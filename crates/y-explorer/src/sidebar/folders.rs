//! The Folders view: the folder tree of the shown tab, the process's cache
//! of the folders read ([`FOLDERS`]), the workers that list them, and F5's
//! verification (`docs/design/folder-tree.md`).

use crate::threads;

use super::answers;
use super::*;

/// The message [`WM_TREE_LISTED`] carries.
pub enum TreeListed {
    /// What a worker found in a folder of the tree: its subfolders (hidden
    /// ones left out), or `None` if it could not be read. For the cache.
    Read {
        path: String,
        folders: Option<Subfolders>,
    },
    /// The cache took the listing of a folder (another window received it):
    /// this one's tree follows.
    Cached { path: String, failed: bool },
    /// A check found the time of a listing that did not know it.
    Stamp { path: String, written: i64 },
    /// F5 found that a folder is not there any more. With `first`, this
    /// window is the one told by the worker: it drops it from the cache and
    /// tells the others.
    Gone { path: String, first: bool },
    /// The files of a folder, read with its subfolders when the tree shows
    /// files: sent before [`TreeListed::Read`]. The names kept, and how many
    /// more there are.
    Files {
        path: String,
        names: Vec<String>,
        more: usize,
    },
}

/// The most files the tree lists under one folder.
pub const FILES_KEPT: usize = 500;

/// How far F5's verification of the tree is (`docs/design/folder-tree.md`,
/// §4), each step starting when the one before ends.
#[derive(Default)]
pub(super) enum Verify {
    #[default]
    Idle,
    /// The list reads the current folder.
    Current,
    /// The folders the tree shows are listed: those not arrived yet (lower
    /// case), and all of them.
    Shown {
        waiting: HashSet<String>,
        done: Vec<String>,
    },
}

thread_local! {
    /// The folder tree's cache, the process's (every window is on this
    /// thread).
    pub(super) static FOLDERS: RefCell<FolderCache> = RefCell::default();
}

/// What the cache holds, for `--stats`.
pub fn tree_cache_text() -> String {
    let stats = FOLDERS.with_borrow(|cache| cache.stats());
    format!(
        "tree cache: folders={} in_use={} bytes={}",
        stats.folders, stats.in_use, stats.bytes
    )
}

/// The memory is being trimmed (F9): the cache keeps only what is in use.
pub fn trim_tree_cache() {
    FOLDERS.with_borrow_mut(|cache| cache.sweep(0));
}

fn tell(window: isize, listed: TreeListed) {
    let _ = post_box(HWND(window as _), WM_TREE_LISTED, WPARAM(0), listed);
}

/// On a worker: lists `path` for the tree and posts what it found.
fn read_folder(window: isize, path: String, max: usize, hide_dots: bool, files: bool) {
    let folders = if files {
        match complete::list_limited(&path, max, hide_dots) {
            Ok((folders, files)) => {
                let (names, more) = files.finish(FILES_KEPT);
                tell(
                    window,
                    TreeListed::Files {
                        path: path.clone(),
                        names,
                        more,
                    },
                );
                Some(folders)
            }
            Err(_) => None,
        }
    } else {
        complete::subfolders_limited(&path, max, hide_dots).ok()
    };
    tell(window, TreeListed::Read { path, folders });
}

/// F5's last step, on its worker: each folder's time is asked, and it is
/// listed again if it changed. One that is not there is said to be gone, if
/// its drive or share answers (a drive taken out keeps what was open).
fn verify_all(
    window: isize,
    folders: Vec<ToVerify>,
    (max, hide_dots, files): (usize, bool, bool),
    stop: &AtomicBool,
) {
    let mut gone: Option<String> = None;
    for folder in folders {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        // Parents come first: what is under a gone one went with it.
        if gone
            .as_ref()
            .is_some_and(|g| folder.path.to_lowercase().starts_with(g))
        {
            continue;
        }
        let probe = complete::probe(&folder.path);
        let verdict = tree::after_probe(folder.written, probe);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let path = folder.path;
        match verdict {
            Verdict::Gone => {
                let top = tree::cache::top_of(&path);
                if top.is_some_and(|top| matches!(complete::probe(&top), Probe::Written(_))) {
                    gone = Some(format!("{}\\", path.trim_end_matches('\\')).to_lowercase());
                    tell(window, TreeListed::Gone { path, first: true });
                }
            }
            Verdict::Unknown => {}
            _ if folder.again => read_folder(window, path, max, hide_dots, files),
            Verdict::Same => {}
            Verdict::Stamp(written) => tell(window, TreeListed::Stamp { path, written }),
            Verdict::List => read_folder(window, path, max, hide_dots, files),
        }
    }
}

