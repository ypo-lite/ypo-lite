//! The sidebar (phase 4, slice 5, D2): the places (`y_plore::places`) in a
//! pane left of the list, painted on the main window as the bar and the
//! status bar are (no child window). The main window holds the keyboard
//! focus while the sidebar is active, and the sidebar draws its own mark.
//!
//! Memory: what the sidebar lists is read once per process (a worker,
//! [`refresh`]) and shared by every window ([`SHARED`]); each window keeps
//! only its own small state (width, scroll, cursor, collapsed sections) and
//! a back buffer one row high, reused for every row (see `layout.rs`).

mod layout;

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_APPS, VK_DOWN, VK_END, VK_ESCAPE, VK_F5, VK_F10, VK_HOME,
    VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use y_core::window::{post_box, take_box};

use y_plore::look::{ListIcons, Look};
use y_plore::model::complete::{self, Folder, Probe, Subfolders};
use y_plore::places::{
    self, Found, Kind, Listed, Place, Section,
    drives::{Drive, DriveKind},
    winicons,
};
use y_plore::settings::favourites::{self, Favourite};
use y_plore::state::Pane;
use y_plore::tree::cache::UNUSED_BUDGET;
use y_plore::tree::{
    self, Ask, Expander, FolderCache, Note, Reveal, Root, TabTree, ToVerify, Tree, Verdict,
};

use crate::ui::frame::Palette;
use crate::ui::looks;
use crate::ui::toplevel;
use layout::{EDGE_W, Geometry, Hit, ROW_H, width_dip, width_px};
use y_plore::controls::paint::{Align, Font, Gdi, Rect, fill_dc};

pub use y_plore::msgs::{WM_PLACES, WM_TREE_LISTED};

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
}

