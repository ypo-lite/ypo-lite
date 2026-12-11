//! The search window: a focusable overlay that the search hotkey opens
//! (`docs/design/search.md`, phase 4; the design is `docs/design/search.md` §2).
//!
//! # Shape
//!
//! Same as `y-snap`'s action overlay: the window's own handler
//! ([`Forwarder`]) holds no state worth the name and **posts private
//! messages to the owner window** (the tray's hidden window), which owns the
//! [`SearchWindow`] and does the work. The overlay is created per opening and
//! dropped on close, like the native popup, so nothing stays committed
//! between uses. The behaviour itself — what a key does to the text, the
//! results and the selection — is `y_pop::search::state`, and the text of a
//! row is `y_pop::search::display`: pure and tested. This file reads the
//! keyboard, the mouse and the clipboard, and paints.
//!
//! Every message the handler posts carries the opening's **generation** in
//! `wParam`. Closing a focused window sends it a `WM_KILLFOCUS` synchronously,
//! which posts a close request that only arrives after the call returns; by
//! then a quick hotkey may have opened a new window, and the stale request
//! would close that one. The generation tells them apart.
//!
//! # Keyboard focus
//!
//! A hotkey grants the process the right to take the foreground, so
//! [`Overlay::activate`] normally works. When it does not (a hotkey claimed
//! through the low-level hook fallback gives no such right), the window asks
//! for a click: it captures the mouse, a click on it takes the focus, and a
//! click outside closes it, which is what `WM_KILLFOCUS` would have meant had
//! it ever had the focus.
//!
//! # Files of this module
//!
//! This file holds the window ([`SearchWindow`], what it keeps between
//! openings; `Open`, one opening: layout, scrolling, messages). `paint` draws
//! it (`paint/rows.rs` draws the rows), `forwarder` is the window procedure
//! of the overlay and what it posts back.
//!
//! # Size
//!
//! The list grows and shrinks with the results, but a layered window's
//! surface is fixed when it is created. So the overlay is created at the
//! tallest the window can be (`layout::max_height`) and shown at the height
//! in use ([`Overlay::refresh_size`]); the part of the surface below is never
//! shown.
//!
//! # Icons
//!
//! Loaded synchronously, for the rows on screen only, and kept as pixels for
//! the life of the window. Async loading is the native popup's roadmap step 7;
//! it is not needed until a slow icon is seen.
//!
//! # Files
//!
//! The files of `/` are listed by a thread ([`y_pop::search::files`]), started
//! by the first `/` of an opening. It only ever posts [`WM_SEARCH_FILES`], with
//! the generation like the rest, and what it found is taken here. A browsed
//! folder a column of the tray menus goes into gets a thread of its own the same
//! way, posting [`WM_SEARCH_LISTED`].
//!
//! # Columns
//!
//! The Miller columns ([`y_pop::search::columns`]) are drawn in place of the rows,
//! at a fixed height. The focused column *is* `State`'s rows, so the keys and the
//! action menu need nothing here. Simplification: the wheel scrolls the focused
//! column wherever the pointer is.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_APPS, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F10, VK_HOME, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};

use y_core::{
    Result, clipboard,
    hotkey::{Fallback, Hotkey, HotkeyManager},
    icon::IconCache,
    ids::WM_APP_FIRST,
    monitor::Monitor,
    overlay::{Overlay, OverlaySpec},
    window::{self},
};

use y_pop::model::{
    ActionId, ActionsConfig, App, ConfigTree, NodeId, ResultsLayout, SearchMonitor, Section,
};
use y_pop::search::columns::PaneView;
use y_pop::search::commands::{Command, PREFIXES};
use y_pop::search::display::{self};
use y_pop::search::files::Files;
use y_pop::search::history::{self, AppNames, Item};
use y_pop::search::hotkey::KeyCombo;
use y_pop::search::index::{Index, Target};
use y_pop::search::keycheck::{self, Availability};
use y_pop::search::layout::{self, Hit, Layout, PaneSpec, Spec};
use y_pop::search::look::{self, Fonts, Palette};
use y_pop::search::sections::{self};
use y_pop::search::state::{Event, Key, Mods, Outcome, State};
use y_pop::{ipc, skins};

mod forwarder;
mod paint;

use forwarder::{Forwarder, Poster};
use paint::chip_label;

/// Posted to the owner when the window should close (focus lost, a click
/// outside). `wParam` is the generation.
pub const WM_SEARCH_CLOSE: u32 = WM_APP_FIRST + 0x10;

/// Posted to the owner when the window got the keyboard focus after having
/// asked for a click. `wParam` is the generation.
pub const WM_SEARCH_FOCUSED: u32 = WM_APP_FIRST + 0x11;

