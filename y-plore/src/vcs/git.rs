//! Finding `git.exe` and reading a status with it (`docs/design/git-plan.md`,
//! "How git is run").
//!
//! **A status can run programs a repository's configuration names.** So
//! [`read_status`] takes only an [`Approved`] repository: trusted, its
//! configuration analysed and unchanged since (G7). What this module also
//! guarantees is that git reads **that** repository and no other: it may not go up to a parent's, nor take a plain folder for a
//! bare repository, either of which would use a configuration nobody looked
//! at.
//!
//! These calls block: they belong on a worker thread.

use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::PCWSTR;

use super::status::RepoStatus;
use super::trust::Approved;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The most output taken from git: far more than any status worth showing.
const MAX_OUTPUT: u64 = 64 * 1024 * 1024;

/// How long the output may take to end once git has.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);

/// Variables that would make git read something else than the folder given.
const REDIRECTS: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

/// Why there is no status.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The process could not be started.
    NotStarted(String),
    /// It took too long and was ended.
    TimedOut,
    /// Git said no: what it wrote on its error output.
    Refused(String),
    /// More output than is taken.
    TooLong,
    /// What was analysed has changed since: it must be checked again.
    Changed,
    /// A read that could not be ended is still running (libgit2).
    StillRunning,
}

/// `<git engine>`: what reads a status (G14).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EngineChoice {
    /// git when it is found, else libgit2.
    #[default]
    Auto,
    Git,
    Libgit2,
}

impl EngineChoice {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "auto" => Self::Auto,
            "git" => Self::Git,
            "libgit2" => Self::Libgit2,
            _ => return None,
        })
    }
}

/// `git.exe`: `program` if one is set (a full path to it), else the first of
/// the `PATH` folders that has it. Relative `PATH` entries are skipped, so git
/// is never taken from the folder being looked at.
pub fn find_git(
    program: Option<&str>,
    path_variable: Option<&std::ffi::OsStr>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(program) = program.map(str::trim).filter(|p| !p.is_empty()) {
        let program = PathBuf::from(program);
        // A program that is set and not there is not replaced by another.
        return (program.is_absolute() && is_file(&program)).then_some(program);
    }
    std::env::split_paths(path_variable?)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("git.exe"))
        .find(|candidate| is_file(candidate))
}

/// [`find_git`] with this process's `PATH` and the disk.
pub fn find_installed_git(program: Option<&str>) -> Option<PathBuf> {
    find_git(program, std::env::var_os("PATH").as_deref(), |path| {
        path.is_file()
    })
}

/// The oldest git used: the first that knows `safe.bareRepository`. An older
/// one ignores the setting without a word, and would take a folder laid out as
/// a bare repository.
pub const MINIMUM: Version = Version(2, 38);

/// A git version, as far as it matters here: major and minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.0, self.1)
    }
}

/// The version in what `git --version` writes
/// (`git version 2.54.0.windows.1`).
pub fn parse_version(text: &str) -> Option<Version> {
    let numbers = text.trim().strip_prefix("git version ")?;
    let mut parts = numbers.split(['.', ' ', '-']);
    Some(Version(
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}

/// Asks `git` its version. It reads no repository: `--version` needs none.
pub fn version_of(git: &Path, timeout: Duration) -> Result<Version, Failure> {
    let mut command = Command::new(git);
    command.arg("--version");
    let output = run(command, timeout)?;
    parse_version(&String::from_utf8_lossy(&output))
        .ok_or_else(|| Failure::Refused("it does not say its version".to_string()))
}

/// The command reading the status of the repository whose root is `root`.
/// What would change the output is written out, whatever the user's settings
/// say. `--no-optional-locks`: the index is not saved, so we never hold its
/// lock.
pub fn status_command(git: &Path, root: &Path, ignored: bool) -> Command {
    let mut command = Command::new(git);
    command
        // A folder that only looks like a bare repository is refused.
        .args(["-c", "safe.bareRepository=explicit"])
        .arg("-C")
        .arg(root)
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
            "--ahead-behind",
            "-z",
            "--untracked-files=normal",
            "--renames",
        ])
        .arg(if ignored {
            "--ignored=traditional"
        } else {
            "--ignored=no"
        });
    for variable in REDIRECTS {
        command.env_remove(variable);
    }
    command.env("GIT_TERMINAL_PROMPT", "0");
    // If `root` is not a repository after all, git must not go up and use a
    // parent's: nobody has looked at that one.
    match root.parent() {
        Some(parent) => command.env("GIT_CEILING_DIRECTORIES", parent),
        None => command.env_remove("GIT_CEILING_DIRECTORIES"),
    };
    command
}