/// How far F5's verification of the tree is (`docs/design/folder-tree.md`,
/// §4), each step starting when the one before ends.
#[derive(Default)]
enum Verify {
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

/// How old the places may be when a window comes to the front before they
/// are read again (the free space moves; a drive may have come or gone
/// without a broadcast, a network one mapped).
const STALE: Duration = Duration::from_secs(30);
/// Keys typed within this time make one type-ahead prefix.
const TYPE_AHEAD: Duration = Duration::from_millis(1000);

/// What every window lists, read once.
struct Shared {
    /// What was read last, and the sections made of it.
    found: Found,
    sections: Vec<Section>,
    read_at: Option<Instant>,
    /// The favourites, as the settings give them now.
    favourites: Vec<Listed>,
}

thread_local! {
    static SHARED: RefCell<Shared> = const { RefCell::new(Shared {
        found: Found { favourites: Vec::new(), known: Vec::new(), drives: Vec::new(), wsl: Vec::new(), shelf: Vec::new(), icons: winicons::Icons::new() },
        sections: Vec::new(),
        read_at: None,
        favourites: Vec::new(),
    }) };
}

thread_local! {
    /// The folder tree's cache, the process's (every window is on this
    /// thread).
    static FOLDERS: RefCell<FolderCache> = RefCell::default();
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

/// A worker is reading; another read was asked meanwhile.
static READING: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

/// Reads the places again on a worker, which posts [`WM_PLACES`] to
/// `hwnd`. One read at a time: asked during one, another follows it.
pub fn refresh(hwnd: HWND) {
    if READING.swap(true, Ordering::AcqRel) {
        AGAIN.store(true, Ordering::Release);
        return;
    }
    let window = hwnd.0 as isize;
    let favourites = SHARED.with_borrow(|s| s.favourites.clone());
    let shelf = toplevel::shelf();
    let started = std::thread::Builder::new()
        .name("places".into())
        .spawn(move || {
            let found = places::gather(favourites, shelf);
            // The window is gone: the next refresh may read again.
            if post_box(HWND(window as _), WM_PLACES, WPARAM(0), found).is_err() {
                READING.store(false, Ordering::Release);
            }
        });
    if started.is_err() {
        READING.store(false, Ordering::Release);
    }
}

/// [`refresh`] if the places were never read, or not for [`STALE`].
pub fn refresh_if_stale(hwnd: HWND) {
    let stale = SHARED.with_borrow(|s| s.read_at.is_none_or(|at| at.elapsed() >= STALE));
    if stale {
        refresh(hwnd);
    }
}

/// [`WM_PLACES`] arrived at `hwnd`: the places are kept, and every window
/// is told ([`WM_PLACES`] with no `lParam`: lay out and repaint).
///
/// # Safety
/// `lparam` is the box [`refresh`] posted, taken once.
pub unsafe fn received(hwnd: HWND, lparam: LPARAM) {
    if lparam.0 == 0 {
        return;
    }
    // SAFETY: as the caller promises.
    let found = unsafe { take_box::<Found>(lparam) };
    SHARED.with_borrow_mut(|s| {
        s.found = *found;
        // The favourites and the shelf may have changed while they were read.
        s.found.favourites = answered(&s.favourites, &s.found.favourites);
        s.found.shelf = shelf_answered(&toplevel::shelf(), &s.found.shelf);
        s.sections = places::sections(&s.found);
        s.read_at = Some(Instant::now());
    });
    READING.store(false, Ordering::Release);
    if AGAIN.swap(false, Ordering::AcqRel) {
        refresh(hwnd);
    }
    for window in toplevel::windows() {
        // SAFETY: posting to our own windows.
        let _ = unsafe { PostMessageW(Some(window), WM_PLACES, WPARAM(0), LPARAM(0)) };
    }
}

/// The favourites the settings give now (keys from their order), at once:
/// what is known of each folder is kept, a new one is taken as there until
/// the next read says. Every window is told; the caller reads them again.
pub fn set_favourites(favourites: &[Favourite]) {
    let keys = favourites::keys(favourites);
    let listed: Vec<Listed> = favourites
        .iter()
        .zip(keys)
        .map(|(f, key)| Listed {
            name: f.name.clone(),
            path: f.path.clone(),
            key: key.map(|k| k.label()).unwrap_or_default(),
        })
        .collect();
    let changed = SHARED.with_borrow_mut(|s| {
        if s.favourites == listed {
            return false;
        }
        s.found.favourites = answered(&listed, &s.found.favourites);
        s.favourites = listed;
        s.sections = places::sections(&s.found);
        true
    });
    if changed {
        for window in toplevel::windows() {
            // SAFETY: posting to our own windows.
            let _ = unsafe { PostMessageW(Some(window), WM_PLACES, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// What the overlay of a hovered drive shows: its name as the row says it,
/// and what was read of it on the places worker (nothing is read now).
pub fn drive_info(root: &str) -> Option<(String, Drive)> {
    SHARED.with_borrow(|shared| {
        let drive = shared
            .found
            .drives
            .iter()
            .find(|d| same_folder(&d.root, root))?;
        Some((places::drive_name(drive), drive.clone()))
    })
}

/// The drives, as the sidebar lists them: (name, root).
pub fn drive_places() -> Vec<(String, String)> {
    SHARED.with_borrow(|shared| {
        shared
            .sections
            .iter()
            .flat_map(|section| section.places.iter())
            .filter(|place| matches!(place.kind, Kind::Drive(_)))
            .map(|place| (place.name.clone(), place.path.clone()))
            .collect()
    })
}

/// The shelf changed (a folder put on it, taken off, moved, a session
/// brought back): what is known of each folder is kept, a new one is taken
/// as there until the next read says. Every window is told; the caller reads
/// the places again (to check a new folder), `hwnd` being one of ours.
pub fn shelf_changed(hwnd: HWND) {
    shelf_reordered();
    refresh(hwnd);
}

/// The shelf's order changed (nothing to check again): every window is told.
pub fn shelf_reordered() {
    SHARED.with_borrow_mut(|s| {
        s.found.shelf = shelf_answered(&toplevel::shelf(), &s.found.shelf);
        s.sections = places::sections(&s.found);
    });
    for window in toplevel::windows() {
        // SAFETY: posting to our own windows.
        let _ = unsafe { PostMessageW(Some(window), WM_PLACES, WPARAM(0), LPARAM(0)) };
    }
}

/// `shelf` with what `known` says of each folder (a folder not in it is
/// taken as there).
fn shelf_answered(shelf: &[String], known: &[(String, bool)]) -> Vec<(String, bool)> {
    shelf
        .iter()
        .map(|folder| {
            let there = known
                .iter()
                .find(|(k, _)| same_folder(k, folder))
                .is_none_or(|(_, there)| *there);
            (folder.clone(), there)
        })
        .collect()
}

/// `listed` with what `known` says of each folder (a folder not in it is
/// taken as there).
fn answered(listed: &[Listed], known: &[(Listed, bool)]) -> Vec<(Listed, bool)> {
    listed
        .iter()
        .map(|l| {
            let there = known
                .iter()
                .find(|(k, _)| same_folder(&k.path, &l.path))
                .is_none_or(|(_, there)| *there);
            (l.clone(), there)
        })
        .collect()
}

/// A row of the sidebar.
#[derive(Clone, Debug)]
enum Row {
    Heading {
        title: &'static str,
        collapsed: bool,
    },
    Place(Place),
    /// A folder of the tree (the Folders view).
    Node(NodeRow),
}

/// A row of the folder tree.
#[derive(Clone, Debug)]
struct NodeRow {
    depth: u16,
    name: String,
    path: String,
    kind: Kind,
    expander: Expander,
    /// `Some` for a row that is not a folder.
    note: Option<Note>,
}

/// The rows on screen, kept (`docs/design/folder-tree.md`, §1.4): built
/// again only when the sidebar scrolls, is resized, changes view, or
/// [`Sidebar::invalidate`] says what it shows changed; a paint, the hover
/// and a drag read them as they are. Only the rows on screen: a few KB,
/// whatever the size of the tree.
#[derive(Default)]
struct Screen {
    rows: Vec<Row>,
    /// What `rows` are: the view (true: the Folders), the first row, how
    /// many; `None`: to build again.
    key: Option<(bool, usize, usize)>,
}

impl Row {
    /// The folder the row opens, if it is one.
    fn path(&self) -> Option<&str> {
        match self {
            Row::Place(place) => Some(&place.path),
            Row::Node(node) if node.note.is_none() => Some(&node.path),
            _ => None,
        }
    }
}

/// What the sidebar asks the window to do.
#[derive(Debug)]
pub enum Event {
    /// Open the folder in the current tab.
    Open(String),
    /// Open it in a background tab (middle click).
    OpenInTab(String),
    /// Its menu, at this point of the screen.
    Menu(String, POINT),
    /// Esc: the focus back to the list.
    ToList,
    /// The width changed (dragged): lay out, and the session.
    Resized,
    /// A shelf entry was dragged to another place: from, to (positions in
    /// the shelf).
    ReorderShelf(usize, usize),
    /// Places or Folders was chosen, or what is open in the tree changed:
    /// the session keeps it.
    ViewChanged,
    /// F5.
    Refresh,
}

/// Where files held over the sidebar would go.
#[derive(Debug, PartialEq, Eq)]
pub enum DropOn {
    /// Into this place's folder (copied or moved).
    Place(String),
    /// The Shelf's heading, or the empty room below the rows: the folders
    /// are put on the shelf (D5), nothing is copied.
    Shelf,
    Nothing,
}

/// A press on a shelf row: a click if the pointer stays, a reorder once it
/// has moved.
#[derive(Clone, Copy, Debug)]
struct Press {
    /// The row pressed, and where the pointer was (client y).
    index: usize,
    y: i32,
    dragging: bool,
    /// The row it would go to (within the shelf's rows).
    over: usize,
}

/// The title of the shelf's section.
const SHELF: &str = "Shelf";

/// The first and last rows of the shelf's entries, from the sections as
/// (title, number of places, folded): no row is built.
fn shelf_range(
    sections: impl IntoIterator<Item = (&'static str, usize, bool)>,
) -> Option<(usize, usize)> {
    let mut index = 0;
    for (title, places, folded) in sections {
        index += 1; // its heading
        let shown = if folded { 0 } else { places };
        if title == SHELF && shown > 0 {
            return Some((index, index + shown - 1));
        }
        index += shown;
    }
    None
}

/// What the folder `path` shows, wherever it does but in the file list: its
/// own `look`; else, in the Windows style, the icon of what it is (`glyph`
/// until it is read); else `glyph`. What it is comes from the places read
/// for the sidebar, whether a window shows it or not.
pub fn folder_icon(
    path: &str,
    glyph: &str,
    look: &Look,
    style: ListIcons,
    dark: bool,
    size: i32,
) -> looks::Drawn {
    // The start page is not a folder: the home glyph (its own look aside).
    let glyph = if y_plore::model::is_start(path) {
        "\u{E80F}"
    } else {
        glyph
    };
    let mut drawn = looks::drawn(look, glyph, dark, size);
    if style == ListIcons::Windows && drawn.image.is_none() && !looks::gives_a_glyph(look) {
        // Asked in two steps: `looks` is asked outside the places' borrow.
        let wanted = SHARED.with_borrow(|s| {
            s.found
                .icons
                .of(path)
                .map(|(file, index)| (file.to_string(), index))
        });
        drawn.image = wanted.and_then(|(file, index)| looks::image(&file, index, size));
    }
    drawn
}

/// [`folder_icon`] for a place of the start page, as its row in the sidebar.
pub fn place_icon(path: &str, kind: Kind, dark: bool, size: i32) -> looks::Drawn {
    row_icon(path, kind, looks::folder_icons().places, dark, size)
}

/// What the start page shows: the sections as the sidebar has them, with
/// the drives' space, then the recent folders. Nothing is read here.
pub fn start_page() -> Vec<y_plore::startpage::Group> {
    let recent = toplevel::recent();
    SHARED.with_borrow(|s| y_plore::startpage::groups(&s.sections, &s.found.drives, &recent))
}

/// [`folder_icon`] for a row of the sidebar, with its `kind`'s glyph.
fn row_icon(path: &str, kind: Kind, style: ListIcons, dark: bool, size: i32) -> looks::Drawn {
    let look = toplevel::look_for(path);
    folder_icon(path, glyph(kind), &look, style, dark, size)
}

/// "Kind" → the glyph (Segoe Fluent Icons / MDL2 Assets).
fn glyph(kind: Kind) -> &'static str {
    match kind {
        Kind::Favourite => "\u{E734}",
        // An open folder: the word "pin" and its glyph stay for pinned tabs.
        Kind::Shelf => "\u{E838}",
        Kind::Home => "\u{E80F}",
        Kind::Desktop => "\u{E7F4}",
        Kind::Documents => "\u{E8A5}",
        Kind::Downloads => "\u{E896}",
        Kind::Drive(DriveKind::Removable) => "\u{E88E}",
        Kind::Drive(DriveKind::Network) => "\u{E8CE}",
        Kind::Drive(DriveKind::Optical) => "\u{E958}",
        Kind::Drive(_) => "\u{EDA2}",
        Kind::Wsl => "\u{E756}",
        Kind::Folder => "\u{E8B7}",
    }
}

/// The same folder, as the sidebar compares them: ignoring case and a
/// trailing separator.
fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

pub struct Sidebar {
    parent: HWND,
    /// One row high, reused for every row.
    painter: Gdi,
    pane: Pane,
    /// Hidden for lack of room (`set_squeezed`).
    squeezed: bool,
    /// Its place on the client area (pixels); empty when hidden.
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    client_width: i32,
    scale: f32,
    colors: Palette,
    /// The first row shown, the keyboard's row, the row under the pointer.
    first: usize,
    cursor: usize,
    hover: Hit,
    /// It has the keyboard (the window's focus is on the sidebar).
    active: bool,
    /// The window itself has the focus (the mark is drawn only then).
    focused: bool,
    collapsed: Vec<&'static str>,
    /// Being resized: the offset of the pointer from the edge.
    resizing: Option<i32>,
    /// The row files are held over.
    drop_row: Option<usize>,
    /// Folders are held over the shelf's drop zone.
    shelf_drop: bool,
    /// A press on a shelf row (see [`Press`]).
    press: Option<Press>,
    /// The folder the tab shows: its row is selected.
    current: String,
    typed: String,
    typed_at: Option<Instant>,
    /// The folder tree of the Folders view: the rows made of what the shown
    /// tab has open (the folders are in [`FOLDERS`]).
    tree: Tree,
    /// The tab whose tree is shown (0: none yet).
    tab: u64,
    /// What every tab of the window refers to: its folder, and what is open
    /// in its tree. The cache keeps them.
    tabs: Vec<(String, TabTree)>,
    /// `tree-max-folders`: a folder with more is not listed in full (0: no
    /// limit).
    tree_max: usize,
    /// `tree-dot-folders="hide"`: the listings leave them out.
    hide_dots: bool,
    /// The current folder's row is kept in view while the levels above it
    /// are listed: until the user scrolls or uses the tree.
    follow: bool,
    /// F5's verification.
    verify: Verify,
    /// Stops the worker of its last step.
    verify_stop: Arc<AtomicBool>,
    /// The height of the header with the two views' names (pixels).
    head: i32,
    /// The rows on screen (see [`Screen`]).
    screen: RefCell<Screen>,
}

impl Drop for Sidebar {
    /// The window goes: what only its tree used is the cache's to drop.
    fn drop(&mut self) {
        self.verify_stop.store(true, Ordering::Relaxed);
        let owner = self.parent.0 as isize;
        // Not there any more while the thread ends.
        let _ = FOLDERS.try_with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.release(owner);
            cache.sweep(UNUSED_BUDGET);
        });
    }
}

/// What the settings say of the folder tree.
#[derive(Clone, Copy)]
pub struct TreeOptions {
    /// `tree-max-folders`.
    pub max: usize,
    /// `tree-dot-folders="hide"`.
    pub hide_dots: bool,
    /// `tree-reveal`.
    pub reveal: Reveal,
    /// `tree-network`.
    pub network: Reveal,
}

fn tell(window: isize, listed: TreeListed) {
    let _ = post_box(HWND(window as _), WM_TREE_LISTED, WPARAM(0), listed);
}

/// On a worker: lists `path` for the tree and posts what it found.
fn read_folder(window: isize, path: String, max: usize, hide_dots: bool) {
    let folders = complete::subfolders_limited(&path, max, hide_dots).ok();
    tell(window, TreeListed::Read { path, folders });
}

/// F5's last step, on its worker: each folder's time is asked, and it is
/// listed again if it changed. One that is not there is said to be gone, if
/// its drive or share answers (a drive taken out keeps what was open).
fn verify_all(
    window: isize,
    folders: Vec<ToVerify>,
    max: usize,
    hide_dots: bool,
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
            _ if folder.again => read_folder(window, path, max, hide_dots),
            Verdict::Same => {}
            Verdict::Stamp(written) => tell(window, TreeListed::Stamp { path, written }),
            Verdict::List => read_folder(window, path, max, hide_dots),
        }
    }
}

/// What the folder tree's roots are now: Home, the drives, the WSL
/// distributions, from what the places worker read.
fn tree_roots() -> Vec<Root> {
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
    pub fn new(parent: HWND, pane: Pane, colors: Palette, options: TreeOptions) -> Self {
        let mut tree = Tree::new();
        tree.set_hide_dots(options.hide_dots);
        tree.set_reveal(options.reveal, options.network);
        Self {
            parent,
            painter: Gdi::new(),
            pane,
            squeezed: false,
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            client_width: 0,
            scale: 1.0,
            colors,
            first: 0,
            cursor: 0,
            hover: Hit::None,
            active: false,
            focused: false,
            collapsed: Vec::new(),
            resizing: None,
            drop_row: None,
            shelf_drop: false,
            press: None,
            current: String::new(),
            typed: String::new(),
            typed_at: None,
            tree,
            tab: 0,
            tabs: Vec::new(),
            tree_max: options.max,
            hide_dots: options.hide_dots,
            follow: false,
            verify: Verify::default(),
            verify_stop: Arc::default(),
            head: 0,
            screen: RefCell::default(),
        }
    }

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

    /// Its part of what the window keeps of its panes.
    pub fn pane(&self) -> Pane {
        self.pane
    }

    pub fn is_shown(&self) -> bool {
        self.pane.shown
    }

    pub fn set_shown(&mut self, shown: bool) {
        self.pane.shown = shown;
        if !shown {
            self.active = false;
        }
    }

    /// Hidden for lack of room (a narrow window with two panes): the user's
    /// choice (`is_shown`) stays. Whether that changed.
    pub fn set_squeezed(&mut self, squeezed: bool) -> bool {
        if self.squeezed == squeezed {
            return false;
        }
        self.squeezed = squeezed;
        if squeezed {
            self.active = false;
        }
        true
    }

    /// On screen: shown, and not hidden for lack of room.
    pub fn is_visible(&self) -> bool {
        self.pane.shown && !self.squeezed
    }

    /// Shown, but hidden for lack of room.
    pub fn is_squeezed(&self) -> bool {
        self.pane.shown && self.squeezed
    }

    /// The width it takes of a client `client_width` wide at `scale` (0 if
    /// hidden).
    pub fn width_for(&self, client_width: i32, scale: f32) -> i32 {
        if self.is_visible() {
            width_px(f32::from(self.pane.width), scale, client_width)
        } else {
            0
        }
    }

    /// The width it would take if it had the room (0 if hidden by the user).
    pub fn wanted_width(&self, client_width: i32, scale: f32) -> i32 {
        if self.pane.shown {
            width_px(f32::from(self.pane.width), scale, client_width)
        } else {
            0
        }
    }

    /// Places it: left of the list, from `top`, `height` high.
    pub fn place(&mut self, top: i32, height: i32, client_width: i32, scale: f32) {
        self.scale = scale;
        self.client_width = client_width;
        self.left = 0;
        // The header (the views' names) takes the first row's height; what
        // `top` and `height` say from here on is the rows' room.
        self.head = (ROW_H * scale).round() as i32;
        self.top = top + self.head;
        self.width = self.width_for(client_width, scale);
        self.height = (height - self.head).max(0);
        self.first = self.geometry().clamp_first(self.first);
        self.invalidate();
    }

    /// The drive the overlay is about (D15): the one under the pointer, else
    /// the one the keyboard mark rests on while the sidebar has the keyboard.
    /// Its root, e.g. `C:\`.
    pub fn drive_in_focus(&self) -> Option<String> {
        if self.pane.folders {
            return None;
        }
        // Walks the sections' rows (a heading, then its places unless
        // folded) without building them: this runs on every pointer move.
        let drive_at = |index: usize| {
            SHARED.with_borrow(|shared| {
                let mut at = 0;
                for section in &shared.sections {
                    if at == index {
                        return None; // its heading
                    }
                    at += 1;
                    if self.collapsed.contains(&section.title) {
                        continue;
                    }
                    if index < at + section.places.len() {
                        let place = &section.places[index - at];
                        return matches!(place.kind, Kind::Drive(_)).then(|| place.path.clone());
                    }
                    at += section.places.len();
                }
                None
            })
        };
        match self.hover {
            Hit::Row(index) => drive_at(index),
            _ if self.active && self.focused => drive_at(self.cursor),
            _ => None,
        }
    }

    pub fn set_colors(&mut self, colors: Palette) {
        self.colors = colors;
        self.invalidate();
    }

    /// Where a popup about the place `path` goes, in client pixels: at the
    /// sidebar's right edge, level with its row (so it covers the list, not
    /// the sidebar). `None` if no row shows it.
    pub fn anchor_for(&self, path: &str) -> Option<POINT> {
        let index = self.row_of(path)?;
        let top = self.geometry().row_top(index)?;
        Some(POINT {
            x: self.left + self.width,
            y: self.top + top as i32,
        })
    }

    /// The tab shown (`id`), the folder it shows now, and what it has open
    /// in the tree. For the tab already shown, `open` is not taken: what is
    /// open is the tree's to say ([`Sidebar::tree_state`]).
    pub fn set_tab(&mut self, id: u64, folder: &str, open: &TabTree) {
        let switched = self.tab != id;
        if switched {
            self.tab = id;
            self.tree.set_state(open.clone());
            self.tree.recheck();
        }
        if switched || !same_folder(&self.current, folder) {
            self.current = folder.to_string();
            if self.pane.folders {
                self.reveal_current();
            }
            self.invalidate();
        }
    }

    /// The tab whose tree is shown, and what it has open now.
    pub fn tree_state(&self) -> (u64, &TabTree) {
        (self.tab, self.tree.state())
    }

    /// The window's tabs are these: (folder, what is open in its tree). What
    /// only a tab that went referred to is the cache's to drop.
    pub fn keep_tabs(&mut self, tabs: Vec<(String, TabTree)>) {
        if self.tabs != tabs {
            self.tabs = tabs;
            self.hold_tree();
        }
    }

    /// Places (false) or Folders (true) is shown: the session keeps it.
    pub fn set_view(&mut self, folders: bool) -> Option<Event> {
        if self.pane.folders == folders {
            return None;
        }
        self.pane.folders = folders;
        self.first = 0;
        self.cursor = 0;
        self.typed.clear();
        if folders {
            self.set_tree_roots();
            self.reveal_current();
        } else {
            self.refresh_tree();
        }
        self.invalidate();
        Some(Event::ViewChanged)
    }

    /// `Ctrl+Shift+E`: the other view.
    pub fn toggle_view(&mut self) -> Option<Event> {
        self.set_view(!self.pane.folders)
    }

    /// The cache is told what the window uses now (the tree's rows, every
    /// tab's folders), and drops what nothing does: after every change of the
    /// tree, before anything else runs.
    fn hold_tree(&self) {
        FOLDERS.with_borrow_mut(|cache| {
            let mut slots = self.tree.slots();
            for (folder, open) in &self.tabs {
                slots.extend(tree::tab_slots(folder, open, cache));
            }
            cache.hold(self.parent.0 as isize, slots);
            cache.sweep(UNUSED_BUDGET);
        });
    }

    fn set_tree_roots(&mut self) {
        let roots = tree_roots();
        FOLDERS.with_borrow_mut(|cache| self.tree.set_roots(roots, cache));
    }

    /// The tree is open down to the current folder, and its row shown; the
    /// keyboard's mark goes there unless it is in use.
    fn reveal_current(&mut self) {
        FOLDERS.with_borrow_mut(|cache| self.tree.set_current(&self.current, cache));
        self.refresh_tree();
        self.follow = true;
        self.show_current();
    }

    /// Scrolls to the current folder's row, if the tree has it; the
    /// keyboard's mark goes there unless it is in use.
    fn show_current(&mut self) {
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
    fn refresh_tree(&mut self) {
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
        for window in toplevel::windows() {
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
        let (max, hide_dots) = (self.tree_max, self.hide_dots);
        let stop = self.verify_stop.clone();
        let _ = std::thread::Builder::new()
            .name("tree-verify".into())
            .spawn(move || {
                verify_all(window, rest, max, hide_dots, &stop);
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
        let (max, hide_dots) = (self.tree_max, self.hide_dots);
        let _ = std::thread::Builder::new()
            .name("tree".into())
            .spawn(move || {
                read_folder(window, path, max, hide_dots);
            });
    }

    /// Asks the disk, on a worker, whether `path` changed since `written`,
    /// and lists it if so (or if that cannot be told).
    fn check_folder(&self, path: String, written: i64) {
        let window = self.parent.0 as isize;
        let (max, hide_dots) = (self.tree_max, self.hide_dots);
        let _ = std::thread::Builder::new()
            .name("tree".into())
            .spawn(move || {
                match tree::after_probe(written, complete::probe(&path)) {
                    Verdict::Same => {}
                    Verdict::Stamp(written) => {
                        tell(window, TreeListed::Stamp { path, written });
                    }
                    // The listing says what became of it.
                    Verdict::List | Verdict::Gone | Verdict::Unknown => {
                        read_folder(window, path, max, hide_dots);
                    }
                }
            });
    }

    /// The expander of row `index` was used: the folder opens (and is
    /// listed) or folds; a ghost opens its folder.
    fn toggle_node(&mut self, index: usize) -> Option<Event> {
        let changed = FOLDERS.with_borrow_mut(|cache| self.tree.toggle(index, cache));
        if !changed {
            return None;
        }
        self.follow = false;
        self.refresh_tree();
        Some(Event::ViewChanged)
    }

    /// Whether a click at client `x` on tree row `index` is on its expander.
    fn on_expander(&self, index: usize, x: i32) -> bool {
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
    fn tree_arrow(&mut self, right: bool) -> Option<Event> {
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

    /// The places changed (read again): the rows may have moved.
    pub fn places_changed(&mut self) {
        if self.pane.folders {
            let first = !self.tree.has_roots();
            self.set_tree_roots();
            if first {
                self.reveal_current();
            } else {
                self.refresh_tree();
            }
        }
        let geometry = self.geometry();
        self.first = geometry.clamp_first(self.first);
        self.cursor = self.cursor.min(geometry.rows.saturating_sub(1));
        self.invalidate();
    }

    /// The rows `from..from + count` (fewer at the end), built from the tree
    /// or the places: only those are copied.
    fn build_rows(&self, from: usize, count: usize) -> Vec<Row> {
        let end = from.saturating_add(count);
        if self.pane.folders {
            let rows = self.tree.rows();
            let end = end.min(rows.len());
            if from >= end {
                return Vec::new();
            }
            return FOLDERS.with_borrow(|cache| {
                (from..end)
                    .map(|index| {
                        let row = &rows[index];
                        Row::Node(NodeRow {
                            depth: row.depth,
                            name: self.tree.name(index, cache),
                            path: self.tree.path(index, cache),
                            kind: self.tree.kind(index),
                            expander: row.expander,
                            note: row.note,
                        })
                    })
                    .collect()
            });
        }
        SHARED.with_borrow(|shared| {
            let mut rows = Vec::with_capacity(count.min(64));
            let mut index = 0;
            for section in &shared.sections {
                if index >= end {
                    break;
                }
                let collapsed = self.collapsed.contains(&section.title);
                if index >= from {
                    rows.push(Row::Heading {
                        title: section.title,
                        collapsed,
                    });
                }
                index += 1;
                if collapsed {
                    continue;
                }
                let places = section.places.len();
                let lo = from.saturating_sub(index).min(places);
                let hi = end.saturating_sub(index).min(places);
                rows.extend(section.places[lo..hi].iter().cloned().map(Row::Place));
                index += places;
            }
            rows
        })
    }

    /// The rows on screen, built again first if they are not what is shown.
    fn screen(&self) -> std::cell::Ref<'_, Screen> {
        let geometry = self.geometry();
        let count = geometry
            .visible()
            .min(geometry.rows.saturating_sub(self.first));
        let key = Some((self.pane.folders, self.first, count));
        if self.screen.borrow().key != key {
            let rows = self.build_rows(self.first, count);
            *self.screen.borrow_mut() = Screen { rows, key };
        }
        self.screen.borrow()
    }

    /// `f` on row `index`: read from the rows on screen (nothing copied), or
    /// built alone if it is not on screen (the keyboard's mark, rarely).
    fn with_row<R>(&self, index: usize, f: impl FnOnce(&Row) -> R) -> Option<R> {
        {
            let screen = self.screen();
            if let Some((_, first, _)) = screen.key
                && let Some(row) = index.checked_sub(first).and_then(|at| screen.rows.get(at))
            {
                return Some(f(row));
            }
        }
        self.build_rows(index, 1).first().map(f)
    }

    /// The row that shows the folder `path`, if one does (no row is built).
    fn row_of(&self, path: &str) -> Option<usize> {
        if self.pane.folders {
            return FOLDERS.with_borrow(|cache| self.tree.row_of(path, cache));
        }
        SHARED.with_borrow(|shared| {
            let mut index = 0;
            for section in &shared.sections {
                index += 1; // its heading
                if self.collapsed.contains(&section.title) {
                    continue;
                }
                if let Some(at) = section
                    .places
                    .iter()
                    .position(|p| same_folder(&p.path, path))
                {
                    return Some(index + at);
                }
                index += section.places.len();
            }
            None
        })
    }

    /// The first and last rows of the shelf's entries (none in the Folders).
    fn shelf_rows(&self) -> Option<(usize, usize)> {
        if self.pane.folders {
            return None;
        }
        SHARED.with_borrow(|shared| {
            shelf_range(
                shared
                    .sections
                    .iter()
                    .map(|s| (s.title, s.places.len(), self.collapsed.contains(&s.title))),
            )
        })
    }

    fn row_count(&self) -> usize {
        if self.pane.folders {
            return self.tree.rows().len();
        }
        SHARED.with_borrow(|shared| {
            shared
                .sections
                .iter()
                .map(|s| {
                    1 + if self.collapsed.contains(&s.title) {
                        0
                    } else {
                        s.places.len()
                    }
                })
                .sum()
        })
    }

    fn geometry(&self) -> Geometry {
        Geometry {
            width: self.width as f32,
            height: self.height as f32,
            scale: self.scale,
            first: self.first,
            rows: self.row_count(),
        }
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        self.is_visible()
            && x >= self.left
            && x < self.left + self.width
            && y >= self.top
            && y < self.top + self.height
    }

    /// In the header (the views' names)? The edge there still resizes.
    fn in_header(&self, x: i32, y: i32) -> bool {
        self.is_visible()
            && x >= self.left
            && x < self.left + self.width
            && y >= self.top - self.head
            && y < self.top
    }

    /// Which view the header has at (`x`, `y`): `Some(true)` the Folders.
    fn header_view(&self, x: i32, y: i32) -> Option<bool> {
        let edge = (EDGE_W * self.scale) as i32;
        (self.in_header(x, y) && x < self.left + self.width - edge)
            .then_some(x >= self.left + self.width / 2)
    }

    fn hit(&self, x: i32, y: i32) -> Hit {
        if self.in_header(x, y) {
            let edge = (EDGE_W * self.scale) as i32;
            return if x >= self.left + self.width - edge {
                Hit::Edge
            } else {
                Hit::None
            };
        }
        if !self.contains(x, y) {
            return Hit::None;
        }
        self.geometry()
            .hit((x - self.left) as f32, (y - self.top) as f32)
    }

    /// What the sidebar shows changed: repainted, and the rows on screen
    /// built again at the next use.
    fn invalidate(&self) {
        self.screen.borrow_mut().key = None;
        let area = RECT {
            left: self.left,
            top: self.top - self.head,
            right: self.left + self.width,
            bottom: self.top + self.height,
        };
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.parent), Some(&area), false) };
    }

    // --- Painting ---------------------------------------------------------------

    /// Paints it at its place on `hdc`, a row at a time.
    pub fn paint(&mut self, hdc: HDC) {
        if !self.is_visible() || self.width <= 0 {
            return;
        }
        let geometry = self.geometry();
        // Built if they must be, then borrowed by field (the painter is
        // borrowed mutably beside it).
        drop(self.screen());
        let screen = self.screen.borrow();
        let row_h = geometry.row_h();
        let colors = self.colors;
        let s = |v: f32| (v * self.scale).round();
        let edge = Rect::new(self.width as f32 - 1.0, 0.0, 1.0, row_h);
        // The header: the two views' names, the shown one underlined.
        {
            let p = &mut self.painter;
            p.begin(self.width, self.head, colors.body);
            p.clear(colors.body);
            let half = (self.width as f32 - 1.0) / 2.0;
            for (index, (label, on)) in [
                ("Places", !self.pane.folders),
                ("Folders", self.pane.folders),
            ]
            .into_iter()
            .enumerate()
            {
                let area = Rect::new(index as f32 * half, 0.0, half, self.head as f32);
                p.text(
                    area,
                    label,
                    Font::Ui,
                    s(11.5),
                    if on { colors.text } else { colors.dim },
                    Align::Center,
                );
                if on {
                    p.fill(
                        Rect::new(
                            area.x + s(14.0),
                            self.head as f32 - s(4.0),
                            area.w - s(28.0),
                            s(2.0),
                        ),
                        s(1.0),
                        colors.accent,
                    );
                }
            }
            p.fill(
                Rect::new(0.0, self.head as f32 - 1.0, self.width as f32, 1.0),
                0.0,
                colors.border,
            );
            p.fill(
                Rect::new(self.width as f32 - 1.0, 0.0, 1.0, self.head as f32),
                0.0,
                colors.border,
            );
            p.end_at(hdc, self.left, self.top - self.head);
        }
        let mut bottom = self.top;
        for (offset, row) in screen.rows.iter().enumerate() {
            let index = self.first + offset;
            let y = self.top + (index - self.first) as i32 * row_h as i32;
            let inner = Rect::new(s(4.0), s(2.0), self.width as f32 - s(10.0), row_h - s(4.0));
            let hovered = self.hover == Hit::Row(index);
            let marked = self.active && self.focused && index == self.cursor;
            let p = &mut self.painter;
            p.begin(self.width, row_h as i32, colors.body);
            p.clear(colors.body);
            match row {
                Row::Heading { title, collapsed } => {
                    if self.shelf_drop && *title == SHELF {
                        p.fill(inner, s(4.0), colors.accent.with_alpha(90));
                    } else if hovered {
                        p.fill(inner, s(4.0), colors.hover);
                    }
                    let chevron = if *collapsed { "\u{E76C}" } else { "\u{E70D}" };
                    p.text(
                        Rect::new(s(8.0), 0.0, s(16.0), row_h),
                        chevron,
                        Font::Icon,
                        s(8.0),
                        colors.dim,
                        Align::Center,
                    );
                    p.text(
                        Rect::new(s(28.0), 0.0, self.width as f32 - s(36.0), row_h),
                        title,
                        Font::Ui,
                        s(11.0),
                        colors.dim,
                        Align::Left,
                    );
                }
                Row::Node(node) => {
                    let selected = node.note.is_none() && same_folder(&node.path, &self.current);
                    if self.drop_row == Some(index) {
                        p.fill(inner, s(4.0), colors.accent.with_alpha(90));
                    } else if selected {
                        p.fill(inner, s(4.0), colors.selection);
                    } else if hovered && !matches!(node.note, Some(Note::More(_))) {
                        p.fill(inner, s(4.0), colors.hover);
                    }
                    // Indented by depth: the expander, the glyph, the name.
                    let x = s(6.0) + f32::from(node.depth) * s(16.0);
                    let chevron = match node.expander {
                        Expander::Collapsed => "\u{E76C}",
                        Expander::Expanded => "\u{E70D}",
                        Expander::None => "",
                    };
                    if !chevron.is_empty() {
                        p.text(
                            Rect::new(x, 0.0, s(16.0), row_h),
                            chevron,
                            Font::Icon,
                            s(8.0),
                            colors.dim,
                            Align::Center,
                        );
                    }
                    let room = |from: f32| (self.width as f32 - from - s(10.0)).max(0.0);
                    if node.note.is_some() {
                        let from = x + s(18.0);
                        p.text(
                            Rect::new(from, 0.0, room(from), row_h),
                            &node.name,
                            Font::Ui,
                            s(12.0),
                            colors.dim,
                            Align::Left,
                        );
                    } else {
                        let image_size = s(16.0).round() as i32;
                        let drawn = row_icon(
                            &node.path,
                            node.kind,
                            looks::folder_icons().tree,
                            colors.dark,
                            image_size,
                        );
                        drawn.paint(
                            p,
                            Rect::new(x + s(16.0), 0.0, s(20.0), row_h),
                            s(13.0),
                            image_size,
                            drawn.color.unwrap_or(colors.text),
                        );
                        let from = x + s(40.0);
                        p.text(
                            Rect::new(from, 0.0, room(from), row_h),
                            &node.name,
                            Font::Ui,
                            s(12.0),
                            colors.text,
                            Align::Left,
                        );
                    }
                }
                Row::Place(place) => {
                    let selected = same_folder(&place.path, &self.current);
                    if self.drop_row == Some(index) {
                        p.fill(inner, s(4.0), colors.accent.with_alpha(90));
                    } else if selected {
                        p.fill(inner, s(4.0), colors.selection);
                    } else if hovered {
                        p.fill(inner, s(4.0), colors.hover);
                    }
                    let text = if place.greyed {
                        colors.text.with_alpha(110)
                    } else {
                        colors.text
                    };
                    // The folder's own look (D11), else the Windows icon or
                    // its kind's glyph.
                    let image_size = s(16.0).round() as i32;
                    let drawn = row_icon(
                        &place.path,
                        place.kind,
                        looks::folder_icons().places,
                        colors.dark,
                        image_size,
                    );
                    let glyph_color = match drawn.color {
                        Some(tint) if place.greyed => tint.with_alpha(110),
                        Some(tint) => tint,
                        None => text,
                    };
                    drawn.paint(
                        p,
                        Rect::new(s(14.0), 0.0, s(20.0), row_h),
                        s(13.0),
                        image_size,
                        glyph_color,
                    );
                    let name_x = s(42.0);
                    let mut name_w = self.width as f32 - name_x - s(14.0);
                    if !place.detail.is_empty() {
                        let detail_w = p.text_width(&place.detail, Font::Ui, s(11.0));
                        let name_needs = p.text_width(&place.name, Font::Ui, s(12.0));
                        // The detail only if the name still fits beside it.
                        if name_needs + detail_w + s(12.0) <= name_w {
                            p.text(
                                Rect::new(name_x + name_w - detail_w, 0.0, detail_w + 1.0, row_h),
                                &place.detail,
                                Font::Ui,
                                s(11.0),
                                colors.dim,
                                Align::Left,
                            );
                            name_w -= detail_w + s(12.0);
                        }
                    }
                    p.text(
                        Rect::new(name_x, 0.0, name_w, row_h),
                        &place.name,
                        Font::Ui,
                        s(12.0),
                        text,
                        Align::Left,
                    );
                }
            }
            if marked {
                p.fill(
                    Rect::new(s(4.0), s(7.0), s(3.0), row_h - s(14.0)),
                    s(1.5),
                    colors.accent,
                );
            }
            // A shelf entry being dragged: a line where it would land (below
            // the row if it moves down, above it if it moves up).
            if let Some(press) = self.press.filter(|p| p.dragging && p.over == index) {
                let top = if press.over > press.index {
                    row_h - s(2.0)
                } else {
                    0.0
                };
                p.fill(
                    Rect::new(s(8.0), top, self.width as f32 - s(18.0), s(2.0)),
                    s(1.0),
                    colors.accent,
                );
            }
            p.fill(edge, 0.0, colors.border);
            p.end_at(hdc, self.left, y);
            bottom = y + row_h as i32;
        }
        let end = self.top + self.height;
        let right = self.left + self.width;
        // Folders held over the empty room below the rows, with no Shelf
        // heading to light up: a row of hint, so the zone can be found.
        drop(screen);
        let has_heading = !self.pane.folders
            && SHARED.with_borrow(|shared| shared.sections.iter().any(|s| s.title == SHELF));
        if self.shelf_drop && !has_heading && end - bottom >= row_h as i32 {
            let inner = Rect::new(s(4.0), s(2.0), self.width as f32 - s(10.0), row_h - s(4.0));
            let p = &mut self.painter;
            p.begin(self.width, row_h as i32, colors.body);
            p.clear(colors.body);
            p.fill(inner, s(4.0), colors.accent.with_alpha(90));
            p.text(
                Rect::new(s(14.0), 0.0, self.width as f32 - s(28.0), row_h),
                "Drop here to put on the shelf",
                Font::Ui,
                s(12.0),
                colors.dim,
                Align::Left,
            );
            p.fill(edge, 0.0, colors.border);
            p.end_at(hdc, self.left, bottom);
            bottom += row_h as i32;
        }
        // Below the rows: the body, and the edge.
        fill_dc(hdc, self.left, bottom, right - 1, end, colors.body);
        fill_dc(hdc, right - 1, bottom, right, end, colors.border);
    }

    // --- Mouse ------------------------------------------------------------------

    /// The pointer moved to (`x`, `y`) of the client area. True if the
    /// sidebar took it (it is being resized).
    pub fn mouse_move(&mut self, x: i32, y: i32) -> bool {
        if let Some(offset) = self.resizing {
            let dip = width_dip((x - self.left + offset) as f32, self.scale);
            if dip != self.pane.width {
                self.pane.width = dip;
                return true;
            }
            return true;
        }
        if self.press.is_some() {
            self.drag_row(y);
            return false;
        }
        let hit = self.hit(x, y);
        if hit != self.hover {
            let before = std::mem::replace(&mut self.hover, hit);
            self.invalidate_hit(before);
            self.invalidate_hit(hit);
        }
        false
    }

    /// Only the row `hit` is, repainted (nothing for the edge or the empty
    /// room: hover paints rows only): the hover moves from row to row without
    /// repainting them all.
    fn invalidate_hit(&self, hit: Hit) {
        let Hit::Row(index) = hit else { return };
        let geometry = self.geometry();
        let Some(top) = geometry.row_top(index) else {
            return;
        };
        let area = RECT {
            left: self.left,
            top: self.top + top as i32,
            right: self.left + self.width,
            bottom: self.top + (top + geometry.row_h()) as i32,
        };
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.parent), Some(&area), false) };
    }

    /// A shelf entry is held and the pointer is at client `y`: past a few
    /// pixels it is a reorder, going to the row under the pointer (kept
    /// within the shelf's rows).
    fn drag_row(&mut self, y: i32) {
        let Some(mut press) = self.press else { return };
        if !press.dragging && (y - press.y).abs() < (4.0 * self.scale) as i32 {
            return;
        }
        let Some((first, last)) = self.shelf_rows() else {
            return;
        };
        let local = (y - self.top) as f32;
        let over = if local < 0.0 {
            first
        } else {
            match self.geometry().hit(1.0, local) {
                Hit::Row(index) => index.clamp(first, last),
                _ => last,
            }
        };
        if !press.dragging || press.over != over {
            press.dragging = true;
            press.over = over;
            self.press = Some(press);
            self.invalidate();
        }
    }

    /// Whether a shelf entry is being dragged (the window does nothing else
    /// with the pointer then).
    pub fn is_reordering(&self) -> bool {
        self.press.is_some_and(|p| p.dragging)
    }

    pub fn mouse_leave(&mut self) {
        if self.hover != Hit::None {
            let before = std::mem::replace(&mut self.hover, Hit::None);
            self.invalidate_hit(before);
        }
    }

    /// Over the edge that resizes it: the cursor shows so.
    pub fn on_edge(&self, x: i32, y: i32) -> bool {
        self.resizing.is_some() || self.hit(x, y) == Hit::Edge
    }

    pub fn is_resizing(&self) -> bool {
        self.resizing.is_some()
    }

    /// A press at (`x`, `y`). True if it was the sidebar's: the edge starts
    /// a resize; a row gets the keyboard.
    pub fn button_down(&mut self, x: i32, y: i32) -> bool {
        match self.hit(x, y) {
            Hit::Edge => {
                self.resizing = Some(self.left + self.width - x);
                // SAFETY: our own window.
                unsafe { SetCapture(self.parent) };
                true
            }
            Hit::Row(index) => {
                self.cursor = index;
                self.active = true;
                // A shelf entry: a click, or a drag to reorder (the pointer
                // is captured so it can be followed out of the pane).
                let on_shelf = self
                    .with_row(
                        index,
                        |row| matches!(row, Row::Place(place) if place.kind == Kind::Shelf),
                    )
                    .unwrap_or(false);
                if on_shelf {
                    self.press = Some(Press {
                        index,
                        y,
                        dragging: false,
                        over: index,
                    });
                    // SAFETY: our own window.
                    unsafe { SetCapture(self.parent) };
                }
                self.invalidate();
                true
            }
            Hit::None => self.contains(x, y) || self.header_view(x, y).is_some(),
        }
    }

    /// A release at (`x`, `y`): the end of a resize, or a click on a row.
    pub fn button_up(&mut self, x: i32, y: i32) -> Option<Event> {
        if self.resizing.take().is_some() {
            // SAFETY: we hold the capture.
            let _ = unsafe { ReleaseCapture() };
            return Some(Event::Resized);
        }
        if let Some(press) = self.press.take() {
            // SAFETY: we hold the capture.
            let _ = unsafe { ReleaseCapture() };
            if press.dragging {
                self.invalidate();
                let (from, over) = (press.index, press.over);
                return match self.shelf_rows() {
                    Some((first, _)) if from != over => {
                        Some(Event::ReorderShelf(from - first, over - first))
                    }
                    _ => None,
                };
            }
        }
        if let Some(folders) = self.header_view(x, y) {
            return self.set_view(folders);
        }
        match self.hit(x, y) {
            Hit::Row(index) if self.pane.folders && self.on_expander(index, x) => {
                self.toggle_node(index)
            }
            Hit::Row(index) => self.activate(index),
            _ => None,
        }
    }

    /// The capture was lost (Esc, another window): a resize ends there, a
    /// reorder is given up.
    pub fn capture_lost(&mut self) -> Option<Event> {
        if self.press.take().is_some_and(|p| p.dragging) {
            self.invalidate();
        }
        self.resizing.take().map(|_| Event::Resized)
    }

    /// A middle click: a place opens in a background tab.
    pub fn middle_up(&mut self, x: i32, y: i32) -> Option<Event> {
        let Hit::Row(index) = self.hit(x, y) else {
            return None;
        };
        self.row_path(index).map(Event::OpenInTab)
    }

    /// A right click: a place's menu.
    pub fn right_up(&mut self, x: i32, y: i32) -> Option<Event> {
        let Hit::Row(index) = self.hit(x, y) else {
            return self.contains(x, y).then_some(None).flatten();
        };
        let mut at = POINT { x, y };
        // SAFETY: converts for our own window.
        let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(self.parent, &mut at) };
        self.row_path(index).map(|path| Event::Menu(path, at))
    }

    /// The folder row `index` opens, if it is one.
    fn row_path(&self, index: usize) -> Option<String> {
        self.with_row(index, |row| row.path().map(str::to_string))
            .flatten()
    }

    /// The wheel over the sidebar scrolls it (by rows). True if over it.
    pub fn wheel(&mut self, delta: i16, x: i32, y: i32) -> bool {
        if !self.contains(x, y) {
            return false;
        }
        let rows = (i32::from(delta) / 40).clamp(-12, 12);
        let geometry = self.geometry();
        let first = (self.first as i32 - rows).max(0) as usize;
        let first = geometry.clamp_first(first);
        if first != self.first {
            self.first = first;
            self.follow = false;
            self.invalidate();
        }
        true
    }

    /// A row chosen (click, Enter): a heading folds or unfolds, a place opens.
    fn activate(&mut self, index: usize) -> Option<Event> {
        enum Chosen {
            Fold(&'static str, bool),
            Open(String),
            Ghost,
            Nothing,
        }
        let chosen = self.with_row(index, |row| match row {
            Row::Heading { title, collapsed } => Chosen::Fold(title, !collapsed),
            Row::Place(place) => Chosen::Open(place.path.clone()),
            Row::Node(node) => match node.note {
                Some(Note::Unlisted) => Chosen::Ghost,
                Some(Note::More(_)) => Chosen::Nothing,
                None => Chosen::Open(node.path.clone()),
            },
        })?;
        match chosen {
            Chosen::Fold(title, collapse) => {
                self.fold(title, collapse);
                None
            }
            Chosen::Open(path) => Some(Event::Open(path)),
            Chosen::Ghost => self.toggle_node(index),
            Chosen::Nothing => None,
        }
    }

    fn fold(&mut self, title: &'static str, collapse: bool) {
        self.collapsed.retain(|t| *t != title);
        if collapse {
            self.collapsed.push(title);
        }
        self.places_changed();
    }

    // --- Drops (D12) --------------------------------------------------------------

    /// The place under (`x`, `y`) files would drop into, highlighted
    /// (`None` clears the highlight).
    pub fn drop_over(&mut self, x: i32, y: i32) -> DropOn {
        let hit = self.hit(x, y);
        let (row, path) = match hit {
            Hit::Row(index) => match self.row_path(index) {
                Some(path) => (Some(index), Some(path)),
                None => (None, None),
            },
            _ => (None, None),
        };
        let zone = path.is_none() && self.shelf_zone(x, y);
        if row != self.drop_row || zone != self.shelf_drop {
            self.drop_row = row;
            self.shelf_drop = zone;
            self.invalidate();
        }
        match path {
            Some(path) => DropOn::Place(path),
            None if zone => DropOn::Shelf,
            None => DropOn::Nothing,
        }
    }

    /// Whether (`x`, `y`), a client point, is on the shelf's drop zone (D5):
    /// the Shelf heading, or the empty room below the rows if there is room
    /// for a row there (so it can say so). The entries are not in it: files
    /// dropped on one go into its folder (D12).
    pub fn shelf_zone(&self, x: i32, y: i32) -> bool {
        if self.pane.folders || !self.contains(x, y) {
            return false;
        }
        let geometry = self.geometry();
        match geometry.hit((x - self.left) as f32, (y - self.top) as f32) {
            Hit::Row(index) => self
                .with_row(
                    index,
                    |row| matches!(row, Row::Heading { title, .. } if *title == SHELF),
                )
                .unwrap_or(false),
            Hit::None => {
                let shown = geometry
                    .rows
                    .saturating_sub(geometry.first)
                    .min(geometry.visible());
                self.height as f32 - shown as f32 * geometry.row_h() >= geometry.row_h()
            }
            Hit::Edge => false,
        }
    }

    /// Over the sidebar at all (a drop there is not the strip's).
    pub fn is_over(&self, x: i32, y: i32) -> bool {
        self.contains(x, y)
    }

    pub fn drop_done(&mut self) {
        let was = self.drop_row.take().is_some() || self.shelf_drop;
        self.shelf_drop = false;
        if was {
            self.invalidate();
        }
    }

    // --- Keyboard -----------------------------------------------------------------

    pub fn is_active(&self) -> bool {
        self.active && self.is_visible()
    }

    /// The keyboard comes to the sidebar (F6, a click), or leaves it.
    pub fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.active = active && self.is_visible();
            if self.active {
                // The cursor starts on the current folder, if it is listed.
                if let Some(index) = self.row_of(&self.current) {
                    self.cursor = index;
                }
                self.show_cursor();
            }
            self.invalidate();
        }
    }