/// A typed character. `lParam` is one UTF-16 unit (a character outside the
/// Basic Multilingual Plane arrives as two of these).
pub const WM_SEARCH_CHAR: u32 = WM_APP_FIRST + 0x12;

/// A key went down. `lParam` is the virtual-key code, with the modifiers in
/// the bits above it ([`MOD_CTRL`], [`MOD_SHIFT`], [`MOD_ALT`], shifted left
/// 16).
pub const WM_SEARCH_KEY: u32 = WM_APP_FIRST + 0x13;

/// The pointer moved. `lParam` is the window's client position, as the
/// original mouse message had it.
pub const WM_SEARCH_MOVE: u32 = WM_APP_FIRST + 0x14;

/// A click (the button went up). Same `lParam`.
pub const WM_SEARCH_CLICK: u32 = WM_APP_FIRST + 0x15;

/// The wheel turned. `lParam` is the signed delta, 120 per notch, positive
/// away from the user (up).
pub const WM_SEARCH_WHEEL: u32 = WM_APP_FIRST + 0x16;

/// A right click. `lParam` is the window's client position, as for a click.
pub const WM_SEARCH_CONTEXT: u32 = WM_APP_FIRST + 0x17;

/// The thread listing the files of `/` has found more
/// ([`y_pop::search::files`]).
pub const WM_SEARCH_FILES: u32 = WM_APP_FIRST + 0x18;

/// The folder a column went into has been listed
/// ([`y_pop::search::files::Files::list_column`]).
pub const WM_SEARCH_LISTED: u32 = WM_APP_FIRST + 0x19;

const MOD_CTRL: isize = 1;
const MOD_SHIFT: isize = 2;
const MOD_ALT: isize = 4;

const CLASS: &str = "YpoLite.YPop.Search";
/// Keys of a section row's icon in the pixel cache, which is otherwise keyed by
/// index entry: far above any entry number.
const SECTIONS_ICON: u32 = u32::MAX;
const SECTION_ICON_BASE: u32 = 1 << 31;
/// "Folder": the icon of a section row, when the system gives no icon.
const GLYPH_FOLDER: &str = "\u{E8B7}";
/// "ChevronRight" (›): the row opens something.
const GLYPH_ENTER: &str = "\u{E76C}";
/// "ChevronDown" (⌄): unfolds a collapsed box.
const GLYPH_CHEVRON: &str = "\u{E70D}";
/// "History": the row that opens everything Windows remembers.
const GLYPH_HISTORY: &str = "\u{E81C}";
/// The id of the hotkey registered for a moment to see whether a key is free.
const PROBE_ID: u32 = 0x7F01;
const ICON_SIZE: i32 = 32;
/// The window's top edge, as a share of the work area's height: the upper
/// third, a little above where the eye rests.
const TOP_SHARE: f32 = 0.18;
/// The list may take this share of the work area's height, input row included.
const MAX_HEIGHT_SHARE: f32 = 0.6;
const SCROLLBAR_WIDTH: i32 = 3;
/// How many rows one notch of the wheel scrolls.
const WHEEL_ROWS: i32 = 3;

const PLACEHOLDER: &str = "Search apps, menus, hotkeys…";
const PLACEHOLDER_UNFOCUSED: &str = "Click here, then type to search";

/// What the user picked in the window.
pub enum Pick {
    Node(NodeId),
    /// An item of Windows's history that no node stands for.
    History(Item),
    /// A file found by `/`, as the tray menu would run it.
    File(App),
}

/// The monitor to open on, as it stands now.
fn monitor_for(choice: SearchMonitor) -> Monitor {
    let at_cursor = || Monitor::from_cursor().unwrap_or_else(|_| Monitor::primary());
    match choice {
        SearchMonitor::Cursor => at_cursor(),
        SearchMonitor::Focus => Monitor::from_foreground().unwrap_or_else(at_cursor),
        SearchMonitor::Primary => Monitor::primary(),
    }
}

/// The size of the window on `monitor`.
fn spec_for(monitor: &Monitor) -> Spec {
    let area = monitor.work_area;
    let (area_width, area_height) = (area.right - area.left, area.bottom - area.top);
    Spec {
        width: layout::width_for(area_width, monitor.scale()),
        scale: monitor.scale(),
        max_list_height: (area_height as f32 * MAX_HEIGHT_SHARE) as i32,
        // Always, here: the surface is made for the tallest the window gets,
        // and `relayout` drops the footer while the list is folded.
        footer: true,
        band: false,
    }
}

