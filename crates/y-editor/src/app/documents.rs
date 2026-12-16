//! The documents the tabs stand for: opening, closing, saving, and what the
//! strip shows of them.

use std::path::Path;
use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use y_core::frame::{StripEvent, TabLabel};
use y_core::window;
use y_textedit::{TextEdit, TextView};

use super::content::text_at_mut;
use super::content::{Content, TextDoc};
use super::focus::Focus;
use super::settings::same_file;
use super::{App, Document, INDEX_MS, INDEX_TIMER, SAVE_MS, SAVE_TIMER};
use crate::host::HostTab;
use crate::preview::Page;

/// What a tab calls the file at `path`.
pub(super) fn title_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

impl Document {
    /// After a save: a document written to another file is that file's.
    fn follow_path(&mut self) {
        let Content::Text(text) = &mut self.content else {
            return;
        };
        let Some(path) = text.view.view().path() else {
            return;
        };
        let shown = path.display().to_string();
        if shown != self.path {
            self.title = title_of(path);
            self.path = shown;
            // Pictures and links are found from the new folder.
            text.page = Page::default();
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

    pub(super) fn push_document(&mut self, title: String, path: String, view: TextEdit) {
        self.push_tab(title, path, Content::Text(TextDoc::new(view)));
    }

    /// A tab of the host's, shown; in place of an untouched "Untitled" that is
    /// the only tab. A `fixed` one goes first, and is shown only if there was
    /// nothing else to show.
    pub(super) fn open_host_tab(
        &mut self,
        hwnd: HWND,
        (title, path): (String, String),
        tab: Rc<dyn HostTab>,
        fixed: bool,
    ) {
        // There is one fixed tab: it is given what the new one would show.
        if fixed && let Some(document) = self.documents.iter_mut().find(|d| d.fixed) {
            (document.title, document.path) = (title, path);
            document.content = Content::Host(tab);
            document.home = None;
            self.after_tabs_changed(hwnd);
            return;
        }
        self.leave_tab(hwnd);
        let nothing = self.documents.is_empty() || self.only_untouched();
        if nothing {
            self.documents.clear();
        }
        let shown = self.active;
        self.push_tab(title, path, Content::Host(tab));
        if fixed && let Some(mut document) = self.documents.pop() {
            (document.fixed, document.pinned) = (true, true);
            self.documents.insert(0, document);
            self.active = if nothing { 0 } else { shown + 1 };
        }
        self.after_tabs_changed(hwnd);
    }

    /// Shows the fixed tab, if there is one, the keyboard with it.
    pub(super) fn show_fixed_tab(&mut self, hwnd: HWND) {
        let Some(index) = self.documents.iter().position(|d| d.fixed) else {
            return;
        };
        self.restore_fixed_tab();
        self.leave_tab_from_panel(hwnd);
        self.active = index;
        self.after_tabs_changed(hwnd);
        self.focus_host_tab(hwnd);
    }

    fn push_tab(&mut self, title: String, path: String, content: Content) {
        self.next_id += 1;
        self.documents.push(Document {
            id: self.next_id,
            title,
            path,
            pinned: false,
            fixed: false,
            content,
            home: None,
        });
        self.active = self.documents.len() - 1;
    }

    pub(super) fn new_editor(&self, view: TextView) -> TextEdit {
        let mut editor = TextEdit::new(view);
        editor.set_options(&self.options());
        editor
    }

    /// The place of the tab that has the file at `path`.
    pub(super) fn tab_of(&self, path: &Path) -> Option<usize> {
        self.documents
            .iter()
            .position(|d| d.file().is_some_and(|p| same_file(p, path)))
    }

    /// Shows the tab of `path`, opening it if none has it.
    pub(super) fn show_file(&mut self, hwnd: HWND, path: &Path) {
        // Previewed: asked for, it is kept.
        if self
            .tab_of(path)
            .is_some_and(|index| self.documents[index].home.is_some())
        {
            self.keep_preview(hwnd);
        }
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
                self.note_leftover(path);
            }
            Err(error) => {
                self.notice = Some(format!("Cannot open {}: {error}", path.display()));
                if self.documents.is_empty() {
                    self.add_document();
                }
            }
        }
    }

