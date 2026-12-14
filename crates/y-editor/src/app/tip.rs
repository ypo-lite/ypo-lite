//! The tooltip of the tabs: the document's path (and its name for a pinned
//! tab, which shows none).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::{NMHDR, TTN_GETDISPINFOW};

use super::App;

impl App {
    /// A mouse message of the window, for the three tooltips: the tabs', the
    /// toolbar's and the clipboard panel's.
    pub(super) fn relay_tips(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        self.relay_tip(hwnd, msg, wparam, lparam);
        self.relay_toolbar_tip(hwnd, msg, wparam, lparam);
        self.relay_panel_tip(hwnd, msg, wparam, lparam);
    }

    /// A mouse message of the window: the tip is told what is under the
    /// pointer, and decides when to show or hide.
    pub(super) fn relay_tip(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        let dark = self.frame.is_dark();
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

    /// `WM_NOTIFY`: the tip asks for its text. `None`: not ours.
    pub(super) fn on_tip_notify(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        // The tabs' tip, the toolbar's or the clipboard panel's.
        let tip = [&self.tip, &self.toolbar.tip, &self.clipboard.tip]
            .into_iter()
            .flatten()
            .find(|t| t.is(header.hwndFrom))?;
        if header.code == TTN_GETDISPINFOW {
            // SAFETY: the structure that goes with this code.
            unsafe { tip.answer(lparam) };
        }
        Some(LRESULT(0))
    }
}
