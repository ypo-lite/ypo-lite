//! The folder tree (phase 4, slice 15, D13): the sidebar's second view, the
//! **Folders** beside the Places. Home, the drives and the WSL distributions
//! are its roots.
//!
//! **What is where** (`docs/design/folder-tree.md`, §3). The folders, their
//! names and what was listed are in the [`cache`], one per process. What is
//! open belongs to the **tab**: its current folder (every folder on the way
//! to it is open) and its [`TabTree`], the folders the user opened by hand,
//! the deepest ones only (opening `C:\a\b` implies `C:\a`). A window's
//! [`Tree`] is the rows made of the two ([`Tree::rebuild`]), which also says
//! what must be listed. A listing goes to the cache first
//! ([`FolderCache::listed`]), then every window's tree is built again.
//!
//! An open folder shows what the cache has of it:
//!
//! * **listed**: all its subfolders;
//! * **big** (more than `tree-max-folders`, §2.1): only the ones the user
//!   went into, and a row that says how many more there are ([`Note::More`],
//!   which does nothing: the folder's own row opens it in the list);
//! * **not listed** (yet): the ones that must be shown.
//!
//! A folder opened by hand is listed, and so is every level on the way to the
//! current folder (§2.2). With `tree-reveal="path"` ([`Reveal::Path`],
//! `tree-network` for a share, a network drive and WSL) a level not opened by
//! hand is not read at all: it shows the way, whatever the cache has, and a
//! grey "… more folders" row (a *ghost*) that opens it by hand. A level of
//! the way that could not be listed has that row too, to try again.
//!
//! Whatever the listing says, the folders on the way to the current one and
//! to the ones opened by hand are shown: a hidden folder, a dot folder
//! (`tree-dot-folders="hide"`), one made since.
//!
//! **Freshness** (§4). Nothing is read for a folder that is not shown. A
//! folder the user opens is listed. Another that comes to be shown (another
//! tab, the Folders view, the window activated, [`Tree::recheck`]) shows what
//! the cache has at once, and is only *checked* ([`Ask::Check`]): listed
//! again if its last-write time changed ([`after_probe`]). Not with
//! `tree-network="path"` for a network root, and without a check on a
//! filesystem that does not keep that time. F5 lists what is shown
//! ([`Tree::shown_folders`]), then checks the rest of the cache
//! ([`Tree::to_verify`]).
//!
//! No window, no disk (unit tested): the sidebar paints the [`Tree::rows`]
//! and starts the listings.

pub mod cache;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::listing::natural_cmp;
use crate::model::complete::{Probe, is_dot_name};
use crate::places::Kind;
use crate::places::drives::DriveKind;

pub use cache::{FolderCache, State};

/// What a root is: its name, the folder, and what it looks like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub name: String,
    pub path: String,
    pub kind: Kind,
    /// Its filesystem (FAT, exFAT) does not keep a folder's last-write time
    /// when its content changes.
    pub timeless: bool,
}

impl Root {
    /// Whether `tree-network` is what rules it: a share, a network drive, a
    /// WSL distribution.
    fn is_network(&self) -> bool {
        matches!(self.kind, Kind::Wsl | Kind::Drive(DriveKind::Network))
            || self.path.starts_with(r"\\")
    }
}

/// `tree-reveal` and `tree-network`: what is read to show the way to the
/// current folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reveal {
    /// Every level of it: each shows all its folders.
    #[default]
    List,
    /// Nothing: a level not opened by hand shows the way and a ghost.
    Path,
}

/// What a rebuild wants read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The folder's listing.
    List(String),
    /// Whether the folder changed since `written` (0: not known).
    Check { path: String, written: i64 },
}

/// A folder of the cache F5 verifies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToVerify {
    pub path: String,
    /// As in [`Ask::Check`].
    pub written: i64,
    /// Its time says nothing: it is listed again.
    pub again: bool,
}

/// What to do once the disk was asked about a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It did not change.
    Same,
    /// Its listing did not know the time: this is it.
    Stamp(i64),
    List,
    Gone,
    /// It cannot be told.
    Unknown,
}

/// The listing knew the time `known` (0: none), the disk says `probe`.
pub fn after_probe(known: i64, probe: Probe) -> Verdict {
    match probe {
        Probe::Gone => Verdict::Gone,
        Probe::Unreadable => Verdict::Unknown,
        // The filesystem does not say.
        Probe::Written(0) => Verdict::List,
        Probe::Written(now) if known == 0 => Verdict::Stamp(now),
        Probe::Written(now) if now == known => Verdict::Same,
        Probe::Written(_) => Verdict::List,
    }
}

/// Whether `path` is the folder `above` or under it, case ignored.
fn is_under(path: &str, above: &str) -> bool {
    let with_separator = |p: &str| format!("{}\\", p.trim_end_matches('\\')).to_lowercase();
    with_separator(path).starts_with(&with_separator(above))
}

/// A folder under a root: Home's folders are also under their drive, and
/// opening one there does not open the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// The root's folder.
    pub root: String,
    pub path: String,
}

/// A folder on the way to the current one that the user folded: it stays so
/// while the current folder is the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fold {
    pub branch: Branch,
    pub current: String,
}

/// What a tab keeps of the tree (§3.2): beside its current folder, the
/// folders opened by hand, the deepest ones only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabTree {
    pub open: Vec<Branch>,
    pub folded: Option<Box<Fold>>,
}

impl TabTree {
    /// The folder `gone` is not there any more: what was open at or under it
    /// is not, and its folder stays open as it was by hand. False if nothing
    /// was.
    pub fn drop_gone(&mut self, gone: &str) -> bool {
        if self
            .folded
            .as_ref()
            .is_some_and(|f| is_under(&f.branch.path, gone))
        {
            self.folded = None;
        }
        let (lost, kept): (Vec<Branch>, Vec<Branch>) = std::mem::take(&mut self.open)
            .into_iter()
            .partition(|b| is_under(&b.path, gone));
        self.open = kept;
        for branch in &lost {
            let Some((parent, _)) = gone.trim_end_matches('\\').rsplit_once('\\') else {
                continue;
            };
            // `C:` alone is not how a drive's root is written.
            let parent = if parent.ends_with(':') {
                format!("{parent}\\")
            } else {
                parent.to_string()
            };
            let implied = self
                .open
                .iter()
                .any(|b| b.root.eq_ignore_ascii_case(&branch.root) && is_under(&b.path, &parent));
            if !implied && is_under(&parent, &branch.root) {
                self.open.push(Branch {
                    root: branch.root.clone(),
                    path: parent,
                });
            }
        }
        !lost.is_empty()
    }
}

/// A row that is not a folder: what it says about the folder above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// "… more folders", of a level that was not listed: choosing it lists
    /// the folder.
    Unlisted,
    /// "N more folders", of a big folder: not clickable.
    More(usize),
}

impl Note {
    /// The text of its row.
    pub fn text(self) -> Cow<'static, str> {
        match self {
            Note::Unlisted => Cow::Borrowed(GHOST_NAME),
            Note::More(1) => Cow::Borrowed("1 more folder"),
            Note::More(more) => Cow::Owned(format!("{more} more folders")),
        }
    }
}

