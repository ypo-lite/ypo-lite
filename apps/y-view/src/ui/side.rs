//! The sidebar beside the grid: y-explorer's places and folder tree. Made
//! when the grid first shows it, so that an ordinary viewing session does not
//! load what it lists with.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, VK_APPS, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HTCLIENT, IDC_SIZEWE, LoadCursorW, SetCursor, WM_CAPTURECHANGED, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETFOCUS,
};
use y_core::{keyboard, window};
use y_explorer::icons::filecache;
use y_explorer::look::looks;
use y_explorer::process_window;
use y_explorer::sidebar::tree::{Reveal, TabTree};
use y_explorer::sidebar::{
    self, Event, Pane, Sidebar, TreeListed, TreeOptions, WM_PLACES, WM_TREE_LISTED,
};
use y_explorer::tab::{self, is_start};
use y_view::pages::{Page, Place};

use super::menu;
use super::messages::WM_SIDE_OPEN_TAB;
use super::paint;
use super::window::App;

/// Every tab of the window shares what is open in the tree.
const TREE: u64 = 1;

/// The keys the sidebar has while it has the keyboard; the others are the
/// window's still.
const OWN_KEYS: [u16; 12] = [
    VK_UP.0,
    VK_DOWN.0,
    VK_LEFT.0,
    VK_RIGHT.0,
    VK_PRIOR.0,
    VK_NEXT.0,
    VK_HOME.0,
    VK_END.0,
    VK_RETURN.0,
    VK_SPACE.0,
    VK_ESCAPE.0,
    VK_APPS.0,
];

impl App {
    /// The width the sidebar takes from the grid, 0 when there is none.
    pub(super) fn side_width(&self, hwnd: HWND) -> i32 {
        let Some(side) = self.side.as_ref().filter(|_| self.side_shown()) else {
            return 0;
        };
        let (width, _) = window::client_size(hwnd);
        side.width_for(width, window::dpi_scale(hwnd))
    }

    fn side_shown(&self) -> bool {
        (self.gallery.browsing || self.start_wanted()) && self.config.sidebar && self.full.is_none()
    }

    /// Makes the sidebar and the start page if they are now wanted, and puts
    /// them where they go.
    pub(super) fn sync_panes(&mut self, hwnd: HWND) {
        self.sync_filter(hwnd);
        self.sync_path(hwnd);
        self.sync_side(hwnd);
        // It takes what the sidebar leaves.
        self.sync_start(hwnd);
    }

    fn sync_side(&mut self, hwnd: HWND) {
        if !self.side_shown() {
            if let Some(side) = &mut self.side {
                side.set_active(false);
                side.set_shown(false);
            }
            return;
        }
        if self.side.is_none() {
            self.make_side(hwnd);
        }
        let top = self.top();
        let status = paint::status_height(hwnd, self.bar());
        let (width, height) = window::client_size(hwnd);
        let scale = window::dpi_scale(hwnd);
        let folder = self.walk.dir().map(Path::to_string_lossy);
        if let Some(side) = &mut self.side {
            side.set_shown(true);
            side.place(top, height - top - status, width, scale);
            let folder = folder.as_deref().unwrap_or(tab::START);
            side.set_tab(TREE, folder, &TabTree::default());
        }
    }

    fn make_side(&mut self, hwnd: HWND) {
        // What is read for the whole process comes to this window.
        process_window::set_receiver(hwnd);
        let pane = Pane {
            shown: true,
            width: self.config.sidebar_width,
            folders: self.config.sidebar_folders,
            ..Pane::default()
        };
        let options = TreeOptions {
            max: 0,
            hide_dots: false,
            reveal: Reveal::List,
            // Nothing of a network folder is read to show the way to it.
            network: Reveal::Path,
        };
        let mut side = Sidebar::new(hwnd, pane, self.frame.palette(), options);
        // SAFETY: a plain query.
        side.set_focused(unsafe { GetFocus() } == hwnd);
        self.side = Some(side);
        sidebar::refresh_if_stale(hwnd);
    }

    pub(super) fn recolour_side(&mut self) {
        let colors = self.frame.palette();
        if let Some(side) = &mut self.side {
            side.set_colors(colors);
        }
    }