/// What the folder tree's roots are now: Home, the drives, the WSL
/// distributions, from what the places worker read.
pub(super) fn tree_roots() -> Vec<Root> {
    SHARED.with_borrow(|shared| {
        let home = shared
            .found
            .known
            .iter()
            .find(|(kind, _)| *kind == Kind::Home)
            .map(|(_, path)| Root {
                name: "Home".into(),
                path: path.clone(),
                kind: Kind::Home,
                timeless: false,
            });
        let drives = shared.found.drives.iter().map(|d| Root {
            name: places::drive_name(d),
            path: d.root.clone(),
            kind: Kind::Drive(d.kind),
            // FAT, FAT32, exFAT.
            timeless: d.fs.to_ascii_uppercase().contains("FAT"),
        });
        let wsl = shared.found.wsl.iter().map(|(name, _)| Root {
            name: name.clone(),
            path: format!(r"\\wsl.localhost\{name}"),
            kind: Kind::Wsl,
            timeless: false,
        });
        home.into_iter().chain(drives).chain(wsl).collect()
    })
}

impl Sidebar {
    /// The tree's settings as they are now: `max` and `hide_dots` for the
    /// listings made from here on, the two reveals at once.
    pub fn set_tree_options(&mut self, options: TreeOptions) {
        // What was listed with the others is made again.
        if self.tree_max != options.max || self.hide_dots != options.hide_dots {
            FOLDERS.with_borrow_mut(FolderCache::outdate);
            self.tree.recheck();
        }
        self.tree_max = options.max;
        self.hide_dots = options.hide_dots;
        self.tree.set_hide_dots(options.hide_dots);
        self.tree.set_reveal(options.reveal, options.network);
        self.refresh_tree();
    }

    /// The cache is told what the window uses now (the tree's rows, every
    /// tab's folders), and drops what nothing does: after every change of the
    /// tree, before anything else runs.
    pub(super) fn hold_tree(&self) {
        FOLDERS.with_borrow_mut(|cache| {
            let mut slots = self.tree.slots();
            for (folder, open) in &self.tabs {
                slots.extend(tree::tab_slots(folder, open, cache));
            }
            cache.hold(self.parent.0 as isize, slots);
            cache.sweep(UNUSED_BUDGET);
        });
    }

    pub(super) fn set_tree_roots(&mut self) {
        let roots = match &self.project {
            Some(root) => vec![root.clone()],
            None => tree_roots(),
        };
        FOLDERS.with_borrow_mut(|cache| self.tree.set_roots(roots, cache));
    }

    /// The tree is open down to the current folder, and its row shown; the
    /// keyboard's mark goes there unless it is in use.
    pub(super) fn reveal_current(&mut self) {
        FOLDERS.with_borrow_mut(|cache| self.tree.set_current(&self.current, cache));
        self.refresh_tree();
        self.follow = true;
        self.show_current();
    }

    /// Scrolls to the current folder's row, if the tree has it; the
    /// keyboard's mark goes there unless it is in use.
    pub(super) fn show_current(&mut self) {
        if let Some(row) = FOLDERS.with_borrow(|cache| self.tree.current_row(cache)) {
            if !self.active {
                self.cursor = row;
            }
            let geometry = self.geometry();
            self.first = geometry.clamp_first(geometry.first_showing(row));
        }
    }

    /// The tree's rows are made again (none while the Places are shown), what
    /// they want listed is, and the scroll and the mark are kept in range.
    pub(super) fn refresh_tree(&mut self) {
        let wanted = FOLDERS.with_borrow_mut(|cache| {
            if self.pane.folders {
                self.tree.rebuild(cache)
            } else {
                self.tree.clear();
                Vec::new()
            }
        });
        for ask in wanted {
            match ask {
                Ask::List(path) => self.list_folder(path),
                Ask::Check { path, written } => self.check_folder(path, written),
            }
        }
        self.hold_tree();
        let geometry = self.geometry();
        self.first = geometry.clamp_first(self.first);
        self.cursor = self.cursor.min(geometry.rows.saturating_sub(1));
        self.invalidate();
    }