    /// Says that a save of `path` was interrupted, if its copy is there: it
    /// is the user's to look at.
    pub(super) fn note_leftover(&mut self, path: &Path) {
        if let Some(left) = y_text::save::leftover(path) {
            let name = left.file_name().unwrap_or_default().to_string_lossy();
            self.notice = Some(format!("A save was interrupted: {name} is beside the file"));
        }
    }

    /// A file over the settings' size opens read-only.
    pub(super) fn protect_if_large(&mut self, editor: &mut TextEdit, path: &Path) {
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
                let untouched = |view: &TextView| {
                    view.path().is_none() && view.is_empty() && !view.is_modified()
                };
                !document.pinned && document.view().is_some_and(untouched)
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
                full: document.fixed,
                modified: document.is_modified(),
                icon_key: match &document.content {
                    Content::Text(text) => {
                        let view = text.view.view();
                        self.config
                            .tab_icons
                            .look(view.path(), view.language())
                            .key()
                    }
                    Content::Host(tab) => tab.icon_key(),
                },
                second: None,
                second_front: false,
                paired: false,
            })
            .collect();
        self.frame.set_tabs(hwnd, labels, self.active);
        self.sync_host_tab(hwnd);
    }

    pub(super) fn on_strip_event(&mut self, hwnd: HWND, event: StripEvent) {
        // A menu changes nothing by opening: what has the keys keeps them.
        match event {
            StripEvent::Menu(x, y) => return self.open_app_menu(hwnd, x, y),
            StripEvent::QuickJump => {
                if let Some(place) = crate::identity::names::get().magnifier {
                    self.run_host_command(hwnd, place);
                }
            }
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
            // A fixed tab stays first: the strip is put back after.
            StripEvent::Moved(from, to)
                if self.documents[from].fixed || self.documents[to].fixed => {}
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
            StripEvent::DropOut {
                index,
                target,
                at,
                grab_dx,
                ..
            } => self.drop_out(hwnd, index, target, at, grab_dx),
            // Copies of a tab are not built.
            _ => {}
        }
        self.after_tabs_changed(hwnd);
    }

    /// Another tab is to be shown, or a new one: its editor has the keys.
    pub(super) fn leave_tab(&mut self, hwnd: HWND) {
        self.leave_focus(Focus::HostPanel);
        self.preview_pane.clicked_last = false;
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
            .and_then(Document::view)
            .is_some_and(TextView::indexing)
    }

    pub(super) fn editor(&mut self) -> Option<&mut TextEdit> {
        let text = text_at_mut(&mut self.documents, self.active);
        text.map(|text| &mut text.view)
    }

    /// Saves the document of tab `index`.
    pub(super) fn save_tab(&mut self, hwnd: HWND, mut index: usize) {
        // Saving under another name must not rename the fixed tab.
        if self.documents.get(index).is_some_and(|d| d.home.is_some()) {
            index = self.keep_preview(hwnd).unwrap_or(index);
        }
        let text = self.documents.get_mut(index).and_then(Document::text_mut);
        let Some(editor) = text.map(|text| &mut text.view) else {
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
            match document.view_mut().and_then(TextView::poll_save) {
                Some(Ok(())) => {
                    ended = true;
                    saved.push(index);
                    document.follow_path();
                    self.notice = Some(format!("Saved {}", document.title));
                    let path = document.file();
                    settings_saved |= path.is_some_and(|p| same_file(p, &settings));
                }
                Some(Err(message)) => {
                    (ended, failed) = (true, true);
                    self.notice = Some(format!("Not saved: {message}"));
                }
                None => {}
            }
        }
        if !self.documents.iter().any(Document::is_saving) {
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