/// What the owner keeps: nothing while closed, the open window otherwise.
pub struct SearchWindow {
    owner: HWND,
    open: Option<Open>,
    /// The Start menu's apps, kept between openings: reading them is slow.
    apps: AppNames,
    /// Bumped by every opening; see the module doc.
    generation: usize,
    /// What the user picked, closed over and waiting for the owner to act on
    /// it ([`SearchWindow::take_activation`]).
    activation: Option<(Pick, ActionId)>,
    /// The y-pop command the user ran with `>`, waiting for the owner
    /// ([`SearchWindow::take_command`]).
    command: Option<Command>,
}

struct Open {
    /// How the threads that list folders tell the owner, as this opening.
    poster: Poster,
    overlay: Overlay,
    layout: Layout,
    spec: Spec,
    /// The first row of the list that is shown.
    scroll: usize,
    /// The size of the part of the surface in use, shared with the handler.
    visible: Rc<Cell<(i32, i32)>>,
    palette: Palette,
    fonts: Fonts,
    /// The corner radius, border width and caret width in physical pixels.
    radius: i32,
    border: i32,
    caret_width: i32,
    /// False while waiting for a click to take the focus.
    focused: bool,
    /// What can be searched. Built for each opening from the tree as it is
    /// now, and dropped with the window.
    index: Index,
    state: State,
    /// What Windows remembers, as of this opening; [`Target::History`] and
    /// the Recent rows point into it. Empty with `history="false"`.
    items: Vec<Item>,
    /// The second lines of those items, as far as they were shown: one means
    /// reading a shortcut.
    details: HashMap<u32, String>,
    /// The files of `/`, listed the first time it is typed.
    files: Files,
    /// Whether Windows keeps recent files at all.
    tracks_files: bool,
    /// Whether y-pop starts with Windows, for the line in `>`; read once.
    startup: bool,
    /// The search hotkey as written, for the line in `#`.
    search_hotkey: Option<String>,
    /// What the system said of the combination `#` is checking.
    check: Option<(String, Availability)>,
    /// The row button under the pointer, if any: a [`Hit::Button`] or [`Hit::More`].
    hover: Option<Hit>,
    icons: IconCache,
    icon_size: i32,
    /// Icons already loaded, as pixels, by index entry.
    pixels: HashMap<u32, Option<Vec<u32>>>,
    /// The details pane's icon: a cache has one size, and that one is bigger
    /// than the rows'.
    big_icons: IconCache,
    /// Icons at another size than the rows': a column's, the details pane's.
    sized_pixels: HashMap<(u32, i32), Option<Vec<u32>>>,
    /// The panes the columns show, as of the last layout; empty out of them.
    panes: Vec<PaneView>,
    /// Which column has the keys, as of the last layout. Another one starts
    /// from its own scroll position, not this one's.
    column_depth: Option<usize>,
    /// The first half of a character outside the Basic Multilingual Plane,
    /// waiting for its second.
    high_surrogate: Option<u16>,
}

