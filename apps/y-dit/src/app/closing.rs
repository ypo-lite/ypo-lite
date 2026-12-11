//! Closing with unsaved changes: Save, Don't save or Cancel, a document at a
//! time, its tab shown. The question is a modal dialog, so it is asked once
//! the message is done and the answer posted back ([`WM_CLOSE_ANSWER`]); a
//! save takes a while, so what was asked for goes on when it ends.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{WM_APP, WM_CLOSE};
use y_core::dialog::{self, SaveChoice};
use y_core::frame::StripEvent;
use y_core::window;

use super::App;

/// The answer to the question: the document's id, then the choice.
pub(super) const WM_CLOSE_ANSWER: u32 = WM_APP + 40;

/// What was answered about a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Closing {
    #[default]
    No,
    /// Its tab closes once it is saved.
    AfterSave,
    /// The window may close without it, as it was at this revision.
    Discarded(u64),
}

impl App {
    /// The tab `index` is to be closed.
    pub(super) fn close_tab(&mut self, hwnd: HWND, index: usize) {
        let Some(document) = self.documents.get_mut(index) else {
            return;
        };
        // A session being loaded takes the pinned ones too.
        if document.pinned && self.keeping.loading.is_none() {
            self.notice = Some("Unpin the tab to close it".to_string());
            return;
        }
        let view = document.view.view();
        if !view.is_modified() {
            self.remove_tab(hwnd, index);
        } else if view.is_saving() {
            document.closing = Closing::AfterSave;
        } else {
            // The question is about what is shown.
            self.active = index;
            self.ask_to_save(hwnd, index);
        }
    }

    /// Closes the tabs of the documents `ids`, one question after the other.
    /// With `keep_window`, the last tab gives way to a new document.
    pub(super) fn close_many(&mut self, hwnd: HWND, mut ids: Vec<usize>, keep_window: bool) {
        ids.reverse();
        self.tabs.queue = ids;
        self.tabs.keep_window = keep_window;
        self.continue_closing(hwnd);
    }

    /// Goes on with [`App::close_many`] until a question or a save is to be
    /// waited for.
    fn continue_closing(&mut self, hwnd: HWND) {
        let waiting = |app: &Self| {
            app.asking || app.documents.iter().any(|d| d.closing == Closing::AfterSave)
        };
        while !waiting(self) {
            let Some(id) = self.tabs.queue.pop() else {
                self.tabs.keep_window = false;
                self.finish_loading(hwnd);
                return;
            };
            if let Some(index) = self.index_of(id) {
                self.close_tab(hwnd, index);
                self.after_tabs_changed(hwnd);
            }
        }
    }

    /// The window is to be closed: `false` while there is a question to ask
    /// or a save to wait for.
    pub(super) fn may_close(&mut self, hwnd: HWND) -> bool {
        if self.asking {
            return false;
        }
        // With the session kept, nothing is asked: it all comes back.
        if self.config.restore_session && self.keeping.primary {
            let saving = self.documents.iter().any(|d| d.view.view().is_saving());
            if saving {
                self.quitting = true;
                return false;
            }
            if self.write_session() {
                return true;
            }
        }
        let unanswered = self.documents.iter().position(|d| {
            let view = d.view.view();
            view.is_modified()
                && !view.is_saving()
                && d.closing != Closing::Discarded(view.revision())
        });
        if let Some(index) = unanswered {
            self.quitting = true;
            self.on_strip_event(hwnd, StripEvent::Activate(index));
            self.ask_to_save(hwnd, index);
            return false;
        }
        let saving = self.documents.iter().any(|d| d.view.view().is_saving());
        self.quitting = saving;
        if !saving && !self.config.restore_session {
            self.forget_session();
        }
        !saving
    }

    fn ask_to_save(&mut self, hwnd: HWND, index: usize) {
        let Some(document) = self.documents.get(index) else {
            return;
        };
        let question = format!("Save the changes to {}?", document.title);
        let (id, window) = (document.id, hwnd.0 as isize);
        self.asking = true;
        window::invalidate(hwnd, None);
        window::defer(move || {
            let hwnd = HWND(window as _);
            let choice = dialog::ask_save(hwnd, &question, "y-dit");
            window::post(hwnd, WM_CLOSE_ANSWER, WPARAM(id), LPARAM(choice as isize));
        });
    }

    pub(super) fn on_close_answer(&mut self, hwnd: HWND, id: usize, choice: isize) {
        self.asking = false;
        let Some(index) = self.documents.iter().position(|d| d.id == id) else {
            return;
        };
        if choice == SaveChoice::Save as isize {
            self.active = index;
            if !self.quitting {
                self.documents[index].closing = Closing::AfterSave;
            }
            self.save_tab(hwnd, index);
        } else if choice == SaveChoice::Discard as isize {
            if self.quitting {
                let revision = self.documents[index].view.view().revision();
                self.documents[index].closing = Closing::Discarded(revision);
                window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            } else {
                self.remove_tab(hwnd, index);
                self.after_tabs_changed(hwnd);
                self.continue_closing(hwnd);
            }
        } else {
            self.abort_close();
        }
    }

    /// Nothing is to be closed any more: Cancel, or a save that did not
    /// happen.
    pub(super) fn abort_close(&mut self) {
        self.quitting = false;
        self.keeping.loading = None;
        self.tabs.queue.clear();
        self.tabs.keep_window = false;
        for document in &mut self.documents {
            document.closing = Closing::No;
        }
    }

    /// Saves have ended (`failed`: one did not work): goes on with what
    /// waited for them.
    pub(super) fn close_after_saves(&mut self, hwnd: HWND, failed: bool) {
        if failed {
            self.abort_close();
            return;
        }
        let done =
            |d: &super::Document| d.closing == Closing::AfterSave && !d.view.view().is_modified();
        while let Some(index) = self.documents.iter().position(done) {
            self.remove_tab(hwnd, index);
            self.after_tabs_changed(hwnd);
        }
        self.continue_closing(hwnd);
        if self.quitting && !self.documents.iter().any(|d| d.view.view().is_saving()) {
            window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Takes the tab `index` away; the window closes with the last one, except
    /// under "Close all".
    fn remove_tab(&mut self, hwnd: HWND, index: usize) {
        let document = self.documents.remove(index);
        let view = document.view.view();
        if let Some(path) = view.path() {
            self.tabs.remember(path.to_path_buf(), view.caret_offset());
            self.note_recent(path);
        }
        if self.documents.is_empty() && self.tabs.keep_window {
            self.add_document();
        } else if self.documents.is_empty() {
            window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        } else if index < self.active || self.active >= self.documents.len() {
            self.active = self.active.saturating_sub(1);
        }
    }
}
