//! What a window knows of git for the folders on screen (dual pane, plan step
//! 5b): a state per repository, which the panes in it share: one read, one
//! watcher, one pace. Each pane looks for its own folder, one look at a time.
//! No window here: the watcher is the caller's `W`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::refresh::Pace;
use super::session::{Seen, Turns, holds};

/// The panes of a window: 0 the main pane, 1 the second.
pub const PANES: usize = 2;

static OUTSIDE: Seen = Seen::Outside;

/// A repository on screen.
pub struct Repo<W> {
    /// Says which repository its watcher's messages are about.
    pub id: usize,
    /// What is known of it: never [`Seen::Outside`], its root is the key.
    pub seen: Seen,
    pub pace: Pace,
    /// Its git folder, when it is elsewhere.
    pub elsewhere: Option<PathBuf>,
    pub watch: Option<W>,
}

impl<W> Repo<W> {
    pub fn root(&self) -> &str {
        self.seen.root().unwrap_or_default()
    }

    /// Whether it is read, so watched.
    pub fn read(&self) -> bool {
        matches!(
            self.seen,
            Seen::Reading { .. } | Seen::Ready { .. } | Seen::Failed { .. }
        )
    }
}

/// A pane, as git sees it.
#[derive(Debug, Default)]
pub struct PaneGit {
    /// Its folder: `None` for the start page, or a pane not on screen.
    folder: Option<String>,
    /// The repository it is in, as far as known.
    root: Option<String>,
    pub turns: Turns,
    /// The look running was asked for under settings since changed.
    pub stale: bool,
}

pub struct OnScreen<W> {
    panes: [PaneGit; PANES],
    repos: Vec<Repo<W>>,
    next: usize,
}

impl<W> Default for OnScreen<W> {
    fn default() -> Self {
        Self {
            panes: Default::default(),
            repos: Vec::new(),
            next: 0,
        }
    }
}

impl<W> OnScreen<W> {
    pub fn pane(&self, pane: usize) -> &PaneGit {
        &self.panes[pane]
    }

    pub fn pane_mut(&mut self, pane: usize) -> &mut PaneGit {
        &mut self.panes[pane]
    }

    pub fn folder(&self, pane: usize) -> Option<&str> {
        self.panes[pane].folder.as_deref()
    }

    /// A pane shows `folder` now. Out of the repository it was in, it is in
    /// the deepest one on screen that holds the folder (its rows show at
    /// once, before its look ends), or in none until its look says.
    pub fn set_folder(&mut self, pane: usize, folder: Option<&str>) {
        if self.panes[pane].folder.as_deref() == folder {
            return;
        }
        self.panes[pane].folder = folder.map(str::to_string);
        self.panes[pane].root = folder.and_then(|folder| {
            self.repos
                .iter()
                .map(Repo::root)
                .filter(|root| holds(root, folder))
                .max_by_key(|root| root.len())
                .map(str::to_string)
        });
        self.prune();
    }

    /// What is known of the repository `pane` is in.
    pub fn seen(&self, pane: usize) -> &Seen {
        self.repo_of(pane).map_or(&OUTSIDE, |repo| &repo.seen)
    }

    pub fn repo_of(&self, pane: usize) -> Option<&Repo<W>> {
        let root = self.panes[pane].root.as_deref()?;
        self.repos.iter().find(|repo| repo.root() == root)
    }

    pub fn repo_of_mut(&mut self, pane: usize) -> Option<&mut Repo<W>> {
        let root = self.panes[pane].root.as_deref()?;
        self.repos.iter_mut().find(|repo| repo.root() == root)
    }

    pub fn repo_by_id_mut(&mut self, id: usize) -> Option<&mut Repo<W>> {
        self.repos.iter_mut().find(|repo| repo.id == id)
    }

    pub fn repos_mut(&mut self) -> impl Iterator<Item = &mut Repo<W>> {
        self.repos.iter_mut()
    }

    /// Whether a pane shows the repository at `root`.
    pub fn has_root(&self, root: &str) -> bool {
        self.repos.iter().any(|repo| repo.root() == root)
    }