impl SearchWindow {
    /// `history`: the file wants the history, so its list of apps is read now,
    /// for the first opening not to wait for it.
    pub fn new(owner: HWND, history: bool) -> Self {
        let mut apps = AppNames::default();
        if history {
            apps.refresh();
        }
        Self {
            owner,
            open: None,
            apps,
            generation: 0,
            activation: None,
            command: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The node the user chose, and what to do with it, once, after the
    /// window has closed. The owner opens it like any other pick from a menu
    /// (an app is launched, `<quit/>` quits, `<settings/>` opens the
    /// settings), or runs it elevated, or shows it in Explorer. Closing first
    /// matters for launching: the window gives the foreground back to what
    /// had it, which the new program can then take.
    pub fn take_activation(&mut self) -> Option<(Pick, ActionId)> {
        self.activation.take()
    }

    /// The command chosen with `>`, once, after the window has closed.
    pub fn take_command(&mut self) -> Option<Command> {
        self.command.take()
    }

    /// The hotkey: opens the window, or closes it if it is already open.
    pub fn toggle(&mut self, tree: &ConfigTree) -> Result<()> {
        if self.is_open() {
            self.close();
            Ok(())
        } else {
            self.open(tree)
        }
    }

    /// Opens the window on the monitor `monitor="…"` asks for, themed like
    /// the tray menus. A no-op while already open.
    pub fn open(&mut self, tree: &ConfigTree) -> Result<()> {
        if self.is_open() {
            return Ok(());
        }
        self.generation += 1;

        let search = tree.search.as_ref();
        let monitor = monitor_for(search.map_or_else(Default::default, |search| search.monitor));
        let spec = spec_for(&monitor);
        let layout = Layout::new(&spec, &[], 0);
        let visible = Rc::new(Cell::new(layout.size));

        let handler = Forwarder {
            poster: Poster::new(self.owner, self.generation),
            size: Rc::clone(&visible),
            swallow_release: false,
        };
        let overlay_spec = OverlaySpec::new(CLASS, (spec.width, layout::max_height(&spec)))
            .interactive()
            .focusable()
            .with_owner(self.owner);
        let overlay = Overlay::with_handler(&overlay_spec, Box::new(handler))?;

        let design = skins::resolve_search_design(tree);
        let scaled = |logical: i32| monitor.scaled(logical);
        let icon_size = scaled(ICON_SIZE);
        let mut index = Index::from_tree(tree);
        let (state, items) = self.start_state(tree, &mut index);
        let files = Files::of(tree, &index);

        let (radius, border) = look::frame_of(design.as_ref());
        let mut open = Open {
            poster: Poster::new(self.owner, self.generation),
            palette: Palette::of(design.as_ref()),
            radius: scaled(radius),
            border: scaled(border),
            caret_width: scaled(1).max(2),
            fonts: Fonts::new(monitor.scale())?,
            overlay,
            layout,
            spec,
            scroll: 0,
            visible,
            focused: true,
            index,
            state,
            items,
            details: HashMap::new(),
            files,
            tracks_files: y_core::recent::tracks_files(),
            startup: y_core::startup::is_enabled(ipc::STARTUP_NAME),
            search_hotkey: tree
                .search_hotkey()
                .map(|(_, binding)| binding.hotkey.to_string()),
            check: None,
            hover: None,
            icons: IconCache::with_size(icon_size),
            icon_size,
            pixels: HashMap::new(),
            big_icons: IconCache::with_size(scaled(layout::DETAILS_ICON)),
            sized_pixels: HashMap::new(),
            panes: Vec::new(),
            column_depth: None,
            high_surrogate: None,
        };

        open.present(tree, &monitor)?;

        self.open = Some(open);
        Ok(())
    }

    /// The state of a new opening, and what Windows remembers (it orders the
    /// results and fills Recent): `index` gains the rankings of the history.
    fn start_state(&mut self, tree: &ConfigTree, index: &mut Index) -> (State, Vec<Item>) {
        let search = tree.search.as_ref();
        let sections = sections::rows(tree, index);
        let history_on = search.is_some_and(|search| search.history);
        let recent_count = search.filter(|_| history_on).and_then(|search| {
            search.sections.iter().find_map(|section| match section {
                Section::Recent { count } => Some(*count as usize),
                _ => None,
            })
        });
        let listing = if history_on {
            let listed = recent_count.is_some();
            let files = if listed {
                y_core::recent::files()
            } else {
                Vec::new()
            };
            history::listing(
                tree,
                index,
                y_core::recent::launches(),
                files,
                self.apps.current(),
                listed,
                history::now(),
            )
        } else {
            history::Listing::default()
        };
        let mut state = State::new(
            search.map_or(ResultsLayout::Sections, |search| search.results),
            search.map_or_else(ActionsConfig::default, |search| search.actions.clone()),
        )
        .with_row_actions(search.is_none_or(|search| search.row_actions))
        .with_collapsed(search.is_some_and(|search| search.collapsed))
        .with_menus_browse(search.map_or_else(Default::default, |search| search.menus_browse()))
        .with_recent_shown(recent_count.unwrap_or(0));
        state.start(index, listing.recent, sections, listing.bonuses);
        (state, listing.items)
    }

    /// Closes the window without acting. Safe when already closed.
    pub fn close(&mut self) {
        // Dropping the overlay destroys its window and frees its pixels.
        self.open = None;
    }

    /// The owner's message hook: `true` if `msg` was one of ours. `tree` is
    /// the tree the window was opened on (a reload closes it first).
    pub fn on_message(
        &mut self,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        tree: &ConfigTree,
    ) -> bool {
        if !(WM_SEARCH_CLOSE..=WM_SEARCH_LISTED).contains(&msg) {
            return false;
        }
        // A message from a window that is already gone.
        if wparam.0 != self.generation {
            return true;
        }

        match msg {
            WM_SEARCH_CLOSE => self.close(),
            WM_SEARCH_FOCUSED => self.on_focused(tree),
            WM_SEARCH_CHAR => self.on_char(tree, lparam),
            WM_SEARCH_KEY => self.on_key(tree, lparam),
            WM_SEARCH_MOVE => self.on_move(tree, lparam),
            WM_SEARCH_CLICK => self.on_click(tree, lparam),
            WM_SEARCH_CONTEXT => self.on_context(tree, lparam),
            WM_SEARCH_WHEEL => self.on_wheel(tree, lparam),
            WM_SEARCH_FILES if self.open.as_mut().is_some_and(Open::take_files) => {
                self.redraw(tree, true);
            }
            WM_SEARCH_LISTED if self.open.as_mut().is_some_and(Open::take_column) => {
                self.redraw(tree, true);
            }
            _ => {}
        }
        true
    }

    /// The window got the keyboard after having asked for a click.
    fn on_focused(&mut self, tree: &ConfigTree) {
        if let Some(open) = self.open.as_mut()
            && !open.focused
        {
            open.focused = true;
            self.redraw(tree, false);
        }
    }

    /// A typed character, as the UTF-16 unit `lparam` carries.
    fn on_char(&mut self, tree: &ConfigTree, lparam: LPARAM) {
        let event = self
            .open
            .as_mut()
            .and_then(|open| open.character(lparam.0 as u16));
        if let Some(event) = event {
            self.event(tree, event);
        }
    }

    /// A key and the modifiers held, as [`Forwarder`] packs them in `lparam`.
    fn on_key(&mut self, tree: &ConfigTree, lparam: LPARAM) {
        let bits = lparam.0 >> 16;
        let mods = Mods {
            ctrl: bits & MOD_CTRL != 0,
            shift: bits & MOD_SHIFT != 0,
            alt: bits & MOD_ALT != 0,
        };
        let code = lparam.0 as u16;
        // Shift+F10 is the keyboard's "context menu", like the Menu key.
        let key = if code == VK_F10.0 && mods.shift {
            Some(Key::ContextMenu)
        } else {
            key_of(code)
        };
        if let Some(key) = key {
            self.event(tree, Event::Key(key, mods));
        }
    }

    /// The pointer moved to the client position `lparam`.
    fn on_move(&mut self, tree: &ConfigTree, lparam: LPARAM) {
        if let Some(open) = self.open.as_mut() {
            let hit = open.hit(lparam);
            let changed = if open.state.menu().is_some() {
                // With the menu open, the pointer lights its lines
                // and leaves the list and the buttons alone.
                matches!(hit, Some(Hit::Menu(item)) if open.state.menu_select(item))
            } else {
                let button = hit.filter(|hit| {
                    matches!(
                        hit,
                        Hit::Button(_)
                            | Hit::More
                            | Hit::Prefix(_)
                            | Hit::Letter(_)
                            | Hit::Details(_)
                    )
                });
                let lit = std::mem::replace(&mut open.hover, button) != button;
                matches!(hit, Some(Hit::Row(row)) if open.state.select_row(row)) || lit
            };
            if changed {
                // Hover must not scroll the list under the pointer.
                self.redraw(tree, false);
            }
        }
    }

    /// A click at the client position `lparam`.
    fn on_click(&mut self, tree: &ConfigTree, lparam: LPARAM) {
        let outcome = self.open.as_mut().and_then(|open| {
            let hit = open.hit(lparam);
            if open.state.menu().is_some() {
                return match hit {
                    Some(Hit::Menu(item)) => Some(open.state.menu_click(&open.index, item)),
                    // Between its lines: nothing; anywhere else, away
                    // with it, and the click is spent doing that.
                    Some(Hit::MenuPanel) => None,
                    _ => {
                        open.state.close_menu();
                        Some(Outcome::Redraw)
                    }
                };
            }
            match hit {
                Some(Hit::Row(row)) => Some(open.state.click_row(&open.index, row)),
                Some(Hit::Pane(pane, row)) => Some(open.state.column_click(&open.index, pane, row)),
                Some(Hit::Details(n)) => Some(open.state.details_click(&open.index, n)),
                Some(Hit::Letter(n)) => open.state.letter_click(n).map(|header| {
                    let kinds = open.state.row_kinds();
                    open.scroll = layout::scroll_to_top(&open.spec, &kinds, header);
                    Outcome::Redraw
                }),
                Some(Hit::Button(n)) => Some(open.state.button_click(&open.index, n)),
                Some(Hit::Chevron) => Some(open.state.unfold(&open.index)),
                Some(Hit::Prefix(n)) => Some(open.state.prefix_click(&open.index, n)),
                Some(Hit::More) => Some(open.state.open_menu(&open.index)),
                _ => None,
            }
        });
        if let Some(outcome) = outcome {
            self.act(tree, outcome, false);
        }
    }

    /// A right click at the client position `lparam`.
    fn on_context(&mut self, tree: &ConfigTree, lparam: LPARAM) {
        let outcome = self.open.as_mut().map(|open| match open.hit(lparam) {
            Some(Hit::Row(row)) => open.state.open_menu_at(&open.index, row),
            Some(Hit::Pane(pane, row)) => {
                open.state.column_select(&open.index, pane, row);
                open.state.open_menu(&open.index)
            }
            // A right click on anything else puts an open menu away.
            _ if open.state.close_menu() => Outcome::Redraw,
            _ => Outcome::Nothing,
        });
        if let Some(outcome) = outcome {
            self.act(tree, outcome, true);
        }
    }

    /// The wheel turned: `lparam` is its delta.
    fn on_wheel(&mut self, tree: &ConfigTree, lparam: LPARAM) {
        if let Some(open) = self.open.as_mut() {
            // The menu hangs from a row; scrolling would leave it
            // hanging from nothing.
            let closed = open.state.close_menu();
            let notches = lparam.0 as i32 / 120;
            let last = open.state.rows().len().saturating_sub(1) as i32;
            let scroll = (open.scroll as i32 - notches * WHEEL_ROWS).clamp(0, last);
            let scrolled = scroll as usize != open.scroll;
            open.scroll = scroll as usize;
            if closed || scrolled {
                self.redraw(tree, false);
            }
        }
    }

    fn event(&mut self, tree: &ConfigTree, event: Event) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let before = open.state.input().text().to_owned();
        open.hover = None;
        let outcome = open.state.handle(&open.index, event);
        if open.state.input().text() != before {
            // A new search starts at the top.
            open.scroll = 0;
        }
        self.act(tree, outcome, true);
    }

    /// Does what `outcome` asks. `follow`: keep the selected row in view.
    fn act(&mut self, tree: &ConfigTree, outcome: Outcome, follow: bool) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Redraw => self.redraw(tree, follow),
            Outcome::Close => self.close(),
            Outcome::Activate(hit, ActionId::Forget) => {
                if let Some(open) = self.open.as_mut()
                    && let Some(row) = open.state.recent_row(hit)
                {
                    // What Windows forgets, y-pop no longer lists: the two
                    // cannot disagree, as there is no second list.
                    if open.items[row.item as usize].forget() {
                        open.state.remove_recent(&open.index, hit.entry);
                    } else {
                        y_core::log::line("search: Windows did not forget that item");
                    }
                }
                self.redraw(tree, true);
            }
            Outcome::Activate(hit, action) => {
                if let Some(open) = self.open.as_mut() {
                    let entry = &open.index.entries()[hit.entry as usize];
                    let item = match entry.target {
                        Target::History(number) => Some(&open.items[number as usize]),
                        Target::Node(_) | Target::File(_) => None,
                    };
                    match action {
                        // Done here: the clipboard needs only a window of
                        // ours, and the tree says what the path is.
                        ActionId::CopyPath => {
                            let path = match (entry.target, item) {
                                (Target::File(number), _) => {
                                    Some(open.files.get(number).path.clone())
                                }
                                (_, Some(item)) => item.file().or_else(|| Some(item.address())),
                                (_, None) => display::target(tree, entry),
                            };
                            if let Some(path) = path {
                                clipboard::set_text(self.owner, &path);
                            }
                        }
                        _ => {
                            let pick = match (entry.target, item) {
                                (Target::Node(node), _) => Some(Pick::Node(node)),
                                (Target::File(number), _) => {
                                    Some(Pick::File(open.files.app(number)))
                                }
                                (_, Some(item)) => Some(Pick::History(item.clone())),
                                (_, None) => None,
                            };
                            self.activation = pick.map(|pick| (pick, action));
                        }
                    }
                }
                self.close();
            }
            Outcome::Copy(text) => {
                clipboard::set_text(self.owner, &text);
                self.redraw(tree, follow);
            }
            Outcome::Paste => {
                if let Some(text) = clipboard::text() {
                    self.event(tree, Event::Paste(text));
                }
            }
            Outcome::Command(command) => {
                self.command = Some(command);
                self.close();
            }
            Outcome::CheckKey => {
                let free = self
                    .open
                    .as_ref()
                    .and_then(|open| open.check.as_ref())
                    .is_some_and(|(_, availability)| *availability == Availability::Free);
                // Free: open the settings, to put the key somewhere.
                if free {
                    self.command = Some(Command::OpenSettings);
                    self.close();
                }
            }
            Outcome::ListFolder(entry) => {
                if let Some(open) = self.open.as_mut() {
                    open.list_column(tree, entry);
                }
                self.redraw(tree, follow);
            }
        }
    }

    fn redraw(&mut self, tree: &ConfigTree, follow: bool) {
        if let Some(open) = self.open.as_mut() {
            open.relayout(follow);
            if open.paint(tree).is_ok() {
                // If it fails, the window keeps showing the last picture.
                let _ = open.overlay.refresh_size(open.layout.size);
            }
        }
    }
}

