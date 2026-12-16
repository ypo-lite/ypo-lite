//! The editor's own messages: what its dialogs, cards and workers post back,
//! and what another window or another start asks.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};

use super::App;
use super::closing::WM_CLOSE_ANSWER;
use crate::identity::{
    WM_ASKED, WM_FIND_ACTION, WM_FIND_KEY, WM_IMAGE_PICKED, WM_MENU_DONE, WM_OPEN_PICKED,
    WM_PALETTE_DONE, WM_RELOAD_CONFIRMED, WM_SAVE_PICKED, WM_SEARCH, WM_TAB_HOVER, WM_TABLE_CLOSE,
    WM_TABLE_PICKED, WM_ZOOM_CLOSE, WM_ZOOM_SET,
};

impl App {
    /// `None` for a message that is not one of these.
    pub(super) fn on_own_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CLOSE_ANSWER => self.on_close_answer(hwnd, wparam.0, lparam.0),
            WM_MENU_DONE => self.on_menu_choice(hwnd, wparam.0 as u32),
            WM_OPEN_PICKED => self.on_open_picked(hwnd),
            WM_SAVE_PICKED => self.on_save_picked(hwnd, wparam.0),
            WM_IMAGE_PICKED => self.on_image_picked(hwnd),
            WM_RELOAD_CONFIRMED => self.reload_now(hwnd, wparam.0, lparam.0 as usize),
            WM_SEARCH => self.on_search(hwnd),
            WM_FIND_ACTION => self.on_find_action(hwnd, wparam.0),
            // Sent, not posted: the box waits to know.
            WM_FIND_KEY => {
                let taken = self.on_find_key(hwnd, wparam.0 as u16, lparam.0 as usize);
                return Some(LRESULT(isize::from(taken)));
            }
            WM_PALETTE_DONE => self.on_palette_done(hwnd, wparam.0),
            WM_TABLE_PICKED => self.on_table_picked(hwnd, wparam.0, lparam.0 as usize),
            WM_TABLE_CLOSE => self.on_table_close(hwnd, wparam.0),
            WM_ZOOM_SET => self.zoom_to(hwnd, wparam.0 as u32),
            WM_ZOOM_CLOSE => self.on_zoom_close(hwnd, wparam.0),
            // A tab of another window is held over the strip.
            WM_TAB_HOVER => self.frame.set_incoming(hwnd, wparam.0, lparam.0 as i32),
            WM_ASKED => self.on_asked(hwnd),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
