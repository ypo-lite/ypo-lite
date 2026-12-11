//! What a second start of y-dit hands to this window: to come to the front,
//! and a file to open.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE};
use y_core::single_instance;
use y_core::window;

use super::App;
use crate::identity::WM_ASKED;
use crate::instance::{MAGIC, read_request};

impl App {
    /// A `WM_COPYDATA`: taken and answered at once, done after.
    pub(super) fn on_copy_data(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: the lParam of the WM_COPYDATA being handled.
        let bytes = unsafe { single_instance::received_data(lparam, MAGIC) }?;
        self.asked.push(read_request(&bytes));
        window::post(hwnd, WM_ASKED, Default::default(), Default::default());
        Some(LRESULT(1))
    }

    /// Comes to the front, and opens what was asked.
    pub(super) fn on_asked(&mut self, hwnd: HWND) {
        // SAFETY: a plain query on our own window.
        if unsafe { IsIconic(hwnd) }.as_bool() {
            window::show(hwnd, SW_RESTORE);
        }
        window::set_foreground(hwnd);
        for (path, place) in std::mem::take(&mut self.asked) {
            let Some(path) = path else {
                continue;
            };
            self.show_file(hwnd, &path);
            if let Some((line, column)) = place
                && self.tab_of(&path) == Some(self.active)
            {
                self.go_to_place(hwnd, line, column);
            }
        }
        window::invalidate(hwnd, None);
    }
}