impl Open {
    /// A typed UTF-16 unit as a character, joining a surrogate pair's two
    /// halves. `None` for the first half, and for a stray second one.
    fn character(&mut self, unit: u16) -> Option<Event> {
        let high = self.high_surrogate.take();
        let decoded = match (high, unit) {
            (_, 0xD800..=0xDBFF) => {
                self.high_surrogate = Some(unit);
                return None;
            }
            (Some(high), 0xDC00..=0xDFFF) => char::decode_utf16([high, unit]).next()?.ok()?,
            (None, 0xDC00..=0xDFFF) => return None,
            (_, unit) => char::from_u32(unit as u32)?,
        };
        Some(Event::Char(decoded))
    }

    /// What is at the client position `lparam` of a mouse message.
    fn hit(&self, lparam: LPARAM) -> Option<Hit> {
        let (x, y) = window::lparam_point(lparam);
        self.layout.hit_test(x, y)
    }

    /// The tallest the window gets: the footer shown, the list full.
    fn tallest(&self) -> i32 {
        layout::max_height(&Spec {
            footer: true,
            ..self.spec
        })
    }

    /// The first `/` of this opening: sets the thread listing the folders off.
    /// It posts to the owner, as nothing else may touch the window from there.
    fn start_files(&mut self) {
        let poster = self.poster;
        self.files.start(move || poster.post(WM_SEARCH_FILES, 0));
        self.state.files_changed(&self.index, self.files.progress());
    }

