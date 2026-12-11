//! The fallback engine (`docs/design/git-plan.md`, G14): a status read by
//! **libgit2**, in the process, when git is not installed. It fills the same
//! [`RepoStatus`] as git.
//!
//! As for git, **only an [`Approved`] repository is read**: the same trust and
//! analysis, so that installing git changes nothing of what was approved. And
//! the repository read is the one analysed: no search of the folders above,
//! and nothing that only looks like a bare repository.
//!
//! libgit2 runs no program (no file monitor, hook or external filter, so what
//! such a filter changes may look modified), keeps libgit2's owner check, and
//! is never asked to write the index. A status **cannot be interrupted**: after
//! the timeout we stop waiting, and start no other run for that repository
//! until this one ends.
//!
//! These calls block: they belong on a worker thread.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use git2::{ErrorCode, Repository, RepositoryOpenFlags, Status, StatusEntry, StatusOptions};

use super::git::Failure;
use super::status::{Branch, RepoStatus, State};
use super::trust::{Approved, same_folder};

/// The repositories being read, by their root in lower case.
static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// A repository's turn to be read, given back when dropped.
struct Turn(String);

impl Turn {
    /// `None` while another has it.
    fn claim(root: &Path) -> Option<Self> {
        let key = root.to_string_lossy().to_lowercase();
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let free = running.get_or_insert_default().insert(key.clone());
        // `then`, not `then_some`: a `Turn` made and thrown away would give
        // the other's turn back, locking the list we hold (and so never end).
        free.then(|| Self(key))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(running) = running.as_mut() {
            running.remove(&self.0);
        }
    }
}

/// The status of an approved repository. As [`super::git::read_status`], the
/// files its analysis came from are compared first.
pub fn read_status(
    repository: &Approved,
    ignored: bool,
    timeout: Duration,
) -> Result<RepoStatus, Failure> {
    if !repository.is_current() {
        return Err(Failure::Changed);
    }
    let root = repository.root().to_path_buf();
    let turn = Turn::claim(&root).ok_or(Failure::StillRunning)?;
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("libgit2".into())
        .spawn(move || {
            // Held until the read ends, waited for or not.
            let _turn = turn;
            let _ = sender.send(read(&root, ignored));
        })
        .map_err(|error| Failure::NotStarted(error.to_string()))?;
    match receiver.recv_timeout(timeout) {
        Ok(result) => result.map_err(Failure::Refused),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(Failure::TimedOut),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(Failure::Refused("the read ended with nothing".to_string()))
        }
    }
}

/// Whether two paths lead to the same folder, as the disk says.
fn same_place(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    match (real(a), real(b)) {
        (Some(a), Some(b)) => same_folder(&a.to_string_lossy(), &b.to_string_lossy()),
        _ => false,
    }
}

/// The repository **at** `root` and no other.
fn open(root: &Path) -> Result<Repository, String> {
    let none: [&OsStr; 0] = [];
    // `NO_SEARCH`: a `.git` that is not valid does not lead to a parent's.
    // Without `FROM_ENV`, no variable redirects it.
    let repository = Repository::open_ext(root, RepositoryOpenFlags::NO_SEARCH, none)
        .map_err(|error| error.message().to_string())?;
    // A folder only laid out as a repository is its own git folder.
    if repository.is_bare() || same_place(repository.path(), root) {
        return Err("not a repository with its own .git".to_string());
    }
    Ok(repository)
}

fn read(root: &Path, ignored: bool) -> Result<RepoStatus, String> {
    let repository = open(root)?;
    let mut options = StatusOptions::new();
    // As `git status --untracked-files=normal --renames`: an untracked folder
    // is one entry, and renames are looked for in the index only (git pairs
    // no untracked file with a deleted one).
    options
        .include_untracked(true)
        .recurse_untracked_dirs(false)
        .include_ignored(ignored)
        .recurse_ignored_dirs(false)
        .renames_head_to_index(true)
        .renames_index_to_workdir(false)
        .exclude_submodules(false);
    let statuses = repository
        .statuses(Some(&mut options))
        .map_err(|error| error.message().to_string())?;
    let changes = statuses.iter().map(|entry| change(&entry));
    Ok(RepoStatus::from_changes(branch(&repository), changes))
}

