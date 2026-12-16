//! What a window knows of git in the folder it shows, and what follows from
//! it (`docs/design/git.md`, G11 and G15): the line of the status bar,
//! what `Ctrl+G` does, and the look itself, which a worker thread makes
//! ([`look`]). No window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::analysis::Finding;
use super::commit::{self, CommitInfo};
use super::diff::{self, Diff};
use super::git::{self, EngineChoice, Failure, MINIMUM};
#[cfg(feature = "libgit2")]
use super::libgit;
use super::refresh;
use super::status::{Branch, RepoStatus, Side, State};
use super::trust::{self, TrustList, Verdict};
use super::write::{self, Op};
use y_core::icon::guard;

/// How long git may take to say its version.
const TIMEOUT: Duration = Duration::from_secs(10);

/// What git is, where the folder shown is.
#[derive(Debug, Clone, Default)]
pub enum Seen {
    /// No repository (or git is off, or the folder is not local), or not
    /// looked yet.
    #[default]
    Outside,
    /// A repository nobody has trusted: nothing of it has been read.
    Untrusted {
        root: String,
    },
    /// Trusted, and git not asked to show it.
    Hidden {
        root: String,
    },
    /// Trusted, and its configuration asks for something not accepted.
    Blocked {
        root: String,
    },
    /// git is reading it.
    Reading {
        root: String,
    },
    Ready {
        root: String,
        status: Arc<RepoStatus>,
    },
    Failed {
        root: String,
        message: String,
    },
}

impl Seen {
    pub fn root(&self) -> Option<&str> {
        match self {
            Seen::Outside => None,
            Seen::Untrusted { root }
            | Seen::Hidden { root }
            | Seen::Blocked { root }
            | Seen::Reading { root }
            | Seen::Ready { root, .. }
            | Seen::Failed { root, .. } => Some(root),
        }
    }

    /// Whether `folder` is the repository's root or under it, by the text.
    pub fn covers(&self, folder: &str) -> bool {
        self.root().is_some_and(|root| holds(root, folder))
    }

    /// What the status bar adds; `None`: nothing of git.
    pub fn status_text(&self) -> Option<String> {
        Some(match self {
            Seen::Outside => return None,
            Seen::Untrusted { .. } | Seen::Hidden { .. } => "git repository · Ctrl+G".into(),
            Seen::Blocked { .. } => {
                "git blocked: its configuration needs your confirmation · Ctrl+G".into()
            }
            Seen::Reading { .. } => "git: reading…".into(),
            Seen::Ready { status, .. } => summary(status),
            Seen::Failed { message, .. } => {
                format!("git: {}", message.lines().next().unwrap_or("failed"))
            }
        })
    }
}

