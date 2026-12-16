//! Read-only documents and followed files: switching them, and looking at the
//! followed ones on a timer.

use windows::Win32::Foundation::HWND;
use y_core::window;

use super::{App, FOLLOW_MS, FOLLOW_TIMER};

impl App {
    /// Says `message` in the status bar.
    pub(crate) fn say(&mut self, message: String) {
        self.notice = Some(message);
    }

    pub(super) fn toggle_read_only(&mut self, hwnd: HWND) {
        let Some(view) = self.editor().map(|e| e.view_mut()) else {
            return;
        };
        // As the menus say: not while the file is followed.
        if view.is_following() {
            self.notice = Some("Stop following the file first".to_string());
            window::invalidate(hwnd, None);
            return;
        }
        let read_only = !view.is_read_only();
        if let Err(message) = view.set_read_only(read_only) {
            self.notice = Some(message);
        }
        window::invalidate(hwnd, None);
    }

    pub(super) fn toggle_follow(&mut self, hwnd: HWND) {
        let Some(view) = self.editor().map(|e| e.view_mut()) else {
            return;
        };
        if view.is_following() {
            view.stop_follow();
        } else {
            match view.start_follow() {
                Ok(()) => window::set_timer(hwnd, FOLLOW_TIMER, FOLLOW_MS),
                Err(message) => self.notice = Some(message),
            }
        }
        // What was added before the first look is to be shown.
        self.changed(hwnd);
    }

    /// Takes what the followed files got; the timer stops with the last.
    pub(super) fn poll_followed(&mut self, hwnd: HWND) {
        let (mut following, mut shown_changed) = (false, false);
        for (index, document) in self.documents.iter_mut().enumerate() {
            let Some(view) = document.view_mut() else {
                continue;
            };
            shown_changed |= view.poll_follow() && index == self.active;
            following |= view.is_following();
        }
        if !following {
            window::kill_timer(hwnd, FOLLOW_TIMER);
        }
        if shown_changed {
            self.changed(hwnd);
            self.start_counting_timer(hwnd);
        }
    }
}