/// The two sides of an entry, as [`RepoStatus`] counts them.
fn sides(flags: Status) -> (Option<State>, Option<State>) {
    // As git's `u` records: the conflict alone, on the side not staged.
    if flags.contains(Status::CONFLICTED) {
        return (None, Some(State::Conflict));
    }
    let staged = if flags.intersects(Status::INDEX_NEW | Status::INDEX_MODIFIED) {
        Some(State::Staged)
    } else if flags.contains(Status::INDEX_DELETED) {
        Some(State::Deleted)
    } else if flags.contains(Status::INDEX_RENAMED) {
        Some(State::Renamed)
    } else if flags.contains(Status::INDEX_TYPECHANGE) {
        Some(State::Staged)
    } else {
        None
    };
    let not_staged = if flags.contains(Status::WT_DELETED) {
        Some(State::Deleted)
    } else if flags.intersects(Status::WT_MODIFIED | Status::WT_TYPECHANGE) {
        Some(State::Modified)
    } else if flags.contains(Status::WT_RENAMED) {
        Some(State::Renamed)
    } else if flags.contains(Status::WT_NEW) {
        Some(State::Untracked)
    } else if flags.contains(Status::IGNORED) {
        Some(State::Ignored)
    } else if flags.contains(Status::WT_UNREADABLE) {
        Some(State::Modified)
    } else {
        None
    };
    (staged, not_staged)
}

/// One entry: its path now (a folder's ends with `/`), its sides, and the
/// path before a rename.
fn change(entry: &StatusEntry<'_>) -> (String, Option<State>, Option<State>, Option<String>) {
    let (staged, not_staged) = sides(entry.status());
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    // The entry's own path is the old one of a rename.
    let (mut path, mut original) = (text(entry.path_bytes()), None);
    if let Some(delta) = entry
        .head_to_index()
        .filter(|_| staged == Some(State::Renamed))
        && let (Some(old), Some(new)) =
            (delta.old_file().path_bytes(), delta.new_file().path_bytes())
    {
        (path, original) = (text(new), Some(text(old)));
    }
    (path, staged, not_staged, original)
}

/// The branch, and how far it is from its upstream.
fn branch(repository: &Repository) -> Branch {
    let mut branch = Branch::default();
    let head = match repository.head() {
        Ok(head) => head,
        // No commit yet: `HEAD` names the branch to be.
        Err(error) if error.code() == ErrorCode::UnbornBranch => {
            branch.name = repository.find_reference("HEAD").ok().and_then(|head| {
                let target = String::from_utf8_lossy(head.symbolic_target_bytes()?);
                target.strip_prefix("refs/heads/").map(str::to_string)
            });
            return branch;
        }
        Err(_) => return branch,
    };
    let commit = head.target();
    branch.commit = commit.map(|commit| commit.to_string());
    if repository.head_detached().unwrap_or(false) {
        return branch;
    }
    let name = String::from_utf8_lossy(head.shorthand_bytes()).into_owned();
    let upstream = repository
        .find_branch(&name, git2::BranchType::Local)
        .and_then(|local| local.upstream());
    branch.name = Some(name);
    if let Ok(upstream) = upstream {
        branch.upstream = upstream
            .name_bytes()
            .ok()
            .map(|name| String::from_utf8_lossy(name).into_owned());
        let other = upstream.get().target();
        if let (Some(here), Some(there)) = (commit, other)
            && let Ok((ahead, behind)) = repository.graph_ahead_behind(here, there)
        {
            branch.ahead = u32::try_from(ahead).unwrap_or(u32::MAX);
            branch.behind = u32::try_from(behind).unwrap_or(u32::MAX);
        }
    }
    branch
}

#[cfg(test)]
mod tests;
