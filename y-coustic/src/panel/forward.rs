//! The panel's window procedure: turns the few messages that matter into
//! posts to the owner.

use super::*;

/// The panel's window procedure: turns the few messages that matter into
/// posts to the owner. See the module doc.
pub(super) struct Forwarder {
    pub(super) owner: HWND,
    pub(super) generation: usize,
    /// The size shown now, to tell a click outside (while the mouse is
    /// captured) from one on the panel.
    pub(super) size: Rc<Cell<(i32, i32)>>,
    /// True while the panel waits for a click to take the focus.
    pub(super) awaiting: Rc<Cell<bool>>,
    /// The click that took the focus must not also act on a row.
    pub(super) swallow_release: bool,
}

impl Forwarder {
    fn post(&self, msg: u32, lparam: isize) {
        post(self.owner, msg, WPARAM(self.generation), LPARAM(lparam));
    }

    fn shift_held() -> isize {
        if unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0 {
            MOD_SHIFT
        } else {
            0
        }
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
                    WM_PANEL_KEY,
                    (wparam.0 as isize & 0xFFFF) | (Self::shift_held() << 16),
                );
                Some(LRESULT(0))
            }
            // Alt+letter has no menu to open here; swallowing the character it
            // makes spares a beep.
            WM_SYSCHAR => Some(LRESULT(0)),
            // Alt held: ours to read, not to swallow (Alt+F4 keeps its meaning).
            WM_SYSKEYDOWN => {
                self.post(
                    WM_PANEL_KEY,
                    (wparam.0 as isize & 0xFFFF) | (Self::shift_held() << 16),
                );
                None
            }
            // The volume keys, when Windows turned them into commands.
            WM_APPCOMMAND => {
                let command = ((lparam.0 >> 16) & 0x0FFF) as u32;
                let key = match command {
                    8 => VK_VOLUME_MUTE,
                    9 => VK_VOLUME_DOWN,
                    10 => VK_VOLUME_UP,
                    _ => return None,
                };
                self.post(WM_PANEL_KEY, key.0 as isize);
                Some(LRESULT(1))
            }

            // Focus lost: a click outside, Alt+Tab, another window in front.
            WM_KILLFOCUS => {
                self.post(WM_PANEL_CLOSE, 0);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                self.awaiting.set(false);
                self.post(WM_PANEL_FOCUSED, 0);
                None
            }

            // While waiting for a click to take the focus, the mouse is captured:
            // a click on the panel takes it, one outside closes.
            WM_LBUTTONDOWN if self.awaiting.get() && unsafe { GetCapture() } == hwnd => {
                let (x, y) = (
                    (lparam.0 & 0xFFFF) as i16 as i32,
                    ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                );
                let (width, height) = self.size.get();
                let _ = unsafe { ReleaseCapture() };
                self.awaiting.set(false);
                if (0..width).contains(&x) && (0..height).contains(&y) {
                    self.swallow_release = true;
                    let _ = unsafe { SetForegroundWindow(hwnd) };
                    // Refused when the window is gone or disabled: nothing to do then.
                    let _ = unsafe { SetFocus(Some(hwnd)) };
                } else {
                    self.post(WM_PANEL_CLOSE, 0);
                }
                Some(LRESULT(0))
            }

            // The button is captured for the length of a press, so a drag that
            // leaves the panel keeps reporting.
            WM_LBUTTONDOWN => {
                let _ = unsafe { SetCapture(hwnd) };
                self.post(WM_PANEL_DOWN, lparam.0);
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                if unsafe { GetCapture() } == hwnd {
                    self.post(WM_PANEL_MOVE, lparam.0);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                if unsafe { GetCapture() } == hwnd {
                    let _ = unsafe { ReleaseCapture() };
                }
                if std::mem::take(&mut self.swallow_release) {
                    return Some(LRESULT(0));
                }
                self.post(WM_PANEL_UP, lparam.0);
                Some(LRESULT(0))
            }
            WM_MBUTTONUP => {
                self.post(WM_PANEL_MIDDLE, lparam.0);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                // The position of a wheel message is the screen's.
                let mut at = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                let delta = (wparam.0 >> 16) as i16;
                let packed = (at.x as i16 as u16 as isize)
                    | ((at.y as i16 as u16 as isize) << 16)
                    | (isize::from(delta) << 32);
                self.post(WM_PANEL_WHEEL, packed);
                Some(LRESULT(0))
            }

            _ => None,
        }
    }
}
