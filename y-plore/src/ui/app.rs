//! The application window: owns the pieces (the tab's model, the frame, the
//! navigation bar, the list, the status bar), routes the window's messages to
//! them and the events of the bar and the list back to the model.
//!
//! This file holds [`App`], its navigation, layout, status line and painting,
//! and the message router (`handle_message`). The rest of `App` is split by
//! feature, each file one more `impl App`:
//!
//! | File | What |
//! | --- | --- |
//! | `tabs.rs` | The tabs: strip events, open, close, move to a window, the tab menu, the list of tabs |
//! | `drag.rs` | Drag and drop outside the list: over the strip and its tabs, a tab dragged out, drops on the shelf |
//! | `list.rs` | The list: its events, file operations, context menu, watcher, type-to-filter |
//! | `side.rs` | The sidebar: focus, events, folder menus, tree view, drive overlay, looks, shelf, favourites |
//! | `jump.rs` | Quick jump (`Ctrl+P`) |
//! | `git.rs` | Git: the look at the folder shown, `Ctrl+G`, the trust dialog |

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME,
    RDW_INVALIDATE, RedrawWindow, ScreenToClient,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::Ole::IDropTarget;
use windows::Win32::System::SystemServices::{
    APPCOMMAND_BROWSER_BACKWARD, APPCOMMAND_BROWSER_FORWARD,
};
use windows::Win32::UI::Controls::{NMHDR, TTN_GETDISPINFOW, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS, HTCLIENT, IDC_SIZEWE, IsChild, KillTimer, LoadCursorW,
    PostMessageW, SIZE_MAXIMIZED, SIZE_MINIMIZED, SetCursor, SetTimer, WA_INACTIVE, WM_ACTIVATE,
    WM_APPCOMMAND, WM_CAPTURECHANGED, WM_CHAR, WM_CLIPBOARDUPDATE, WM_COMMAND, WM_CONTEXTMENU,
    WM_COPYDATA, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DEVICECHANGE, WM_DPICHANGED,
    WM_ENDSESSION, WM_EXITSIZEMOVE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_PARENTNOTIFY, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETFOCUS, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOMMAND, WM_TIMER,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SW_HIDE, SW_SHOWNA, ShowWindow, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};
use y_core::monitor::cursor_position;
use y_core::window::{
    self, WindowHandler, client_size, hiword, loword, lparam_point, post_box, take_box,
};
use y_plore::controls::dark::{AppMode, UxDark};
use y_plore::controls::text::local_minutes as list_local_minutes;
use y_plore::listing::lister::WM_LISTED;
use y_plore::look::Look;
use y_plore::model::Tab;
use y_plore::model::tabs::{self as tabs_model, TabSet};
use y_plore::msgs::{
    WM_DRAGDONE, WM_FAVOURITE_DONE, WM_FILEOP, WM_GIT_ANSWER, WM_GIT_CHANGED, WM_GIT_CHOICES,
    WM_GIT_LOCATED, WM_GIT_LOOKED, WM_GIT_PANEL, WM_GIT_PROPOSAL, WM_GIT_READING, WM_INSTANCE_OPEN,
    WM_LISTED_SECOND, WM_MENU_DONE, WM_SHELF_DROP, WM_SHELF_TAB, WM_SIDEBAR_COMMAND, WM_STRIP_DRAG,
    WM_STRIP_OPEN, WM_SWITCH_TAB, WM_TAB_COMMAND, WM_TAB_PICKED,
};
use y_plore::settings::{Loaded, Settings};
use y_plore::shell::dragdrop::{self, DragQuery, RoutedTarget};
use y_plore::shell::fileops::FileOps;
use y_plore::shell::menuhost::MenuResult;
use y_plore::state::{Pane, WindowState, history};

use crate::ui::filecache;
use crate::ui::frame::{ANIM_TIMER, Frame, SC_EXIT, SC_SETTINGS, WM_TAB_HOVER, carry};
use crate::ui::instance;
use crate::ui::lookpicker;
use crate::ui::looks;
use crate::ui::navbar::{
    EDIT_ID, Event as NavEvent, FAVOURITE_BASE, FILTER_ID, NavBar, Shortcut, WM_FILTER_CHANGED,
    WM_FILTER_KEY, WM_NAV_CHANGED, WM_NAV_JUMP, WM_NAV_KEY, WM_NAV_RESULT, WM_NAV_SHORTCUT,
};
use crate::ui::popup::WM_NAV_PICK;
use crate::ui::rename::WM_RENAME_KEY;
use crate::ui::settings_app::Screen;
use crate::ui::settings_watch::{self, WM_SETTINGS_APPLY, WM_SETTINGS_READ};
use crate::ui::sidebar::{self, Sidebar, TreeListed, TreeOptions, WM_PLACES, WM_TREE_LISTED};
use crate::ui::startpage::{StartPage, TileMenu, WM_START_MENU, WM_START_OPEN};
use crate::ui::stats::{Stats, listing_line};
use crate::ui::statusbar::{Piece, Section, StatusBar};
use crate::ui::tabmenu::{Picked, TabCommand};
use crate::ui::tabtip::{TabTip, VIEW_BUTTON};
use crate::ui::toplevel;
use crate::ui::view::control::Column;
use crate::ui::view::{View, WM_LIST_MIDDLE};
use crate::ui::viewmenu;
use pane::{ListPane, Side};
use y_plore::controls::paint::fill_dc;
use y_plore::model::is_start;
use y_plore::msgs::WM_RECENT;

mod display;
mod drag;
mod git;
mod jump;
mod list;
mod pane;
mod second;
mod side;
mod tabs;

/// Refreshes the status line shortly after the selection stops changing (a
/// select-all fires a notification per row).
const STATUS_TIMER: usize = 1;
/// Ticks while a folder is being read, so the status line can say how long.
const LOADING_TIMER: usize = 2;
/// `--stats`: keeps the memory in the status line current.
const STATS_TIMER: usize = 3;
/// Waits for the changes to stop coming before reading the folder again.
const WATCH_TIMER: usize = 4;
/// [`WATCH_TIMER`], for the second pane's folder.
const WATCH_TIMER_SECOND: usize = 10;
/// Files held over a tab for a moment switch to it.
const SWITCH_TIMER: usize = 6;
/// The pointer (or the keyboard mark) has rested on a drive: its overlay shows.
const DRIVE_TIP_TIMER: usize = 7;
/// The read of a repository its changes ask for.
const GIT_TIMER: usize = 8;
/// The clipboard was busy when it changed: it is read again (`clipmarks`).
const CLIP_TIMER: usize = 9;
const DRIVE_TIP_MS: u32 = 400;
const SWITCH_MS: u32 = 500;
/// `WM_DEVICECHANGE`'s volume arrival and removal (`DBT_*`).
const DBT_DEVICEARRIVAL: usize = 0x8000;
const DBT_DEVICEREMOVECOMPLETE: usize = 0x8004;

/// What `WM_SHELF_TAB` carries: where the tab was dropped (screen) and the
/// folder it shows.
struct ShelfTab {
    at: (i32, i32),
    folder: String,
}

/// What the settings say of the sidebar's folder tree.
fn tree_options(settings: &Settings) -> TreeOptions {
    TreeOptions {
        max: settings.tree_max_folders,
        hide_dots: settings.tree_hide_dots,
        reveal: settings.tree_reveal,
        network: settings.tree_network,
    }
}

/// Now in local minutes since 1601 (what the list writes dates in), if the
/// system can say.
fn local_minutes_now() -> Option<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| list_local_minutes(history::unix_to_filetime(d.as_secs())))
}

/// When a session ended, as the menus say it: "Today 18:40", or "Earlier".
fn session_when(ended: Option<u64>, now: Option<i64>) -> String {
    let ended = ended.and_then(|t| list_local_minutes(history::unix_to_filetime(t)));
    match (ended, now) {
        (Some(ended), Some(now)) => history::when(ended, now),
        _ => "Earlier".to_string(),
    }
}