    /// [`WM_TREE_LISTED`]. The folder that is gone, if that is what it says:
    /// the window's tabs forget it too.
    pub fn tree_listed(&mut self, listed: TreeListed) -> Option<String> {
        match listed {
            TreeListed::Read { path, folders } => {
                self.take_listing(&path, folders.as_ref());
                let arrived = path.to_lowercase();
                if let Verify::Shown { waiting, .. } = &mut self.verify
                    && waiting.remove(&arrived)
                    && waiting.is_empty()
                {
                    self.verify_rest();
                }
            }
            TreeListed::Files { path, names, more } => {
                self.files_read(&path, names, more);
            }
            TreeListed::Cached { path, failed } => {
                let slot = FOLDERS.with_borrow(|cache| cache.lookup(&path));
                self.follow_cache(slot, failed);
            }
            TreeListed::Stamp { path, written } => {
                FOLDERS.with_borrow_mut(|cache| cache.stamp(&path, written));
            }
            TreeListed::Gone { path, first } => {
                if first {
                    FOLDERS.with_borrow_mut(|cache| cache.gone(&path));
                    self.tell_others(|| TreeListed::Gone {
                        path: path.clone(),
                        first: false,
                    });
                }
                let mut open = self.tree.state().clone();
                if open.drop_gone(&path) {
                    self.tree.set_state(open);
                }
                for (_, open) in &mut self.tabs {
                    open.drop_gone(&path);
                }
                self.refresh_tree();
                return Some(path);
            }
        }
        None
    }

    fn tell_others(&self, told: impl Fn() -> TreeListed) {
        for window in answers::windows() {
            if window != self.parent {
                let _ = post_box(window, WM_TREE_LISTED, WPARAM(0), told());
            }
        }
    }

    /// A folder was read, by a worker of this window or what else reads
    /// folders: the cache takes it, and every window's tree follows.
    fn take_listing(&mut self, path: &str, folders: Option<&Subfolders>) {
        let failed = folders.is_none();
        let slot = FOLDERS.with_borrow_mut(|cache| cache.listed(path, folders));
        self.tell_others(|| TreeListed::Cached {
            path: path.to_string(),
            failed,
        });
        self.follow_cache(slot, failed);
    }

    /// The files of a folder the tree shows, as they were read (before its
    /// subfolders: the rows are made then).
    pub fn files_read(&mut self, path: &str, names: Vec<String>, more: usize) {
        if let Some(slot) = FOLDERS.with_borrow_mut(|cache| cache.slot(path)) {
            self.tree.files_read(slot, names, more);
        }
    }

    /// Whether the tree shows files under its folders.
    pub fn shows_files(&self) -> bool {
        self.tree.shows_files()
    }

    /// The tree shows the files of its open folders, or only the folders.
    pub fn set_show_files(&mut self, show: bool) {
        if self.tree.shows_files() != show {
            self.tree.set_show_files(show);
            FOLDERS.with_borrow_mut(FolderCache::outdate);
            self.refresh_tree();
        }
    }

    /// The list read the folder it shows (its subfolders, or `None` if it
    /// could not).
    pub fn list_read(&mut self, path: &str, folders: Option<Subfolders>) {
        // A failure makes no slot: there is nothing to forget of it.
        if folders.is_some() || FOLDERS.with_borrow(|cache| cache.lookup(path)).is_some() {
            self.take_listing(path, folders.as_ref());
        }
        if matches!(self.verify, Verify::Current) {
            self.verify_shown(path);
        }
    }

    /// The go-to box listed these on the way to where it goes.
    pub fn go_to_listed(&mut self, listings: Vec<(String, Vec<Folder>)>) {
        for (path, folders) in listings {
            let found = Subfolders::of(&folders, self.tree_max, self.hide_dots);
            self.take_listing(&path, Some(&found));
        }
    }

    /// F5: what the tree shows, then the rest of the cache, is verified once
    /// the list has read its folder again ([`Sidebar::list_read`]).
    pub fn start_verify(&mut self) {
        self.verify_stop.store(true, Ordering::Relaxed);
        self.verify_stop = Arc::default();
        self.verify = Verify::Current;
    }

    /// F5's second step: the folders the tree shows are listed, whatever
    /// their times say.
    fn verify_shown(&mut self, current: &str) {
        let done: Vec<String> = FOLDERS.with_borrow(|cache| self.tree.shown_folders(cache));
        let waiting: HashSet<String> = done
            .iter()
            .filter(|path| !same_folder(path, current))
            .map(|path| path.to_lowercase())
            .collect();
        for path in done.iter().filter(|path| !same_folder(path, current)) {
            self.list_folder(path.clone());
        }
        let mut done = done;
        done.push(current.to_string());
        let none = waiting.is_empty();
        self.verify = Verify::Shown { waiting, done };
        if none {
            self.verify_rest();
        }
    }

