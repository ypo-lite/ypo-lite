//! What a second start of the program hands to this window: to come to the
//! front, and a file to open.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE};
use y_core::frame::carry;
use y_core::single_instance;
use y_core::window;

use super::App;
use crate::identity::WM_ASKED;
use crate::startup::instance::{MAGIC, read_request};

/// What a start of the program asked for, this one or a later one, and is
/// still to be done.
#[derive(Default)]
pub(super) struct Asked {
    /// The line and column the command line asked for, until the window is
    /// first painted.
    pub(super) line: Option<(u64, usize)>,
    /// What other starts asked for.
    pub(super) requests: Vec<crate::startup::instance::Request>,
}

impl App {
    /// A `WM_COPYDATA`: taken and answered at once, done after.
    pub(super) fn on_copy_data(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: the lParam of the WM_COPYDATA being handled.
        if let Some(sent) = unsafe { carry::received(lparam) } {
            return Some(LRESULT(isize::from(self.receive_tab(hwnd, &sent))));
        }
        // SAFETY: the lParam of the WM_COPYDATA being handled.
        let bytes = unsafe { single_instance::received_data(lparam, MAGIC) }?;
        self.asked.requests.push(read_request(&bytes));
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
        for (path, place) in std::mem::take(&mut self.asked.requests) {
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
