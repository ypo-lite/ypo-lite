//! Reading a file again, and noticing that it was changed by another program.
//! The dialogs that choose a file are in [`super::dialogs`].

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use y_core::dialog;
use y_core::window;
use y_text::encoding::Encoding;
use y_textedit::TextView;

use super::content::Content;
use super::{App, Document};
use crate::commands::Command;
use crate::identity::WM_RELOAD_CONFIRMED;
use crate::preview::Page;

impl App {
    /// Reads the active document's file again, in `encoding`.
    pub(super) fn reopen(&mut self, hwnd: HWND, encoding: Encoding) {
        self.read_again(hwnd, self.active, Some(encoding));
    }

    /// Reads the file of tab `index` again, asking first if that loses
    /// changes.
    pub(super) fn read_again(&mut self, hwnd: HWND, index: usize, encoding: Option<Encoding>) {
        let Some(document) = self.documents.get(index) else {
            return;
        };
        let Some(view) = document.view() else {
            return;
        };
        // What the message carries of the encoding: 0 for the one found.
        let code = encoding.map_or(0, |e| Command::Reopen(e).code());
        if view.path().is_none() || !view.is_modified() {
            self.reload_now(hwnd, index, code);
            return;
        }
        let question = format!(
            "{} has changes that are not saved. Reload anyway?",
            document.title
        );
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            if dialog::confirm_warning(hwnd, &question, crate::identity::names::get().title) {
                window::post(
                    hwnd,
                    WM_RELOAD_CONFIRMED,
                    WPARAM(index),
                    LPARAM(code as isize),
                );
            }
        });
    }

    pub(super) fn reload_now(&mut self, hwnd: HWND, index: usize, code: usize) {
        let Some(document) = self.documents.get_mut(index) else {
            return;
        };
        let Content::Text(text) = &mut document.content else {
            return;
        };
        let view = text.view.view_mut();
        let read = match Command::from_code(code) {
            Some(Command::Reopen(encoding)) => view.reopen(encoding),
            _ => view.reload(),
        };
        match read {
            Ok(()) => {
                // The new text may carry the revision of the old one: the
                // preview would not cut it again.
                text.page = Page::default();
                self.notice = Some(format!("Reloaded {}", document.title));
                self.restore_bookmarks(index);
            }
            Err(message) => self.notice = Some(format!("Not reloaded: {message}")),
        }
        self.start_counting_timer(hwnd);
        self.changed(hwnd);
    }

    /// Looks whether the active document's file was changed by another
    /// program: the status bar says so.
    pub(super) fn check_disk(&mut self, hwnd: HWND) {
        if self
            .documents
            .get_mut(self.active)
            .and_then(Document::view_mut)
            .is_some_and(TextView::check_disk)
        {
            window::invalidate(hwnd, None);
        }
    }
}
