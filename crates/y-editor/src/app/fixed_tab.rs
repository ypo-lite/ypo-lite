//! The host's fixed tab as a preview: it shows the host's own content, or the
//! text of a file it was asked to show there. An edit (or anything that opens
//! the file) keeps that text: it becomes a tab of its own, and the fixed tab
//! has the host's content again.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use y_core::frame::StripEvent;
use y_textedit::TextView;

use super::content::{Content, Home, TextDoc};
use super::focus::Focus;
use super::settings::same_file;
use super::{App, Document};

impl App {
    /// The place of the fixed tab, if there is one.
    fn fixed_index(&self) -> Option<usize> {
        self.documents.iter().position(|d| d.fixed)
    }

    /// Leaves the tab shown without taking the keys from the host's panel:
    /// what is chosen there goes on being chosen with them.
    pub(super) fn leave_tab_from_panel(&mut self, hwnd: HWND) {
        let panel = self.focus == Focus::HostPanel;
        self.leave_tab(hwnd);
        if panel {
            self.focus = Focus::HostPanel;
        }
    }

    /// Shows the file at `path` in the fixed tab; in its own tab if it has
    /// one.
    pub(super) fn preview_file(&mut self, hwnd: HWND, path: &Path) {
        let Some(fixed) = self.fixed_index() else {
            return self.show_file(hwnd, path);
        };
        match self.tab_of(path) {
            Some(index) if index != fixed => {
                return self.on_strip_event(hwnd, StripEvent::Activate(index));
            }
            Some(_) => {}
            None => {
                if !self.load_preview(fixed, path) {
                    return;
                }
            }
        }
        self.leave_tab_from_panel(hwnd);
        self.active = fixed;
        self.after_tabs_changed(hwnd);
    }

    /// Shows the file at `path` with `place` of its text selected: previewed,
    /// or with `open` in its own tab, which has the keys.
    pub(super) fn show_match_of(&mut self, hwnd: HWND, path: &Path, place: (u64, u64), open: bool) {
        if open {
            self.leave_focus(Focus::HostPanel);
            self.show_file(hwnd, path);
        } else {
            self.preview_file(hwnd, path);
        }
        // Selected when the tab is painted: its height is then known.
        if let Some(document) = self.documents.get(self.active)
            && document.file().is_some_and(|f| same_file(f, path))
        {
            self.selecting = Some((document.id, place));
        }
    }

    /// Reads `path` into the fixed tab, `index`. `false` if it cannot be.
    fn load_preview(&mut self, index: usize, path: &Path) -> bool {
        let view = match TextView::open(path) {
            Ok(view) => view,
            Err(error) => {
                self.notice = Some(format!("Cannot open {}: {error}", path.display()));
                return false;
            }
        };
        let mut view = self.new_editor(view);
        self.protect_if_large(&mut view, path);
        self.keep_bookmarks(index);
        let document = &mut self.documents[index];
        let was = std::mem::replace(&mut document.content, Content::Text(TextDoc::new(view)));
        if let Content::Host(tab) = was {
            document.home = Some(Box::new(Home {
                title: std::mem::take(&mut document.title),
                path: std::mem::take(&mut document.path),
                tab,
            }));
        }
        document.title = super::documents::title_of(path);
        document.path = path.display().to_string();
        self.restore_bookmarks(index);
        true
    }

    /// Gives the fixed tab the host's content again, if it shows a file.
    pub(super) fn restore_fixed_tab(&mut self) {
        let Some(index) = self.fixed_index() else {
            return;
        };
        if self.documents[index].home.is_none() {
            return;
        }
        self.keep_bookmarks(index);
        let document = &mut self.documents[index];
        if let Some(home) = document.home.take() {
            let Home { title, path, tab } = *home;
            (document.title, document.path) = (title, path);
            document.content = Content::Host(tab);
        }
    }

    /// What the host calls its content of the fixed tab.
    pub(super) fn title_fixed_tab(&mut self, hwnd: HWND, title: String, path: String) {
        let Some(index) = self.fixed_index() else {
            return;
        };
        let document = &mut self.documents[index];
        match &mut document.home {
            Some(home) => (home.title, home.path) = (title, path),
            None => (document.title, document.path) = (title, path),
        }
        self.sync_strip(hwnd);
    }

    /// Makes the file the fixed tab shows a tab of its own, the first of the
    /// unpinned ones. Where it is now; `None` if the fixed tab shows no file.
    pub(super) fn keep_preview(&mut self, hwnd: HWND) -> Option<usize> {
        let fixed = self.fixed_index()?;
        let home = self.documents[fixed].home.take()?;
        let shown = self.documents.get(self.active).map(|d| d.id);
        let mut kept = self.documents.remove(fixed);
        (kept.fixed, kept.pinned) = (false, false);
        self.next_id += 1;
        let Home { title, path, tab } = *home;
        let host = Document {
            id: self.next_id,
            title,
            path,
            pinned: true,
            fixed: true,
            content: Content::Host(tab),
            home: None,
        };
        self.documents.insert(fixed, host);
        let at = self.documents.iter().take_while(|d| d.pinned).count();
        let file = kept.file().map(Path::to_path_buf);
        self.documents.insert(at, kept);
        if let Some(index) = shown.and_then(|id| self.index_of(id)) {
            self.active = index;
        }
        if let Some(file) = file {
            self.note_recent(&file);
        }
        self.after_tabs_changed(hwnd);
        Some(at)
    }

    /// The text of the fixed tab was changed: it is a tab of its own.
    pub(super) fn keep_edited_preview(&mut self, hwnd: HWND) {
        let edited = self
            .documents
            .iter()
            .any(|d| d.home.is_some() && d.is_modified());
        if edited {
            self.keep_preview(hwnd);
        }
    }
}