    /// The window got or lost the focus.
    pub fn set_focused(&mut self, focused: bool) {
        if self.focused != focused {
            self.focused = focused;
            self.invalidate();
        }
    }

    fn show_cursor(&mut self) {
        self.first = self.geometry().first_showing(self.cursor);
        self.first = self.geometry().clamp_first(self.first);
    }

    fn move_cursor(&mut self, to: usize) {
        let rows = self.row_count();
        if rows == 0 {
            return;
        }
        self.cursor = to.min(rows - 1);
        self.follow = false;
        self.show_cursor();
        self.invalidate();
    }

    /// `WM_KEYDOWN` while it has the keyboard.
    pub fn key_down(&mut self, key: u16, shift: bool) -> Option<Event> {
        let page = self.geometry().visible().max(2) - 1;
        let heading = self
            .with_row(self.cursor, |row| match row {
                Row::Heading { title, collapsed } => Some((*title, *collapsed)),
                _ => None,
            })
            .flatten();
        match key {
            k if self.pane.folders && (k == VK_LEFT.0 || k == VK_RIGHT.0) => {
                return self.tree_arrow(k == VK_RIGHT.0);
            }
            k if k == VK_F5.0 => return Some(Event::Refresh),
            k if k == VK_UP.0 => self.move_cursor(self.cursor.saturating_sub(1)),
            k if k == VK_DOWN.0 => self.move_cursor(self.cursor + 1),
            k if k == VK_PRIOR.0 => self.move_cursor(self.cursor.saturating_sub(page)),
            k if k == VK_NEXT.0 => self.move_cursor(self.cursor + page),
            k if k == VK_HOME.0 => self.move_cursor(0),
            k if k == VK_END.0 => self.move_cursor(usize::MAX),
            k if k == VK_LEFT.0 => {
                if let Some((title, false)) = heading {
                    self.fold(title, true);
                }
            }
            k if k == VK_RIGHT.0 => {
                if let Some((title, true)) = heading {
                    self.fold(title, false);
                }
            }
            k if k == VK_RETURN.0 || k == VK_SPACE.0 => return self.activate(self.cursor),
            k if k == VK_ESCAPE.0 && self.press.is_some() => {
                // A reorder in progress is given up (the capture goes with it).
                if self.press.take().is_some_and(|p| p.dragging) {
                    self.invalidate();
                }
                // SAFETY: releases our own capture; harmless if we hold none.
                let _ = unsafe { ReleaseCapture() };
            }
            k if k == VK_ESCAPE.0 => return Some(Event::ToList),
            k if k == VK_APPS.0 || (k == VK_F10.0 && shift) => {
                if let Some(path) = self.row_path(self.cursor) {
                    let geometry = self.geometry();
                    let y = geometry.row_top(self.cursor).unwrap_or(0.0) + geometry.row_h();
                    let mut at = POINT {
                        x: self.left + (self.width / 3),
                        y: self.top + y as i32,
                    };
                    // SAFETY: converts for our own window.
                    let _ = unsafe {
                        windows::Win32::Graphics::Gdi::ClientToScreen(self.parent, &mut at)
                    };
                    return Some(Event::Menu(path, at));
                }
            }
            _ => {}
        }
        None
    }

