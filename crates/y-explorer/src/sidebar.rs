//! The sidebar (y-plore's phase 4, slice 5, D2): the places
//! (`crate::sidebar::places`) or the folder tree in a pane left of the list, painted
//! on the application's window (no child window). That window holds the
//! keyboard focus while the sidebar is active, and the sidebar draws its own
//! mark.
//!
//! What it asks of the application (its windows, shelf, folders' looks) is
//! [`Answers`]; with [`Sidebar::set_project`] it is the folder tree of one
//! folder, without the Places.
//!
//! Memory: what the sidebar lists is read once per process (a worker,
//! [`refresh`]) and shared by every window ([`SHARED`]); each window keeps
//! only its own small state (width, scroll, cursor, collapsed sections) and
//! a back buffer one row high, reused for every row (see `layout.rs`).
//!
//! Files: `shared.rs` (what every window lists), `folders.rs` (the folder
//! tree), `rows.rs` (the rows on screen), `paint.rs`, `input.rs` (mouse,
//! drops, keyboard), `layout.rs` (the geometry), `answers.rs`, `pane.rs`.

mod answers;
pub mod arrange;
mod folders;
mod input;
mod layout;
mod paint;
mod pane;
pub mod places;
mod rows;
mod shared;
pub mod tree;

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_APPS, VK_DOWN, VK_END, VK_ESCAPE, VK_F5, VK_F10, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use y_core::window::{post_box, take_box};

use crate::look::{ListIcons, Look};
use crate::tab::complete::{self, Folder, Probe, Subfolders};
use arrange::{Arrangement, Entry, Group};
use places::{
    Found, Kind, Listed, Place, Section,
    drives::{Drive, DriveKind},
    winicons,
};
use tree::cache::UNUSED_BUDGET;
use tree::{Ask, Expander, FolderCache, Note, Reveal, Root, TabTree, ToVerify, Tree, Verdict};

use crate::controls::paint::{Align, Font, Gdi, Rect, fill_dc};
use crate::look::looks;
use layout::{EDGE_W, Geometry, Hit, ROW_H, width_dip, width_px};
pub use layout::{MAX_W, MIN_W};
use y_core::frame::Palette;

pub use crate::win_msgs::{WM_PLACES, WM_TREE_LISTED};

pub use answers::{Answers, answers};
pub use layout::Dock;
pub use pane::Pane;

pub use folders::{FILES_KEPT, TreeListed, tree_cache_text, trim_tree_cache};
use folders::{FOLDERS, Verify};
use input::{BarPress, Press};
use rows::{Row, SHELF, Screen};
use shared::{SHARED, row_icon};
pub use shared::{
    arrangement, drive_info, drive_places, folder_icon, place_icon, received, refresh,
    refresh_if_stale, set_arrangement, set_favourites, shelf_changed, shelf_reordered, shown_entry,
    shown_groups, with_places,
};

/// What the sidebar asks the window to do.
#[derive(Debug)]
pub enum Event {
    /// Open the folder in the current tab.
    Open(String),
    /// Open the file (the tree shows files): Enter, or a double click.
    OpenFile(String),
    /// A click on a file.
    PreviewFile(String),
    /// Open it in a background tab (middle click).
    OpenInTab(String),
    /// Its menu, at this point of the screen.
    Menu(String, POINT),
    /// A heading's menu: its group, at this point of the screen.
    HeadingMenu(Group, POINT),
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
    /// The side of the window it is on.
    dock: Dock,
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
    /// The scroll bar is pressed (see [`BarPress`]).
    bar: Option<BarPress>,
    /// The last click on a tree row, to recognise a double click.
    last_click: Option<(usize, i32, i32, std::time::Instant)>,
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
    /// The one root of the tree, for a project: no Places, no header.
    project: Option<Root>,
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
            dock: Dock::Left,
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
            bar: None,
            last_click: None,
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
            project: None,
        }
    }

    /// From here on it is the folder tree of `root`, named `name`: no Places
    /// and no header. What is open and which folder is current are said by
    /// [`Sidebar::set_tab`], with another id than before.
    pub fn set_project(&mut self, root: &str, name: &str) {
        self.project = Some(Root {
            name: name.to_string(),
            path: root.to_string(),
            kind: Kind::Folder,
            timeless: false,
        });
        self.pane.folders = true;
        self.first = 0;
        self.cursor = 0;
        self.typed.clear();
        self.current.clear();
        self.tab = 0;
        self.set_tree_roots();
    }

    /// Its part of what the window keeps of its panes.
    pub fn pane(&self) -> Pane {
        self.pane
    }

    /// Takes the width `px` pixels make at `scale`, within the sidebar's
    /// limits: for a host that resizes it by an edge of its own. Whether it
    /// changed.
    pub fn set_width_px(&mut self, px: f32, scale: f32) -> bool {
        let dip = layout::width_dip(px, scale);
        std::mem::replace(&mut self.pane.width, dip) != dip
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

    /// Puts it on a side of the window, its left at `left` (pixels). Without
    /// this it is at the left, from 0. [`Sidebar::place`] follows.
    pub fn dock(&mut self, dock: Dock, left: i32) {
        self.dock = dock;
        self.left = left;
    }

    /// Places it: beside the list, from `top`, `height` high.
    pub fn place(&mut self, top: i32, height: i32, client_width: i32, scale: f32) {
        self.scale = scale;
        self.client_width = client_width;
        // The header (the views' names) takes the first row's height; what
        // `top` and `height` say from here on is the rows' room.
        self.head = match self.project {
            Some(_) => 0,
            None => (ROW_H * scale).round() as i32,
        };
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
        if self.pane.folders == folders || self.project.is_some() {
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

    fn geometry(&self) -> Geometry {
        Geometry {
            width: self.width as f32,
            height: self.height as f32,
            scale: self.scale,
            first: self.first,
            rows: self.row_count(),
            dock: self.dock,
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
        (self.in_header(x, y) && !self.on_header_edge(x)).then_some(x >= self.left + self.width / 2)
    }

    /// Whether `x`, on the header, is on the edge that resizes.
    fn on_header_edge(&self, x: i32) -> bool {
        let edge = (EDGE_W * self.scale) as i32;
        match self.dock {
            Dock::Left => x >= self.left + self.width - edge,
            Dock::Right => x < self.left + edge,
        }
    }

    fn hit(&self, x: i32, y: i32) -> Hit {
        if self.in_header(x, y) {
            return if self.on_header_edge(x) {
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
}