pub struct App {
    /// The window's tabs; the active one is what the bar and the list show.
    tabs: TabSet,
    /// The tab as it was before the navigation now being read, if that one has
    /// not settled: where to go back to if the folder cannot be read. Kept
    /// from the first of several navigations in a row.
    settled: Option<Tab>,
    /// Said in the status line after a folder could not be opened, until the
    /// next navigation.
    notice: Option<String>,
    /// The configuration, `y-plore.xml` (replaced when the file changes).
    settings: Settings,
    /// `--stats`: memory in the status line, a log of timings.
    stats: Option<Stats>,
    first_rows_logged: bool,
    frame: Frame,
    navbar: Option<NavBar>,
    /// The list of the tab shown, with its watcher and drop target.
    main: ListPane,
    /// The list of its partner, when the tab shown has one (dual pane); made
    /// the first time a pair is shown.
    second: Option<ListPane>,
    /// Between the two panes, while there are two.
    divider: Option<second::Divider>,
    /// The divider is being dragged.
    dividing: bool,
    /// The last press on the divider, to tell a double click.
    divider_click: Option<Instant>,
    /// The start page whose tile's menu is open is the second pane's.
    start_menu_second: bool,
    /// The pane our list menus (the context menu, the header's) were opened
    /// on: what their choice acts on.
    menu_side: Side,
    /// The second pane is on screen (`show_second`).
    second_visible: bool,
    /// Quick jump is open as the pair picker (`Ctrl+Alt+P`: false, a tab
    /// into this one's second pane; `Ctrl+Alt+O`: true, this tab into a
    /// tab's).
    pair_picker: Option<bool>,
    /// The second pane hides for lack of room (`<second-pane narrow>`).
    narrow_second: bool,
    /// The focus pane (dual pane): what selection commands, the filter box
    /// and the View button act on. Not the keyboard's focus; the main pane
    /// whenever there is one pane only.
    focus: Side,
    status: StatusBar,
    /// The file-operations thread, started with the first operation.
    ops: Option<FileOps>,
    /// The drop target of the rest of the window: the strip (see
    /// `on_strip_drag`).
    strip_target: Option<IDropTarget>,
    /// The tab (its id) that files are held over, to switch to.
    switch_to: Option<u64>,
    /// The column the header's menu was opened on (for "Size … to fit").
    header_column: Option<Column>,
    /// The folder of the start page's tile whose menu is open.
    start_menu: Option<String>,
    /// The tooltip of the tabs.
    tip: Option<TabTip>,
    ux: UxDark,
    /// The look the list was given last.
    applied_dark: Option<bool>,
    /// The window's last rectangle neither maximized nor minimized, and
    /// whether it is maximized: for the session (see `session_changed`).
    normal_rect: Option<RECT>,
    maximized: bool,
    /// Its only tab went to another window: closing is not a window closed.
    carried_away: bool,
    /// The folder this window last showed, read well: the same one read
    /// again (F5, a change on disk) is not a new recent folder.
    last_shown: String,
    /// The places pane; its state when the window opens (from the session,
    /// or the window that opened this one).
    sidebar: Option<Sidebar>,
    /// The drive (its root) the overlay is about or about to be (slice 13).
    drive_tip: Option<String>,
    pane: Pane,
    git: git::GitPane,
}

/// "1 item", "3 items".
fn count(n: usize) -> String {
    if n == 1 {
        "1 item".to_string()
    } else {
        format!("{n} items")
    }
}

impl App {
    pub fn new(mut tabs: TabSet, stats: Option<Stats>, loaded: Loaded, pane: Pane) -> Self {
        // The second pane switched off: the session's pairs are tabs again.
        if !loaded.settings.second_pane_enabled {
            tabs.split_all();
        }
        // What was wrong in the configuration file is said once, in the
        // status line, until the first navigation.
        let notice = (!loaded.warnings.is_empty()).then(|| loaded.warnings.join("  ·  "));
        Self {
            tabs,
            settled: None,
            notice,
            settings: loaded.settings,
            stats,
            first_rows_logged: false,
            frame: Frame::new(),
            navbar: None,
            main: ListPane::default(),
            second: None,
            divider: None,
            dividing: false,
            divider_click: None,
            start_menu_second: false,
            menu_side: Side::Main,
            second_visible: false,
            pair_picker: None,
            narrow_second: false,
            focus: Side::Main,
            status: StatusBar::new(),
            ops: None,
            strip_target: None,
            switch_to: None,
            header_column: None,
            start_menu: None,
            tip: None,
            ux: UxDark::load(),
            applied_dark: None,
            normal_rect: None,
            maximized: false,
            carried_away: false,
            last_shown: String::new(),
            sidebar: None,
            drive_tip: None,
            pane,
            git: git::GitPane::new(pane),
        }
    }

    /// Tells the session what this window holds now (its place, its tabs,
    /// what the list shows), for the state file: called where any of it may
    /// have changed; the same state again is not written again.
    fn session_changed(&mut self, hwnd: HWND) {
        // What is open in the sidebar's tree is the shown tab's.
        if let Some(sidebar) = &mut self.sidebar {
            let (id, open) = sidebar.tree_state();
            self.tabs.set_tree(id, open);
            sidebar.keep_tabs(
                self.tabs
                    .entries()
                    .iter()
                    .map(|e| (folder_of(e.tab.location()).to_string(), e.tree.clone()))
                    .collect(),
            );
        }
        let Some(view) = &self.main.view else { return };
        let active = self.tabs.active_index();
        let mut tabs = self.tabs.entries().to_vec();
        if let Some(entry) = tabs.get_mut(active)
            && !self.on_start()
        {
            entry.memory = view.memory();
        }
        self.second_into(&mut tabs);
        let place = toplevel::place(hwnd, &mut self.normal_rect);
        let pane = self.sidebar.as_ref().map_or(self.pane, Sidebar::pane);
        let pane = self.git.kept(pane);
        toplevel::changed(
            hwnd,
            WindowState {
                place,
                active,
                tabs,
                pane,
            },
        );
    }