    /// F5's last step: one worker goes through the rest of the cache, until
    /// another F5 or the window's end. One stuck on a dead share ends when
    /// its call returns.
    fn verify_rest(&mut self) {
        let Verify::Shown { done, .. } = std::mem::take(&mut self.verify) else {
            return;
        };
        if !self.tree.has_roots() {
            self.set_tree_roots();
        }
        let rest = FOLDERS.with_borrow(|cache| self.tree.to_verify(&done, cache));
        let window = self.parent.0 as isize;
        let options = (self.tree_max, self.hide_dots, self.tree.shows_files());
        let stop = self.verify_stop.clone();
        threads::spawn("tree-verify", move || {
            verify_all(window, rest, options, &stop);
        });
    }

    /// The tree is looked at again: what it shows is checked.
    pub fn recheck(&mut self) {
        if self.pane.folders && self.pane.shown {
            self.tree.recheck();
            self.refresh_tree();
        }
    }

    /// The cache changed for `slot`: the tree follows.
    fn follow_cache(&mut self, slot: Option<u32>, failed: bool) {
        let Some(slot) = slot else {
            return;
        };
        if failed {
            FOLDERS.with_borrow_mut(|cache| self.tree.failed(slot, cache));
        }
        // Folders may come in above what is shown: the mark and the top row
        // stay on theirs.
        let marked = self.tree.rows().get(self.cursor).copied();
        let top = self.tree.rows().get(self.first).copied();
        // Held again even if no row shows it: it is then counted as unused.
        self.refresh_tree();
        if let Some(row) = marked.and_then(|r| self.tree.row_like(&r)) {
            self.cursor = row;
        }
        if self.follow {
            self.show_current();
        } else if let Some(row) = top.and_then(|r| self.tree.row_like(&r)) {
            self.first = self.geometry().clamp_first(row);
        }
    }

    /// Starts listing `path`'s folders on a worker, which posts them back
    /// (the UI thread reads no folder).
    fn list_folder(&self, path: String) {
        let window = self.parent.0 as isize;
        let (max, hide_dots, files) = (self.tree_max, self.hide_dots, self.tree.shows_files());
        threads::spawn("tree", move || {
            read_folder(window, path, max, hide_dots, files);
        });
    }

    /// Asks the disk, on a worker, whether `path` changed since `written`,
    /// and lists it if so (or if that cannot be told).
    fn check_folder(&self, path: String, written: i64) {
        let window = self.parent.0 as isize;
        let (max, hide_dots, files) = (self.tree_max, self.hide_dots, self.tree.shows_files());
        threads::spawn("tree", move || {
            match tree::after_probe(written, complete::probe(&path)) {
                Verdict::Same => {}
                Verdict::Stamp(written) => {
                    tell(window, TreeListed::Stamp { path, written });
                }
                // The listing says what became of it.
                Verdict::List | Verdict::Gone | Verdict::Unknown => {
                    read_folder(window, path, max, hide_dots, files);
                }
            }
        });
    }

    /// The expander of row `index` was used: the folder opens (and is
    /// listed) or folds; a ghost opens its folder.
    pub(super) fn toggle_node(&mut self, index: usize) -> Option<Event> {
        let changed = FOLDERS.with_borrow_mut(|cache| self.tree.toggle(index, cache));
        if !changed {
            return None;
        }
        self.follow = false;
        self.refresh_tree();
        Some(Event::ViewChanged)
    }

    /// Whether a click at client `x` on tree row `index` is on its expander.
    pub(super) fn on_expander(&self, index: usize, x: i32) -> bool {
        let Some(visible) = self.tree.rows().get(index) else {
            return false;
        };
        if visible.expander == Expander::None {
            return false;
        }
        let left = self.left as f32 + (6.0 + f32::from(visible.depth) * 16.0) * self.scale;
        (x as f32) >= left && (x as f32) < left + 18.0 * self.scale
    }

    /// Right and Left in the tree: Right opens a folded folder (or goes to
    /// its first folder), Left folds an open one (or goes to its parent).
    pub(super) fn tree_arrow(&mut self, right: bool) -> Option<Event> {
        let &row = self.tree.rows().get(self.cursor)?;
        match (right, row.expander) {
            (true, Expander::Collapsed) | (false, Expander::Expanded) => {
                return self.toggle_node(self.cursor);
            }
            (true, Expander::Expanded) => self.move_cursor(self.cursor + 1),
            (false, _) => {
                if let Some(parent) = row.parent {
                    self.move_cursor(parent);
                }
            }
            (true, Expander::None) => {}
        }
        None
    }
}
