//! The tooltip of the tabs: the document's path (and its name for a pinned
//! tab, which shows none).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};

use super::App;

impl App {
    /// A mouse message of the window, for the three tooltips: the tabs', the
    /// toolbar's and the clipboard panel's.
    pub(super) fn relay_tips(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        self.relay_tip(msg, wparam, lparam);
        self.relay_toolbar_tip(hwnd, msg, wparam, lparam);
        self.relay_panel_tip(hwnd, msg, wparam, lparam);
    }

    /// A mouse message of the window: the tip is told what is under the
    /// pointer, and decides when to show or hide.
    pub(super) fn relay_tip(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        if let Some(tip) = &mut self.tip {
            tip.relay_tabs(&self.frame, msg, wparam, lparam);
        }
    }

    /// `WM_NOTIFY`: the tip asks for its text. `None`: not ours.
    pub(super) fn on_tip_notify(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        // The tabs' tip, the toolbar's or the clipboard panel's.
        [&self.tip, &self.toolbar.tip, &self.clipboard.tip]
            .into_iter()
            .flatten()
            // SAFETY: the `lParam` of the WM_NOTIFY being handled.
            .any(|tip| unsafe { tip.on_notify(lparam) })
            .then_some(LRESULT(0))
    }
}