    /// What the thread has found since last time joins the list. `true` if the
    /// list changed.
    fn take_files(&mut self) -> bool {
        let changed = self.files.take(&mut self.index);
        if changed {
            self.state.files_changed(&self.index, self.files.progress());
        }
        changed
    }

    /// A column opened on the browsed folder `entry`: lists it on a thread,
    /// which only ever posts to the owner.
    fn list_column(&mut self, tree: &ConfigTree, entry: u32) {
        let poster = self.poster;
        let started = self.files.list_column(tree, &self.index, entry, move || {
            poster.post(WM_SEARCH_LISTED, 0)
        });
        if !started {
            self.state.column_listed(&self.index, entry, Vec::new());
        }
    }

    /// What the thread of [`Self::list_column`] found joins its column. `true`
    /// if there was anything.
    fn take_column(&mut self) -> bool {
        match self.files.take_column(&mut self.index) {
            Some((folder, items)) => {
                self.state.column_listed(&self.index, folder, items);
                true
            }
            None => false,
        }
    }

    /// The Miller columns, for the state as it is.
    fn columns_layout(&mut self, panes: Vec<PaneView>, depth: usize, follow: bool) -> Layout {
        if follow && let Some(selected) = self.state.selected() {
            self.scroll = layout::scroll_column(&self.spec, self.scroll, selected);
        }
        let specs: Vec<PaneSpec> = panes
            .iter()
            .map(|pane| PaneSpec {
                rows: pane.items.len(),
                selected: pane.selected,
            })
            .collect();
        let layout = Layout::columns(&self.spec, &specs, depth, self.scroll);
        self.scroll = layout.first;
        let details = panes.last().is_some_and(|pane| pane.details.is_some());
        self.panes = panes;
        if !details {
            return layout;
        }
        let widths: Vec<i32> = self
            .state
            .details_buttons(&self.index)
            .iter()
            .map(|&id| {
                let label = self.state.action_short_label(&self.index, id);
                self.fonts.small.measure(label).0
            })
            .collect();
        layout.with_details_buttons(&widths)
    }