/// The text of a ghost entry.
pub const GHOST_NAME: &str = "… more folders";

/// The expander a row has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expander {
    /// No folder under it (found by a listing), or a note.
    None,
    Collapsed,
    Expanded,
}

/// A row that is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// The folder in the cache; a note's is its parent's.
    pub slot: u32,
    /// Which root it is under.
    root: usize,
    /// A root is 0.
    pub depth: u16,
    /// The row of its folder.
    pub parent: Option<usize>,
    /// `Some` for a row that is not a folder.
    pub note: Option<Note>,
    pub expander: Expander,
    /// Its subfolders (what is known of them) are under it.
    pub open: bool,
}

#[derive(Default)]
pub struct Tree {
    roots: Vec<(Root, u32)>,
    /// The current folder, as given and in the cache.
    current: String,
    target: Option<u32>,
    /// The shown tab's.
    state: TabTree,
    rows: Vec<Row>,
    /// The folders whose content is wanted: one that joins them is listed.
    wanted: HashSet<u32>,
    /// The wanted folders whose listing failed: those on the way get a
    /// ghost, to try again.
    unread: HashSet<u32>,
    /// Opened by the user since the last rebuild: listed, not only checked.
    opened: HashSet<u32>,
    /// The next rebuild checks what stayed shown too.
    again: bool,
    /// The listings leave the dot folders out.
    hide_dots: bool,
    /// `tree-reveal`.
    reveal: Reveal,
    /// `tree-network`.
    network: Reveal,
}

/// What is open under each root, worked out for one rebuild.
#[derive(Default)]
struct Plan {
    /// (root, folder): opened by hand, or above one that was.
    hand: HashSet<(usize, u32)>,
    /// The folders above the current one, under its root.
    way: HashSet<u32>,
    way_root: usize,
    /// (root, folder) → the subfolders that must be shown.
    needed: HashMap<(usize, u32), Vec<u32>>,
}

impl Plan {
    fn need(&mut self, root: usize, parent: u32, child: u32) {
        let children = self.needed.entry((root, parent)).or_default();
        if !children.contains(&child) {
            children.push(child);
        }
    }
}

