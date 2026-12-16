//! Finding `git.exe` and reading a status with it (`docs/design/git.md`,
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
    let mut command = command_in(git, root);
    command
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
    command
}

/// The files of the repository whose root is `root`, those not yet added with
/// them and the ignored ones not, each ended by a zero.
fn files_command(git: &Path, root: &Path) -> Command {
    let mut command = command_in(git, root);
    command.args([
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--deduplicate",
    ]);
    command
}

/// The files of an approved repository, as paths from its root with `/`. As
/// [`read_status`], what its analysis came from is compared first.
pub fn read_files(
    git: &Path,
    repository: &Approved,
    timeout: Duration,
) -> Result<Vec<String>, Failure> {
    if !repository.is_current() {
        return Err(Failure::Changed);
    }
    let output = run(files_command(git, repository.root()), timeout)?;
    Ok(output
        .split(|&byte| byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

/// The lines a file of the folder differs by, against the index.
fn diff_command(git: &Path, root: &Path, file: &str) -> Command {
    let mut command = command_in(git, root);
    command.args([
        "--literal-pathspecs",
        "--no-optional-locks",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--unified=0",
        "--",
        file,
    ]);
    command
}

/// Where the lines of `file` (from the root, with `/`) on disk differ from
/// the index's. As [`read_status`], what the analysis came from is compared
/// first.
pub fn read_hunks(
    git: &Path,
    repository: &Approved,
    file: &str,
    timeout: Duration,
) -> Result<Vec<Hunk>, Failure> {
    if !repository.is_current() {
        return Err(Failure::Changed);
    }
    let output = run(diff_command(git, repository.root(), file), timeout)?;
    Ok(hunks(&output))
}

/// The difference of `file` (from the root, with `/`), as git writes it:
/// the working tree against the index, or `staged`, the index against `HEAD`
/// (`original`: what a renamed file was called there).
pub fn read_patch(
    git: &Path,
    repository: &Approved,
    file: &str,
    original: Option<&str>,
    staged: bool,
    timeout: Duration,
) -> Result<Vec<u8>, Failure> {
    if !repository.is_current() {
        return Err(Failure::Changed);
    }
    let mut command = command_in(git, repository.root());
    command.args([
        "-c",
        "diff.suppressBlankEmpty=false",
        "--literal-pathspecs",
        "--no-optional-locks",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--unified=3",
        "--find-renames",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ]);
    if staged {
        command.arg("--cached");
    }
    command.arg("--").args(original).arg(file);
    run(command, timeout)
}

/// A stretch of a file that differs, by its place in the file as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunk {
    /// Lines that are gone.
    pub removed: u64,
    /// The first line that is new, from 1; with none, the line after which
    /// lines are gone (0: before the first).
    pub start: u64,
    /// The lines that are new.
    pub added: u64,
}

/// The hunks of a diff of one file: its `@@ -a,b +c,d @@` lines.
fn hunks(diff: &[u8]) -> Vec<Hunk> {
    // `12` or `12,3`: where, and how many (one when not said).
    let range = |text: &str| {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse::<u64>().ok()?, count.parse::<u64>().ok()?))
    };
    diff.split(|&b| b == b'\n')
        .filter_map(|line| {
            let line = line.strip_prefix(b"@@ -")?;
            let text = String::from_utf8_lossy(line);
            let (old, rest) = text.split_once(" +")?;
            let (new, _) = rest.split_once(" @@")?;
            let ((_, removed), (start, added)) = (range(old)?, range(new)?);
            Some(Hunk {
                removed,
                start,
                added,
            })
        })
        .collect()
}

/// git on the repository whose root is `root`, and on no other.
pub(super) fn command_in(git: &Path, root: &Path) -> Command {
    let mut command = Command::new(git);
    command
        // A folder that only looks like a bare repository is refused.
        .args(["-c", "safe.bareRepository=explicit"])
        .arg("-C")
        .arg(root);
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
            // "nothing to commit" is said on the other output.
            .or_else(|| {
                Some(
                    String::from_utf8_lossy(output.as_deref().unwrap_or_default())
                        .trim()
                        .to_string(),
                )
            })
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| format!("git ended with {status}"));
        return Err(Failure::Refused(message));
    }
    output.ok_or(Failure::TooLong)
}

#[cfg(test)]
mod tests;