    /// `WM_CHAR` while it has the keyboard: type-ahead on the names.
    pub fn char(&mut self, c: char) {
        if c.is_control() || c == ' ' && self.typed.is_empty() {
            return;
        }
        let fresh = self.typed_at.is_none_or(|at| at.elapsed() > TYPE_AHEAD);
        if fresh {
            self.typed.clear();
        }
        self.typed.push(c);
        self.typed_at = Some(Instant::now());
        // A new prefix looks from the next row; a longer one stays put if it
        // still matches.
        let from = if self.typed.chars().count() == 1 {
            self.cursor + 1
        } else {
            self.cursor
        };
        // The names of every row: the tree's are made for the key typed, the
        // places' are borrowed where they live.
        let found = if self.pane.folders {
            let names: Vec<String> = FOLDERS.with_borrow(|cache| {
                self.tree
                    .rows()
                    .iter()
                    .enumerate()
                    .map(|(index, row)| match row.note {
                        // A big folder's "N more folders" is not a name to type.
                        Some(Note::More(_)) => String::new(),
                        _ => self.tree.name(index, cache),
                    })
                    .collect()
            });
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            places::find_prefix(&names, from, &self.typed)
        } else {
            SHARED.with_borrow(|shared| {
                let mut names: Vec<&str> = Vec::new();
                for section in &shared.sections {
                    names.push(section.title);
                    if !self.collapsed.contains(&section.title) {
                        names.extend(section.places.iter().map(|p| p.name.as_str()));
                    }
                }
                places::find_prefix(&names, from, &self.typed)
            })
        };
        if let Some(index) = found {
            self.move_cursor(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shelf_rows_are_found_among_the_others() {
        // Favourites: a heading and one place, then the Shelf's heading.
        let with = |shelf: usize, folded: bool| {
            shelf_range([("Favourites", 1, false), (SHELF, shelf, folded)])
        };
        assert_eq!(with(3, false), Some((3, 5)));
        assert_eq!(with(0, false), None, "a heading with no entry");
        assert_eq!(with(1, false), Some((3, 3)), "a single entry");
        assert_eq!(with(3, true), None, "folded");
        assert_eq!(
            shelf_range([("Favourites", 2, true), (SHELF, 2, false)]),
            Some((2, 3)),
            "a folded section above takes only its heading"
        );
    }
}