    /// Where things go: the bar below the strip; below the bar, the
    /// sidebar and the list right of it; the status bar at the bottom.
    fn layout(&mut self, hwnd: HWND) {
        let (width, height) = client_size(hwnd);
        let scale = self.frame.scale();
        let strip = self.frame.strip_height();
        let bar = NavBar::height(scale);
        let status = StatusBar::height(scale);
        if let Some(navbar) = &mut self.navbar {
            navbar.place(strip, width);
        }
        let top = strip + bar;
        let body = (height - top - status).max(0);
        // A window too narrow for two panes gives way as the setting says.
        let (squeeze, drop_second) = self.narrow_now(hwnd);
        let mut side = 0;
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.set_squeezed(squeeze);
            sidebar.place(top, body, width, scale);
            side = sidebar.width_for(width, scale);
        }
        let panel = self.place_git_panel(hwnd, top, body);
        let total = (width - side - panel).max(0);
        self.divider = None;
        let split = self.tabs.entries()[self.tabs.active_index()].split;
        match &self.second {
            // Two panes: the main one, the divider, the second one.
            Some(second) if self.second_visible => {
                let divider = (pane::DIVIDER * scale).round() as i32;
                let min = (pane::MIN_PANE * scale).round() as i32;
                let (main, other) = pane::split_widths(total, split, divider, min);
                // Each pane inside room for the focus pane's border.
                let edge = (pane::BORDER * scale).round() as i32;
                let inner = |left: i32, width: i32| {
                    (
                        left + edge,
                        top + edge,
                        (width - 2 * edge).max(0),
                        (body - 2 * edge).max(0),
                    )
                };
                let (x, y, w, h) = inner(side, main);
                self.main.place(x, y, w, h);
                let (x, y, w, h) = inner(side + main + divider, other);
                second.place(x, y, w, h);
                let rect = |left: i32, width: i32| RECT {
                    left,
                    top,
                    right: left + width,
                    bottom: top + body,
                };
                self.divider = Some(second::Divider {
                    rect: rect(side + main, divider),
                    left: side,
                    total,
                    main: rect(side, main),
                    second: rect(side + main + divider, other),
                });
            }
            _ => self.main.place(side, top, total, body),
        }
        // The room changed what the second pane can be: it follows.
        let want = self.second_wanted() && !drop_second;
        if want != self.second_visible && self.main.view.is_some() {
            self.show_second(hwnd, true);
        }
    }

    fn sync_bar(&mut self) {
        if let Some(sidebar) = &mut self.sidebar {
            let entry = &self.tabs.entries()[self.tabs.active_index()];
            sidebar.set_tab(entry.id, folder_of(entry.tab.location()), &entry.tree);
        }
        if let Some(navbar) = &mut self.navbar {
            navbar.sync(
                self.tabs.active().location(),
                self.tabs.active().can_go_back(),
                self.tabs.active().can_go_forward(),
                self.tabs.active().can_go_up(),
            );
        }
    }

    /// Reads the tab's folder again (or for the first time) and says so.
    fn show(&mut self, hwnd: HWND) {
        self.show_folder(hwnd, false);
    }

    /// [`App::show`]. `changed`: because the folder changed on disk.
    fn show_folder(&mut self, hwnd: HWND, changed: bool) {
        if self.on_start() {
            self.show_start(hwnd);
            return;
        }
        self.hide_start();
        self.sync_display(hwnd);
        let Some(view) = &mut self.main.view else {
            return;
        };
        view.show(self.tabs.active().location(), self.tabs.active().sort());
        // The same folder read again keeps its watcher.
        let location = self.tabs.active().location().to_string();
        self.main.watch(&location);
        self.sync_strip(hwnd);
        self.sync_bar();
        self.sync_filter_box();
        // A watched repository sees the change itself, and paces its reads: a
        // build writing here must not start one each time.
        if !(changed && self.git.watching(Side::Main)) {
            self.git_look(hwnd, Side::Main);
        }
        self.update_status(hwnd);
        // While it reads, the status line counts the seconds.
        // SAFETY: our own window and timer.
        let _ = unsafe { SetTimer(Some(hwnd), LOADING_TIMER, 500, None) };
    }

    /// A navigation by the user starts: remember where we were (once, until
    /// a folder is read without error) and drop the last notice.
    fn begin_navigation(&mut self, before: Tab) {
        if self.settled.is_none() {
            self.settled = Some(before);
        }
        self.notice = None;
    }

    /// The listing ended or went on. If a folder could not be read, and we
    /// got there by navigating, go back to where we were and say why: an empty
    /// list in a place you cannot open is a trap, and the history should not
    /// keep it.
    fn after_listing(&mut self, hwnd: HWND) {
        // The first rows reaching the list, measured from the start of `main`.
        if let (Some(stats), Some(view)) = (&self.stats, &self.main.view)
            && !self.first_rows_logged
            && view.rows() > 0
        {
            self.first_rows_logged = true;
            stats.log(format!(
                "startup: first rows in the list {:.1} ms after main began",
                stats.since_start().as_secs_f64() * 1000.0
            ));
        }
        let Some(view) = &self.main.view else { return };
        if self.on_start() {
            // The folder left for the page ended reading: nothing to say.
            return;
        }
        if view.is_loading() {
            self.update_status(hwnd);
            return;
        }
        if let Some(stats) = &self.stats
            && let Some(report) = self.main.view.as_mut().and_then(|v| v.take_report())
        {
            stats.log(listing_line(&report));
            stats.log(stats.memory_line("after listing"));
            stats.log(sidebar::tree_cache_text());
        }
        let Some(view) = &self.main.view else { return };
        // SAFETY: our own window and timer.
        let _ = unsafe { KillTimer(Some(hwnd), LOADING_TIMER) };
        match view.failure().map(str::to_string) {
            Some(error) => {
                // Not a recent folder any more (D6: dropped when it fails).
                let failed = self.tabs.active().location().to_string();
                toplevel::unreachable(&failed);
                if let Some(previous) = self.settled.take() {
                    *self.tabs.active_mut() = previous;
                    self.notice = Some(format!("Cannot open {failed}: {error}"));
                    self.show(hwnd);
                    return;
                }
            }
            None => {
                self.settled = None;
                // A folder shown (not the same one read again): the latest
                // recent folder.
                let location = self.tabs.active().location();
                if !self.last_shown.eq_ignore_ascii_case(location) {
                    self.last_shown = location.to_string();
                    toplevel::visited(location);
                }
            }
        }
        if let Some(view) = &mut self.main.view {
            view.apply_pending();
        }
        self.update_status(hwnd);
        // The selection and the place in the list are put back now.
        self.session_changed(hwnd);
    }

    /// The text of pane `side`'s section of the status bar. `focus`: it is
    /// the focus pane's, which has the notice and `--stats`.
    fn pane_status(&self, side: Side, focus: bool) -> Option<Vec<Piece>> {
        let pane = self.pane(side)?;
        let view = pane.view.as_ref()?;
        let start = pane.shown_start().is_some();
        let notice = self.notice.as_ref().filter(|_| focus);
        let mut pieces = Vec::new();
        match notice {
            Some(notice) if start => pieces.push(Piece::new(notice.clone(), "", 0)),
            _ if start => pieces.push(Piece::new("Start", "", 0)),
            _ => {
                if let Some(notice) = notice.filter(|_| !view.is_loading()) {
                    pieces.push(Piece::new(notice.clone(), "", 0));
                }
                let (line, selected, size) = view.status_parts();
                pieces.push(Piece::new(line, "  ·  ", 0));
                if let Some(selected) = selected {
                    pieces.push(Piece::new(selected, " · ", 1));
                }
                if let Some(size) = size {
                    pieces.push(Piece::new(format!("({size})"), " ", 3));
                }
                if let Some(git) = self.git_text(side) {
                    pieces.push(Piece::new(git, "   ·   ", 2));
                }
            }
        }
        if focus && let Some(stats) = &self.stats {
            pieces.push(Piece::new(stats.memory_text(), "   ·   ", 0));
        }
        Some(pieces)
    }

    fn update_status(&mut self, hwnd: HWND) {
        // One section per pane shown; the other pane's dimmed.
        let two = self.divider.is_some();
        let focus = self.focus_side();
        let mut sections = Vec::new();
        for side in [Side::Main, Side::Second] {
            if side == Side::Second && !two {
                break;
            }
            let Some(pieces) = self.pane_status(side, side == focus) else {
                if side == Side::Main {
                    return;
                }
                break;
            };
            sections.push(Section {
                pieces,
                dim: two && side != focus,
            });
        }
        let split = self
            .divider
            .filter(|_| sections.len() > 1)
            .map(|d| (d.rect.left + d.rect.right) / 2);
        if self.status.set_sections(sections, split) {
            let (width, height) = client_size(hwnd);
            let bar = StatusBar::height(self.frame.scale());
            let area = RECT {
                left: 0,
                top: height - bar,
                right: width,
                bottom: height,
            };
            // SAFETY: our own window.
            let _ = unsafe { InvalidateRect(Some(hwnd), Some(&area), false) };
        }
    }

    /// Dark or light for what is ours to theme (the list, the box), following
    /// the frame, which follows Windows.
    fn apply_theme(&mut self, hwnd: HWND) {
        let dark = self.frame.is_dark();
        if self.applied_dark == Some(dark) {
            return;
        }
        self.applied_dark = Some(dark);
        self.ux.allow_for_window(hwnd, dark);
        for pane in std::iter::once(&mut self.main).chain(&mut self.second) {
            if let Some(view) = &mut pane.view {
                view.apply_theme(&self.ux, dark);
            }
            if let Some(start) = &pane.start {
                start.set_colors(self.frame.palette());
            }
        }
        if let Some(navbar) = &mut self.navbar {
            navbar.set_theme(&self.ux, dark, self.frame.palette());
        }
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.set_colors(self.frame.palette());
        }
        if let Some(tip) = &self.tip {
            tip.apply_theme(&self.ux, dark);
        }
        self.git_panel_theme();
        // SAFETY: repaint our window and every child, frames included.
        let _ = unsafe {
            RedrawWindow(
                Some(hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
            )
        };
    }

    /// The active tab is on the start page, not a folder.
    fn on_start(&self) -> bool {
        is_start(self.tabs.active().location())
    }

    /// The window in the list's place: the start page while it is shown,
    /// else the list.
    fn list_window(&self) -> Option<HWND> {
        match &self.main.start {
            Some(start) if start.is_shown() => Some(start.hwnd()),
            _ => self.main.view.as_ref().map(View::hwnd),
        }
    }

    /// The tab is on the start page: it takes the list's place, with what
    /// the places and the recent folders are now. Nothing is listed, watched
    /// or asked of git.
    fn show_start(&mut self, hwnd: HWND) {
        // Nothing to come back to if the page "failed": it cannot.
        self.settled = None;
        if self.main.start.is_none() {
            match StartPage::create(hwnd, self.frame.scale(), self.frame.palette(), false) {
                Ok(start) => self.main.start = Some(start),
                Err(error) => {
                    self.notice = Some(format!("The start page failed: {}", error.message()));
                    self.update_status(hwnd);
                    return;
                }
            }
            self.layout(hwnd);
        }
        sidebar::refresh_if_stale(hwnd);
        let list_had_focus = self.main.view.as_ref().is_some_and(|v| {
            // SAFETY: a plain query.
            (unsafe { GetFocus() }) == v.hwnd()
        });
        if let Some(start) = &self.main.start {
            if !start.is_shown() {
                start.reset();
            }
            start.set_groups(sidebar::start_page());
            start.show(true);
            if list_had_focus {
                // SAFETY: our own child.
                let _ = unsafe { SetFocus(Some(start.hwnd())) };
            }
        }
        if let Some(view) = &self.main.view {
            // SAFETY: our own child.
            let _ = unsafe { ShowWindow(view.hwnd(), SW_HIDE) };
        }
        // SAFETY: our own window and timer.
        let _ = unsafe { KillTimer(Some(hwnd), LOADING_TIMER) };
        self.sync_strip(hwnd);
        self.sync_bar();
        self.sync_filter_box();
        self.git_look(hwnd, Side::Main);
        self.update_status(hwnd);
    }

    /// The tab shows a folder: the list is back in its place.
    fn hide_start(&mut self) {
        let Some(start) = self.main.start.as_ref().filter(|s| s.is_shown()) else {
            return;
        };
        // SAFETY: a plain query.
        let page_had_focus = unsafe { GetFocus() } == start.hwnd();
        start.show(false);
        if let Some(view) = &self.main.view {
            // SAFETY: our own child.
            unsafe {
                let _ = ShowWindow(view.hwnd(), SW_SHOWNA);
                if page_had_focus {
                    let _ = SetFocus(Some(view.hwnd()));
                }
            }
        }
    }

    fn navigate(&mut self, hwnd: HWND, path: &str) {
        let before = self.tabs.active().clone();
        if self.tabs.active_mut().go_to(path) {
            self.begin_navigation(before);
            self.show(hwnd);
        }
    }

    fn history(&mut self, hwnd: HWND, back: bool) {
        let before = self.tabs.active().clone();
        let moved = if back {
            self.tabs.active_mut().go_back()
        } else {
            self.tabs.active_mut().go_forward()
        };
        if moved {
            self.begin_navigation(before);
            self.show(hwnd);
        }
    }

    fn go_up(&mut self, hwnd: HWND) {
        let before = self.tabs.active().clone();
        if self.tabs.active_mut().up() {
            self.begin_navigation(before);
            self.show(hwnd);
        }
    }

    fn on_nav_event(&mut self, hwnd: HWND, event: NavEvent) {
        match event {
            NavEvent::Sidebar => self.toggle_sidebar(hwnd),
            NavEvent::SecondPane => self.toggle_second(hwnd),
            NavEvent::Back => self.history(hwnd, true),
            NavEvent::Forward => self.history(hwnd, false),
            NavEvent::Up => self.go_up(hwnd),
            NavEvent::GoTo(path) => {
                // What the go-to box listed on the way, for the tree.
                if let Some(sidebar) = &mut self.sidebar
                    && let Some(navbar) = &mut self.navbar
                {
                    sidebar.go_to_listed(navbar.take_listings());
                }
                self.navigate(hwnd, &path);
            }
            NavEvent::OpenInTab(path) => self.open_in_tab(hwnd, &path, false),
            NavEvent::Menu(path, (x, y)) => self.crumb_menu(hwnd, path, POINT { x, y }),
        }
    }

    /// The settings read again (`WM_SETTINGS_APPLY`): this window takes them;
    /// a file that could not be read changes nothing, and is said.
    fn apply_settings(&mut self, hwnd: HWND, loaded: Loaded) {
        if !loaded.warnings.is_empty() {
            self.notice = Some(loaded.warnings.join("  ·  "));
        }
        if !loaded.malformed {
            let git_changed = !self.settings.git.runs_as(&loaded.settings.git);
            self.settings = loaded.settings;
            // The second pane switched off: every pair is split into tabs.
            if !self.settings.second_pane_enabled && self.tabs.split_all() {
                self.show_second(hwnd, true);
                self.sync_strip(hwnd);
                self.session_changed(hwnd);
            }
            if git_changed {
                // Where git may run may have changed: nothing of before holds.
                self.git_forget(hwnd);
            } else {
                // The badges' look may have.
                self.git_rows(hwnd);
            }
            self.frame.set_close_button(self.settings.close_button);
            let options = tree_options(&self.settings);
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.set_tree_options(options);
            }
            self.sync_strip(hwnd);
            // `<git view>` may have taken the panel, or given it back.
            self.layout(hwnd);
        }
        self.update_status(hwnd);
    }

    fn on_shortcut(&mut self, hwnd: HWND, value: usize) {
        if value >= FAVOURITE_BASE {
            self.open_favourite(hwnd, value - FAVOURITE_BASE);
            return;
        }
        match Shortcut::from(value) {
            // What acts on the folder shown does nothing on the start page.
            Some(Shortcut::ToggleFavourite | Shortcut::ToggleShelf | Shortcut::Filter)
                if self.on_start() => {}
            Some(Shortcut::ToggleFavourite) => {
                let folder = self.tabs.active().location().to_string();
                self.toggle_favourite(hwnd, &folder);
            }
            Some(Shortcut::QuickJump) => self.open_quick_jump(hwnd),
            Some(Shortcut::ViewMenu) => self.open_view_menu(hwnd, true),
            Some(Shortcut::Git) => self.git_toggle(hwnd, self.focus_side()),
            Some(Shortcut::GitPanel) => self.git_panel_toggle(hwnd),
            Some(Shortcut::SidebarView) => self.toggle_sidebar_view(hwnd),
            Some(Shortcut::Filter) => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.focus_filter();
                }
            }
            Some(Shortcut::ToggleShelf) => {
                let folder = self.tabs.active().location().to_string();
                self.toggle_shelf(hwnd, &folder);
            }
            Some(Shortcut::GoBox) => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.open_from_location();
                }
            }
            Some(Shortcut::Back) => self.history(hwnd, true),
            Some(Shortcut::Forward) => self.history(hwnd, false),
            Some(Shortcut::Up) => self.go_up(hwnd),
            Some(Shortcut::NewTab) => self.new_tab(hwnd),
            Some(Shortcut::CloseTab) => self.close_tab(hwnd, self.tabs.active_index()),
            Some(Shortcut::ReopenTab) => self.reopen_tab(hwnd),
            Some(Shortcut::CancelDrag) => self.frame.cancel_drag(hwnd),
            Some(Shortcut::NewWindow) => self.new_window(hwnd),
            Some(Shortcut::Exit) => toplevel::exit(),
            Some(Shortcut::Settings) => self.open_settings(hwnd, Screen::General, ""),
            Some(Shortcut::Sidebar) => self.toggle_sidebar(hwnd),
            Some(Shortcut::NextPane) => self.cycle_focus(hwnd, true),
            Some(Shortcut::PrevPane) => self.cycle_focus(hwnd, false),
            Some(Shortcut::SecondPane) => self.toggle_second(hwnd),
            Some(Shortcut::SecondPaneHere) => self.pair_shortcut(hwnd, TabCommand::OpenSecondHere),
            Some(Shortcut::SplitPair) => self.pair_shortcut(hwnd, TabCommand::SplitPair),
            Some(Shortcut::CloseSecond) => self.pair_shortcut(hwnd, TabCommand::CloseSecond),
            Some(Shortcut::PairOtherHere) => self.pick_tab_to_pair(hwnd, false),
            Some(Shortcut::PairIntoOther) => self.pick_tab_to_pair(hwnd, true),
            Some(Shortcut::CopyToOther) => self.send_to_other_pane(hwnd, self.focus_side(), false),
            Some(Shortcut::MoveToOther) => self.send_to_other_pane(hwnd, self.focus_side(), true),
            Some(Shortcut::NextTab) | Some(Shortcut::PrevTab) => {
                let back = matches!(Shortcut::from(value), Some(Shortcut::PrevTab));
                let before = self.tabs.active_index();
                let count = self.tabs.len();
                if count > 1 {
                    let target = if back {
                        (before + count - 1) % count
                    } else {
                        (before + 1) % count
                    };
                    self.switch_to_tab(hwnd, target);
                }
            }
            Some(other) => {
                if let Some(number) = other.tab_number() {
                    let index = if number >= 9 {
                        self.tabs.len() - 1
                    } else {
                        number - 1
                    };
                    self.switch_to_tab(hwnd, index);
                }
            }
            None => {}
        }
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let (width, height) = client_size(hwnd);
        let colors = self.frame.palette();
        let scale = self.frame.scale();
        let strip_rows = self.frame.paint_strip(hwnd, hdc, width);
        let strip = self.frame.strip_height();
        let bar_bottom = strip + NavBar::height(scale);
        if let Some(navbar) = &mut self.navbar {
            navbar.paint(hdc);
        }
        let status = StatusBar::height(scale);
        let status_top = (height - status).max(bar_bottom);
        self.status.paint(hdc, status_top, width, scale, &colors);
        // Between them is the list, which paints itself; its colour where it
        // does not reach (a moment of resizing). Not under the sidebar: it
        // paints every pixel of its own, and a fill there would show for a
        // moment (a flash) each time a row is repainted.
        let side = self
            .sidebar
            .as_ref()
            .map_or(0, |sidebar| sidebar.width_for(width, scale));
        fill_dc(
            hdc,
            side,
            strip_rows.max(bar_bottom),
            width,
            status_top,
            colors.body,
        );
        // The divider between two panes: a line in its middle; the focus
        // pane's border, greyed while the window is not the active one.
        if let Some(divider) = self.divider {
            let x = (divider.rect.left + divider.rect.right) / 2;
            fill_dc(
                hdc,
                x,
                divider.rect.top,
                x + 1,
                divider.rect.bottom,
                colors.border,
            );
            let around = match self.focus {
                Side::Main => divider.main,
                Side::Second => divider.second,
            };
            let color = if self.frame.is_active() {
                colors.accent
            } else {
                colors.dim
            };
            let edge = (pane::BORDER * scale).round() as i32;
            let RECT {
                left,
                top,
                right,
                bottom,
            } = around;
            fill_dc(hdc, left, top, right, top + edge, color);
            fill_dc(hdc, left, bottom - edge, right, bottom, color);
            fill_dc(hdc, left, top, left + edge, bottom, color);
            fill_dc(hdc, right - edge, top, right, bottom, color);
        }
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.paint(hdc);
        }
        // SAFETY: paired with BeginPaint above.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        // What is ours follows the DPI the frame is about to take.
        if msg == WM_DPICHANGED {
            let dpi = u32::from(loword(wparam.0));
            for pane in std::iter::once(&mut self.main).chain(&mut self.second) {
                if let Some(view) = &mut pane.view {
                    view.set_dpi(dpi);
                }
                if let Some(start) = &pane.start {
                    start.set_scale(dpi as f32 / 96.0);
                }
            }
            self.git_panel_dpi(dpi);
            if let Some(navbar) = &mut self.navbar {
                navbar.set_dpi(dpi);
            }
        }
        if let Some(result) = self.frame.handle(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        match msg {
            WM_CREATE => {
                toplevel::opened(hwnd);
                settings_watch::set_receiver(hwnd);
                self.frame.attach(hwnd);
                self.frame.set_close_button(self.settings.close_button);
                self.ux.set_app_mode(AppMode::AllowDark);
                let dpi = self.frame.dpi();
                match ListPane::create(hwnd, dpi, Side::Main) {
                    Ok(pane) => self.main = pane,
                    Err(_) => return Some(LRESULT(-1)),
                }
                // The columns the user hid, the same in every window.
                self.apply_hidden_columns();
                match NavBar::new(hwnd, dpi, self.frame.palette()) {
                    Ok(mut navbar) => {
                        if let Some(view) = &self.main.view {
                            navbar.set_refocus(view.hwnd());
                        }
                        self.navbar = Some(navbar);
                    }
                    Err(_) => return Some(LRESULT(-1)),
                }
                self.sidebar = Some(Sidebar::new(
                    hwnd,
                    self.pane,
                    self.frame.palette(),
                    tree_options(&self.settings),
                ));
                sidebar::refresh_if_stale(hwnd);
                self.tip = TabTip::new(hwnd);
                // The rest of the window (the strip; the list has its own).
                let strip = RoutedTarget::create(hwnd, WM_STRIP_DRAG);
                dragdrop::register(hwnd, &strip);
                self.strip_target = Some(strip);
                // Files cut or copied are marked in the list: told of each
                // change of the clipboard, and read once now.
                // SAFETY: our own window, taken off in WM_DESTROY.
                let _ = unsafe { AddClipboardFormatListener(hwnd) };
                self.on_clipboard(hwnd);
                self.apply_theme(hwnd);
                self.layout(hwnd);
                // A tab come with what it showed (restored, moved to a new
                // window) gets its selection and its place in the list back.
                if let (Some(view), Some(entry)) = (
                    &mut self.main.view,
                    self.tabs.entries().get(self.tabs.active_index()),
                ) && entry.memory != Default::default()
                {
                    view.restore(&entry.memory, true);
                }
                self.show(hwnd);
                // A pair come with the tab (restored, moved to a new window).
                self.show_second(hwnd, true);
                if let Some(stats) = &self.stats {
                    stats.log(format!(
                        "startup: uxtheme dark-mode exports {}, window created {:.1} ms after main began",
                        if self.ux.available() {
                            "found"
                        } else {
                            "MISSING"
                        },
                        stats.since_start().as_secs_f64() * 1000.0
                    ));
                    stats.log(stats.memory_line("at start"));
                    // The memory in the status line stays current.
                    // SAFETY: our own window and timer.
                    let _ = unsafe { SetTimer(Some(hwnd), STATS_TIMER, 1000, None) };
                }
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.layout(hwnd);
                // Maximized or restored (a drag ends with WM_EXITSIZEMOVE).
                let maximized = wparam.0 == SIZE_MAXIMIZED as usize;
                if wparam.0 != SIZE_MINIMIZED as usize && maximized != self.maximized {
                    self.maximized = maximized;
                    self.session_changed(hwnd);
                }
                if wparam.0 != SIZE_MINIMIZED as usize {
                    self.git_schedule(hwnd);
                }
                None
            }
            WM_SETFOCUS => {
                // The sidebar has the keyboard: the window keeps the focus.
                if let Some(sidebar) = &mut self.sidebar
                    && sidebar.is_active()
                {
                    sidebar.set_focused(true);
                    return Some(LRESULT(0));
                }
                if let Some(list) = self.list_window() {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(list)) };
                }
                Some(LRESULT(0))
            }
            WM_KILLFOCUS => {
                self.hide_drive_tip(hwnd);
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.set_focused(false);
                    // To one of our controls (the list, the box): the
                    // keyboard leaves the sidebar; to another window, it
                    // comes back with the focus.
                    let to = HWND(wparam.0 as _);
                    // SAFETY: a plain query.
                    if !to.is_invalid() && unsafe { IsChild(hwnd, to) }.as_bool() {
                        sidebar.set_active(false);
                    }
                }
                None
            }
            WM_KEYDOWN if self.sidebar.as_ref().is_some_and(Sidebar::is_active) => {
                // SAFETY: a plain key state query.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                let event = self
                    .sidebar
                    .as_mut()
                    .and_then(|s| s.key_down(wparam.0 as u16, shift));
                if let Some(event) = event {
                    self.on_side_event(hwnd, event);
                }
                self.update_drive_tip(hwnd);
                Some(LRESULT(0))
            }
            WM_CHAR if self.sidebar.as_ref().is_some_and(Sidebar::is_active) => {
                if let (Some(sidebar), Some(c)) =
                    (&mut self.sidebar, char::from_u32(wparam.0 as u32))
                {
                    sidebar.char(c);
                }
                Some(LRESULT(0))
            }
            WM_SETCURSOR
                if u32::from(loword(lparam.0 as usize)) == HTCLIENT && {
                    let mut at = cursor_position().unwrap_or_default();
                    // SAFETY: converts for our own window.
                    let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                    self.sidebar.as_ref().is_some_and(|s| s.on_edge(at.x, at.y))
                        || self.on_divider(at.x, at.y)
                } =>
            {
                // SAFETY: a system cursor.
                unsafe {
                    if let Ok(size) = LoadCursorW(None, IDC_SIZEWE) {
                        SetCursor(Some(size));
                    }
                }
                Some(LRESULT(1))
            }
            WM_PLACES => {
                // SAFETY: posted by `sidebar::refresh` (a box) or by
                // `sidebar::received` (none), taken once.
                unsafe { sidebar::received(hwnd, lparam) };
                if lparam.0 == 0 {
                    if let Some(sidebar) = &mut self.sidebar {
                        sidebar.places_changed();
                    }
                    for pane in std::iter::once(&self.main).chain(&self.second) {
                        if let Some(start) = pane.shown_start() {
                            start.set_groups(sidebar::start_page());
                        }
                    }
                    // What a folder is comes with the places: the tabs too.
                    // SAFETY: our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                    if let Some(navbar) = &self.navbar {
                        navbar.repaint_popup();
                    }
                }
                Some(LRESULT(0))
            }
            WM_NAV_JUMP => {
                self.on_jump_chosen(hwnd);
                Some(LRESULT(0))
            }
            WM_SWITCH_TAB => {
                self.on_switch_tab(hwnd, wparam.0, lparam.0 == 1);
                Some(LRESULT(0))
            }
            viewmenu::WM_VIEW_CHOSEN => {
                // SAFETY: posted by the view menu, taken once.
                let chosen = unsafe { take_box::<viewmenu::Shown>(lparam) };
                self.on_view_chosen(hwnd, *chosen);
                Some(LRESULT(0))
            }
            viewmenu::WM_VIEW_MENU_CLOSED => {
                self.on_view_menu_closed(hwnd);
                Some(LRESULT(0))
            }
            lookpicker::WM_LOOK_CHOSEN => {
                // SAFETY: posted by the picker, taken once.
                let chosen = unsafe { take_box::<(String, Look)>(lparam) };
                let (folder, look) = *chosen;
                self.on_look_chosen(hwnd, &folder, look);
                Some(LRESULT(0))
            }
            filecache::WM_FILE_ICON => {
                // SAFETY: posted by the worker of `filecache`, taken once.
                let arrived = unsafe { take_box::<filecache::Arrived>(lparam) };
                filecache::received(*arrived);
                Some(LRESULT(0))
            }
            looks::WM_ICON_LOADED => {
                // SAFETY: posted by a thread of `looks`, taken once.
                let loaded = unsafe { take_box::<looks::Loaded>(lparam) };
                if let Some(said) = looks::received(*loaded) {
                    self.notice = Some(said);
                    self.update_status(hwnd);
                }
                toplevel::looks_changed();
                lookpicker::repaint();
                Some(LRESULT(0))
            }
            toplevel::WM_LOOKS => {
                self.git_panel_repaint();
                // A folder's look changed: the tabs, the sidebar and the
                // list show it.
                self.sync_strip(hwnd);
                if let Some(navbar) = &self.navbar {
                    navbar.repaint_popup();
                }
                for pane in std::iter::once(&mut self.main).chain(&mut self.second) {
                    if let Some(view) = &mut pane.view {
                        view.looks_changed();
                    }
                    if let Some(start) = &pane.start {
                        start.repaint();
                    }
                }
                // Or a column was hidden or shown, in this window or another.
                self.apply_hidden_columns();
                // The labels may be the same and their drawing not (the
                // catalog changed, a file's icon arrived).
                // SAFETY: our own window.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.places_changed();
                }
                Some(LRESULT(0))
            }
            WM_SIDEBAR_COMMAND => {
                // SAFETY: posted by `sidebar_menu`, taken once.
                let path = unsafe { take_box::<String>(lparam) };
                self.on_sidebar_command(hwnd, wparam.0, *path);
                Some(LRESULT(0))
            }
            WM_FAVOURITE_DONE => {
                // SAFETY: posted by `toggle_favourite`, taken once.
                let said = unsafe { take_box::<String>(lparam) };
                self.notice = Some(*said);
                self.update_status(hwnd);
                Some(LRESULT(0))
            }
            WM_SETTINGS_READ => {
                // SAFETY: posted by the settings watcher, taken once.
                let loaded = unsafe { take_box::<Loaded>(lparam) };
                toplevel::settings_read(*loaded);
                Some(LRESULT(0))
            }
            WM_SETTINGS_APPLY => {
                // SAFETY: posted by `toplevel::settings_read`, taken once.
                let loaded = unsafe { take_box::<Loaded>(lparam) };
                self.apply_settings(hwnd, *loaded);
                Some(LRESULT(0))
            }
            WM_DEVICECHANGE
                if wparam.0 == DBT_DEVICEARRIVAL || wparam.0 == DBT_DEVICEREMOVECOMPLETE =>
            {
                // A drive came or went: every window hears it, one reads.
                if toplevel::most_recent() == Some(hwnd) {
                    sidebar::refresh(hwnd);
                }
                Some(LRESULT(1))
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            // The mouse's back and forward buttons (and a keyboard's browser
            // keys): Windows turns `WM_XBUTTONUP` into this and hands it up from
            // whatever window was clicked, the list and the sidebar included.
            WM_APPCOMMAND => {
                let command = ((lparam.0 >> 16) & 0x0FFF) as u32;
                let back = if command == APPCOMMAND_BROWSER_BACKWARD.0 {
                    true
                } else if command == APPCOMMAND_BROWSER_FORWARD.0 {
                    false
                } else {
                    return None;
                };
                // The mouse's buttons act on the pane under the pointer; a
                // keyboard's keys, and the mouse anywhere else, on the main one.
                let mouse = (lparam.0 >> 16) & 0xF000 == 0x8000;
                if mouse && self.pane_under_pointer(hwnd) == Some(Side::Second) {
                    if back {
                        self.second_moves(hwnd, Tab::go_back);
                    } else {
                        self.second_moves(hwnd, Tab::go_forward);
                    }
                } else {
                    self.history(hwnd, back);
                }
                Some(LRESULT(1))
            }
            WM_SETTINGCHANGE => {
                self.apply_theme(hwnd);
                None
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_point(lparam);
                if self.divider_move(hwnd, x) {
                    return Some(LRESULT(0));
                }
                if self.sidebar.as_mut().is_some_and(|s| s.mouse_move(x, y)) {
                    // Being resized: the list follows.
                    self.layout(hwnd);
                    return Some(LRESULT(0));
                }
                if self.sidebar.as_ref().is_some_and(Sidebar::is_reordering) {
                    return Some(LRESULT(0));
                }
                self.update_drive_tip(hwnd);
                self.frame.mouse_move(hwnd, x, y);
                self.take_strip_event(hwnd);
                let button = self.view_button_tip(hwnd, x, y);
                if let Some(tip) = &mut self.tip {
                    let (area, tab, text) = match (button, self.frame.hovered_tab()) {
                        (Some((area, text)), _) => (area, Some(VIEW_BUTTON), text),
                        (None, Some((tab, path))) => (self.frame.tabs_area(hwnd), Some(tab), path),
                        (None, None) => (self.frame.tabs_area(hwnd), None, String::new()),
                    };
                    tip.set_area(area);
                    tip.hover(tab, &text);
                    tip.relay(msg, wparam, lparam);
                }
                if let Some(navbar) = &mut self.navbar {
                    navbar.mouse_move(x, y);
                }
                self.view_button_hover(hwnd, Some((x, y)));
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.frame.mouse_leave(hwnd);
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.mouse_leave();
                }
                self.update_drive_tip(hwnd);
                if let Some(navbar) = &mut self.navbar {
                    navbar.mouse_leave();
                }
                self.view_button_hover(hwnd, None);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_point(lparam);
                self.hide_drive_tip(hwnd);
                if let Some(tip) = &self.tip {
                    tip.relay(msg, wparam, lparam);
                }
                if self.frame.button_down(hwnd, x, y) {
                    self.take_strip_event(hwnd);
                    return Some(LRESULT(0));
                }
                if self.divider_down(hwnd, x, y) {
                    return Some(LRESULT(0));
                }
                if self.sidebar.as_mut().is_some_and(|s| s.button_down(x, y)) {
                    if !self.sidebar.as_ref().is_some_and(Sidebar::is_resizing) {
                        self.focus_sidebar(hwnd);
                    }
                    return Some(LRESULT(0));
                }
                if self.view_button_down(hwnd, x, y) {
                    return Some(LRESULT(0));
                }
                None
            }
            WM_MBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                if let Some(event) = self.sidebar.as_mut().and_then(|s| s.middle_up(x, y)) {
                    self.on_side_event(hwnd, event);
                    return Some(LRESULT(0));
                }
                if let Some(event) = self.navbar.as_mut().and_then(|n| n.middle_up(x, y)) {
                    self.on_nav_event(hwnd, event);
                    return Some(LRESULT(0));
                }
                self.frame.middle_up(hwnd, x, y);
                self.take_strip_event(hwnd);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                if self.divider_up(hwnd) {
                    return Some(LRESULT(0));
                }
                if let Some(event) = self.sidebar.as_mut().and_then(|s| s.button_up(x, y)) {
                    self.on_side_event(hwnd, event);
                    return Some(LRESULT(0));
                }
                self.frame.button_up(hwnd, x, y);
                self.take_strip_event(hwnd);
                let event = self.navbar.as_mut().and_then(|n| n.click(x, y));
                if let Some(event) = event {
                    self.on_nav_event(hwnd, event);
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL if self.navbar.as_ref().is_some_and(|n| n.is_open()) => {
                // The box is open: the wheel over this window (the sidebar,
                // the strip, the box) scrolls the suggestions; over the
                // popup itself, the popup does it.
                let delta = hiword(wparam.0) as i16;
                if let Some(navbar) = &self.navbar {
                    navbar.scroll(delta);
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL
                if {
                    let mut at = POINT {
                        x: lparam_point(lparam).0,
                        y: lparam_point(lparam).1,
                    };
                    // SAFETY: converts for our own window.
                    let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                    let delta = hiword(wparam.0) as i16;
                    self.sidebar
                        .as_mut()
                        .is_some_and(|s| s.wheel(delta, at.x, at.y))
                } =>
            {
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL
                if {
                    // The wheel over the strip scrolls the row of tabs.
                    let mut at = POINT {
                        x: lparam_point(lparam).0,
                        y: lparam_point(lparam).1,
                    };
                    // SAFETY: converts for our own window.
                    let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                    let delta = hiword(wparam.0) as i16;
                    self.frame.wheel(hwnd, delta, at.x, at.y)
                } =>
            {
                Some(LRESULT(0))
            }
            WM_TAB_COMMAND => {
                if let Some(command) = TabCommand::from_id(wparam.0) {
                    self.on_tab_command(hwnd, command, lparam.0 as usize);
                }
                Some(LRESULT(0))
            }
            WM_LIST_MIDDLE => {
                // A middle click on a folder opens it in a background tab.
                let path = self
                    .side_of_list(HWND(lparam.0 as _))
                    .and_then(|side| self.pane(side))
                    .and_then(|pane| pane.view.as_ref())
                    .and_then(|v| v.path_of_row(wparam.0));
                if let Some((path, true)) = path {
                    // From the list: shown as this tab is.
                    self.open_folders_in_tabs(hwnd, &[path], false);
                }
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                if let Some(event) = self.sidebar.as_mut().and_then(|s| s.right_up(x, y)) {
                    self.on_side_event(hwnd, event);
                    return Some(LRESULT(0));
                }
                if let Some(event) = self.navbar.as_mut().and_then(|n| n.right_up(x, y)) {
                    self.on_nav_event(hwnd, event);
                    return Some(LRESULT(0));
                }
                if self.frame.right_up(hwnd, x, y) {
                    self.take_strip_event(hwnd);
                    return Some(LRESULT(0));
                }
                None
            }
            WM_INSTANCE_OPEN => {
                // SAFETY: posted by the WM_COPYDATA handler for this message,
                // taken once.
                let folder = unsafe { take_box::<Option<String>>(lparam) };
                self.on_instance_open(hwnd, *folder);
                Some(LRESULT(0))
            }
            WM_TAB_PICKED => {
                if let Some(picked) = Picked::from_id(wparam.0) {
                    self.on_list_pick(hwnd, picked);
                }
                Some(LRESULT(0))
            }
            WM_NAV_KEY => {
                let handled = self
                    .navbar
                    .as_mut()
                    .is_some_and(|n| n.on_key(wparam.0, lparam.0 == 1));
                Some(LRESULT(isize::from(handled)))
            }
            WM_NAV_CHANGED => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.on_changed();
                }
                Some(LRESULT(0))
            }
            WM_NAV_PICK => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.on_pick(wparam.0);
                }
                Some(LRESULT(0))
            }
            WM_NAV_RESULT => {
                let event = self.navbar.as_mut().and_then(|n| n.on_result(lparam));
                if let Some(event) = event {
                    self.on_nav_event(hwnd, event);
                }
                Some(LRESULT(0))
            }
            m if let Some(side) = Side::of_drag(m) => {
                // SAFETY: sent by the list's RoutedTarget with a live DragQuery.
                let query = unsafe { &mut *(lparam.0 as *mut DragQuery) };
                self.on_list_drag(hwnd, side, query);
                Some(LRESULT(0))
            }
            WM_DRAGDONE => {
                // A move was done by whoever took the drop; the watcher
                // reads the folder again.
                self.notice = match wparam.0 {
                    usize::MAX => Some("Could not start the drag".to_string()),
                    1 => Some("Dropped: copied".to_string()),
                    2 => Some("Dropped: moved".to_string()),
                    4 => Some("Dropped: linked".to_string()),
                    _ => None,
                };
                self.update_status(hwnd);
                Some(LRESULT(0))
            }
            m if let Some(side) = Side::of_changed(m) => {
                if let Some(pane) = self.pane_mut(side) {
                    pane.dirty.get_or_insert_with(Instant::now);
                    // SAFETY: our own window and timer.
                    let _ = unsafe { SetTimer(Some(hwnd), side.watch_timer(), 250, None) };
                }
                Some(LRESULT(0))
            }
            WM_CLIPBOARDUPDATE => {
                self.on_clipboard(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == CLIP_TIMER => {
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), CLIP_TIMER) };
                self.on_clipboard(hwnd);
                Some(LRESULT(0))
            }
            WM_START_MENU => {
                // SAFETY: posted by the start page for this message, taken once.
                let menu = unsafe { take_box::<TileMenu>(lparam) };
                self.start_menu_second = wparam.0 == 1;
                self.on_start_menu(hwnd, *menu);
                Some(LRESULT(0))
            }
            WM_RECENT => {
                for pane in std::iter::once(&self.main).chain(&self.second) {
                    if let Some(start) = pane.shown_start() {
                        start.set_groups(sidebar::start_page());
                    }
                }
                Some(LRESULT(0))
            }
            WM_START_OPEN => {
                // SAFETY: posted by the start page for this message, taken once.
                let path = unsafe { take_box::<String>(lparam) };
                if wparam.0 & 1 != 0 {
                    self.open_in_tab(hwnd, &path, false);
                } else if wparam.0 & 2 != 0 {
                    // The second pane's page: its own tab goes there.
                    self.navigate_second(hwnd, &path);
                } else {
                    self.navigate(hwnd, &path);
                }
                Some(LRESULT(0))
            }
            WM_TIMER if let Some(side) = Side::of_watch_timer(wparam.0) => {
                self.on_watch_timer(hwnd, side);
                Some(LRESULT(0))
            }
            WM_CONTEXTMENU if let Some(side) = self.side_of_list(HWND(wparam.0 as _)) => {
                self.on_context_menu(hwnd, side, lparam);
                Some(LRESULT(0))
            }
            WM_MENU_DONE => {
                // SAFETY: posted by the menu's closure for this message, taken once.
                let result = unsafe { take_box::<MenuResult>(lparam) };
                match *result {
                    MenuResult::Chose(id) => self.on_menu_choice(hwnd, id),
                    MenuResult::Failed(error) => {
                        self.notice = Some(error);
                        self.update_status(hwnd);
                    }
                    MenuResult::Done => {}
                }
                Some(LRESULT(0))
            }
            WM_RENAME_KEY => {
                // The list a name is being edited in.
                let swallow = [Side::Main, Side::Second]
                    .into_iter()
                    .filter_map(|side| self.view_of(side))
                    .find(|v| v.is_editing())
                    .is_some_and(|v| v.on_edit_key(wparam.0, lparam.0 == 1));
                Some(LRESULT(isize::from(swallow)))
            }
            WM_FILEOP => {
                self.on_file_op(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_NAV_SHORTCUT => {
                self.on_shortcut(hwnd, wparam.0);
                Some(LRESULT(0))
            }
            WM_COMMAND if i32::from(loword(wparam.0)) == EDIT_ID => {
                let code = u32::from(hiword(wparam.0));
                if code == EN_CHANGE {
                    // Read later: this arrives while we set the text too.
                    // SAFETY: posted to our own window.
                    let _ =
                        unsafe { PostMessageW(Some(hwnd), WM_NAV_CHANGED, WPARAM(0), LPARAM(0)) };
                } else if code == EN_KILLFOCUS
                    && let Some(navbar) = &mut self.navbar
                {
                    navbar.close_box(false);
                }
                Some(LRESULT(0))
            }
            WM_COMMAND if i32::from(loword(wparam.0)) == FILTER_ID => {
                let code = u32::from(hiword(wparam.0));
                if code == EN_CHANGE {
                    // Read later, as the go-to box's: it also fires when we set
                    // the text ourselves.
                    // SAFETY: posted to our own window.
                    let _ = unsafe {
                        PostMessageW(Some(hwnd), WM_FILTER_CHANGED, WPARAM(0), LPARAM(0))
                    };
                } else if (code == EN_SETFOCUS || code == EN_KILLFOCUS)
                    && let Some(navbar) = &mut self.navbar
                {
                    navbar.set_filter_focus(code == EN_SETFOCUS);
                }
                Some(LRESULT(0))
            }
            WM_FILTER_CHANGED => {
                self.on_filter_changed(hwnd);
                Some(LRESULT(0))
            }
            WM_FILTER_KEY => {
                self.on_filter_key(wparam.0 as u16);
                Some(LRESULT(0))
            }
            WM_CTLCOLOREDIT => {
                let navbar = self.navbar.as_ref()?;
                Some(navbar.ctl_color(HDC(wparam.0 as _)))
            }
            WM_NOTIFY => {
                // SAFETY: WM_NOTIFY always carries an NMHDR.
                let header = unsafe { &*(lparam.0 as *const NMHDR) };
                if let Some(tip) = &self.tip
                    && tip.is(header.hwndFrom)
                {
                    if header.code == TTN_GETDISPINFOW {
                        // SAFETY: the structure that goes with this code.
                        unsafe { tip.answer(lparam) };
                    }
                    return Some(LRESULT(0));
                }
                let side = self.side_of_list(header.hwndFrom)?;
                let view = self.pane_mut(side)?.view.as_mut()?;
                let (result, event) = view.on_notify(lparam)?;
                if let Some(event) = event {
                    self.on_event(hwnd, side, event);
                }
                Some(result)
            }
            WM_GIT_PANEL => {
                self.on_git_panel(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_GIT_LOCATED => {
                self.on_git_located(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_GIT_CHANGED => {
                self.on_git_changed(hwnd, wparam);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == GIT_TIMER => {
                self.on_git_timer(hwnd);
                Some(LRESULT(0))
            }
            WM_GIT_READING => {
                self.on_git_reading(hwnd, wparam, lparam);
                Some(LRESULT(0))
            }
            WM_GIT_LOOKED => {
                self.on_git_looked(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_GIT_PROPOSAL => {
                self.on_git_proposal(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_GIT_ANSWER => {
                self.on_git_answer(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_GIT_CHOICES => {
                self.git_look(hwnd, Side::Main);
                self.git_look(hwnd, Side::Second);
                self.update_status(hwnd);
                Some(LRESULT(0))
            }
            WM_LISTED_SECOND => {
                self.on_second_listed(hwnd, wparam, lparam);
                Some(LRESULT(0))
            }
            WM_LISTED => {
                if let Some(view) = &mut self.main.view
                    && view.on_listed(wparam, lparam)
                {
                    // The tree takes the folders of a listing that ended.
                    if let Some(sidebar) = &mut self.sidebar
                        && let Some((path, folders)) = view.take_subfolders(
                            self.settings.tree_max_folders,
                            self.settings.tree_hide_dots,
                        )
                    {
                        sidebar.list_read(&path, folders);
                    }
                    self.after_listing(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == ANIM_TIMER => {
                self.frame.animation_step(hwnd);
                Some(LRESULT(0))
            }
            WM_PARENTNOTIFY => {
                // A press in one of our children: in a pane, it becomes the
                // focus pane (its list, its header, its start page).
                let what = u32::from(loword(wparam.0));
                if [
                    WM_LBUTTONDOWN,
                    WM_RBUTTONDOWN,
                    WM_MBUTTONDOWN,
                    WM_XBUTTONDOWN,
                ]
                .contains(&what)
                {
                    let (x, y) = lparam_point(lparam);
                    if let Some(side) = self.pane_at(x, y) {
                        self.set_focus_pane(hwnd, side);
                    }
                }
                None
            }
            WM_CAPTURECHANGED => {
                if self.dividing {
                    self.dividing = false;
                    self.session_changed(hwnd);
                }
                if let Some(event) = self.sidebar.as_mut().and_then(Sidebar::capture_lost) {
                    self.on_side_event(hwnd, event);
                }
                self.frame.capture_lost(hwnd, lparam.0);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == DRIVE_TIP_TIMER => {
                self.show_drive_tip(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == STATS_TIMER => {
                self.update_status(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == LOADING_TIMER => {
                // The seconds in the status line; the timer ends with the listing.
                self.after_listing(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == STATUS_TIMER => {
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), STATUS_TIMER) };
                self.update_status(hwnd);
                // The selection has settled: the session keeps it.
                self.session_changed(hwnd);
                Some(LRESULT(0))
            }
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_EXIT => {
                toplevel::exit();
                Some(LRESULT(0))
            }
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_SETTINGS => {
                self.open_settings(hwnd, Screen::General, "");
                Some(LRESULT(0))
            }
            // Windows ends the session (shut down, restart, log off): every
            // window still open stays in the session, written at once.
            WM_ENDSESSION if wparam.0 != 0 => {
                self.session_changed(hwnd);
                toplevel::flush();
                Some(LRESULT(0))
            }
            WM_EXITSIZEMOVE => {
                self.session_changed(hwnd);
                None
            }
            WM_ACTIVATE => {
                if u32::from(loword(wparam.0)) != WA_INACTIVE {
                    toplevel::activated(hwnd);
                    settings_watch::set_receiver(hwnd);
                    sidebar::refresh_if_stale(hwnd);
                    if let Some(sidebar) = &mut self.sidebar {
                        sidebar.recheck();
                    }
                    self.git_activated(hwnd);
                }
                None
            }
            WM_DESTROY => {
                // What it holds last (the last window's is the session's).
                self.session_changed(hwnd);
                for pane in std::iter::once(&self.main).chain(&self.second) {
                    if let Some(view) = &pane.view {
                        dragdrop::revoke(view.hwnd());
                    }
                }
                dragdrop::revoke(hwnd);
                // SAFETY: our own window, put on in WM_CREATE.
                let _ = unsafe { RemoveClipboardFormatListener(hwnd) };
                // A tab still held (the window closed under it) lets go.
                self.frame.cancel_drag(hwnd);
                // The process ends with its last window.
                let last = toplevel::closed(hwnd, !self.carried_away);
                if let Some(next) = toplevel::most_recent() {
                    settings_watch::set_receiver(next);
                }
                if last {
                    window::quit(0);
                }
                Some(LRESULT(0))
            }
            WM_STRIP_DRAG => {
                // SAFETY: sent by our RoutedTarget with a live DragQuery.
                let query = unsafe { &mut *(lparam.0 as *mut DragQuery) };
                self.on_strip_drag(hwnd, query);
                Some(LRESULT(0))
            }
            WM_TREE_LISTED => {
                // SAFETY: posted by the sidebar's worker, taken once.
                let listed = unsafe { take_box::<TreeListed>(lparam) };
                if let Some(sidebar) = &mut self.sidebar
                    && let Some(gone) = sidebar.tree_listed(*listed)
                {
                    self.tabs.forget_open(&gone);
                    self.session_changed(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_SHELF_DROP => {
                // SAFETY: posted by `shelve_dropped`, taken once.
                let items = unsafe { take_box::<Vec<(String, bool)>>(lparam) };
                self.on_shelf_drop(hwnd, *items);
                Some(LRESULT(0))
            }
            WM_SHELF_TAB => {
                // SAFETY: sent by `shelve_tab_drop` with a live `ShelfTab`.
                let tab = unsafe { &*(lparam.0 as *const ShelfTab) };
                let taken = self.take_shelf_tab(hwnd, tab.at, &tab.folder);
                Some(LRESULT(isize::from(taken)))
            }
            WM_STRIP_OPEN => {
                // SAFETY: posted by `sort_dropped` for this message, taken once.
                let items = unsafe { take_box::<Vec<(String, bool)>>(lparam) };
                let entries = tabs_model::tabs_for_drop(&items);
                if !entries.is_empty() {
                    self.receive(hwnd, wparam.0 as isize as i32, entries);
                }
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == SWITCH_TIMER => {
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), SWITCH_TIMER) };
                let index = self
                    .switch_to
                    .take()
                    .and_then(|id| self.tabs.entries().iter().position(|e| e.id == id));
                if let Some(index) = index {
                    self.switch_to_tab(hwnd, index);
                }
                Some(LRESULT(0))
            }
            WM_TAB_HOVER => {
                self.frame.set_incoming(hwnd, wparam.0, lparam.0 as i32);
                Some(LRESULT(0))
            }
            WM_COPYDATA => {
                // A folder from a second start: for the most recently active
                // window, after the sender has its answer.
                // SAFETY: the lParam of the WM_COPYDATA being handled.
                if let Some(folder) = unsafe { instance::received(lparam) } {
                    let target = toplevel::most_recent().unwrap_or(hwnd);
                    // Taken back by WM_INSTANCE_OPEN; the answer 0 tells the
                    // sender it could not go.
                    let posted = post_box(target, WM_INSTANCE_OPEN, WPARAM(0), folder);
                    return Some(LRESULT(posted.is_ok().into()));
                }
                // SAFETY: the lParam of the WM_COPYDATA being handled.
                let text = unsafe { carry::received(lparam) }?;
                let Some((x, entries)) = tabs_model::decode(&text) else {
                    self.frame.set_incoming(hwnd, 0, 0);
                    return Some(LRESULT(0));
                };
                self.receive(hwnd, x, entries);
                Some(LRESULT(1))
            }
            _ => None,
        }
    }
}

/// What the sidebar and its tree are told a tab shows: its folder, or none
/// for the start page.
fn folder_of(location: &str) -> &str {
    if is_start(location) { "" } else { location }
}
