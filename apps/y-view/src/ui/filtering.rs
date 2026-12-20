//! The toolbar's filter box: only the names that match what is typed in it
//! are walked, as in y-plore (the box and the matching are y-explorer's).

use windows::Win32::Foundation::{HWND, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{WM_COMMAND, WM_CTLCOLOREDIT, WM_LBUTTONDOWN};
use y_core::window;
use y_explorer::controls::dark::UxDark;
use y_explorer::filterbox::{FilterBox, WM_FILTER_KEY};

use super::messages::FILTER_ID;
use super::window::App;

const EN_CHANGE: u16 = 0x0300;
/// The box's focus came or went: its field is painted again.
const EN_SETFOCUS: u16 = 0x0100;
const EN_KILLFOCUS: u16 = 0x0200;

impl App {
    /// The box is where the toolbar has its field, and says what the walk is
    /// filtered on.
    pub(super) fn sync_filter(&mut self, hwnd: HWND) {
        let area = self.filter_field(hwnd);
        if area.is_some() && self.toolbar.filter.is_none() {
            let colors = self.frame.palette();
            let dpi = window::dpi(hwnd);
            if let Ok(mut filter) = FilterBox::new(hwnd, FILTER_ID, dpi, colors) {
                filter.set_theme(&UxDark::load(), self.dark, colors);
                self.toolbar.filter = Some(filter);
            }
        }
        let Some(filter) = &mut self.toolbar.filter else {
            return;
        };
        if area.is_none() && filter.has_focus() {
            window::focus(hwnd);
        }
        filter.set_dpi(window::dpi(hwnd));
        filter.place(area);
        filter.set_text(self.walk.filter());
    }

    pub(super) fn recolour_filter(&mut self) {
        let colors = self.frame.palette();
        if let Some(filter) = &mut self.toolbar.filter {
            filter.set_theme(&UxDark::load(), self.dark, colors);
        }
    }

    /// `Ctrl+F`.
    pub(super) fn focus_filter(&mut self, hwnd: HWND) {
        self.sync_filter(hwnd);
        if self.filter_field(hwnd).is_some()
            && let Some(filter) = &self.toolbar.filter
        {
            filter.focus();
        }
    }

    fn set_filter(&mut self, hwnd: HWND, text: &str) {
        if self.walk.set_filter(text) {
            self.warnings.clear();
            self.gallery.rewind();
            self.look_afresh();
            self.arrive(hwnd);
            window::invalidate(hwnd, None);
        }
    }

    /// What the box sends; `None` leaves the message to the window.
    pub(super) fn filter_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
    ) -> Option<LRESULT> {
        let filter = self.toolbar.filter.as_ref()?;
        match msg {
            WM_COMMAND if i32::from(window::loword(wparam.0)) == FILTER_ID => {
                match window::hiword(wparam.0) {
                    EN_CHANGE => {
                        let text = filter.text();
                        self.set_filter(hwnd, &text);
                    }
                    EN_SETFOCUS | EN_KILLFOCUS => window::invalidate(hwnd, None),
                    _ => {}
                }
            }
            // Esc empties it; Esc again, Enter, Down and Tab leave it.
            WM_FILTER_KEY => {
                if wparam.0 as u16 == VK_ESCAPE.0 && !filter.text().is_empty() {
                    filter.set_text("");
                    self.set_filter(hwnd, "");
                } else {
                    window::focus(hwnd);
                }
            }
            WM_CTLCOLOREDIT => return Some(filter.ctl_color(HDC(wparam.0 as _))),
            // A click elsewhere takes the keys back.
            WM_LBUTTONDOWN => {
                if filter.has_focus() {
                    window::focus(hwnd);
                }
                return None;
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
