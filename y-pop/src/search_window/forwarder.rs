//! The window procedure of the overlay and how it tells the owner.

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_CHAR, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_RBUTTONUP, WM_SETFOCUS, WM_SYSCHAR, WM_SYSKEYDOWN,
};

use y_core::{
    keyboard,
    window::{self, WindowHandler},
};

use super::{
    MOD_ALT, MOD_CTRL, MOD_SHIFT, WM_SEARCH_CHAR, WM_SEARCH_CLICK, WM_SEARCH_CLOSE,
    WM_SEARCH_CONTEXT, WM_SEARCH_FOCUSED, WM_SEARCH_KEY, WM_SEARCH_MOVE, WM_SEARCH_WHEEL,
};

/// Posts to the owner window as one opening of the search window. `Copy` and
/// `Send`, so a thread that lists folders can hold one: the window handle is
/// kept as a number, which is all a thread that only ever posts to it needs.
#[derive(Clone, Copy)]
pub(super) struct Poster {
    owner: isize,
    generation: usize,
}

impl Poster {
    pub(super) fn new(owner: HWND, generation: usize) -> Self {
        Self {
            owner: owner.0 as isize,
            generation,
        }
    }

    /// Posts `msg` with this opening's generation in `wParam` (see the module
    /// doc) and `lparam`.
    pub(super) fn post(self, msg: u32, lparam: isize) {
        let owner = HWND(self.owner as *mut _);
        window::post(owner, msg, WPARAM(self.generation), LPARAM(lparam));
    }
}

/// The overlay's window procedure: turns the few messages that matter into
/// posts to the owner. See the module doc.
pub(super) struct Forwarder {
    pub(super) poster: Poster,
    /// The size of the window as shown now, to tell a click outside (while
    /// the mouse is captured) from one on it.
    pub(super) size: Rc<Cell<(i32, i32)>>,
    /// The click that took the focus must not also be a click on a row.
    pub(super) swallow_release: bool,
}

impl Forwarder {
    fn post(&self, msg: u32, lparam: isize) {
        self.poster.post(msg, lparam);
    }

    /// The modifier keys held now, as the bits [`WM_SEARCH_KEY`] carries.
    fn modifiers() -> isize {
        let down = keyboard::is_down;
        (if down(VK_CONTROL) { MOD_CTRL } else { 0 })
            | (if down(VK_SHIFT) { MOD_SHIFT } else { 0 })
            | (if down(VK_MENU) { MOD_ALT } else { 0 })
    }
}

impl WindowHandler for Forwarder {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_KEYDOWN => {
                self.post(
                    WM_SEARCH_KEY,
                    window::loword(wparam.0) as isize | Self::modifiers() << 16,
                );
                Some(LRESULT(0))
            }
            // Alt+letter has no menu to open here; swallowing the character it
            // makes spares a beep.
            WM_SYSCHAR => Some(LRESULT(0)),
            // Alt held: also ours to read, but not to swallow — Alt+F4 and
            // the like still have their system meaning.
            WM_SYSKEYDOWN => {
                self.post(
                    WM_SEARCH_KEY,
                    window::loword(wparam.0) as isize | Self::modifiers() << 16,
                );
                None
            }
            // Control characters (Backspace, Enter, Esc, Ctrl+letter) are
            // keys, which arrive above; only what is printable is typed.
            WM_CHAR => {
                if wparam.0 >= 0x20 {
                    self.post(WM_SEARCH_CHAR, wparam.0 as isize);
                }
                Some(LRESULT(0))
            }

            // Focus lost: a click outside, Alt+Tab, another window coming to
            // the front. Closes the window, as Escape on an empty box does.
            WM_KILLFOCUS => {
                self.post(WM_SEARCH_CLOSE, 0);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                self.post(WM_SEARCH_FOCUSED, 0);
                None
            }

            // The mouse is captured only while the window is waiting for a
            // click to take the focus (see the module doc).
            WM_LBUTTONDOWN if window::has_capture(hwnd) => {
                let (x, y) = window::lparam_point(lparam);
                let (width, height) = self.size.get();
                window::release_capture();
                if (0..width).contains(&x) && (0..height).contains(&y) {
                    self.swallow_release = true;
                    window::set_foreground(hwnd);
                    window::focus(hwnd);
                } else {
                    self.post(WM_SEARCH_CLOSE, 0);
                }
                Some(LRESULT(0))
            }

            WM_MOUSEMOVE => {
                self.post(WM_SEARCH_MOVE, lparam.0);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                if std::mem::take(&mut self.swallow_release) {
                    return Some(LRESULT(0));
                }
                self.post(WM_SEARCH_CLICK, lparam.0);
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                self.post(WM_SEARCH_CONTEXT, lparam.0);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let delta = (wparam.0 >> 16) as i16 as isize;
                self.post(WM_SEARCH_WHEEL, delta);
                Some(LRESULT(0))
            }

            _ => None,
        }
    }
}
