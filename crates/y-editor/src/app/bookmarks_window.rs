//! Bookmarks in the app: kept per file, listed to choose one, and jumped to.
//! The editor holds them (`y_textedit`).

use windows::Win32::Foundation::HWND;
use windows::core::w;
use y_textedit::TextView;

use super::palette_window::Card;
use super::{App, Document};
use crate::bookmarks as store;
use crate::commands::{self, Command};
use crate::palette::{List, Row};

/// Where the bookmarked lines of `view` start.
pub(super) fn marks_of(view: &mut TextView) -> Vec<u64> {
    view.bookmarks()
}

/// Bookmarks the lines at `at`.
pub(super) fn set_marks(view: &mut TextView, at: &[u64]) {
    view.restore_bookmarks(at);
}

impl App {
    /// Writes down the bookmarks of tab `index`, if its text is the file's:
    /// else they are written when it is saved.
    pub(super) fn keep_bookmarks(&mut self, index: usize) {
        let Some(view) = self.documents.get_mut(index).and_then(Document::view_mut) else {
            return;
        };
        if view.is_modified() {
            return;
        }
        let at = view.bookmarks();
        let Some(file) = view.path() else {
            return;
        };
        if let Err(error) = store::keep(&store::path(), file, &at) {
            self.notice = Some(format!("Bookmarks not kept: {error}"));
        }
    }

    /// Gives tab `index` the bookmarks written down for its file.
    pub(super) fn restore_bookmarks(&mut self, index: usize) {
        let Some(view) = self.documents.get_mut(index).and_then(Document::view_mut) else {
            return;
        };
        let at = view.path().map(|file| store::load(&store::path(), file));
        if let Some(at) = at {
            view.restore_bookmarks(&at);
        }
    }

    /// The card that lists the bookmarks of the active document.
    pub(super) fn open_bookmark_list(&mut self, hwnd: HWND) {
        self.close_palette(hwnd);
        let Some(list) = self.editor().map(|e| e.view_mut().bookmark_list()) else {
            return;
        };
        if list.is_empty() {
            self.notice = Some("No bookmark: Ctrl+F2 marks a line".to_string());
            return;
        }
        let rows = list
            .iter()
            .enumerate()
            .map(|(n, mark)| {
                let number = mark
                    .number
                    .map_or_else(|| "\u{2026}".to_string(), |n| n.to_string());
                Row::new(Command::Jump(n as u32), format!("{number}: {}", mark.text))
            })
            .collect();
        let card = Card {
            opener: Some(Command::Bookmarks),
            cue: w!("Find a bookmark"),
            none: "No bookmark matches",
            typed: Default::default(),
        };
        match self.open_card(hwnd, List::new(rows, Vec::new()), card) {
            Ok(()) => self.cards.places = list.iter().map(|mark| mark.at).collect(),
            Err(error) => self.notice = Some(format!("Cannot open the bookmarks: {error}")),
        }
    }

    /// The `n`th bookmark of the list was chosen.
    pub(super) fn jump(&mut self, hwnd: HWND, n: u32) {
        let Some(at) = self.cards.place(n) else {
            return;
        };
        if let Some(editor) = self.editor() {
            editor.view_mut().go_to(at, 1, 0);
            self.preview_pane.clicked_last = false;
            self.changed(hwnd);
        }
    }

    /// After a command of the bookmarks ran in the editor.
    pub(super) fn after_bookmark(&mut self, command: commands::BookmarkStep) {
        match command {
            commands::BookmarkStep::Marked => self.keep_bookmarks(self.active),
            commands::BookmarkStep::Moved => {
                let Some(view) = self.editor().map(|e| e.view_mut()) else {
                    return;
                };
                if view.shows_bytes() {
                    self.notice = Some("Bytes have no lines to bookmark".to_string());
                } else if view.bookmarks().is_empty() {
                    self.notice = Some("No bookmark: Ctrl+F2 marks a line".to_string());
                }
            }
        }
    }
}