    /// The pane a repository is read from: the main pane's first.
    pub fn reader(&self, root: &str) -> Option<usize> {
        (0..PANES).find(|&pane| self.panes[pane].root.as_deref() == Some(root))
    }

    /// git started to read `root` for `folder`, looked at by `pane`. True
    /// when what shows changed (what is read stays while it is read again).
    pub fn reading(&mut self, pane: usize, folder: &str, root: String) -> bool {
        if self.folder(pane) != Some(folder) {
            return false;
        }
        let known = self
            .repos
            .iter()
            .any(|repo| repo.root() == root && matches!(repo.seen, Seen::Ready { .. }));
        let moved = self.panes[pane].root.as_deref() != Some(&root);
        self.panes[pane].root = Some(root.clone());
        if !known {
            self.put(Seen::Reading { root });
        }
        self.prune();
        moved || !known
    }

    /// `pane`'s look at `folder` ended with `seen`. False: the pane is
    /// elsewhere now, nothing is taken. The same status again is not taken
    /// either: the one kept, so nothing moves.
    pub fn looked(
        &mut self,
        pane: usize,
        folder: &str,
        seen: Seen,
        elsewhere: Option<PathBuf>,
    ) -> bool {
        if self.folder(pane) != Some(folder) {
            return false;
        }
        let root = seen.root().map(str::to_string);
        self.panes[pane].root = root.clone();
        if let Some(root) = root {
            let same = self.repos.iter().any(|repo| match (&repo.seen, &seen) {
                (
                    Seen::Ready {
                        root: old,
                        status: before,
                    },
                    Seen::Ready { status: after, .. },
                ) => *old == root && before == after,
                _ => false,
            });
            if !same {
                self.put(seen);
            }
            if let Some(elsewhere) = elsewhere
                && let Some(repo) = self.repos.iter_mut().find(|repo| repo.root() == root)
            {
                repo.elsewhere = Some(elsewhere);
            }
        }
        self.prune();
        true
    }

    /// Nothing known holds any more (git's settings changed): every
    /// repository goes, with its watcher.
    pub fn forget(&mut self) {
        self.repos.clear();
        for pane in &mut self.panes {
            pane.root = None;
        }
    }

    /// How long until each watched repository with changes is to be read
    /// again (zero: now), by the pane it is read from. A repository whose
    /// pane is looking waits for the look's end.
    pub fn waits(&self, now: Instant) -> Vec<(usize, Duration)> {
        self.repos
            .iter()
            .filter(|repo| repo.watch.is_some())
            .filter_map(|repo| {
                let pane = self.reader(repo.root())?;
                if self.panes[pane].turns.busy() {
                    return None;
                }
                Some((pane, repo.pace.wait(now)?))
            })
            .collect()
    }

    /// Takes `seen` (which has a root) as its repository's state, keeping
    /// its pace and watcher, or making it.
    fn put(&mut self, seen: Seen) {
        let root = seen.root().unwrap_or_default();
        match self.repos.iter_mut().find(|repo| repo.root() == root) {
            Some(repo) => repo.seen = seen,
            None => {
                self.next += 1;
                self.repos.push(Repo {
                    id: self.next,
                    seen,
                    pace: Pace::default(),
                    elsewhere: None,
                    watch: None,
                });
            }
        }
    }

