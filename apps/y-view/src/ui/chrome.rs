//! What the window's own title bar asks: its identity, the messages of the
//! strip of tabs, and the files other processes hand to the window.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Controls::{NMHDR, TTN_GETDISPINFOW, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, SW_RESTORE, WM_CAPTURECHANGED, WM_COPYDATA, WM_CREATE, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST,
    WM_NOTIFY, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER,
};
use y_core::frame::tip::TabTip;
use y_core::frame::{self, FrameIdentity, TabIcon, carry};
use y_core::{single_instance, window};
use y_view::formats;
use y_view::ipc::CLASS;
use y_view::pages::Page;

use super::messages::{WM_OPEN_TAB, WM_TAB_HOVER};
use super::window::App;

/// The timer of the tabs' slide.
const ANIM_TIMER: usize = 1;
/// Marks a tab carried between windows, and a path handed over.
const CARRY_MAGIC: usize = 0x5956_5442;
const OPEN_MAGIC: usize = 0x5956_4F50;
const SEND_MS: u32 = 2000;

/// Gives the frame the application's identity; call before the first window.
pub(super) fn init() {
    frame::set_identity(FrameIdentity {
        window_class: CLASS,
        ghost_class: "YpoLite.YView.TabGhost",
        carry_magic: CARRY_MAGIC,
        hover_message: WM_TAB_HOVER,
        anim_timer: ANIM_TIMER,
        quick_jump: false,
        menu_button: true,
        system_items: Vec::new,
        tab_icon,
    });
}

/// A folder browsed, or a picture.
fn tab_icon(_path: &str, key: u64, _dark: bool, _size: i32) -> TabIcon {
    let glyph = if key == 1 { "\u{E8B7}" } else { "\u{E8B9}" };
    TabIcon {
        glyph: glyph.to_string(),
        color: None,
        image: None,
    }
}

/// Gives `path` to a window already open, for a tab there: whether one took
/// it.
pub(super) fn hand_over(path: &Path) -> bool {
    let Some(target) = single_instance::window_of_this_program(CLASS) else {
        return false;
    };
    // This process's current folder is not the other's.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let bytes = path.to_string_lossy().into_owned().into_bytes();
    single_instance::send_data(target, OPEN_MAGIC, &bytes, SEND_MS)
}

impl App {
    /// The height of the title bar over the picture; none in full screen.
    pub(super) fn top(&self) -> i32 {
        if self.full.is_some() {
            0
        } else {
            self.frame.chrome_height() + self.toolbar_height()
        }
    }

    /// A mouse message's point, from the top of what is under the title bar.
    pub(super) fn content_point(&self, hwnd: HWND, lparam: LPARAM) -> (i32, i32) {
        let (x, y) = window::lparam_point(lparam);
        (x - self.side_width(hwnd), y - self.top())
    }

    /// The messages of the title bar and of other processes; `None` leaves
    /// them to the window.
    pub(super) fn chrome_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let full = self.full.is_some();
        // Covering the screen, the window has no frame at all.
        if full && matches!(msg, WM_NCCALCSIZE | WM_NCHITTEST) {
            return None;
        }
        if let Some(result) = self.frame.handle(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        let done = Some(LRESULT(0));
        match msg {
            WM_CREATE => {
                self.frame.attach(hwnd);
                self.frame.set_dark(hwnd, self.dark);
                self.tip = TabTip::new(hwnd);
                self.sync_tabs(hwnd);
                done
            }
            WM_TIMER if wparam.0 == ANIM_TIMER => {
                self.frame.animation_step(hwnd);
                done
            }
            WM_TAB_HOVER => {
                self.frame.set_incoming(hwnd, wparam.0, lparam.0 as i32);
                done
            }
            WM_COPYDATA => Some(LRESULT(isize::from(self.copy_data(hwnd, lparam)))),
            WM_OPEN_TAB => {
                // SAFETY: posted by `copy_data` with a `PathBuf`, taken once.
                let path = unsafe { window::take_box::<PathBuf>(lparam) };
                // SAFETY: a plain query on our own window.
                if unsafe { IsIconic(hwnd) }.as_bool() {
                    window::show(hwnd, SW_RESTORE);
                }
                window::set_foreground(hwnd);
                self.open_in_tab(hwnd, &path);
                done
            }
            WM_NOTIFY => self.tip_notify(lparam),
            _ if full => None,
            _ => self.strip_message(hwnd, msg, wparam, lparam),
        }
    }

