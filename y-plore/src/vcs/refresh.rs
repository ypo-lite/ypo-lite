//! When a status is read again by itself (`docs/design/git-plan.md`, G8):
//! which changes on disk ask for it, how soon, and where else than under the
//! repository's root they can happen. No window.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::analysis::{is_within, tidy};

/// Changes are over when none came for this long.
const QUIET: Duration = Duration::from_millis(500);
/// Changes that never stop do not put a read off longer than this.
const LONGEST: Duration = Duration::from_secs(5);
/// Between two reads: this many times what the last one took, so that a large
/// repository is not read all the time...
const TIMES: u32 = 3;
/// ...but never more than this.
const SPACING: Duration = Duration::from_secs(60);
/// A status older than this is read again when its window is activated.
const STALE: Duration = Duration::from_secs(2);

/// How soon the reads of one repository follow each other.
#[derive(Debug, Default)]
pub struct Pace {
    /// The first and the last change no read has started after.
    changes: Option<(Instant, Instant)>,
    /// When the last read ended, and how long it took.
    last: Option<(Instant, Duration)>,
    /// The last read took too long: no more by itself until one succeeds.
    on_demand: bool,
}

impl Pace {
    /// Something changed on disk.
    pub fn changed(&mut self, now: Instant) {
        let first = self.changes.map_or(now, |(first, _)| first);
        self.changes = Some((first, now));
    }

    /// A read starts: it sees what changed so far.
    pub fn started(&mut self) {
        self.changes = None;
    }

    pub fn ended(&mut self, now: Instant, took: Duration, timed_out: bool) {
        self.last = Some((now, took));
        self.on_demand = timed_out;
    }

    /// How long until a read for the changes is due (zero: now). `None`:
    /// none is wanted.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        if self.on_demand {
            return None;
        }
        let (first, latest) = self.changes?;
        let mut due = (latest + QUIET).min(first + LONGEST);
        if let Some((ended, took)) = self.last {
            due = due.max(ended + took.saturating_mul(TIMES).min(SPACING));
        }
        Some(due.saturating_duration_since(now))
    }

    /// Whether the window's activation should read again.
    pub fn stale(&self, now: Instant) -> bool {
        !self.on_demand
            && self
                .last
                .is_none_or(|(ended, _)| now.saturating_duration_since(ended) >= STALE)
    }
}

/// Whether a change of `path`, relative to a watched folder and with `\`, can
/// change a status. `git_folder`: the watched folder is a git folder, not a
/// repository's files. `modified`: neither created, removed nor renamed.
pub fn wakes(path: &str, modified: bool, git_folder: bool) -> bool {
    let parts: Vec<&str> = path.split('\\').collect();
    let inside = if git_folder {
        &parts[..]
    } else {
        match parts.iter().position(|p| p.eq_ignore_ascii_case(".git")) {
            // A working file.
            None => return true,
            // `.git` itself is "modified" by every file made in it.
            Some(at) if at + 1 == parts.len() => return !modified,
            Some(at) => &parts[at + 1..],
        }
    };
    // Objects come before the reference or the index that uses them. git's
    // file monitor writes a file for each question asked, ours included:
    // following those would never end.
    !(inside.first() == Some(&"objects")
        || inside.contains(&"fsmonitor--daemon")
        || inside.last().is_some_and(|name| name.ends_with(".lock")))
}