    /// A repository no pane is in goes, with its watcher.
    fn prune(&mut self) {
        let panes = &self.panes;
        self.repos.retain(|repo| {
            panes
                .iter()
                .any(|pane| pane.root.as_deref() == Some(repo.root()))
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::vcs::status::RepoStatus;

    type Screen = OnScreen<()>;

    fn ready(root: &str) -> Seen {
        Seen::Ready {
            root: root.to_string(),
            status: Arc::new(RepoStatus::default()),
        }
    }

    #[test]
    fn two_panes_in_one_repository_share_its_state() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        assert!(screen.looked(0, r"C:\app", ready(r"C:\app"), None));
        // The second pane is in it before its own look ends.
        screen.set_folder(1, Some(r"C:\App\src"));
        assert!(matches!(screen.seen(1), Seen::Ready { .. }));
        assert_eq!(screen.reader(r"C:\app"), Some(0));
        assert_eq!(screen.repos.len(), 1);
    }

    #[test]
    fn two_repositories_each_have_their_own() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.set_folder(1, Some(r"C:\lib"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        screen.looked(
            1,
            r"C:\lib",
            Seen::Untrusted {
                root: r"C:\lib".into(),
            },
            None,
        );
        assert!(matches!(screen.seen(0), Seen::Ready { .. }));
        assert!(matches!(screen.seen(1), Seen::Untrusted { .. }));
        assert_eq!(screen.reader(r"C:\lib"), Some(1));
    }

    #[test]
    fn a_repository_no_pane_shows_goes() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.set_folder(1, Some(r"C:\lib"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        screen.looked(1, r"C:\lib", ready(r"C:\lib"), None);
        screen.set_folder(1, None);
        assert!(!screen.has_root(r"C:\lib"));
        assert!(screen.has_root(r"C:\app"));
        assert!(matches!(screen.seen(1), Seen::Outside));
    }

    #[test]
    fn the_deepest_repository_on_screen_holds_a_folder() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.set_folder(1, Some(r"C:\app\vendor\lib"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        screen.looked(1, r"C:\app\vendor\lib", ready(r"C:\app\vendor\lib"), None);
        screen.set_folder(0, Some(r"C:\app\vendor\lib\src"));
        assert_eq!(screen.seen(0).root(), Some(r"C:\app\vendor\lib"));
        assert!(!screen.has_root(r"C:\app"));
    }

    #[test]
    fn a_look_for_a_folder_left_is_not_taken() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.set_folder(0, Some(r"C:\other"));
        assert!(!screen.looked(0, r"C:\app", ready(r"C:\app"), None));
        assert!(!screen.reading(0, r"C:\app", r"C:\app".into()));
        assert!(matches!(screen.seen(0), Seen::Outside));
    }

    #[test]
    fn what_is_read_stays_while_it_is_read_again() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        assert!(!screen.reading(0, r"C:\app", r"C:\app".into()));
        assert!(matches!(screen.seen(0), Seen::Ready { .. }));
        // A repository not read yet says it is being read.
        screen.set_folder(1, Some(r"C:\lib"));
        assert!(screen.reading(1, r"C:\lib", r"C:\lib".into()));
        assert!(matches!(screen.seen(1), Seen::Reading { .. }));
    }

    #[test]
    fn the_same_status_again_is_the_one_kept() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        let Seen::Ready { status: before, .. } = screen.seen(0).clone() else {
            panic!()
        };
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        let Seen::Ready { status: after, .. } = screen.seen(0) else {
            panic!()
        };
        assert!(Arc::ptr_eq(&before, after));
    }

    #[test]
    fn a_folder_out_of_any_repository_is_outside() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        screen.set_folder(0, Some(r"C:\temp"));
        assert!(screen.looked(0, r"C:\temp", Seen::Outside, None));
        assert!(matches!(screen.seen(0), Seen::Outside));
        assert!(!screen.has_root(r"C:\app"));
    }

    #[test]
    fn forgetting_drops_every_repository() {
        let mut screen = Screen::default();
        screen.set_folder(0, Some(r"C:\app"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        screen.forget();
        assert!(matches!(screen.seen(0), Seen::Outside));
        assert_eq!(screen.folder(0), Some(r"C:\app"));
    }

    #[test]
    fn a_change_waits_for_the_look_running_from_its_pane() {
        let mut screen = Screen::default();
        let now = Instant::now();
        screen.set_folder(0, Some(r"C:\app"));
        screen.looked(0, r"C:\app", ready(r"C:\app"), None);
        let repo = screen.repo_of_mut(0).unwrap();
        repo.watch = Some(());
        repo.pace.changed(now);
        assert_eq!(screen.waits(now).len(), 1);
        assert!(screen.pane_mut(0).turns.want());
        assert!(screen.waits(now).is_empty());
    }
}
