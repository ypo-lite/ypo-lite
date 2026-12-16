//! Closing with unsaved changes: Save, Don't save or Cancel, a document at a
//! time, its tab shown. The question is a modal dialog, so it is asked once
//! the message is done and the answer posted back ([`WM_CLOSE_ANSWER`]); a
//! save takes a while, so what was asked for goes on when it ends.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use windows::core::w;
use y_core::dialog::{self, SaveChoice};
use y_core::frame::StripEvent;
use y_core::window;
use y_textedit::TextView;

use super::{App, Document};
pub(super) use crate::identity::WM_CLOSE_ANSWER;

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

/// The window closing, a document at a time.
#[derive(Default)]
pub(super) struct Quit {
    pub(super) going: bool,
    /// A question about a document is on screen.
    pub(super) asking: bool,
}

impl App {
    /// The tab `index` is to be closed.
    pub(super) fn close_tab(&mut self, hwnd: HWND, index: usize) {
        let Some(document) = self.documents.get_mut(index) else {
            return;
        };
        if document.fixed {
            return;
        }
        // A session being loaded takes the pinned ones too.
        if document.pinned && self.sessions.loading.is_none() {
            self.notice = Some("Unpin the tab to close it".to_string());
            return;
        }
        if !document.is_modified() {
            self.remove_tab(hwnd, index);
        } else if document.is_saving() {
            document.set_closing(Closing::AfterSave);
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
            app.quit.asking
                || app
                    .documents
                    .iter()
                    .any(|d| d.closing() == Closing::AfterSave)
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

    /// Windows is about to shut down or log off: `false` if unsaved text
    /// would be lost, the session not keeping it.
    pub(super) fn may_end_session(&mut self, hwnd: HWND) -> bool {
        let unsaved = self.documents.iter().any(|d| {
            d.view().is_some_and(|view| {
                view.is_modified() && d.closing() != Closing::Discarded(view.revision())
            })
        });
        if !unsaved || self.write_session() {
            return true;
        }
        // SAFETY: the window is ours and the text is a constant.
        let told = unsafe { ShutdownBlockReasonCreate(hwnd, w!("Unsaved text")) };
        if let Err(error) = told {
            self.notice = Some(format!("Windows was not told why: {error}"));
        }
        window::invalidate(hwnd, None);
        false
    }

    /// The window is to be closed: `false` while there is a question to ask
    /// or a save to wait for.
    pub(super) fn may_close(&mut self, hwnd: HWND) -> bool {
        if self.quit.asking {
            return false;
        }
        // With the session kept, nothing is asked: it all comes back.
        if self.config.restore_session && self.sessions.primary {
            let saving = self.documents.iter().any(Document::is_saving);
            if saving {
                self.quit.going = true;
                return false;
            }
            if self.write_session() {
                return true;
            }
        }
        let unanswered = self.documents.iter().position(|d| {
            d.view().is_some_and(|view| {
                view.is_modified()
                    && !view.is_saving()
                    && d.closing() != Closing::Discarded(view.revision())
            })
        });
        if let Some(index) = unanswered {
            self.quit.going = true;
            self.on_strip_event(hwnd, StripEvent::Activate(index));
            self.ask_to_save(hwnd, index);
            return false;
        }
        let saving = self.documents.iter().any(Document::is_saving);
        self.quit.going = saving;
        if !saving && !self.sessions.primary {
            self.leave_home();
        }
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
        self.quit.asking = true;
        window::invalidate(hwnd, None);
        window::defer(move || {
            let hwnd = HWND(window as _);
            let choice = dialog::ask_save(hwnd, &question, crate::identity::names::get().title);
            window::post(hwnd, WM_CLOSE_ANSWER, WPARAM(id), LPARAM(choice as isize));
        });
    }

    pub(super) fn on_close_answer(&mut self, hwnd: HWND, id: usize, choice: isize) {
        self.quit.asking = false;
        let Some(index) = self.documents.iter().position(|d| d.id == id) else {
            return;
        };
        if choice == SaveChoice::Save as isize {
            self.active = index;
            if !self.quit.going {
                self.documents[index].set_closing(Closing::AfterSave);
            }
            self.save_tab(hwnd, index);
        } else if choice == SaveChoice::Discard as isize {
            if self.quit.going {
                if let Some(revision) = self.documents[index].view().map(TextView::revision) {
                    self.documents[index].set_closing(Closing::Discarded(revision));
                }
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
        self.quit.going = false;
        self.sessions.loading = None;
        self.tabs.queue.clear();
        self.tabs.keep_window = false;
        for document in &mut self.documents {
            document.set_closing(Closing::No);
        }
    }

    /// Saves have ended (`failed`: one did not work): goes on with what
    /// waited for them.
    pub(super) fn close_after_saves(&mut self, hwnd: HWND, failed: bool) {
        if failed {
            self.abort_close();
            return;
        }
        let done = |d: &Document| d.closing() == Closing::AfterSave && !d.is_modified();
        while let Some(index) = self.documents.iter().position(done) {
            self.remove_tab(hwnd, index);
            self.after_tabs_changed(hwnd);
        }
        self.continue_closing(hwnd);
        if self.quit.going && !self.documents.iter().any(Document::is_saving) {
            window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Takes the tab `index` away; the window closes with the last one, except
    /// under "Close all".
    fn remove_tab(&mut self, hwnd: HWND, index: usize) {
        let document = self.documents.remove(index);
        if let Some(view) = document.view()
            && let Some(path) = view.path()
        {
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

/// The shutdown was called off: the reason given for refusing it goes.
pub(super) fn shutdown_allowed(hwnd: HWND) {
    // SAFETY: the window is ours. It fails when there was no reason.
    let _ = unsafe { ShutdownBlockReasonDestroy(hwnd) };
}