/// What the walk of a rebuild has still to put in the rows, the next last.
enum Next {
    Folder {
        root: usize,
        slot: u32,
        depth: u16,
        parent: Option<usize>,
    },
    Note {
        root: usize,
        slot: u32,
        depth: u16,
        parent: usize,
        note: Note,
    },
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }

    /// `tree-dot-folders` as the settings give it: what the listings do.
    pub fn set_hide_dots(&mut self, hide: bool) {
        self.hide_dots = hide;
    }

    /// `tree-reveal` and `tree-network` as the settings give them. A rebuild
    /// follows.
    pub fn set_reveal(&mut self, reveal: Reveal, network: Reveal) {
        self.reveal = reveal;
        self.network = network;
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The shown tab's own part.
    pub fn state(&self) -> &TabTree {
        &self.state
    }

    /// Another tab is shown: its own part. A rebuild follows.
    pub fn set_state(&mut self, state: TabTree) {
        self.state = state;
    }

    /// The current folder is `path`. A rebuild follows.
    pub fn set_current(&mut self, path: &str, cache: &mut FolderCache) {
        self.current = path.to_string();
        self.target = cache.slot(path);
    }

    /// The roots are now `roots`, in that order. A rebuild follows.
    pub fn set_roots(&mut self, roots: Vec<Root>, cache: &mut FolderCache) {
        self.roots = roots
            .into_iter()
            .filter_map(|root| cache.slot(&root.path).map(|slot| (root, slot)))
            .collect();
        // The rows pointed at the old list.
        self.rows.clear();
    }

    pub fn has_roots(&self) -> bool {
        !self.roots.is_empty()
    }

    /// The tree is not shown: no row, and what is shown next is listed anew.
    pub fn clear(&mut self) {
        self.rows = Vec::new();
        self.wanted = HashSet::new();
        self.unread = HashSet::new();
        self.opened = HashSet::new();
        self.again = false;
    }

    /// The tree is looked at again (another tab, the window activated): the
    /// next rebuild also checks the folders that stayed shown.
    pub fn recheck(&mut self) {
        self.again = true;
    }

    /// The folders whose content the rows show.
    pub fn shown_folders(&self, cache: &FolderCache) -> Vec<String> {
        self.wanted.iter().map(|&slot| cache.path(slot)).collect()
    }

    /// F5's last step: the folders the cache has a listing of, `done` aside,
    /// each before what is under it. Network ones are left out with
    /// `tree-network="path"`.
    pub fn to_verify(&self, done: &[String], cache: &FolderCache) -> Vec<ToVerify> {
        let done: HashSet<u32> = done.iter().filter_map(|path| cache.lookup(path)).collect();
        let mut found: Vec<ToVerify> = cache
            .listings()
            .filter(|slot| !done.contains(slot))
            .filter_map(|slot| {
                let path = cache.path(slot);
                // The nearest root above it.
                let mut at = Some(slot);
                let mut root = None;
                while let Some(here) = at
                    && root.is_none()
                {
                    root = self.roots.iter().find(|(_, s)| *s == here).map(|(r, _)| r);
                    at = cache.parent(here);
                }
                let network = root.map_or_else(|| path.starts_with(r"\\"), Root::is_network);
                (!(network && self.network == Reveal::Path)).then(|| ToVerify {
                    written: cache.written(slot),
                    again: cache.is_outdated(slot) || root.is_some_and(|r| r.timeless),
                    path,
                })
            })
            .collect();
        found.sort_by_cached_key(|f| f.path.to_lowercase());
        found
    }

    /// What row `index` says.
    pub fn name(&self, index: usize, cache: &FolderCache) -> String {
        let row = &self.rows[index];
        match row.note {
            Some(note) => note.text().into_owned(),
            None if row.depth == 0 => self.roots[row.root].0.name.clone(),
            None => String::from_utf16_lossy(cache.name(row.slot)),
        }
    }

    /// The folder of row `index` (a note's: its parent's).
    pub fn path(&self, index: usize, cache: &FolderCache) -> String {
        cache.path(self.rows[index].slot)
    }

    pub fn kind(&self, index: usize) -> Kind {
        let row = &self.rows[index];
        if row.depth == 0 {
            self.roots[row.root].0.kind
        } else {
            Kind::Folder
        }
    }

    /// The root the current folder is shown under: the nearest to it (Home
    /// before C:).
    fn way_root(&self, cache: &FolderCache) -> Option<usize> {
        let mut at = self.target?;
        loop {
            if let Some(root) = self.roots.iter().position(|(_, slot)| *slot == at) {
                return Some(root);
            }
            at = cache.parent(at)?;
        }
    }

    fn root_of(&self, branch: &Branch, cache: &FolderCache) -> Option<usize> {
        let slot = cache.lookup(&branch.root)?;
        self.roots.iter().position(|(_, s)| *s == slot)
    }

    fn plan(&mut self, cache: &mut FolderCache) -> Plan {
        let mut plan = Plan {
            way_root: usize::MAX,
            ..Plan::default()
        };
        // The folders opened by hand, and what is above them.
        for branch in &self.state.open {
            // A root that went (a drive taken out) waits for its return.
            let Some(root_slot) = cache.slot(&branch.root) else {
                continue;
            };
            let Some(root) = self.roots.iter().position(|(_, s)| *s == root_slot) else {
                continue;
            };
            let Some(mut at) = cache.slot(&branch.path) else {
                continue;
            };
            if !cache.is_within(at, root_slot) {
                continue;
            }
            plan.hand.insert((root, at));
            while at != root_slot {
                let Some(parent) = cache.parent(at) else {
                    break;
                };
                plan.need(root, parent, at);
                plan.hand.insert((root, parent));
                at = parent;
            }
        }
        // The way to the current folder.
        if let (Some(target), Some(root)) = (self.target, self.way_root(cache)) {
            plan.way_root = root;
            let root_slot = self.roots[root].1;
            let mut at = target;
            while at != root_slot {
                let Some(parent) = cache.parent(at) else {
                    break;
                };
                plan.need(root, parent, at);
                plan.way.insert(parent);
                at = parent;
            }
        }
        // What was folded on that way stays folded while the folder shown is
        // the same.
        if self
            .state
            .folded
            .as_ref()
            .is_some_and(|f| !f.current.eq_ignore_ascii_case(&self.current))
        {
            self.state.folded = None;
        }
        if let Some(fold) = &self.state.folded
            && self.root_of(&fold.branch, cache) == Some(plan.way_root)
            && let Some(folded) = cache.lookup(&fold.branch.path)
        {
            plan.way.retain(|&slot| !cache.is_within(slot, folded));
        }
        plan
    }

    /// What the levels of the way show under `root`.
    fn reveal_under(&self, root: usize) -> Reveal {
        if self.roots[root].0.is_network() {
            self.network
        } else {
            self.reveal
        }
    }

    /// The subfolders row `slot` shows, in natural order, and its note row.
    /// `listing` is what to show of the cache, and `ghost` whether a level
    /// not listed says there is more.
    fn under(
        &self,
        root: usize,
        slot: u32,
        (listing, ghost): (State, bool),
        plan: &Plan,
        cache: &FolderCache,
    ) -> (Vec<u32>, Option<Note>) {
        let mut needed = plan.needed.get(&(root, slot)).cloned().unwrap_or_default();
        needed.sort_by(|&a, &b| natural_cmp(cache.name(a), cache.name(b)));
        match listing {
            State::Listed => {
                let mut children = cache.children(slot).to_vec();
                if !needed.is_empty() {
                    let listed: HashSet<u32> = children.iter().copied().collect();
                    for child in needed.into_iter().filter(|c| !listed.contains(c)) {
                        let name = cache.name(child);
                        let at = children
                            .iter()
                            .position(|&c| natural_cmp(cache.name(c), name).is_gt())
                            .unwrap_or(children.len());
                        children.insert(at, child);
                    }
                }
                (children, None)
            }
            State::Big(count) => {
                // A hidden dot folder was not counted by the listing.
                let counted = needed
                    .iter()
                    .filter(|&&c| !(self.hide_dots && is_dot_name(cache.name(c))))
                    .count();
                let more = count.saturating_sub(counted);
                (needed, (more > 0).then_some(Note::More(more)))
            }
            State::Unlisted => (needed, ghost.then_some(Note::Unlisted)),
        }
    }

    /// Builds the rows again from the cache, the current folder and the
    /// tab's part. What to read for the folders whose content is wanted now
    /// and was not at the last rebuild (a folder opened by hand, a level of
    /// the way unless it shows the way only), and, after
    /// [`Tree::recheck`], for those that stayed.
    pub fn rebuild(&mut self, cache: &mut FolderCache) -> Vec<Ask> {
        let plan = self.plan(cache);
        let disk = &mut *cache;
        let cache = &*disk;
        let mut rows = Vec::with_capacity(self.rows.len());
        let mut wanted = HashSet::new();
        // (slot, root) of those that may have to be read.
        let mut fresh = Vec::new();
        let mut stack: Vec<Next> = (0..self.roots.len())
            .rev()
            .map(|root| Next::Folder {
                root,
                slot: self.roots[root].1,
                depth: 0,
                parent: None,
            })
            .collect();
        while let Some(next) = stack.pop() {
            let (root, slot, depth, parent) = match next {
                Next::Note {
                    root,
                    slot,
                    depth,
                    parent,
                    note,
                } => {
                    rows.push(Row {
                        slot,
                        root,
                        depth,
                        parent: Some(parent),
                        note: Some(note),
                        expander: Expander::None,
                        open: false,
                    });
                    continue;
                }
                Next::Folder {
                    root,
                    slot,
                    depth,
                    parent,
                } => (root, slot, depth, parent),
            };
            let by_hand = plan.hand.contains(&(root, slot));
            let open = by_hand || root == plan.way_root && plan.way.contains(&slot);
            let index = rows.len();
            let mut row = Row {
                slot,
                root,
                depth,
                parent,
                note: None,
                expander: Expander::Collapsed,
                open,
            };
            if open {
                let read = by_hand || self.reveal_under(root) == Reveal::List;
                if read
                    && wanted.insert(slot)
                    // One that stayed and has no listing is being listed, or
                    // failed.
                    && (!self.wanted.contains(&slot)
                        || self.again && cache.state(slot) != State::Unlisted)
                {
                    fresh.push((slot, root));
                }
                // A level that shows the way only does so whatever the cache
                // has of it. One being listed has no ghost: its folders come.
                let listing = if read {
                    cache.state(slot)
                } else {
                    State::Unlisted
                };
                let ghost = !by_hand && (!read || self.unread.contains(&slot));
                let (children, note) = self.under(root, slot, (listing, ghost), &plan, cache);
                row.expander = if listing == State::Listed && children.is_empty() {
                    Expander::None
                } else {
                    Expander::Expanded
                };
                if let Some(note) = note {
                    stack.push(Next::Note {
                        root,
                        slot,
                        depth: depth + 1,
                        parent: index,
                        note,
                    });
                }
                stack.extend(children.into_iter().rev().map(|child| Next::Folder {
                    root,
                    slot: child,
                    depth: depth + 1,
                    parent: Some(index),
                }));
            }
            rows.push(row);
        }
        self.rows = rows;
        self.unread.retain(|slot| wanted.contains(slot));
        self.wanted = wanted;
        self.again = false;
        let opened = std::mem::take(&mut self.opened);
        let now = Instant::now();
        fresh
            .into_iter()
            .filter_map(|(slot, root)| self.ask(slot, root, opened.contains(&slot), now, disk))
            .collect()
    }

    /// What to read of folder `slot`, shown under `root`, if anything.
    fn ask(
        &self,
        slot: u32,
        root: usize,
        opened: bool,
        now: Instant,
        cache: &mut FolderCache,
    ) -> Option<Ask> {
        let root = &self.roots[root].0;
        if opened || cache.state(slot) == State::Unlisted || cache.is_outdated(slot) {
            return Some(Ask::List(cache.path(slot)));
        }
        if root.is_network() && self.network == Reveal::Path || !cache.due(slot, now) {
            return None;
        }
        let path = cache.path(slot);
        Some(if root.timeless {
            Ask::List(path)
        } else {
            Ask::Check {
                path,
                written: cache.written(slot),
            }
        })
    }

    /// The expander of row `index` was used (or Right/Left, Enter on it): an
    /// open folder folds, a folded one opens; a ghost opens its folder by
    /// hand (a big folder's note does nothing). False if nothing changed; a
    /// rebuild follows.
    pub fn toggle(&mut self, index: usize, cache: &mut FolderCache) -> bool {
        let Some(&row) = self.rows.get(index) else {
            return false;
        };
        let slot = row.slot;
        match row.note {
            Some(Note::More(_)) => false,
            Some(Note::Unlisted) => {
                // Listed anew even if it was asked for and failed.
                self.wanted.remove(&slot);
                self.unread.remove(&slot);
                self.open(row.root, slot, cache);
                true
            }
            None if row.open => {
                let on_way = self.way_root(cache) == Some(row.root)
                    && self
                        .target
                        .is_some_and(|t| t != slot && cache.is_within(t, slot));
                self.close(row.root, slot, cache);
                if on_way {
                    self.state.folded = Some(Box::new(Fold {
                        branch: self.branch(row.root, slot, cache),
                        current: self.current.clone(),
                    }));
                }
                true
            }
            None => {
                self.open(row.root, slot, cache);
                true
            }
        }
    }

    fn branch(&self, root: usize, slot: u32, cache: &FolderCache) -> Branch {
        Branch {
            root: self.roots[root].0.path.clone(),
            path: cache.path(slot),
        }
    }

    /// The open folders of the tab under `root`: where each is in
    /// `state.open`, and its slot.
    fn open_under(&self, root: usize, cache: &mut FolderCache) -> Vec<(usize, u32)> {
        let root_slot = self.roots[root].1;
        let mut under = Vec::new();
        for (at, branch) in self.state.open.iter().enumerate() {
            if cache.slot(&branch.root) == Some(root_slot)
                && let Some(slot) = cache.slot(&branch.path)
            {
                under.push((at, slot));
            }
        }
        under
    }

    /// Takes the entries at `gone` out of the tab's open folders.
    fn forget(&mut self, gone: &HashSet<usize>) {
        let mut at = 0;
        self.state.open.retain(|_| {
            at += 1;
            !gone.contains(&(at - 1))
        });
    }

    /// Folder `slot` is opened by hand.
    fn open(&mut self, root: usize, slot: u32, cache: &mut FolderCache) {
        self.opened.insert(slot);
        if self
            .state
            .folded
            .as_ref()
            .is_some_and(|f| cache.slot(&f.branch.path) == Some(slot))
        {
            self.state.folded = None;
        }
        let under = self.open_under(root, cache);
        // Already open by hand: something open under it says so.
        if under.iter().any(|&(_, leaf)| cache.is_within(leaf, slot)) {
            return;
        }
        // The folders above it are implied by it now.
        let implied = under
            .iter()
            .filter(|&&(_, leaf)| cache.is_within(slot, leaf))
            .map(|&(at, _)| at)
            .collect();
        self.forget(&implied);
        let branch = self.branch(root, slot, cache);
        self.state.open.push(branch);
    }

    /// Folder `slot` is folded: what was open under it is forgotten, and its
    /// folder stays open by hand if it was.
    fn close(&mut self, root: usize, slot: u32, cache: &mut FolderCache) {
        let gone: HashSet<usize> = self
            .open_under(root, cache)
            .into_iter()
            .filter(|&(_, leaf)| cache.is_within(leaf, slot))
            .map(|(at, _)| at)
            .collect();
        if gone.is_empty() {
            return;
        }
        self.forget(&gone);
        if slot == self.roots[root].1 {
            return;
        }
        if let Some(parent) = cache.parent(slot)
            && !self
                .open_under(root, cache)
                .iter()
                .any(|&(_, leaf)| cache.is_within(leaf, parent))
        {
            let branch = self.branch(root, parent, cache);
            self.state.open.push(branch);
        }
    }

    /// The folder `slot` could not be listed: where the user had opened it
    /// (or something under it), it is folded; on the way to the current one
    /// it gets a ghost. It is not asked for again by itself. A rebuild
    /// follows.
    pub fn failed(&mut self, slot: u32, cache: &mut FolderCache) {
        if self.wanted.contains(&slot) {
            self.unread.insert(slot);
        }
        // Only if it is shown open: a failure elsewhere is not this tab's.
        for root in 0..self.roots.len() {
            if self
                .rows
                .iter()
                .any(|r| r.root == root && r.slot == slot && r.open)
            {
                self.close(root, slot, cache);
            }
        }
    }

    /// The row of the current folder, if it is shown.
    pub fn current_row(&self, cache: &FolderCache) -> Option<usize> {
        let (target, root) = (self.target?, self.way_root(cache)?);
        self.rows
            .iter()
            .position(|r| r.root == root && r.slot == target && r.note.is_none())
    }

    /// Where `row`, one of before a rebuild, is now.
    pub fn row_like(&self, row: &Row) -> Option<usize> {
        self.rows.iter().position(|r| {
            r.root == row.root && r.slot == row.slot && r.note.is_some() == row.note.is_some()
        })
    }

    /// The first row of the folder `path`, if one is shown (a note is not
    /// one).
    pub fn row_of(&self, path: &str, cache: &FolderCache) -> Option<usize> {
        let wanted = cache.lookup(path)?;
        self.rows
            .iter()
            .position(|r| r.note.is_none() && r.slot == wanted)
    }

    /// The cache's slots the tree uses (its rows, the roots, the current
    /// folder): what it must be held for ([`FolderCache::hold`]) after any
    /// change. The tabs not shown are [`tab_slots`].
    pub fn slots(&self) -> Vec<u32> {
        self.rows
            .iter()
            .map(|r| r.slot)
            .chain(self.roots.iter().map(|(_, slot)| *slot))
            .chain(self.target)
            .collect()
    }
}