    /// Lays the rows out again for the state as it is. `follow` scrolls the
    /// list to keep the selected row in view (after typing or a key, not
    /// after the wheel or hover).
    fn relayout(&mut self, follow: bool) {
        if self.state.wants_files() && !self.files.progress().started {
            self.start_files();
        }
        self.spec.footer = !self.state.folded();
        self.spec.band = !self.state.letters().is_empty();

        // Each column has its own scroll position, which is the one its
        // selection gives: the focus moving starts from there.
        let depth = self.state.column_depth();
        let moved = std::mem::replace(&mut self.column_depth, depth) != depth;
        if moved {
            self.scroll = 0;
        }
        let follow = follow || moved;
        let panes = self.state.column_panes(&self.index);
        if let (Some(panes), Some(depth)) = (panes, depth) {
            self.layout = self.columns_layout(panes, depth, follow);
            self.attach_menu();
            return;
        }
        self.panes.clear();

        let kinds = self.state.row_kinds();
        if follow && let Some(selected) = self.state.selected() {
            self.scroll = layout::scroll_to_show(&self.spec, &kinds, self.scroll, selected);
        }
        let mut layout = Layout::new(&self.spec, &kinds, self.scroll);
        self.scroll = layout.first;
        if self.state.folded() && self.state.collapsible() {
            layout = layout.with_chevron();
        }
        layout = layout.with_letters(self.state.letters().len());
        // The selected row's buttons, each as wide as its label.
        if let Some(selected) = self.state.selected()
            && self.state.has_row_buttons(&self.index)
        {
            let widths: Vec<i32> = self
                .state
                .row_buttons(&self.index)
                .iter()
                .map(|&id| {
                    let label = self.state.action_short_label(&self.index, id);
                    self.fonts.small.measure(label).0
                })
                .collect();
            layout = layout.with_row_buttons(selected, &widths);
        }
        // The line of prefixes, each chip as wide as its label.
        let chips: Vec<i32> = PREFIXES
            .iter()
            .map(|info| {
                self.fonts
                    .small
                    .measure(&chip_label(info.prefix, info.name))
                    .0
            })
            .collect();
        self.layout = layout.with_prefix_chips(&chips);
        self.attach_menu();
        self.probe_check();
    }