    /// The mouse and keys on the strip.
    fn strip_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let (x, y) = window::lparam_point(lparam);
        match msg {
            WM_MOUSEMOVE => {
                self.frame.mouse_move(hwnd, x, y);
                self.relay_tip(hwnd, msg, wparam, lparam);
                // A picture dragged goes on under the strip.
                None
            }
            WM_MOUSELEAVE => {
                self.frame.mouse_leave(hwnd);
                None
            }
            WM_LBUTTONDOWN => {
                self.relay_tip(hwnd, msg, wparam, lparam);
                let taken = self.frame.button_down(hwnd, x, y);
                self.take_strip_event(hwnd);
                // The rows of the strip with nothing on them are not the
                // picture's either.
                (taken || y < self.top()).then_some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                self.relay_tip(hwnd, msg, wparam, lparam);
                self.frame.button_up(hwnd, x, y);
                self.take_strip_event(hwnd);
                None
            }
            WM_RBUTTONDOWN => {
                self.relay_tip(hwnd, msg, wparam, lparam);
                None
            }
            // Below the strip, the system turns it into `WM_CONTEXTMENU`.
            WM_RBUTTONUP if y < self.top() => {
                self.frame.right_up(hwnd, x, y);
                self.take_strip_event(hwnd);
                Some(LRESULT(0))
            }
            WM_MBUTTONUP => {
                if y < self.top() {
                    self.frame.middle_up(hwnd, x, y);
                    self.take_strip_event(hwnd);
                } else if let Some(file) = self.tile_file(hwnd, self.content_point(hwnd, lparam)) {
                    if self.gallery.browsing {
                        self.open_path(hwnd, file, self.config.middle_click_new_tab);
                    } else if formats::is_picture(file.as_os_str()) {
                        self.add_tab(hwnd, Page::of(file), false);
                    }
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                // The wheel's point is on the screen.
                let at = window::to_client(hwnd, POINT { x, y });
                let delta = window::hiword(wparam.0) as i16;
                self.frame
                    .wheel(hwnd, delta, at.x, at.y)
                    .then_some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                self.frame.capture_lost(hwnd, lparam.0);
                None
            }
            WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) && frame::dragging() => {
                self.frame.cancel_drag(hwnd);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn copy_data(&mut self, hwnd: HWND, lparam: LPARAM) -> bool {
        // SAFETY: the lParam of the WM_COPYDATA being handled.
        if let Some(sent) = unsafe { carry::received(lparam) } {
            return self.receive_tab(hwnd, &sent);
        }
        // SAFETY: as above.
        let Some(bytes) = (unsafe { single_instance::received_data(lparam, OPEN_MAGIC) }) else {
            return false;
        };
        let path = PathBuf::from(String::from_utf8_lossy(&bytes).into_owned());
        // Answered at once: the other process waits.
        window::post_box(hwnd, WM_OPEN_TAB, WPARAM(0), path).is_ok()
    }

    /// A tab's tooltip: its path.
    fn relay_tip(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        let dark = self.dark;
        let Some(tip) = &mut self.tip else {
            return;
        };
        let (tab, text) = self
            .frame
            .hovered_tab()
            .map_or((None, String::new()), |(tab, text)| (Some(tab), text));
        tip.set_dark(dark);
        tip.set_area(self.frame.tabs_area(hwnd));
        tip.hover(tab, &text);
        tip.relay(msg, wparam, lparam);
    }

    /// The tip asks for its text.
    fn tip_notify(&self, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        let tip = self.tip.as_ref().filter(|t| t.is(header.hwndFrom))?;
        if header.code == TTN_GETDISPINFOW {
            // SAFETY: the structure that goes with this code.
            unsafe { tip.answer(lparam) };
        }
        Some(LRESULT(0))
    }
}