/// The slots a tab refers to: its current folder and the folders open in it.
/// Holding them keeps their parents, and the listings of all of these.
pub fn tab_slots(current: &str, tree: &TabTree, cache: &mut FolderCache) -> Vec<u32> {
    std::iter::once(current)
        .chain(tree.open.iter().map(|b| b.path.as_str()))
        .filter_map(|path| cache.slot(path))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::complete::Subfolders;
    use crate::places::drives::DriveKind;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// A window's tree with the cache it shows; `asked` is what the last
    /// action wanted listed.
    #[derive(Default)]
    struct Held {
        tree: Tree,
        cache: FolderCache,
        asked: Vec<String>,
        /// What it wanted checked only.
        checked: Vec<String>,
    }

    impl Held {
        /// What the sidebar does after any change.
        fn refresh(&mut self) {
            self.asked = Vec::new();
            self.checked = Vec::new();
            for ask in self.tree.rebuild(&mut self.cache) {
                match ask {
                    Ask::List(path) => self.asked.push(path),
                    Ask::Check { path, .. } => self.checked.push(path),
                }
            }
            self.cache.hold(1, self.tree.slots());
            self.cache.sweep(cache::UNUSED_BUDGET);
        }

        fn go(&mut self, current: &str) {
            self.tree.set_current(current, &mut self.cache);
            self.refresh();
        }

        /// Another tab is shown.
        fn tab(&mut self, current: &str, state: TabTree) {
            self.tree.set_state(state);
            self.go(current);
        }

        fn toggle(&mut self, row: usize) -> bool {
            let changed = self.tree.toggle(row, &mut self.cache);
            self.refresh();
            changed
        }

        /// The first row that says `name`.
        fn row(&self, name: &str) -> usize {
            (0..self.tree.rows().len())
                .find(|&i| self.tree.name(i, &self.cache) == name)
                .unwrap_or_else(|| panic!("no row {name} in {:?}", self.shown()))
        }

        fn click(&mut self, name: &str) -> bool {
            let row = self.row(name);
            self.toggle(row)
        }

        /// A worker's listing of `path` arrives (`None`: it failed).
        fn arrives(&mut self, path: &str, found: Option<Subfolders>) {
            let slot = self.cache.listed(path, found.as_ref()).unwrap();
            if found.is_none() {
                self.tree.failed(slot, &mut self.cache);
            }
            self.refresh();
        }

        fn listed(&mut self, path: &str, folders: &[&str]) {
            self.arrives(path, Some(limited(folders, 0)));
        }

        /// The shown rows, indented by their depth.
        fn shown(&self) -> Vec<String> {
            self.tree
                .rows()
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    format!(
                        "{}{}",
                        "  ".repeat(usize::from(r.depth)),
                        self.tree.name(i, &self.cache)
                    )
                })
                .collect()
        }

        /// What is shown under the drive D:, the last root.
        fn data(&self) -> Vec<String> {
            let at = self.row("Data (D:)");
            self.shown().split_off(at + 1)
        }

        fn open_paths(&self) -> Vec<&str> {
            self.tree
                .state()
                .open
                .iter()
                .map(|b| b.path.as_str())
                .collect()
        }

        fn expander(&self, name: &str) -> Expander {
            self.tree.rows()[self.row(name)].expander
        }
    }

    /// A listing that found `list`, kept if there are no more than `max`.
    fn limited<S: AsRef<str>>(list: &[S], max: usize) -> Subfolders {
        let mut found = Subfolders::default();
        for name in list {
            found.push(&utf16(name.as_ref()), max);
        }
        found
    }

    fn root(name: &str, path: &str, kind: Kind) -> Root {
        Root {
            name: name.into(),
            path: path.into(),
            kind,
            timeless: false,
        }
    }

    fn roots() -> Vec<Root> {
        vec![
            root("Home", r"C:\Users\me", Kind::Home),
            root("Windows (C:)", r"C:\", Kind::Drive(DriveKind::Fixed)),
            root("Data (D:)", r"D:\", Kind::Drive(DriveKind::Fixed)),
        ]
    }

    fn tree() -> Held {
        let mut tree = Held::default();
        tree.tree.set_roots(roots(), &mut tree.cache);
        tree.refresh();
        tree
    }

    /// A tree with `tree-reveal="path"`.
    fn path_tree() -> Held {
        let mut tree = tree();
        tree.tree.set_reveal(Reveal::Path, Reveal::Path);
        tree
    }

    #[test]
    fn the_roots_are_shown_folded_and_nothing_is_listed() {
        let tree = tree();
        assert_eq!(tree.shown(), ["Home", "Windows (C:)", "Data (D:)"]);
        assert_eq!(
            tree.expander("Home"),
            Expander::Collapsed,
            "not known to be empty"
        );
        assert!(tree.asked.is_empty());
    }

    #[test]
    fn opening_a_folder_asks_for_its_listing_once_and_the_tab_keeps_it() {
        let mut tree = tree();
        tree.click("Data (D:)");
        assert_eq!(tree.asked, [r"D:\"]);
        assert_eq!(tree.expander("Data (D:)"), Expander::Expanded);
        assert!(
            tree.data().is_empty(),
            "no ghost on a folder opened by hand"
        );
        assert_eq!(tree.open_paths(), [r"D:\"]);
        tree.refresh();
        assert!(tree.asked.is_empty(), "already asked");
        tree.listed(r"d:\", &["Photos", "docs", "Music 2", "Music 10"]);
        assert_eq!(
            tree.data(),
            ["  docs", "  Music 2", "  Music 10", "  Photos"]
        );
        assert!(tree.asked.is_empty());
    }

    #[test]
    fn a_folder_with_no_folder_in_it_loses_its_expander() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &[]);
        assert_eq!(tree.expander("Data (D:)"), Expander::None);
    }

    #[test]
    fn only_the_deepest_open_folders_are_kept_and_folding_keeps_the_one_above() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["a", "z"]);
        tree.click("a");
        assert_eq!(tree.open_paths(), [r"D:\a"], "it implies D:");
        tree.listed(r"D:\a", &["b", "c"]);
        tree.click("b");
        tree.click("c");
        assert_eq!(tree.open_paths(), [r"D:\a\b", r"D:\a\c"]);
        tree.click("b");
        assert_eq!(tree.open_paths(), [r"D:\a\c"]);
        tree.click("c");
        assert_eq!(
            tree.open_paths(),
            [r"D:\a"],
            "its folder was open by hand too"
        );
        assert_eq!(tree.data(), ["  a", "    b", "    c", "  z"]);
        tree.click("a");
        assert_eq!(tree.open_paths(), [r"D:\"]);
        assert_eq!(tree.data(), ["  a", "  z"]);
        tree.click("Data (D:)");
        assert!(tree.open_paths().is_empty());
        assert!(tree.data().is_empty());
    }

    #[test]
    fn with_path_the_way_shows_with_ghosts_without_listing_anything() {
        let mut tree = path_tree();
        tree.go(r"D:\Photos\2026\Trip");
        assert!(tree.asked.is_empty());
        assert_eq!(
            tree.data(),
            [
                "  Photos",
                "    2026",
                "      Trip",
                "      … more folders",
                "    … more folders",
                "  … more folders",
            ]
        );
        let current = tree.tree.current_row(&tree.cache).unwrap();
        assert_eq!(tree.tree.name(current, &tree.cache), "Trip");
        assert!(
            !tree.tree.rows()[current].open,
            "the folder itself stays folded"
        );
        assert_eq!(
            tree.tree.row_of(r"d:\photos\2026\TRIP", &tree.cache),
            Some(current)
        );
        assert!(
            tree.open_paths().is_empty(),
            "none of it is kept by the tab"
        );
        tree.go(r"D:\Music");
        assert_eq!(
            tree.data(),
            ["  Music", "  … more folders"],
            "the rest is gone"
        );
        assert!(tree.cache.lookup(r"D:\Photos").is_none(), "and freed");
    }

    #[test]
    fn the_levels_of_the_way_are_listed_and_filled_in_as_they_arrive() {
        let mut tree = tree();
        tree.go(r"D:\Photos\2026");
        let mut asked = tree.asked.clone();
        asked.sort();
        assert_eq!(
            asked,
            [r"D:\", r"D:\Photos"],
            "not the current folder itself"
        );
        assert_eq!(
            tree.data(),
            ["  Photos", "    2026"],
            "the way at once, no ghost"
        );
        assert!(
            tree.open_paths().is_empty(),
            "none of it is kept by the tab"
        );
        tree.listed(r"D:\", &["Music", "Photos", "Video"]);
        assert!(tree.asked.is_empty());
        tree.listed(r"D:\Photos", &["2025", "2026"]);
        assert_eq!(
            tree.data(),
            ["  Music", "  Photos", "    2025", "    2026", "  Video"]
        );
        // Deeper: only the new level is asked for.
        tree.go(r"D:\Photos\2026\Trip");
        assert_eq!(tree.asked, [r"D:\Photos\2026"]);
        tree.go(r"D:\Music");
        assert!(tree.asked.is_empty(), "D: is still on the way");
        assert_eq!(tree.data(), ["  Music", "  Photos", "  Video"]);
        // Back on a level that was left: from the cache at once, checked.
        tree.go(r"D:\Photos\2025");
        assert!(tree.asked.is_empty());
        assert_eq!(tree.checked, [r"D:\Photos"]);
    }

    #[test]
    fn a_big_level_of_the_way_shows_the_way_and_how_many_more() {
        let mut tree = tree();
        tree.go(r"D:\c");
        tree.arrives(r"D:\", Some(limited(&["a", "b", "c", "d"], 3)));
        assert_eq!(tree.data(), ["  c", "  3 more folders"]);
    }

    #[test]
    fn a_level_of_the_way_that_fails_has_a_ghost_to_try_again() {
        let mut tree = tree();
        tree.go(r"D:\locked\inner");
        tree.listed(r"D:\", &["locked"]);
        tree.arrives(r"D:\locked", None);
        assert!(tree.asked.is_empty(), "not again by itself");
        assert_eq!(tree.data(), ["  locked", "    inner", "    … more folders"]);
        tree.refresh();
        assert!(tree.asked.is_empty());
        tree.click("… more folders");
        assert_eq!(tree.asked, [r"D:\locked"]);
        assert_eq!(tree.data(), ["  locked", "    inner"], "being listed");
        // It fails again: folded as opened by hand, the ghost is back.
        tree.arrives(r"D:\locked", None);
        assert!(tree.asked.is_empty());
        assert_eq!(tree.data().last().unwrap(), "    … more folders");
        // Left and come back to: asked for again.
        tree.go(r"C:\");
        tree.go(r"D:\locked\inner");
        assert!(tree.asked.contains(&r"D:\locked".to_string()));
        assert!(!tree.data().contains(&"    … more folders".to_string()));
    }

    #[test]
    fn with_path_what_the_cache_has_of_a_level_is_not_shown() {
        let mut tree = path_tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["Music", "Photos"]);
        tree.go(r"D:\Photos");
        tree.click("Data (D:)");
        assert!(tree.open_paths().is_empty());
        tree.go(r"D:\Music");
        assert_eq!(tree.data(), ["  Music", "  … more folders"]);
        assert!(tree.asked.is_empty());
    }

    #[test]
    fn a_changed_reveal_lists_what_it_now_shows() {
        let mut tree = path_tree();
        tree.go(r"D:\x");
        tree.tree.set_reveal(Reveal::List, Reveal::List);
        tree.refresh();
        assert_eq!(tree.asked, [r"D:\"]);
        assert_eq!(tree.data(), ["  x"]);
    }

    #[test]
    fn shares_network_drives_and_wsl_follow_their_own_setting() {
        let network = [
            root("Linux", r"\\wsl.localhost\Linux", Kind::Wsl),
            root("Share (Z:)", r"Z:\", Kind::Drive(DriveKind::Network)),
            root("Home", r"\\server\homes\me", Kind::Home),
        ];
        let local = root("Data (D:)", r"D:\", Kind::Drive(DriveKind::Fixed));
        for far in network {
            let under = format!(r"{}\a\b", far.path.trim_end_matches('\\'));
            for (reveal, apart) in [(Reveal::List, Reveal::Path), (Reveal::Path, Reveal::List)] {
                let mut tree = Held::default();
                tree.tree
                    .set_roots(vec![far.clone(), local.clone()], &mut tree.cache);
                tree.tree.set_reveal(reveal, apart);
                tree.go(&under);
                assert_eq!(tree.asked.is_empty(), apart == Reveal::Path, "{under}");
                tree.go(r"D:\a\b");
                assert_eq!(tree.asked.is_empty(), reveal == Reveal::Path, "{under}");
            }
        }
    }

    #[test]
    fn a_row_is_found_again_after_rows_came_above_it() {
        let mut tree = tree();
        tree.go(r"D:\Photos");
        let before = tree.tree.rows()[tree.row("Photos")];
        tree.listed(r"D:\", &["Music", "Photos"]);
        assert_eq!(tree.tree.row_like(&before), Some(tree.row("Photos")));
        tree.go(r"C:\");
        assert_eq!(tree.tree.row_like(&before), None, "D: is folded again");
    }

    #[test]
    fn the_longest_root_wins_so_home_comes_before_its_drive() {
        let mut tree = path_tree();
        tree.go(r"C:\Users\me\Documents");
        assert_eq!(
            tree.shown()[..3],
            ["Home", "  Documents", "  … more folders"]
        );
        assert_eq!(tree.tree.current_row(&tree.cache), Some(1));
        assert!(!tree.tree.rows()[tree.row("Windows (C:)")].open);
        tree.go(r"E:\nowhere");
        assert_eq!(tree.shown().len(), 3, "under no root");
        assert_eq!(tree.tree.current_row(&tree.cache), None);
    }

    #[test]
    fn the_ghost_opens_its_folder_by_hand_and_it_stays_open() {
        let mut tree = path_tree();
        tree.go(r"D:\Photos\2026");
        let ghost = tree
            .shown()
            .iter()
            .position(|r| r == "  … more folders")
            .unwrap();
        tree.toggle(ghost);
        assert_eq!(tree.asked, [r"D:\"]);
        tree.listed(r"D:\", &["Music", "Photos", "Video"]);
        assert_eq!(
            tree.data(),
            [
                "  Music",
                "  Photos",
                "    2026",
                "    … more folders",
                "  Video"
            ]
        );
        tree.go(r"C:\Windows");
        assert_eq!(
            tree.data(),
            ["  Music", "  Photos", "  Video"],
            "Photos was only on the way"
        );
    }

    #[test]
    fn a_folder_on_the_way_can_be_folded_until_the_current_folder_changes() {
        let mut tree = path_tree();
        tree.go(r"D:\Photos\2026");
        tree.click("Photos");
        assert_eq!(tree.data(), ["  Photos", "  … more folders"]);
        tree.refresh();
        assert_eq!(tree.data().len(), 2, "still folded");
        tree.click("Photos");
        assert_eq!(
            tree.asked,
            [r"D:\", r"D:\Photos"],
            "opened by hand now, so what is above too"
        );
        assert_eq!(
            tree.data(),
            ["  Photos", "    2026"],
            "no ghost on what is open by hand"
        );
        assert_eq!(tree.open_paths(), [r"D:\Photos"]);
        tree.click("Data (D:)");
        assert!(tree.data().is_empty());
        assert!(tree.open_paths().is_empty());
        tree.go(r"D:\Photos\2025");
        assert_eq!(tree.tree.state().folded, None);
        assert_eq!(tree.data()[0], "  Photos", "the way shows again");
    }

    #[test]
    fn each_tab_has_its_own_open_folders_and_switching_lists_what_comes_to_show() {
        let mut tree = path_tree();
        tree.go(r"D:\x");
        tree.click("Windows (C:)");
        tree.listed(r"C:\", &["Windows"]);
        let first = tree.tree.state().clone();
        // What the sidebar holds for the tab left behind.
        let kept = tab_slots(r"D:\x", &first, &mut tree.cache);
        tree.cache.hold(2, kept);
        tree.tab(r"D:\y", TabTree::default());
        assert_eq!(
            tree.shown(),
            [
                "Home",
                "Windows (C:)",
                "Data (D:)",
                "  y",
                "  … more folders"
            ]
        );
        // Back: the cache has C:, which shows at once and is only checked.
        tree.tab(r"D:\x", first);
        assert_eq!(tree.shown()[2], "  Windows");
        assert!(tree.asked.is_empty());
        assert_eq!(tree.checked, [r"C:\"]);
    }

    #[test]
    fn a_tab_brought_back_lists_the_folders_it_had_open() {
        let mut tree = tree();
        let state = TabTree {
            open: vec![Branch {
                root: r"D:\".into(),
                path: r"D:\a\b".into(),
            }],
            folded: None,
        };
        tree.tab(r"C:\", state);
        let mut asked = tree.asked.clone();
        asked.sort();
        assert_eq!(
            asked,
            [r"D:\", r"D:\a", r"D:\a\b"],
            "it and what is above it"
        );
        assert_eq!(tree.data(), ["  a", "    b"]);
        tree.listed(r"D:\a", &["b", "c"]);
        assert_eq!(tree.data(), ["  a", "    b", "    c"]);
    }

    #[test]
    fn home_and_its_folder_under_the_drive_are_opened_apart() {
        let mut tree = tree();
        tree.click("Home");
        tree.listed(r"C:\Users\me", &["Docs"]);
        tree.click("Windows (C:)");
        assert_eq!(
            tree.shown(),
            ["Home", "  Docs", "Windows (C:)", "Data (D:)"]
        );
        tree.listed(r"C:\", &["Users"]);
        tree.click("Users");
        tree.listed(r"C:\Users", &["me"]);
        assert_eq!(tree.expander("me"), Expander::Collapsed);
        tree.click("me");
        assert_eq!(
            tree.shown()[4..6],
            ["    me", "      Docs"],
            "from the cache, at once"
        );
        assert!(tree.asked.is_empty(), "Home already wants it");
    }

    #[test]
    fn a_folder_opened_again_shows_what_the_cache_has_and_is_listed_again() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["a", "b", "c"]);
        tree.click("Data (D:)");
        tree.click("Data (D:)");
        assert_eq!(tree.asked, [r"D:\"]);
        assert_eq!(tree.data(), ["  a", "  b", "  c"]);
        tree.click("b");
        tree.listed(r"D:\b", &["inner"]);
        tree.listed(r"D:\", &["b", "c", "d"]);
        assert_eq!(tree.data(), ["  b", "    inner", "  c", "  d"]);
        assert_eq!(tree.cache.lookup(r"D:\a"), None);
    }

    #[test]
    fn a_failed_listing_folds_a_folder_opened_by_hand() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.arrives(r"D:\", None);
        assert_eq!(
            tree.expander("Data (D:)"),
            Expander::Collapsed,
            "to try again"
        );
        assert!(tree.open_paths().is_empty());
        tree.click("Data (D:)");
        assert_eq!(tree.asked, [r"D:\"]);
        // One that went, left open: folded by the failure, its folder stays.
        tree.listed(r"D:\", &["a"]);
        tree.click("a");
        tree.arrives(r"D:\a", None);
        assert_eq!(tree.open_paths(), [r"D:\"]);
        // On the way to the current folder, it still shows the way.
        tree.go(r"D:\gone\deeper");
        tree.arrives(r"D:\gone", None);
        assert!(tree.data().contains(&"    deeper".to_string()));
    }

    #[test]
    fn a_big_folder_shows_only_what_was_gone_into_and_how_many_more() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.arrives(r"D:\", Some(limited(&["a", "b", "c", "d"], 3)));
        assert_eq!(tree.data(), ["  4 more folders"]);
        assert_eq!(tree.expander("Data (D:)"), Expander::Expanded);
        assert_eq!(tree.expander("4 more folders"), Expander::None);
        assert!(!tree.click("4 more folders"), "the note does nothing");
        tree.go(r"D:\c");
        assert_eq!(tree.data(), ["  c", "  3 more folders"]);
        tree.go(r"D:\a");
        assert_eq!(tree.data(), ["  a", "  3 more folders"]);
        tree.click("a");
        tree.listed(r"D:\a", &[]);
        tree.go(r"D:\b");
        assert_eq!(
            tree.data(),
            ["  a", "  b", "  2 more folders"],
            "a is left open"
        );
        for name in ["c", "d"] {
            tree.go(&format!(r"D:\{name}"));
            tree.click(name);
        }
        tree.go(r"D:\b");
        tree.click("b");
        assert_eq!(
            tree.data(),
            ["  a", "  b", "  c", "  d"],
            "all shown: no row for the rest"
        );
    }

    #[test]
    fn a_hidden_dot_folder_shows_only_while_it_is_gone_into_or_open() {
        let mut tree = path_tree();
        tree.tree.set_hide_dots(true);
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["src"]);
        tree.go(r"D:\.git\objects");
        assert_eq!(
            tree.data(),
            ["  .git", "    objects", "    … more folders", "  src"]
        );
        tree.go(r"D:\.git");
        assert_eq!(tree.data(), ["  .git", "  src"]);
        tree.go(r"D:\src");
        assert_eq!(tree.data(), ["  src"], "gone once left");
        tree.go(r"D:\.git");
        tree.click(".git");
        tree.listed(r"D:\.git", &["hooks"]);
        tree.go(r"D:\src");
        assert_eq!(
            tree.data(),
            ["  .git", "    hooks", "  src"],
            "opened by hand"
        );
        tree.click(".git");
        assert_eq!(tree.data(), ["  src"]);
    }

    #[test]
    fn a_hidden_dot_folder_is_not_counted_off_a_big_folder() {
        let mut tree = tree();
        tree.tree.set_hide_dots(true);
        tree.click("Data (D:)");
        tree.arrives(r"D:\", Some(limited(&["a", "b", "c"], 2)));
        tree.go(r"D:\.config");
        assert_eq!(tree.data(), ["  .config", "  3 more folders"]);
        tree.go(r"D:\a");
        assert_eq!(tree.data(), ["  a", "  2 more folders"]);
    }

    #[test]
    fn a_huge_level_is_built_quickly_without_doubles() {
        let mut tree = tree();
        tree.go(r"C:\Windows\winsxs\x86_f00");
        let mut folders: Vec<String> = (0..30_000).map(|i| format!("x86_f{i:03}")).collect();
        folders.push("WinSxS".into());
        let started = std::time::Instant::now();
        tree.arrives(r"C:\Windows", Some(limited(&folders, 0)));
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
        let shown = tree.shown();
        assert_eq!(
            shown
                .iter()
                .filter(|r| r.trim().eq_ignore_ascii_case("WinSxS"))
                .count(),
            1
        );
        assert!(tree.tree.current_row(&tree.cache).is_some());
    }

    /// D: open and listed, then looked at again.
    fn looked_at_again(set: impl Fn(&mut Held)) -> Held {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["a"]);
        set(&mut tree);
        tree.tree.recheck();
        tree.refresh();
        tree
    }

    #[test]
    fn what_stayed_shown_is_checked_when_looked_at_again_but_not_in_a_burst() {
        let mut tree = looked_at_again(|_| {});
        assert!(tree.asked.is_empty());
        assert_eq!(tree.checked, [r"D:\"]);
        tree.tree.recheck();
        tree.refresh();
        assert!(tree.checked.is_empty(), "just done");
        tree.refresh();
        assert!(tree.checked.is_empty());
    }

    #[test]
    fn what_is_being_listed_or_failed_is_not_asked_for_by_a_recheck() {
        let mut tree = tree();
        tree.go(r"D:\locked\inner");
        tree.tree.recheck();
        tree.refresh();
        assert!(tree.asked.is_empty() && tree.checked.is_empty());
        tree.arrives(r"D:\", None);
        tree.tree.recheck();
        tree.refresh();
        assert!(tree.asked.is_empty() && tree.checked.is_empty());
    }

    #[test]
    fn outdated_listings_and_those_without_times_are_made_again() {
        let tree = looked_at_again(|tree| tree.cache.outdate());
        assert_eq!(tree.asked, [r"D:\"]);
        let tree = looked_at_again(|tree| {
            let mut timeless = roots();
            timeless[2].timeless = true;
            tree.tree.set_roots(timeless, &mut tree.cache);
        });
        assert_eq!(tree.asked, [r"D:\"]);
        assert!(tree.checked.is_empty());
    }

    #[test]
    fn with_path_a_network_folder_is_never_checked_but_opening_it_lists_it() {
        let mut tree = Held::default();
        let share = root("Share (Z:)", r"Z:\", Kind::Drive(DriveKind::Network));
        tree.tree.set_roots(vec![share], &mut tree.cache);
        tree.tree.set_reveal(Reveal::List, Reveal::Path);
        tree.refresh();
        tree.click("Share (Z:)");
        tree.listed(r"Z:\", &["a"]);
        tree.tree.recheck();
        tree.refresh();
        assert!(tree.asked.is_empty() && tree.checked.is_empty());
        assert!(
            tree.tree.to_verify(&[], &tree.cache).is_empty(),
            "nor by F5's last step"
        );
        tree.click("Share (Z:)");
        tree.click("Share (Z:)");
        assert_eq!(tree.asked, [r"Z:\"]);
    }

    #[test]
    fn f5_lists_what_is_shown_then_verifies_the_rest_parents_first() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["a", "b"]);
        tree.listed(r"D:\b\deeper", &[]);
        tree.listed(r"D:\b", &["deeper"]);
        tree.listed(r"C:\x", &["y"]);
        let shown = tree.tree.shown_folders(&tree.cache);
        assert_eq!(shown, [r"D:\"]);
        let rest: Vec<String> = tree
            .tree
            .to_verify(&shown, &tree.cache)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(rest, [r"C:\x", r"D:\b", r"D:\b\deeper"]);
    }

    #[test]
    fn a_probe_says_whether_to_list() {
        assert_eq!(after_probe(5, Probe::Written(5)), Verdict::Same);
        assert_eq!(after_probe(5, Probe::Written(6)), Verdict::List);
        assert_eq!(after_probe(0, Probe::Written(6)), Verdict::Stamp(6));
        assert_eq!(after_probe(5, Probe::Written(0)), Verdict::List);
        assert_eq!(after_probe(5, Probe::Gone), Verdict::Gone);
        assert_eq!(after_probe(5, Probe::Unreadable), Verdict::Unknown);
    }

    #[test]
    fn a_folder_that_went_is_not_open_any_more_and_its_folder_stays() {
        let branch = |root: &str, path: &str| Branch {
            root: root.into(),
            path: path.into(),
        };
        let mut tab = TabTree {
            open: vec![
                branch(r"D:\", r"D:\a\b\c"),
                branch(r"D:\", r"D:\a\Bee"),
                branch(r"C:\", r"C:\a\b"),
            ],
            folded: None,
        };
        assert!(!tab.drop_gone(r"D:\other"));
        assert!(tab.drop_gone(r"d:\A\B"));
        assert_eq!(
            tab.open,
            [branch(r"D:\", r"D:\a\Bee"), branch(r"C:\", r"C:\a\b")],
            "d:\\A is implied by what stays"
        );
        assert!(tab.drop_gone(r"C:\a"));
        assert_eq!(tab.open[1], branch(r"C:\", r"C:\"));
        // The root itself: nothing above it is opened.
        assert!(tab.drop_gone(r"C:\"));
        assert_eq!(tab.open, [branch(r"D:\", r"D:\a\Bee")]);
    }

    #[test]
    fn roots_that_stay_keep_what_is_open_and_one_that_returns_too() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["Photos"]);
        tree.tree
            .set_roots(vec![roots().remove(0)], &mut tree.cache);
        tree.refresh();
        assert_eq!(tree.shown(), ["Home"]);
        assert_eq!(tree.open_paths(), [r"D:\"], "the tab still has it");
        tree.tree.set_roots(roots(), &mut tree.cache);
        tree.refresh();
        assert!(tree.tree.rows()[tree.row("Data (D:)")].open);
    }

    #[test]
    fn two_windows_take_the_same_listing_from_the_cache() {
        let mut first = tree();
        let mut other = Tree::new();
        other.set_roots(roots(), &mut first.cache);
        other.rebuild(&mut first.cache);
        assert!(other.toggle(2, &mut first.cache));
        assert_eq!(other.rebuild(&mut first.cache), [Ask::List(r"D:\".into())]);
        first.cache.hold(2, other.slots());
        first.click("Data (D:)");
        first.listed(r"D:\", &["a"]);
        other.rebuild(&mut first.cache);
        first.cache.hold(2, other.slots());
        assert_eq!(other.rows().len(), 4);
        // One lets go: the other's folders stay, in a cache with no budget.
        first.click("Data (D:)");
        first.cache.sweep(0);
        assert_eq!(other.path(3, &first.cache), r"D:\a");
    }

    #[test]
    fn a_tree_not_shown_has_no_row_and_lists_again_when_it_is_back() {
        let mut tree = tree();
        tree.click("Data (D:)");
        tree.listed(r"D:\", &["a"]);
        tree.tree.clear();
        assert!(tree.tree.rows().is_empty());
        tree.refresh();
        assert_eq!(tree.checked, [r"D:\"]);
        assert_eq!(tree.data(), ["  a"]);
    }
}
