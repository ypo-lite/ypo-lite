//! The documents the tabs stand for: opening, closing, saving, and what the
//! strip shows of them.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use y_core::frame::{StripEvent, TabLabel};
use y_core::window;
use y_editor::{Editor, TextView};

use super::settings::same_file;
use super::closing::Closing;
use super::{App, Document, INDEX_MS, INDEX_TIMER, SAVE_MS, SAVE_TIMER};
use crate::preview::Page;
use crate::split::Viewing;

/// What a tab calls the file at `path`.
fn title_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

impl Document {
    /// After a save: a document written to another file is that file's.
    fn follow_path(&mut self) {
        let Some(path) = self.view.view().path() else {
            return;
        };
        let shown = path.display().to_string();
        if shown != self.path {
            self.title = title_of(path);
            self.path = shown;
            // Pictures and links are found from the new folder.
            self.page = Page::default();
        }
    }
}

impl App {
    pub(super) fn add_document(&mut self) {
        let title = format!("Untitled {}", self.next_number);
        self.next_number += 1;
        let view = self.new_editor(TextView::empty_as(self.config.new_format));
        self.push_document(title.clone(), title, view);
    }

    pub(super) fn push_document(&mut self, title: String, path: String, view: Editor) {
        self.next_id += 1;
        self.documents.push(Document {
            id: self.next_id,
            title,
            path,
            closing: Closing::No,
            pinned: false,
            view,
            page: Page::default(),
            viewing: Viewing::default(),
        });
        self.active = self.documents.len() - 1;
    }

    pub(super) fn new_editor(&self, view: TextView) -> Editor {
        let mut editor = Editor::new(view);
        editor.set_options(&self.options());
        editor
    }

    /// The place of the tab that has the file at `path`.
    pub(super) fn tab_of(&self, path: &Path) -> Option<usize> {
        self.documents
            .iter()
            .position(|d| d.view.view().path().is_some_and(|p| same_file(p, path)))
    }

    /// Shows the tab of `path`, opening it if none has it.
    pub(super) fn show_file(&mut self, hwnd: HWND, path: &Path) {
        match self.tab_of(path) {
            Some(index) => self.on_strip_event(hwnd, StripEvent::Activate(index)),
            None => {
                self.open(path);
                self.find_retarget();
                self.sync_strip(hwnd);
                self.start_counting_timer(hwnd);
            }
        }
    }

    /// Opens `path` in a tab of its own, in place of an untouched "Untitled"
    /// that is the only tab. If it cannot be read, says so.
    pub(super) fn open(&mut self, path: &Path) {
        match TextView::open(path) {
            Ok(view) => {
                let mut view = self.new_editor(view);
                self.protect_if_large(&mut view, path);
                if self.only_untouched() {
                    self.documents.clear();
                }
                let title = title_of(path);
                self.push_document(title, path.display().to_string(), view);
                self.restore_bookmarks(self.active);
                self.note_recent(path);
            }
            Err(error) => {
                self.notice = Some(format!("Cannot open {}: {error}", path.display()));
                if self.documents.is_empty() {
                    self.add_document();
                }
            }
        }
    }

    /// A file over the settings' size opens read-only.
    pub(super) fn protect_if_large(&mut self, editor: &mut Editor, path: &Path) {
        let above = self.config.read_only_above;
        // A binary file is read-only already, and cannot be made otherwise.
        let large = above > 0
            && !editor.view().is_binary()
            && std::fs::metadata(path).is_ok_and(|m| m.len() > above);
        if large && editor.view_mut().set_read_only(true).is_ok() {
            self.notice = Some("Large file: click Read-only to edit it".to_string());
        }
    }

    /// There is one document, new and never typed in.
    pub(super) fn only_untouched(&self) -> bool {
        match self.documents.as_slice() {
            [document] => {
                let view = document.view.view();
                !document.pinned && view.path().is_none() && view.is_empty() && !view.is_modified()
            }
            _ => false,
        }
    }

    /// What the strip shows of the documents.
    pub(super) fn sync_strip(&mut self, hwnd: HWND) {
        let labels = self
            .documents
            .iter()
            .map(|document| TabLabel {
                title: document.title.clone(),
                path: document.path.clone(),
                pinned: document.pinned,
                modified: document.view.view().is_modified(),
                icon_key: self
                    .config
                    .tab_icons
                    .look(document.view.view().path(), document.view.view().language())
                    .key(),
                second: None,
                second_front: false,
                paired: false,
            })
            .collect();
        self.frame.set_tabs(hwnd, labels, self.active);
    }

