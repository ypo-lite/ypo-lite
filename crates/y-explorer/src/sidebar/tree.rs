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

use crate::list::read::natural_cmp;
use crate::sidebar::places::Kind;
use crate::sidebar::places::drives::DriveKind;
use crate::tab::complete::{Probe, is_dot_name};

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
    /// A file of the folder above it (tree files shown): its place in that
    /// folder's names.
    File(u32),
    /// "N more files", of a folder with too many to list: not clickable.
    MoreFiles(usize),
}

impl Note {
    /// The text of its row.
    pub fn text(self) -> Cow<'static, str> {
        match self {
            Note::Unlisted => Cow::Borrowed(GHOST_NAME),
            Note::More(1) => Cow::Borrowed("1 more folder"),
            Note::More(more) => Cow::Owned(format!("{more} more folders")),
            // A file's name is the tree's to say ([`Tree::name`]).
            Note::File(_) => Cow::Borrowed(""),
            Note::MoreFiles(1) => Cow::Borrowed("1 more file"),
            Note::MoreFiles(more) => Cow::Owned(format!("{more} more files")),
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
    /// Files are shown under their folders ([`Tree::set_show_files`]), and
    /// the names read of each open folder: how many there are besides.
    show_files: bool,
    files: HashMap<u32, (Vec<String>, usize)>,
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

/// What a rebuild collects as it walks the tree.
struct Walk {
    /// The folders whose content is wanted.
    wanted: HashSet<u32>,
    /// (slot, root) of those that may have to be read.
    fresh: Vec<(u32, usize)>,
    /// What is left to walk, the next on top.
    stack: Vec<Next>,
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

    /// Whether the files of an open folder are shown under it. What was read
    /// before was read without them: a recheck follows.
    pub fn set_show_files(&mut self, show: bool) {
        if self.show_files != show {
            self.show_files = show;
            self.files.clear();
            self.again = true;
        }
    }

    pub fn shows_files(&self) -> bool {
        self.show_files
    }

    /// The files of folder `slot`, as a listing read them: the names kept and
    /// how many more there were. A rebuild follows.
    pub fn files_read(&mut self, slot: u32, names: Vec<String>, more: usize) {
        if self.show_files {
            self.files.insert(slot, (names, more));
        }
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
            Some(Note::File(at)) => self
                .files
                .get(&row.slot)
                .and_then(|(names, _)| names.get(at as usize))
                .cloned()
                .unwrap_or_default(),
            Some(note) => note.text().into_owned(),
            None if row.depth == 0 => self.roots[row.root].0.name.clone(),
            None => String::from_utf16_lossy(cache.name(row.slot)),
        }
    }

    /// The folder of row `index` (a note's: its parent's).
    pub fn path(&self, index: usize, cache: &FolderCache) -> String {
        let folder = cache.path(self.rows[index].slot);
        match self.rows[index].note {
            Some(Note::File(_)) => format!(
                "{}\\{}",
                folder.trim_end_matches('\\'),
                self.name(index, cache)
            ),
            _ => folder,
        }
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
        let mut walk = Walk {
            wanted: HashSet::new(),
            fresh: Vec::new(),
            stack: Vec::new(),
        };
        walk.stack = (0..self.roots.len())
            .rev()
            .map(|root| Next::Folder {
                root,
                slot: self.roots[root].1,
                depth: 0,
                parent: None,
            })
            .collect();
        while let Some(next) = walk.stack.pop() {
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
                self.expand(&mut row, index, by_hand, &plan, cache, &mut walk);
            }
            rows.push(row);
        }
        self.rows = rows;
        let Walk { wanted, fresh, .. } = walk;
        self.files.retain(|slot, _| wanted.contains(slot));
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

    /// An open folder's row: whether its listing is wanted (and has to be
    /// read), its expander, and its children (and its note) to walk next.
    fn expand(
        &self,
        row: &mut Row,
        index: usize,
        by_hand: bool,
        plan: &Plan,
        cache: &FolderCache,
        walk: &mut Walk,
    ) {
        let (slot, root, depth) = (row.slot, row.root, row.depth);
        let read = by_hand || self.reveal_under(root) == Reveal::List;
        if read
            && walk.wanted.insert(slot)
            // One that stayed and has no listing is being listed, or
            // failed.
            && (!self.wanted.contains(&slot)
                || self.again && cache.state(slot) != State::Unlisted)
        {
            walk.fresh.push((slot, root));
        }
        // A level that shows the way only does so whatever the cache
        // has of it. One being listed has no ghost: its folders come.
        let listing = if read {
            cache.state(slot)
        } else {
            State::Unlisted
        };
        let ghost = !by_hand && (!read || self.unread.contains(&slot));
        let (children, note) = self.under(root, slot, (listing, ghost), plan, cache);
        let files = self.files.get(&slot).filter(|_| self.show_files);
        row.expander = if listing == State::Listed
            && children.is_empty()
            && files.is_none_or(|(names, more)| names.is_empty() && *more == 0)
        {
            Expander::None
        } else {
            Expander::Expanded
        };
        if let Some(note) = note {
            walk.stack.push(Next::Note {
                root,
                slot,
                depth: depth + 1,
                parent: index,
                note,
            });
        }
        // The files come after the folders, and before the note.
        if let Some((names, more)) = files {
            if *more > 0 {
                walk.stack.push(Next::Note {
                    root,
                    slot,
                    depth: depth + 1,
                    parent: index,
                    note: Note::MoreFiles(*more),
                });
            }
            walk.stack
                .extend((0..names.len() as u32).rev().map(|at| Next::Note {
                    root,
                    slot,
                    depth: depth + 1,
                    parent: index,
                    note: Note::File(at),
                }));
        }
        walk.stack
            .extend(children.into_iter().rev().map(|child| Next::Folder {
                root,
                slot: child,
                depth: depth + 1,
                parent: Some(index),
            }));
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
            Some(Note::More(_) | Note::File(_) | Note::MoreFiles(_)) => false,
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
            r.root == row.root
                && r.slot == row.slot
                && r.note.is_some() == row.note.is_some()
                // One file is not another.
                && (!matches!(row.note, Some(Note::File(_))) || r.note == row.note)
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
mod tests;
