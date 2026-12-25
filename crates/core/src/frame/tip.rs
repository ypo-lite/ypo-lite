//! The tooltip of the strip's tabs: one native tooltip control covering the
//! strip (or another area the app gives it), whose text is asked for
//! (`TTN_GETDISPINFOW`) when it is about to show, so it is the hovered tab's;
//! moving to another tab hides it so it shows again with the new text. The
//! mouse messages of the window are relayed to it by hand
//! (`TTM_RELAYEVENT`).

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    NMHDR, NMTTDISPINFOW, SetWindowTheme, TTF_TRANSPARENT, TTM_ADDTOOLW, TTM_NEWTOOLRECTW, TTM_POP,
    TTM_RELAYEVENT, TTM_SETMAXTIPWIDTH, TTN_GETDISPINFOW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{MSG, SendMessageW, WM_THEMECHANGED};
use windows::core::{PCWSTR, PWSTR};

use super::Frame;
use crate::window::{Control, wide};

/// `LPSTR_TEXTCALLBACKW`: "ask me for the text".
const TEXT_CALLBACK: PCWSTR = PCWSTR(-1isize as *const u16);

pub struct TabTip {
    hwnd: HWND,
    owner: HWND,
    /// The text to show for what is under the pointer (NUL-terminated).
    text: Vec<u16>,
    /// The tab the text is for.
    tab: Option<usize>,
    /// The look last asked for.
    dark: Option<bool>,
}

impl TabTip {
    pub fn new(owner: HWND) -> Option<Self> {
        let hwnd = Control::tooltip(owner, TTS_ALWAYSTIP | TTS_NOPREFIX)
            .create()
            .ok()?;
        // Several lines: a width makes the control break at the newlines.
        // SAFETY: a plain message to our own control.
        unsafe { SendMessageW(hwnd, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(600))) };
        let tip = Self {
            hwnd,
            owner,
            text: vec![0],
            tab: None,
            dark: None,
        };
        let info = tip.info(RECT::default());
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

    fn info(&self, rect: RECT) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRANSPARENT,
            hwnd: self.owner,
            uId: 1,
            rect,
            lpszText: PWSTR(TEXT_CALLBACK.0 as *mut u16),
            ..Default::default()
        }
    }

    /// The control itself, for a theme that needs more than [`Self::set_dark`].
    pub fn window(&self) -> HWND {
        self.hwnd
    }

    /// The dark or light look. Nothing is sent when it is the one already set.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark.replace(dark) == Some(dark) {
            return;
        }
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

    /// The area the tooltip covers (client coordinates).
    pub fn set_area(&self, area: RECT) {
        let info = self.info(area);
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

    /// The pointer is over `tab` (with this text), or over none. Moving to
    /// another hides the tip, so it comes back with the new text.
    pub fn hover(&mut self, tab: Option<usize>, text: &str) {
        let text = wide(text);
        if self.tab == tab && self.text == text {
            return;
        }
        self.tab = tab;
        self.text = text;
        // SAFETY: a plain message to our own control.
        unsafe { SendMessageW(self.hwnd, TTM_POP, None, None) };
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

    /// A mouse message of the window, for the tip of `frame`'s tabs: it is told
    /// which is under the pointer, and decides when to show or hide.
    pub fn relay_tabs(&mut self, frame: &Frame, message: u32, wparam: WPARAM, lparam: LPARAM) {
        let (tab, text) = frame
            .hovered_tab()
            .map_or((None, String::new()), |(tab, text)| (Some(tab), text));
        self.set_dark(frame.is_dark());
        self.set_area(frame.tabs_area(self.owner));
        self.hover(tab, &text);
        self.relay(message, wparam, lparam);
    }

    /// `WM_NOTIFY`: answers if it is this tip's, asking for its text or not;
    /// `false` if it is another control's.
    ///
    /// # Safety
    /// `lparam` must be that of a `WM_NOTIFY`.
    pub unsafe fn on_notify(&self, lparam: LPARAM) -> bool {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if !self.is(header.hwndFrom) {
            return false;
        }
        if header.code == TTN_GETDISPINFOW {
            // SAFETY: the structure that goes with this code.
            unsafe { self.answer(lparam) };
        }
        true
    }

    /// Whether `hwnd` is the tooltip control (a `WM_NOTIFY` from it).
    pub fn is(&self, hwnd: HWND) -> bool {
        hwnd == self.hwnd
    }

    /// Answers `TTN_GETDISPINFOW`: the text of what is hovered.
    ///
    /// # Safety
    /// `lparam` must be the `NMTTDISPINFOW` of that notification.
    pub unsafe fn answer(&self, lparam: LPARAM) {
        // SAFETY: by the contract above; our buffer outlives the tooltip's use.
        let info = unsafe { &mut *(lparam.0 as *mut NMTTDISPINFOW) };
        info.lpszText = PWSTR(self.text.as_ptr() as *mut u16);
    }
}