/// Whether `folder` is `root` or under it (case ignored).
pub fn holds(root: &str, folder: &str) -> bool {
    let (root, folder) = (compared(root), compared(folder));
    folder
        .strip_prefix(&root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

fn compared(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}

/// `main ↑1 ↓2`: the branch, and how far it is from its upstream.
pub fn branch_text(branch: &Branch) -> String {
    let mut text = match (&branch.name, &branch.commit) {
        (Some(name), _) => name.clone(),
        (None, Some(commit)) => {
            format!("{} (detached)", commit.get(..7).unwrap_or(commit))
        }
        (None, None) => "(no commit)".to_string(),
    };
    if branch.ahead > 0 {
        text += &format!(" ↑{}", branch.ahead);
    }
    if branch.behind > 0 {
        text += &format!(" ↓{}", branch.behind);
    }
    text
}

/// `main ↑1 ↓2 · 2 staged · 3 modified · 2 untracked`, or `main · clean`.
pub fn summary(status: &RepoStatus) -> String {
    let text = branch_text(&status.branch);
    let totals = status.totals();
    let staged: u32 = State::ALL
        .iter()
        .map(|&state| totals.count(Side::Staged, state))
        .sum();
    let not_staged = [
        (State::Conflict, "in conflict"),
        (State::Deleted, "deleted"),
        (State::Modified, "modified"),
        (State::Renamed, "renamed"),
        (State::Untracked, "untracked"),
    ];
    let mut parts = Vec::new();
    if staged > 0 {
        parts.push(format!("{staged} staged"));
    }
    for (state, word) in not_staged {
        let count = totals.count(Side::NotStaged, state);
        if count > 0 {
            parts.push(format!("{count} {word}"));
        }
    }
    if parts.is_empty() {
        parts.push("clean".to_string());
    }
    if status.fallback {
        parts.push("read by libgit2".to_string());
    }
    text + " · " + &parts.join(" · ")
}

/// What `Ctrl+G` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Toggle {
    /// git is off in the settings.
    Off,
    NoRepository,
    /// Look at its configuration and ask whether to trust it.
    Ask(String),
    Show(String),
    Hide(String),
}

pub fn toggle(enabled: bool, seen: &Seen) -> Toggle {
    if !enabled {
        return Toggle::Off;
    }
    match seen {
        Seen::Outside => Toggle::NoRepository,
        Seen::Untrusted { root } | Seen::Blocked { root } => Toggle::Ask(root.clone()),
        Seen::Hidden { root } => Toggle::Show(root.clone()),
        Seen::Reading { root } | Seen::Ready { root, .. } | Seen::Failed { root, .. } => {
            Toggle::Hide(root.clone())
        }
    }
}

/// What the user chose with `Ctrl+G` or the menu, for as long as the program
/// runs: per repository, over what the settings say.
#[derive(Debug, Clone, Default)]
pub struct Choices(Option<HashMap<String, bool>>);

impl Choices {
    pub const fn new() -> Self {
        Self(None)
    }

    pub fn set(&mut self, root: &str, shown: Option<bool>) {
        let choices = self.0.get_or_insert_default();
        match shown {
            Some(shown) => choices.insert(compared(root), shown),
            None => choices.remove(&compared(root)),
        };
    }

    pub fn is_shown(&self, list: &TrustList, root: &str) -> bool {
        self.0
            .as_ref()
            .and_then(|choices| choices.get(&compared(root)))
            .copied()
            .unwrap_or_else(|| list.is_shown(root))
    }
}

/// What a look needs.
#[derive(Debug, Clone)]
pub struct Request {
    /// The folder shown.
    pub folder: String,
    pub list: TrustList,
    pub choices: Choices,
    /// `<git program>`.
    pub program: String,
    /// `<git engine>`.
    pub engine: EngineChoice,
    /// `<git ignored>`: ignored files are asked for.
    pub ignored: bool,
    /// `<git timeout>`.
    pub timeout: Duration,
}

/// A look's answer, with how long its parts took (for `--stats`).
#[derive(Debug, Clone, Default)]
pub struct Looked {
    pub seen: Seen,
    /// Trust and the analysis of the configuration.
    pub checked: Option<Duration>,
    /// git's own run.
    pub read: Option<Duration>,
    /// git was ended for taking too long (G12).
    pub timed_out: bool,
    /// Where else than under its root the repository changes (G8).
    pub elsewhere: Option<PathBuf>,
}

/// The repository root above `folder`: the first folder holding `.git`.
pub fn find_root(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .map(Path::to_path_buf)
}

/// The git to run, new enough. Its version is asked once per path.
fn usable_git(program: &str) -> Result<PathBuf, String> {
    let git = git::find_installed_git(Some(program)).ok_or_else(|| {
        if program.is_empty() {
            "git.exe was not found in the PATH".to_string()
        } else {
            format!("{program} is not there (<git program>)")
        }
    })?;
    static ASKED: Mutex<Option<(PathBuf, git::Version)>> = Mutex::new(None);
    let known = ASKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .filter(|(path, _)| *path == git)
        .map(|&(_, version)| version);
    let version = match known {
        Some(version) => version,
        None => {
            let version = git::version_of(&git, TIMEOUT).map_err(|e| describe(&e, TIMEOUT))?;
            // Only a good one is remembered: git may be updated.
            if version >= MINIMUM {
                *ASKED
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    Some((git.clone(), version));
            }
            version
        }
    };
    if version < MINIMUM {
        return Err(format!(
            "git {version} is too old: {MINIMUM} or later is needed"
        ));
    }
    Ok(git)
}

fn describe(failure: &Failure, timeout: Duration) -> String {
    match failure {
        Failure::NotStarted(why) => format!("git did not start: {why}"),
        Failure::TimedOut => format!("git took more than {} s", timeout.as_secs()),
        Failure::Refused(message) => message.clone(),
        Failure::TooLong => "git wrote too much".to_string(),
        Failure::Changed => "the configuration keeps changing".to_string(),
        Failure::StillRunning => "the last read is still running".to_string(),
    }
}

/// [`describe`] for libgit2's runs: its own words are kept as they are.
#[cfg(feature = "libgit2")]
fn describe_libgit2(failure: &Failure, timeout: Duration) -> String {
    match failure {
        Failure::TimedOut => format!("libgit2 took more than {} s", timeout.as_secs()),
        other => format!("libgit2: {}", describe(other, timeout)),
    }
}

/// What reads a status.
enum Engine {
    Git(PathBuf),
    #[cfg(feature = "libgit2")]
    Libgit2,
}

/// Whether libgit2 is to read: asked for, or git **not found**. A `program`
/// that is set and not there is a mistake to show, not git missing; and a git
/// that is there and fails shows its error.
fn takes_libgit2(choice: EngineChoice, program: &str, found: bool) -> bool {
    match choice {
        EngineChoice::Libgit2 => true,
        EngineChoice::Git => false,
        EngineChoice::Auto => !found && program.is_empty(),
    }
}

fn engine(choice: EngineChoice, program: &str) -> Result<Engine, String> {
    // The `PATH` is not searched for an engine that will not be used.
    let found = choice != EngineChoice::Libgit2 && git::find_installed_git(Some(program)).is_some();
    if takes_libgit2(choice, program, found) {
        fallback(choice, program)
    } else {
        usable_git(program).map(Engine::Git)
    }
}

#[cfg(feature = "libgit2")]
fn fallback(_: EngineChoice, _: &str) -> Result<Engine, String> {
    Ok(Engine::Libgit2)
}

/// A build without libgit2: asked for by name, it says so; otherwise there
/// is simply no git, and that is what is said.
#[cfg(not(feature = "libgit2"))]
fn fallback(choice: EngineChoice, program: &str) -> Result<Engine, String> {
    if choice == EngineChoice::Libgit2 {
        return Err("libgit2 is not built into this Y-Plore (<git engine>)".to_string());
    }
    usable_git(program).map(Engine::Git)
}

/// The files git knows under the folder of `request`, as paths from it with
/// `/`. `None` where git may not or cannot say: no repository, not trusted, no
/// git. Where it may run is as for [`look`]. **On a worker thread.**
pub fn files(request: &Request) -> Option<Vec<String>> {
    if guard::is_remote(&request.folder) {
        return None;
    }
    let folder = Path::new(&request.folder);
    let root = find_root(folder)?;
    let name = root.to_str()?;
    if !request.list.is_trusted(name) {
        return None;
    }
    let Verdict::Approved(approved) = trust::check(&request.list, name) else {
        return None;
    };
    let git = usable_git(&request.program).ok()?;
    let files = git::read_files(&git, &approved, request.timeout).ok()?;
    let inside = folder
        .strip_prefix(&root)
        .ok()?
        .to_str()?
        .replace('\\', "/");
    Some(under(files, &inside))
}

/// Those of `files` under the folder `inside` (empty: all), from it.
fn under(files: Vec<String>, inside: &str) -> Vec<String> {
    if inside.is_empty() {
        return files;
    }
    files
        .into_iter()
        .filter_map(|file| {
            let (first, rest) = file.split_at_checked(inside.len())?;
            let rest = rest.strip_prefix('/')?;
            first.eq_ignore_ascii_case(inside).then(|| rest.to_string())
        })
        .collect()
}

/// The git, the repository and the path from its root of `file`, under the
/// repository of `request.folder`. `None` where git may not or cannot run.
fn approved_file(request: &Request, file: &str) -> Option<(PathBuf, trust::Approved, String)> {
    if guard::is_remote(&request.folder) {
        return None;
    }
    let root = find_root(Path::new(&request.folder))?;
    let name = root.to_str()?;
    if !request.list.is_trusted(name) || !holds(name, file) {
        return None;
    }
    let Verdict::Approved(approved) = trust::check(&request.list, name) else {
        return None;
    };
    let relative = file.get(name.len()..)?.trim_start_matches('\\');
    if relative.is_empty() {
        return None;
    }
    let git = usable_git(&request.program).ok()?;
    Some((git, approved, relative.replace('\\', "/")))
}

/// Where `file` differs from the index. `None` where git may not or cannot
/// say, as for [`files`]. **On a worker thread.**
pub fn hunks(request: &Request, file: &str) -> Option<Vec<git::Hunk>> {
    let (git, approved, relative) = approved_file(request, file)?;
    git::read_hunks(&git, &approved, &relative, request.timeout).ok()
}

/// The difference of `file`, staged or not ([`git::read_patch`]). The error
/// is what to show in its place. **On a worker thread.**
pub fn diff(
    request: &Request,
    file: &str,
    original: Option<&str>,
    staged: bool,
) -> Result<Diff, String> {
    let (git, approved, relative) = approved_file(request, file).ok_or("Git may not run here")?;
    git::read_patch(
        &git,
        &approved,
        &relative,
        original,
        staged,
        request.timeout,
    )
    .map(|output| diff::parse(&output))
    .map_err(|failure| describe(&failure, request.timeout))
}

/// What a commit box starts from; `None` where git may not or cannot run.
/// **On a worker thread.**
pub fn commit_info(request: &Request) -> Option<CommitInfo> {
    let root = &request.folder;
    if guard::is_remote(root) || !request.list.is_trusted(root) {
        return None;
    }
    let Verdict::Approved(approved) = trust::check(&request.list, root) else {
        return None;
    };
    let git = usable_git(&request.program).ok()?;
    Some(commit::read(&git, &approved, request.timeout))
}

/// What became of a write.
#[derive(Debug)]
pub enum Written {
    Done,
    /// Nothing was done: these must be accepted first.
    Unaccepted(Vec<Finding>),
    Failed(String),
}

/// Makes `op` in the repository whose root is `request.folder`. **On a worker
/// thread.**
pub fn write(request: &Request, op: &Op) -> Written {
    let root = &request.folder;
    if guard::is_remote(root) {
        return Written::Failed("git is not used on the network".into());
    }
    let approved = match trust::check_write(&request.list, root) {
        Verdict::Untrusted => return Written::Failed("This repository is not trusted".into()),
        Verdict::Blocked { waiting, .. } => return Written::Unaccepted(waiting),
        Verdict::Approved(approved) => approved,
    };
    match usable_git(&request.program) {
        Ok(git) => match write::apply(&git, &approved, op) {
            Ok(()) => Written::Done,
            Err(failure) => Written::Failed(describe(&failure, write::TIME)),
        },
        Err(message) => Written::Failed(message),
    }
}

/// Looks at git for the folder of `request`. `reading` is told the root just
/// before git runs, which can take long. **Disk and process work: on a worker
/// thread.**
pub fn look(request: &Request, reading: impl FnOnce(&str)) -> Looked {
    let mut looked = Looked::default();
    // Shares and distributions are left alone for now (G12).
    if guard::is_remote(&request.folder) {
        return looked;
    }
    let Some(root) = find_root(Path::new(&request.folder)) else {
        return looked;
    };
    let Some(root) = root.to_str().map(str::to_string) else {
        return looked;
    };
    if !request.list.is_trusted(&root) {
        looked.seen = Seen::Untrusted { root };
        return looked;
    }
    if !request.choices.is_shown(&request.list, &root) {
        looked.seen = Seen::Hidden { root };
        return looked;
    }
    let mut reading = Some(reading);
    // Once more if the configuration changes between the check and the run.
    for last in [false, true] {
        let started = Instant::now();
        let verdict = trust::check(&request.list, &root);
        looked.checked = Some(started.elapsed());
        let approved = match verdict {
            Verdict::Untrusted => {
                looked.seen = Seen::Untrusted { root };
                return looked;
            }
            Verdict::Blocked { .. } => {
                looked.seen = Seen::Blocked { root };
                return looked;
            }
            Verdict::Approved(approved) => approved,
        };
        looked.elsewhere = refresh::outside_git_folder(Path::new(&root));
        let engine = match engine(request.engine, &request.program) {
            Ok(engine) => engine,
            Err(message) => {
                looked.seen = Seen::Failed { root, message };
                return looked;
            }
        };
        if let Some(reading) = reading.take() {
            reading(&root);
        }
        let started = Instant::now();
        let result = match &engine {
            Engine::Git(git) => git::read_status(git, &approved, request.ignored, request.timeout),
            #[cfg(feature = "libgit2")]
            Engine::Libgit2 => libgit::read_status(&approved, request.ignored, request.timeout)
                .map(|mut status| {
                    status.fallback = true;
                    status
                }),
        };
        looked.read = Some(started.elapsed());
        // Either way nothing more is read by itself (G12).
        looked.timed_out = matches!(result, Err(Failure::TimedOut | Failure::StillRunning));
        looked.seen = match result {
            Ok(status) => Seen::Ready {
                root,
                status: Arc::new(status),
            },
            Err(Failure::Changed) if !last => continue,
            Err(failure) => {
                let message = match engine {
                    Engine::Git(_) => describe(&failure, request.timeout),
                    #[cfg(feature = "libgit2")]
                    Engine::Libgit2 => describe_libgit2(&failure, request.timeout),
                };
                Seen::Failed { root, message }
            }
        };
        return looked;
    }
    looked
}

/// One look at a time for a window, and one waiting: more asked meanwhile are
/// the same wait.
#[derive(Debug, Default)]
pub struct Turns {
    busy: bool,
    again: bool,
}

impl Turns {
    /// A look is wanted. True: start one now.
    pub fn want(&mut self) -> bool {
        if self.busy {
            self.again = true;
            false
        } else {
            self.busy = true;
            true
        }
    }

    /// Whether a look runs.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// The look ended. True: another was wanted meanwhile, start it now.
    pub fn ended(&mut self) -> bool {
        let again = std::mem::take(&mut self.again);
        self.busy = again;
        again
    }
}

#[cfg(test)]
mod tests;