    /// An open action menu hangs from its row, and the window grows to hold it.
    /// Last in a layout: this is also where the window learns its size.
    fn attach_menu(&mut self) {
        let anchor = self.state.menu().and_then(|menu| {
            let anchor = self.layout.rect_of(menu.row)?;
            Some((anchor, menu.items.len()))
        });
        if let Some((anchor, count)) = anchor {
            let tallest = self.tallest();
            self.layout = std::mem::replace(&mut self.layout, Layout::new(&self.spec, &[], 0))
                .with_menu(anchor, count, tallest);
        }
        self.visible.set(self.layout.size);
    }

    /// Asks the system whether the combination `#` is checking is free, once
    /// for each: it is tried on this window and let go at once.
    fn probe_check(&mut self) {
        let Some(typed) = self.state.check().map(str::to_owned) else {
            self.check = None;
            return;
        };
        if self.check.as_ref().is_some_and(|(done, _)| *done == typed) {
            return;
        }
        let (Some(hotkey), Some(combo)) = (Hotkey::parse(&typed), KeyCombo::parse(&typed)) else {
            return;
        };
        let mut probe = HotkeyManager::new(self.overlay.hwnd());
        let registered = probe.register(PROBE_ID, hotkey, Fallback::None).is_ok();
        probe.unregister(PROBE_ID);
        self.check = Some((typed, keycheck::availability(&combo, registered)));
    }
}

impl Open {
    /// Shows the window in the upper part of `monitor`, centred, and takes the
    /// keyboard, or asks for a click when Windows refuses it.
    fn present(&mut self, tree: &ConfigTree, monitor: &Monitor) -> Result<()> {
        let area = monitor.work_area;
        let (area_width, area_height) = (area.right - area.left, area.bottom - area.top);
        // The upper part of the monitor, centred. Placed for the tallest the
        // window gets, so that it can grow without leaving the screen.
        self.relayout(false);
        let size = self.layout.size;
        let position = monitor.keep_inside(
            POINT {
                x: area.left + (area_width - size.0) / 2,
                y: area.top + (area_height as f32 * TOP_SHARE) as i32,
            },
            (size.0, self.tallest()),
        );

        self.paint(tree)?;
        self.overlay.show_at_size(position, size)?;
        self.overlay.activate();

        // If the system refused the foreground, ask for a click instead of
        // sitting there deaf to the keyboard.
        if !window::is_foreground(self.overlay.hwnd()) {
            self.focused = false;
            self.paint(tree)?;
            self.overlay.refresh_size(size)?;
            window::capture_mouse(self.overlay.hwnd());
        }

        Ok(())
    }
}

/// The keys the box reacts to, by virtual-key code.
fn key_of(code: u16) -> Option<Key> {
    Some(match code {
        c if c == VK_UP.0 => Key::Up,
        c if c == VK_DOWN.0 => Key::Down,
        c if c == VK_PRIOR.0 => Key::PageUp,
        c if c == VK_NEXT.0 => Key::PageDown,
        c if c == VK_LEFT.0 => Key::Left,
        c if c == VK_RIGHT.0 => Key::Right,
        c if c == VK_HOME.0 => Key::Home,
        c if c == VK_END.0 => Key::End,
        c if c == VK_RETURN.0 => Key::Enter,
        c if c == VK_ESCAPE.0 => Key::Escape,
        c if c == VK_TAB.0 => Key::Tab,
        c if c == VK_APPS.0 => Key::ContextMenu,
        c if c == VK_BACK.0 => Key::Backspace,
        c if c == VK_DELETE.0 => Key::Delete,
        // The number row: `Alt+1…9` picks a result.
        digit @ 0x30..=0x39 => Key::Digit((digit - 0x30) as u8),
        // F1…F12.
        function @ 0x70..=0x7B => Key::Function((function - 0x6F) as u8),
        // Letters have the code of their upper-case ASCII.
        letter @ 0x41..=0x5A => Key::Letter(letter as u8 as char),
        _ => return None,
    })
}