    pub(super) fn on_strip_event(&mut self, hwnd: HWND, event: StripEvent) {
        // A menu changes nothing by opening: what has the keys keeps them.
        match event {
            StripEvent::Menu(x, y) => return self.open_app_menu(hwnd, x, y),
            StripEvent::TabMenu(index, x, y) => return self.open_tab_menu(hwnd, index, x, y),
            StripEvent::ListTabs(x, y) => return self.open_tab_list(hwnd, x, y),
            _ => {}
        }
        self.leave_tab(hwnd);
        match event {
            StripEvent::Activate(index) => {
                self.active = index.min(self.documents.len() - 1);
                self.check_disk(hwnd);
            }
            StripEvent::NewTab => self.add_document(),
            StripEvent::Close(index) => self.close_tab(hwnd, index),
            // The strip has moved the tab already (and slides the others).
            StripEvent::Moved(from, to) => {
                let document = self.documents.remove(from);
                self.documents.insert(to, document);
                self.active = if self.active == from {
                    to
                } else if from < self.active && self.active <= to {
                    self.active - 1
                } else if to <= self.active && self.active < from {
                    self.active + 1
                } else {
                    self.active
                };
            }
            // Copies and carrying a tab to another window are not built.
            _ => {}
        }
        self.after_tabs_changed(hwnd);
    }

    /// Another tab is to be shown, or a new one: its editor has the keys.
    pub(super) fn leave_tab(&mut self, hwnd: HWND) {
        self.preview_focus = false;
        self.leave_preview(hwnd);
        self.close_picture(hwnd);
    }

    /// The tabs or the active one changed: what follows them does.
    pub(super) fn after_tabs_changed(&mut self, hwnd: HWND) {
        if self.documents.is_empty() {
            return;
        }
        self.close_hidden_find(hwnd);
        self.find_retarget();
        self.sync_strip(hwnd);
        self.start_counting_timer(hwnd);
        self.session_changed(hwnd);
        window::invalidate(hwnd, None);
    }

    pub(super) fn take_strip_event(&mut self, hwnd: HWND) {
        if let Some(event) = self.frame.take_event() {
            self.on_strip_event(hwnd, event);
        }
    }

    /// The status text refreshes while the active file's lines are counted.
    pub(super) fn start_counting_timer(&self, hwnd: HWND) {
        if self.view_indexing() {
            window::set_timer(hwnd, INDEX_TIMER, INDEX_MS);
        }
    }

    pub(super) fn view_indexing(&self) -> bool {
        self.documents
            .get(self.active)
            .is_some_and(|d| d.view.view().indexing())
    }

    pub(super) fn editor(&mut self) -> Option<&mut Editor> {
        self.documents.get_mut(self.active).map(|d| &mut d.view)
    }

    /// Saves the document of tab `index`.
    pub(super) fn save_tab(&mut self, hwnd: HWND, index: usize) {
        let Some(editor) = self.documents.get_mut(index).map(|d| &mut d.view) else {
            return;
        };
        if editor.view().path().is_none() {
            self.save_as(hwnd, index);
            return;
        }
        if editor.view().is_saving() {
            return;
        }
        match editor.view_mut().begin_save() {
            Ok(()) => {
                window::set_timer(hwnd, SAVE_TIMER, SAVE_MS);
            }
            Err(message) => {
                self.notice = Some(message);
                self.abort_close();
            }
        }
    }

    /// The end of the saves in progress.
    pub(super) fn poll_saves(&mut self, hwnd: HWND) {
        let settings = crate::config::path();
        let (mut settings_saved, mut ended, mut failed) = (false, false, false);
        let mut saved = Vec::new();
        for (index, document) in self.documents.iter_mut().enumerate() {
            match document.view.view_mut().poll_save() {
                Some(Ok(())) => {
                    ended = true;
                    saved.push(index);
                    document.follow_path();
                    self.notice = Some(format!("Saved {}", document.title));
                    let path = document.view.view().path();
                    settings_saved |= path.is_some_and(|p| same_file(p, &settings));
                }
                Some(Err(message)) => {
                    (ended, failed) = (true, true);
                    self.notice = Some(format!("Not saved: {message}"));
                }
                None => {}
            }
        }
        if !self.documents.iter().any(|d| d.view.view().is_saving()) {
            window::kill_timer(hwnd, SAVE_TIMER);
        }
        for index in saved {
            self.keep_bookmarks(index);
        }
        if settings_saved {
            self.load_config();
        }
        self.start_counting_timer(hwnd);
        self.changed(hwnd);
        if ended {
            self.close_after_saves(hwnd, failed);
        }
    }
}