/// The git folder of the repository at `root` when it is not under it, as a
/// linked worktree's or a submodule's: the common one, which holds a
/// worktree's own. **Disk work.** Only for a repository the analysis passed.
pub fn outside_git_folder(root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(root.join(".git")).ok()?;
    let git = tidy(&root.join(text.trim().strip_prefix("gitdir:")?.trim()));
    let common = std::fs::read_to_string(git.join("commondir"))
        .map_or_else(|_| git.clone(), |text| tidy(&git.join(text.trim())));
    let remote = common.to_string_lossy().starts_with(r"\\");
    (!remote && !is_within(&common, root)).then_some(common)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vcs::testing::{Folder, git, git_in, repository};

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_read_waits_for_the_changes_to_stop() {
        let start = Instant::now();
        let mut pace = Pace::default();
        assert_eq!(pace.wait(start), None);
        pace.changed(start);
        assert_eq!(pace.wait(start), Some(QUIET));
        pace.changed(start + 300 * MS);
        assert_eq!(pace.wait(start + 300 * MS), Some(QUIET));
        assert_eq!(pace.wait(start + 800 * MS), Some(Duration::ZERO));
        pace.started();
        assert_eq!(pace.wait(start + 800 * MS), None);
    }

    #[test]
    fn changes_that_never_stop_do_not_put_it_off_for_ever() {
        let start = Instant::now();
        let mut pace = Pace::default();
        for step in 0..50 {
            pace.changed(start + 100 * step * MS);
        }
        assert_eq!(pace.wait(start + 4900 * MS), Some(100 * MS));
    }

    #[test]
    fn a_slow_repository_is_read_less_often() {
        let start = Instant::now();
        let mut pace = Pace::default();
        pace.ended(start, 2000 * MS, false);
        pace.changed(start);
        assert_eq!(pace.wait(start), Some(6000 * MS));
        pace.ended(start, Duration::from_secs(300), false);
        assert_eq!(pace.wait(start), Some(SPACING));
    }

    #[test]
    fn after_a_timeout_nothing_is_read_by_itself_until_a_read_succeeds() {
        let start = Instant::now();
        let later = start + Duration::from_secs(100);
        let mut pace = Pace::default();
        pace.ended(start, 10_000 * MS, true);
        pace.changed(start);
        assert_eq!(pace.wait(later), None);
        assert!(!pace.stale(later));
        pace.ended(start, 10 * MS, false);
        assert_eq!(pace.wait(later), Some(Duration::ZERO));
        assert!(pace.stale(later) && !pace.stale(start + MS));
    }

    #[test]
    fn what_cannot_change_a_status_does_not_wake() {
        for path in [
            "src\\main.rs",
            "Cargo.lock",
            "objects\\a",
            ".gitignore",
            ".git\\index",
            ".git\\HEAD",
            ".git\\config",
            ".git\\refs\\heads\\objects",
            ".git\\info\\exclude",
            "sub\\.git\\index",
        ] {
            assert!(wakes(path, true, false), "{path}");
        }
        for path in [
            ".git\\index.lock",
            ".git\\objects",
            ".git\\objects\\ab\\cdef",
            ".git\\fsmonitor--daemon\\cookies\\1-2",
            ".git\\worktrees\\w\\fsmonitor--daemon",
            ".GIT\\refs\\heads\\main.lock",
        ] {
            assert!(!wakes(path, false, false), "{path}");
        }
        assert!(!wakes(".git", true, false));
        assert!(wakes(".git", false, false), "made or removed");
        // The same inside a git folder watched for itself.
        assert!(wakes("worktrees\\w\\index", true, true));
        assert!(!wakes("objects\\ab\\cdef", false, true));
        assert!(!wakes("worktrees\\w\\index.lock", false, true));
    }

    #[test]
    fn a_linked_worktree_s_git_folder_is_found_outside_it() {
        let Some(git_path) = git() else { return };
        let main = repository(&git_path);
        assert_eq!(outside_git_folder(&main.0), None);
        let other = Folder::new();
        let tree = other.0.join("tree");
        let tree_text = tree.to_str().expect("UTF-8");
        git_in(
            &git_path,
            &main.0,
            &["worktree", "add", "--quiet", "--detach", tree_text],
        );
        let found = outside_git_folder(&tree).expect("outside");
        let real = |path: &Path| std::fs::canonicalize(path).expect("it is there");
        assert_eq!(real(&found), real(&main.0.join(".git")));
    }
}
