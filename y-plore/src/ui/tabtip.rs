//! The tooltip of a tab: its folder's full path; and of the status bar's
//! View button: the size, spacing and sort. One native tooltip control
//! covering the strip, or the button while the pointer is on it; the text is asked for (`TTN_GETDISPINFOW`) when it is
//! about to show, so it is the hovered tab's, and moving to another tab hides
//! it so it shows again with the new text. The mouse messages of the window
//! are relayed to it by hand (`TTM_RELAYEVENT`).

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    NMTTDISPINFOW, SetWindowTheme, TOOLTIPS_CLASSW, TTF_TRANSPARENT, TTM_ADDTOOLW,
    TTM_NEWTOOLRECTW, TTM_POP, TTM_RELAYEVENT, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, MSG, SendMessageW, WINDOW_EX_STYLE, WM_THEMECHANGED, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::PCWSTR;
use y_plore::controls::dark::UxDark;
use y_plore::controls::text::wide;

/// What [`TabTip::hover`] is given for the View button, as its "tab".
pub const VIEW_BUTTON: usize = usize::MAX;

/// `LPSTR_TEXTCALLBACKW`: "ask me for the text".
const TEXT_CALLBACK: PCWSTR = PCWSTR(-1isize as *const u16);

pub struct TabTip {
    hwnd: HWND,
    owner: HWND,
    /// The text to show for the tab under the pointer (NUL-terminated).
    text: Vec<u16>,
    /// The tab the text is for, or [`VIEW_BUTTON`].
    tab: Option<usize>,
}

impl TabTip {
    pub fn new(owner: HWND) -> Option<Self> {
        // SAFETY: a tooltip window owned by our window.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WINDOW_EX_STYLE(0),
                TOOLTIPS_CLASSW,
                PCWSTR::null(),
                WS_POPUP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                        TTS_ALWAYSTIP | TTS_NOPREFIX,
                    ),
                0,
                0,
                0,
                0,
                Some(owner),
                None,
                None,
                None,
            )
        }
        .ok()?;
        // Several lines (the View button's): a width makes the control break
        // at the newlines.
        // SAFETY: a plain message to our own control.
        unsafe {
            SendMessageW(
                hwnd,
                windows::Win32::UI::Controls::TTM_SETMAXTIPWIDTH,
                None,
                Some(LPARAM(600)),
            );
        }
        let tip = Self {
            hwnd,
            owner,
            text: vec![0],
            tab: None,
        };
        let info = tip.info(RECT::default(), TEXT_CALLBACK);
        // SAFETY: a valid TTTOOLINFOW; the control copies what it needs.
        unsafe {
            SendMessageW(
                hwnd,
                TTM_ADDTOOLW,
                None,
                Some(LPARAM(&info as *const _ as isize)),
            );
        }
        Some(tip)
    }

    fn info(&self, rect: RECT, text: PCWSTR) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRANSPARENT,
            hwnd: self.owner,
            uId: 1,
            rect,
            lpszText: windows::core::PWSTR(text.0 as *mut u16),
            ..Default::default()
        }
    }

    /// The tooltip follows the system's dark or light look.
    pub fn apply_theme(&self, ux: &UxDark, dark: bool) {
        ux.allow_for_window(self.hwnd, dark);
        let name = wide(if dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        // SAFETY: our own control; a NUL-terminated name.
        unsafe {
            let _ = SetWindowTheme(self.hwnd, PCWSTR(name.as_ptr()), PCWSTR::null());
            SendMessageW(self.hwnd, WM_THEMECHANGED, None, None);
        }
    }

    /// The area the tooltip covers (client coordinates): the strip's tabs,
    /// or the View button.
    pub fn set_area(&self, area: RECT) {
        let info = self.info(area, TEXT_CALLBACK);
        // SAFETY: a valid TTTOOLINFOW.
        unsafe {
            SendMessageW(
                self.hwnd,
                TTM_NEWTOOLRECTW,
                None,
                Some(LPARAM(&info as *const _ as isize)),
            );
        }
    }

    /// The pointer is over `tab` (with this path; the View button with its
    /// tip), or over none. Moving to another hides the tip, so it comes back
    /// with the new text.
    pub fn hover(&mut self, tab: Option<usize>, path: &str) {
        let text = wide(path);
        if self.tab == tab && self.text == text {
            return;
        }
        self.tab = tab;
        self.text = text;
        // SAFETY: a plain message to our own control.
        unsafe {
            SendMessageW(self.hwnd, TTM_POP, None, None);
        }
    }

    /// Hands a mouse message of the owner to the tooltip, which decides when
    /// to show or hide.
    pub fn relay(&self, message: u32, wparam: WPARAM, lparam: LPARAM) {
        let msg = MSG {
            hwnd: self.owner,
            message,
            wParam: wparam,
            lParam: lparam,
            ..Default::default()
        };
        // SAFETY: a valid MSG for the length of the call.
        unsafe {
            SendMessageW(
                self.hwnd,
                TTM_RELAYEVENT,
                None,
                Some(LPARAM(&msg as *const _ as isize)),
            );
        }
    }

    /// Whether `hwnd` is the tooltip control (a `WM_NOTIFY` from it).
    pub fn is(&self, hwnd: HWND) -> bool {
        hwnd == self.hwnd
    }

    /// Answers `TTN_GETDISPINFOW`: the text of the hovered tab.
    ///
    /// # Safety
    /// `lparam` must be the `NMTTDISPINFOW` of that notification.
    pub unsafe fn answer(&self, lparam: LPARAM) {
        // SAFETY: by the contract above; our buffer outlives the tooltip's use.
        let info = unsafe { &mut *(lparam.0 as *mut NMTTDISPINFOW) };
        info.lpszText = windows::core::PWSTR(self.text.as_ptr() as *mut u16);
    }
}
