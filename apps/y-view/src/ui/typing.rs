//! Typing a path (`Ctrl+L`): y-explorer's go-to box in the toolbar, in the
//! breadcrumb's place, opened also by a click right of the crumbs or on one of
//! their chevrons.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{
    WM_COMMAND, WM_CTLCOLOREDIT, WM_LBUTTONDOWN, WM_MOUSEWHEEL,
};
use y_core::window;
use y_explorer::controls::dark::UxDark;
use y_explorer::controls::paint::Rect;
use y_explorer::look::Look;
use y_explorer::pathbox::{PathBox, Reply, WM_NAV_CHANGED, WM_NAV_KEY, WM_NAV_RESULT};
use y_explorer::suggest::WM_NAV_PICK;

use super::messages::PATH_ID;
use super::window::App;

const EN_CHANGE: u16 = 0x0300;
const EN_KILLFOCUS: u16 = 0x0200;

impl App {
    /// Whether the box has the breadcrumb's place.
    pub(super) fn typing_path(&self) -> bool {
        self.toolbar.path.as_ref().is_some_and(PathBox::is_open)
    }

    /// The box, made when first asked for, with the field it goes in; `None`
    /// while there is no toolbar.
    fn path_box(&mut self, hwnd: HWND) -> Option<(&mut PathBox, Rect)> {
        let field = self.address_field(hwnd)?;
        if self.toolbar.path.is_none() {
            let colors = self.frame.palette();
            let dpi = window::dpi(hwnd);
            // Folders have the glyph: y-view gives them no look of their own.
            let mut path = PathBox::new(hwnd, PATH_ID, dpi, colors, |_| Look::default()).ok()?;
            path.set_theme(&UxDark::load(), self.dark, colors);
            self.toolbar.path = Some(path);
        }
        let location = self.location();
        let path = self.toolbar.path.as_mut()?;
        path.set_dpi(window::dpi(hwnd));
        path.set_location(&location);
        path.place(field);
        Some((path, field))
    }

    /// `Ctrl+L`: the box on the folder shown.
    pub(super) fn type_path(&mut self, hwnd: HWND) {
        if let Some((path, _)) = self.path_box(hwnd) {
            path.open();
            window::invalidate(hwnd, None);
        }
    }

    /// The box on `folder`, its subfolders suggested.
    pub(super) fn type_path_from(&mut self, hwnd: HWND, folder: &str) {
        if let Some((path, _)) = self.path_box(hwnd) {
            path.open_at(&format!("{}\\", folder.trim_end_matches('\\')));
            window::invalidate(hwnd, None);
        }
    }

    /// Closes the box; `refocus` gives the keys back to the window.
    fn close_path(&mut self, hwnd: HWND, refocus: bool) {
        if !self.typing_path() {
            return;
        }
        if let Some(path) = &mut self.toolbar.path {
            path.close();
        }
        if refocus {
            window::focus(hwnd);
        }
        window::invalidate(hwnd, None);
    }

    /// The box stays where the toolbar has its address, and goes with it: on
    /// another folder or tab, or with no toolbar.
    pub(super) fn sync_path(&mut self, hwnd: HWND) {
        if !self.typing_path() {
            return;
        }
        let location = self.location();
        let same = self
            .toolbar
            .path
            .as_ref()
            .is_some_and(|path| path.location() == location);
        match self.address_field(hwnd) {
            Some(field) if same => {
                if let Some(path) = &mut self.toolbar.path {
                    path.set_dpi(window::dpi(hwnd));
                    path.place(field);
                }
            }
            _ => self.close_path(hwnd, true),
        }
    }

    pub(super) fn recolour_path(&mut self) {
        let colors = self.frame.palette();
        if let Some(path) = &mut self.toolbar.path {
            path.set_theme(&UxDark::load(), self.dark, colors);
        }
    }

    /// What the box and its suggestions send; `None` leaves the message to
    /// the window.
    pub(super) fn path_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let path = self.toolbar.path.as_mut()?;
        match msg {
            WM_COMMAND if i32::from(window::loword(wparam.0)) == PATH_ID => {
                match window::hiword(wparam.0) {
                    // Read later: this arrives while we set the text too.
                    EN_CHANGE => window::post(hwnd, WM_NAV_CHANGED, WPARAM(0), LPARAM(0)),
                    // The keys went elsewhere already.
                    EN_KILLFOCUS => self.close_path(hwnd, false),
                    _ => {}
                }
            }
            WM_NAV_KEY => {
                let handled = match path.on_key(wparam.0, lparam.0 == 1) {
                    Reply::Ignored => false,
                    Reply::Handled => true,
                    Reply::Close => {
                        self.close_path(hwnd, true);
                        true
                    }
                };
                return Some(LRESULT(isize::from(handled)));
            }
            WM_NAV_CHANGED => path.changed(),
            WM_NAV_PICK => path.pick(wparam.0),
            WM_NAV_RESULT => {
                if let Some(answer) = path.on_result(lparam) {
                    self.close_path(hwnd, true);
                    self.open(hwnd, Path::new(&answer.path));
                }
            }
            WM_CTLCOLOREDIT if lparam.0 == path.edit().0 as isize => {
                return Some(path.ctl_color(HDC(wparam.0 as _)));
            }
            WM_MOUSEWHEEL if path.is_open() => {
                path.scroll(window::hiword(wparam.0) as i16);
            }
            // A click outside the field takes the keys back.
            WM_LBUTTONDOWN if path.is_open() => {
                let (x, y) = window::lparam_point(lparam);
                let inside = self
                    .address_field(hwnd)
                    .is_some_and(|field| field.contains(x as f32, y as f32));
                if !inside {
                    self.close_path(hwnd, true);
                }
                return None;
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