/// The status of an approved repository. The files its analysis came from are
/// compared first; a change in the instant between that and git reading them
/// is not seen.
pub fn read_status(
    git: &Path,
    repository: &Approved,
    ignored: bool,
    timeout: Duration,
) -> Result<RepoStatus, Failure> {
    if !repository.is_current() {
        return Err(Failure::Changed);
    }
    let output = run(status_command(git, repository.root(), ignored), timeout)?;
    Ok(RepoStatus::parse(&output))
}

/// A job holding a process and those it starts, so that all can be ended.
struct Job(HANDLE);

impl Job {
    /// `None` if the system refuses: the process alone is then ended.
    fn holding(child: &Child) -> Option<Self> {
        // SAFETY: an unnamed job, and the handle of a child we hold.
        unsafe {
            let job = Self(CreateJobObjectW(None, PCWSTR::null()).ok()?);
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
            Some(job)
        }
    }

    fn end(&self) {
        // SAFETY: our own job.
        let _ = unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Job {
    /// Closing ends nothing: what git leaves running on purpose (its file
    /// monitor) stays.
    fn drop(&mut self) {
        // SAFETY: opened above, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Reads `pipe` to its end on a thread; the bytes, or `None` if they were more
/// than [`MAX_OUTPUT`]. The pipe is emptied either way, so the writer never
/// waits for us.
fn collect(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Option<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut fits = true;
        if let Some(mut pipe) = pipe {
            let _ = pipe.by_ref().take(MAX_OUTPUT).read_to_end(&mut bytes);
            fits = std::io::copy(&mut pipe, &mut std::io::sink()).unwrap_or(0) == 0;
        }
        let _ = sender.send(fits.then_some(bytes));
    });
    receiver
}

/// Runs `command` without a window or input and returns its output. After
/// `timeout` it is ended, with the processes it started. (One started before
/// it joins the job, in the instant after the start, would be missed.)
pub(super) fn run(mut command: Command, timeout: Duration) -> Result<Vec<u8>, Failure> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = command
        .spawn()
        .map_err(|error| Failure::NotStarted(error.to_string()))?;
    let job = Job::holding(&child);
    let output = collect(child.stdout.take());
    let errors = collect(child.stderr.take());

    let milliseconds = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: the handle of a child we hold.
    let waited = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), milliseconds) };
    if waited != WAIT_OBJECT_0 {
        if let Some(job) = &job {
            job.end();
        }
        let _ = child.kill();
        let _ = child.wait();
        return Err(if waited == WAIT_TIMEOUT {
            Failure::TimedOut
        } else {
            Failure::NotStarted("cannot wait for the process".to_string())
        });
    }
    let status = child
        .wait()
        .map_err(|error| Failure::NotStarted(error.to_string()))?;

    // Something git left behind could hold a pipe open: not waited for long.
    let output = output
        .recv_timeout(OUTPUT_GRACE)
        .map_err(|_| Failure::TimedOut)?;
    if !status.success() {
        let message = errors
            .recv_timeout(OUTPUT_GRACE)
            .ok()
            .flatten()
            .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| format!("git ended with {status}"));
        return Err(Failure::Refused(message));
    }
    output.ok_or(Failure::TooLong)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::time::Instant;

    use super::*;
    use crate::vcs::status::{Priority, Side, State};
    use crate::vcs::testing::{Folder, LONG, git, git_in, isolate, repository, status_of};

    #[test]
    fn git_comes_from_the_full_path_folders_only() {
        let variable = OsString::from(r".;tools;C:\one;C:\two");
        let has = |wanted: &'static str| move |path: &Path| path == Path::new(wanted);
        assert_eq!(
            find_git(None, Some(&variable), has(r"C:\two\git.exe")),
            Some(PathBuf::from(r"C:\two\git.exe"))
        );
        // `.` and `tools` have it: they are relative, so not asked.
        assert_eq!(
            find_git(None, Some(&variable), |path| path.is_relative()),
            None
        );
        assert_eq!(find_git(None, None, |_| true), None);
    }

    #[test]
    fn a_program_that_is_set_is_the_only_one_tried() {
        let variable = OsString::from(r"C:\one");
        let there = |path: &Path| path != Path::new(r"C:\gone\git.exe");
        assert_eq!(
            find_git(Some(r"D:\git\git.exe"), Some(&variable), there),
            Some(PathBuf::from(r"D:\git\git.exe"))
        );
        assert_eq!(
            find_git(Some(r"C:\gone\git.exe"), Some(&variable), there),
            None
        );
        assert_eq!(find_git(Some("git.exe"), Some(&variable), there), None);
        assert_eq!(
            find_git(Some("  "), Some(&variable), there),
            Some(PathBuf::from(r"C:\one\git.exe"))
        );
    }

    #[test]
    fn the_status_command_never_saves_the_index_nor_leaves_the_repository() {
        let command = status_command(Path::new(r"C:\git.exe"), Path::new(r"C:\a\repo"), false);
        let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy()).collect();
        assert!(args.contains(&"--no-optional-locks".into()));
        assert!(args.contains(&"safe.bareRepository=explicit".into()));
        assert!(args.contains(&"--ignored=no".into()));
        assert!(!args.iter().any(|a| a.contains("safe.directory")));
        let variables: Vec<_> = command.get_envs().collect();
        let value = |name: &str| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
        };
        assert_eq!(value("GIT_DIR"), Some(None), "removed");
        assert_eq!(
            value("GIT_CEILING_DIRECTORIES"),
            Some(Some(std::ffi::OsStr::new(r"C:\a")))
        );
    }

    #[test]
    fn the_version_is_read_and_old_ones_are_below_the_minimum() {
        let version = |text| parse_version(text);
        assert_eq!(
            version(
                "git version 2.54.0.windows.1
"
            ),
            Some(Version(2, 54))
        );
        assert_eq!(version("git version 2.38.0"), Some(MINIMUM));
        assert!(version("git version 2.37.9").is_some_and(|v| v < MINIMUM));
        assert!(version("git version 3.0.0-rc1").is_some_and(|v| v > MINIMUM));
        assert_eq!(version("hg 6.0"), None);
        assert_eq!(MINIMUM.to_string(), "2.38");
    }

    #[test]
    fn a_process_that_takes_too_long_is_ended() {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        // About thirty seconds, to this machine only.
        let mut command = Command::new(format!(r"{system}\System32\ping.exe"));
        command.args(["-n", "30", "127.0.0.1"]);
        let started = Instant::now();
        assert_eq!(
            run(command, Duration::from_millis(300)),
            Err(Failure::TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_program_that_is_not_there_is_not_started() {
        let result = run(Command::new(r"C:\no\such\git.exe"), LONG);
        assert!(matches!(result, Err(Failure::NotStarted(_))), "{result:?}");
    }

    // The tests below run the installed git (see `testing`).

    /// What git says without our protections: shows that a test of one tests
    /// something.
    fn unprotected_status(git: &Path, root: &Path) -> Result<Vec<u8>, Failure> {
        let mut command = Command::new(git);
        command
            .arg("-C")
            .arg(root)
            .args(["status", "--porcelain=v2"]);
        isolate(&mut command);
        run(command, LONG)
    }

    #[test]
    fn a_real_status_gives_each_state_on_its_side() {
        use State::*;
        let Some(git) = git() else { return };
        let folder = repository(&git);
        folder.write("edited.txt", "changed\n");
        folder.write("twice.txt", "staged\n");
        git_in(&git, &folder.0, &["add", "twice.txt"]);
        folder.write("twice.txt", "and changed again\n");
        std::fs::remove_file(folder.0.join("dir/gone.txt")).expect("delete");
        git_in(&git, &folder.0, &["rm", "--quiet", "dir/removed.txt"]);
        git_in(&git, &folder.0, &["mv", "old name.txt", "né w.txt"]);
        git_in(
            &git,
            &folder.0,
            &["rm", "--quiet", "--cached", "untracked-later.txt"],
        );
        folder.write("new/deep/file.txt", "new\n");
        folder.write("trace.log", "ignored\n");

        let status = status_of(&git, &folder.0).expect("a status");
        let priority = Priority::default();
        let column = |path: &str| {
            let totals = status.row(path).unwrap_or_default();
            (
                totals.most_urgent(Side::Staged, &priority),
                totals.most_urgent(Side::NotStaged, &priority),
            )
        };
        assert!(status.branch.name.is_some() && status.branch.commit.is_some());
        assert_eq!(column("edited.txt"), (None, Some(Modified)));
        assert_eq!(column("twice.txt"), (Some(Staged), Some(Modified)));
        assert_eq!(column("dir/gone.txt"), (None, Some(Deleted)));
        assert_eq!(column("dir/removed.txt"), (Some(Deleted), None));
        assert_eq!(column("dir"), (Some(Deleted), Some(Deleted)));
        assert_eq!(column("né w.txt"), (Some(Renamed), None));
        assert_eq!(
            status
                .change("né w.txt")
                .and_then(|c| c.original.as_deref()),
            Some("old name.txt")
        );
        assert_eq!(
            column("untracked-later.txt"),
            (Some(Deleted), Some(Untracked))
        );
        assert_eq!(column("new/deep/file.txt"), (None, Some(Untracked)));
        assert_eq!(column("trace.log"), (None, Some(Ignored)));
        assert_eq!(status.row(".gitignore"), None, "unchanged");
    }

    #[test]
    fn a_real_merge_conflict_is_a_conflict() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        let commit = |text: &str| {
            folder.write("edited.txt", text);
            git_in(&git, &folder.0, &["commit", "--quiet", "-am", "change"]);
        };
        git_in(&git, &folder.0, &["checkout", "--quiet", "-b", "other"]);
        commit("theirs\n");
        git_in(&git, &folder.0, &["checkout", "--quiet", "-"]);
        commit("ours\n");
        // The merge fails, which is the point.
        let mut merge = Command::new(&git);
        merge.arg("-C").arg(&folder.0).args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@localhost",
            "merge",
            "other",
        ]);
        isolate(&mut merge);
        assert!(run(merge, LONG).is_err());

        let status = status_of(&git, &folder.0).expect("a status");
        let change = status.change("edited.txt").expect("listed");
        assert_eq!(
            (change.staged, change.not_staged),
            (None, Some(State::Conflict))
        );
        assert_eq!(status.totals().count(Side::NotStaged, State::Conflict), 1);
    }

    /// Both keep their git folder elsewhere: the protections must let them be.
    #[test]
    fn a_submodule_and_a_linked_worktree_are_read() {
        let Some(git) = git() else { return };
        let library = repository(&git);
        let folder = repository(&git);
        let from = library.0.to_str().expect("a UTF-8 path");
        git_in(
            &git,
            &folder.0,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "--quiet",
                "add",
                from,
                "lib",
            ],
        );
        git_in(&git, &folder.0, &["commit", "--quiet", "-m", "lib"]);
        folder.write("lib/edited.txt", "changed in the submodule\n");

        // Seen from the repository above.
        let status = status_of(&git, &folder.0).expect("with a submodule");
        let lib = status.change("lib").expect("the submodule is listed");
        assert_eq!(lib.not_staged, Some(State::Modified));
        // And from inside it, where `.git` is a file.
        let inside = status_of(&git, &folder.0.join("lib")).expect("the submodule");
        assert!(inside.change("edited.txt").is_some());

        let parent = Folder::new();
        let tree = parent.0.join("tree");
        let to = tree.to_str().expect("a UTF-8 path");
        git_in(
            &git,
            &folder.0,
            &["worktree", "add", "--quiet", "-b", "side", to],
        );
        std::fs::write(tree.join("edited.txt"), "changed in the worktree\n").expect("write");
        let linked = status_of(&git, &tree).expect("the linked worktree");
        assert_eq!(linked.branch.name.as_deref(), Some("side"));
        assert!(linked.change("edited.txt").is_some());
    }

    #[test]
    fn reading_a_status_does_not_write_the_index() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        // The same contents written again: git would save the new file times.
        std::thread::sleep(Duration::from_millis(20));
        folder.write("edited.txt", "the contents of edited.txt\n");
        let index = folder.0.join(".git/index");
        let before = std::fs::read(&index).expect("the index");
        let status = status_of(&git, &folder.0).expect("a status");
        assert!(status.changes().is_empty(), "{:?}", status.changes());
        assert_eq!(std::fs::read(&index).expect("the index"), before);
    }

    #[test]
    fn git_does_not_go_up_to_a_parent_repository() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        // A `.git` that is not one, inside a repository.
        let inner = folder.0.join("inner");
        std::fs::create_dir_all(inner.join(".git")).expect("an empty .git");
        let unprotected = unprotected_status(&git, &inner);
        assert!(unprotected.is_ok(), "it goes up: {unprotected:?}");
        let result = status_of(&git, &inner);
        assert!(matches!(result, Err(Failure::Refused(_))), "{result:?}");
    }

    #[test]
    fn a_folder_that_looks_like_a_bare_repository_is_refused() {
        let Some(git) = git() else { return };
        let folder = Folder::new();
        git_in(&git, &folder.0, &["init", "--quiet", "--bare"]);
        // Even one that says it has files.
        git_in(&git, &folder.0, &["config", "core.bare", "false"]);
        git_in(&git, &folder.0, &["config", "core.worktree", "."]);
        let unprotected = unprotected_status(&git, &folder.0);
        assert!(unprotected.is_ok(), "git takes it: {unprotected:?}");
        let result = status_of(&git, &folder.0);
        assert!(matches!(result, Err(Failure::Refused(_))), "{result:?}");
    }
}