    /// What y-explorer's threads send, and the mouse and keys that are the
    /// sidebar's; `None` leaves the message to the window.
    pub(super) fn side_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let done = Some(LRESULT(0));
        match msg {
            WM_PLACES => {
                // SAFETY: posted by `sidebar::refresh`, taken once.
                unsafe { sidebar::received(hwnd, lparam) };
                if let Some(side) = &mut self.side {
                    side.places_changed();
                }
                self.fill_start();
                done
            }
            WM_TREE_LISTED => {
                // SAFETY: posted by y-explorer for this message, taken once.
                let listed = unsafe { window::take_box::<TreeListed>(lparam) };
                if let Some(side) = &mut self.side {
                    // A folder found gone has nothing of ours to close.
                    let _ = side.tree_listed(*listed);
                }
                done
            }
            filecache::WM_FILE_ICON => {
                // SAFETY: as above.
                filecache::received(*unsafe { window::take_box::<filecache::Arrived>(lparam) });
                self.repaint_start();
                window::invalidate(hwnd, None);
                done
            }
            looks::WM_ICON_LOADED => {
                // SAFETY: as above.
                let loaded = unsafe { window::take_box::<looks::Loaded>(lparam) };
                let _ = looks::received(*loaded);
                self.repaint_start();
                window::invalidate(hwnd, None);
                done
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                if let Some(side) = &mut self.side {
                    side.set_focused(msg == WM_SETFOCUS);
                }
                None
            }
            WM_CAPTURECHANGED => {
                let event = self.side.as_mut().and_then(Sidebar::capture_lost);
                self.side_event(hwnd, event);
                None
            }
            _ if self.side_shown() => self.side_input(hwnd, msg, wparam, lparam),
            _ => None,
        }
    }

    fn side_input(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let side = self.side.as_mut()?;
        let (x, y) = window::lparam_point(lparam);
        let done = Some(LRESULT(0));
        match msg {
            WM_MOUSEMOVE => {
                if side.mouse_move(x, y) {
                    // Being resized: the grid follows.
                    self.request(hwnd);
                    return done;
                }
                None
            }
            WM_LBUTTONDOWN => {
                if !side.button_down(x, y) {
                    side.set_active(false);
                    return None;
                }
                if !side.takes_no_focus() {
                    side.set_active(true);
                    // The keys leave the start page.
                    window::focus(hwnd);
                }
                done
            }
            WM_LBUTTONUP => {
                let event = side.button_up(x, y);
                self.side_event(hwnd, event);
                None
            }
            WM_MBUTTONUP if side.is_over(x, y) => {
                let event = side.middle_up(x, y);
                self.side_event(hwnd, event);
                done
            }
            WM_RBUTTONUP if side.is_over(x, y) => {
                let event = side.right_up(x, y);
                self.side_event(hwnd, event);
                done
            }
            WM_MOUSEWHEEL => {
                // The wheel's point is on the screen.
                let at = window::to_client(hwnd, POINT { x, y });
                let delta = window::hiword(wparam.0) as i16;
                side.wheel(delta, at.x, at.y).then_some(LRESULT(0))
            }
            WM_SETCURSOR if lparam.0 & 0xFFFF == HTCLIENT as isize => {
                let at = window::to_client(hwnd, y_core::monitor::cursor_position().ok()?);
                if !side.on_edge(at.x, at.y) {
                    return None;
                }
                // SAFETY: a system cursor.
                unsafe { SetCursor(LoadCursorW(None, IDC_SIZEWE).ok()) };
                Some(LRESULT(1))
            }
            WM_KEYDOWN if side.is_active() && !keyboard::is_down(VK_CONTROL) => {
                let key = wparam.0 as u16;
                if !OWN_KEYS.contains(&key) {
                    return None;
                }
                let shift = keyboard::is_down(VK_SHIFT);
                let event = side.key_down(key, shift);
                self.side_event(hwnd, event);
                done
            }
            _ => None,
        }
    }

    fn side_event(&mut self, hwnd: HWND, event: Option<Event>) {
        let Some(event) = event else {
            return;
        };
        match event {
            Event::Open(path) if is_start(&path) => self.go_start(hwnd),
            Event::Open(path) => self.open_folder(hwnd, &path),
            Event::OpenFile(path) => self.open(hwnd, Path::new(&path)),
            Event::OpenInTab(path) => self.open_folder_tab(hwnd, path),
            Event::Menu(path, at) => folder_menu(hwnd, path, at, self.dark),
            Event::ToList => {
                if let Some(side) = &mut self.side {
                    side.set_active(false);
                }
            }
            Event::Resized => {
                if let Some(side) = &self.side {
                    self.config.sidebar_width = side.pane().width;
                    let width = self.config.sidebar_width.to_string();
                    self.remember(hwnd, "window", "sidebar-width", &width);
                }
            }
            Event::ViewChanged => {
                if let Some(side) = &self.side {
                    let folders = side.pane().folders;
                    if folders != self.config.sidebar_folders {
                        self.config.sidebar_folders = folders;
                        let view = if folders { "folders" } else { "places" };
                        self.remember(hwnd, "window", "sidebar-view", view);
                    }
                }
            }
            Event::Refresh => sidebar::refresh(hwnd),
            // There is no shelf, no group is arranged, and no file is shown.
            Event::PreviewFile(_) | Event::HeadingMenu(..) | Event::ReorderShelf(..) => {}
        }
        window::invalidate(hwnd, None);
    }

    /// A folder in a tab of its own, behind the one shown.
    /// With one browser, it goes there instead.
    pub(super) fn open_folder_tab(&mut self, hwnd: HWND, path: String) {
        if self.one_browser() {
            self.open(hwnd, Path::new(&path));
            return;
        }
        let page = Page {
            place: Place::Folder(path.into()),
            browsing: true,
            ..Page::default()
        };
        self.add_tab(hwnd, page, false);
    }
}

/// A folder's menu: modal, so it starts once the message has returned.
pub(super) fn folder_menu(hwnd: HWND, path: String, at: POINT, dark: bool) {
    window::defer(move || {
        let items = [menu::item(1, "Open in a new tab", String::new(), false)];
        if menu::choose_from(hwnd, &items, at, dark).is_some() {
            // Undelivered, it is dropped: the window is gone.
            let _ = window::post_box(hwnd, WM_SIDE_OPEN_TAB, WPARAM(0), path);
        }
    });
}
