//! The caret and the edits: moving by character, line and page, typing,
//! deleting, undo and redo. A step is a cluster: a character with what
//! attaches to it (a stray byte counts as one); a tab is shown as the
//! width the settings give it; `\r\n` is one step.

use super::TextView;
use crate::document::width::{CLUSTER_WINDOW, cluster_of_bytes};

/// The longest selection that is copied to the clipboard, in bytes.
pub const COPY_MAX: u64 = 64 * 1024 * 1024;

impl TextView {
    /// Edits are refused while a save runs (the text it writes is the one it
    /// was given), in a read-only document and in one being followed.
    pub fn can_edit(&self) -> bool {
        self.saving.is_none() && !self.is_read_only() && !self.following
    }

    /// A copy of the selection after it, or with none a copy of the caret's
    /// line below it. The caret and the selection stay where they are. One
    /// step of undo. `true` if the text changed.
    pub(crate) fn duplicate(&mut self) -> bool {
        if !self.can_edit() {
            return false;
        }
        let revision = self.buffer.revision();
        if let Some((start, end)) = self.selection() {
            self.buffer.repeat(start, end, end);
        } else {
            let start = self.buffer.line_start(self.caret);
            let end = self.buffer.line_end(start);
            let next = self.buffer.next_line_start(start);
            if next > end {
                self.buffer.repeat(start, next, next);
            } else {
                // The last line, with no break: it gets one first.
                let typed = self.typed_break();
                self.buffer.begin_group();
                self.buffer.insert(end, typed.as_bytes());
                self.buffer.repeat(start, end, end + typed.len() as u64);
                self.buffer.end_group();
            }
        }
        if self.buffer.revision() == revision {
            return false;
        }
        self.buffer.keep_caret(self.caret);
        true
    }

    /// Where the caret is (the tests look).
    #[cfg(test)]
    pub(crate) fn caret(&self) -> u64 {
        self.caret
    }

    /// The column of the caret in its line.
    pub(crate) fn caret_column(&mut self) -> usize {
        let start = self.start_of(self.caret);
        self.column_in(start, self.caret)
    }

    /// After the text was read again: the caret in `column` of the line that
    /// holds the byte it was at, nothing selected.
    pub(super) fn restore_caret(&mut self, column: usize) {
        let start = self.buffer.line_start(self.caret.min(self.buffer.len()));
        self.caret = self.byte_in(start, column);
        self.upper = None;
        self.anchor = None;
        self.want_col = None;
        // A text read again may have the revision the carets were made for.
        self.single();
    }

    /// The column where the selection starts, the caret's if there is none.
    pub(crate) fn selection_start_column(&mut self) -> usize {
        let at = self.selection().map_or(self.caret, |(start, _)| start);
        let start = self.buffer.line_start(at);
        self.column_in(start, at)
    }

    /// The caret goes to cell `col` of the shown row `row` (a click).
    pub(crate) fn place_caret(&mut self, row: usize, col: usize) {
        self.single();
        if self.follow_mouse(row, col) {
            self.anchor = None;
        }
    }

    /// The caret goes where the pointer is, the selection's anchor staying.
    fn follow_mouse(&mut self, row: usize, col: usize) -> bool {
        let Some((at, upper)) = self.offset_at(row, col) else {
            return false;
        };
        self.caret = at;
        self.upper = upper.then_some(at);
        self.moved(false);
        true
    }

    /// A press of the mouse in the text: the caret goes there and a
    /// selection starts from it, which [`TextView::drag_caret`] grows.
    pub(crate) fn start_selection(&mut self, row: usize, col: usize) {
        self.place_caret(row, col);
        self.anchor = Some(self.caret);
    }

    /// The mouse moved with the button down: the caret follows, the anchor
    /// stays. A row past the last shown is the last.
    pub(crate) fn drag_caret(&mut self, row: usize, col: usize) {
        self.follow_mouse(row, col);
    }

    /// A right click on the shown row `row`, column `col`: the caret goes
    /// there unless the click is inside the selection (the menu acts on it).
    pub(crate) fn click_for_menu(&mut self, row: usize, col: usize) {
        if self.is_multi() && self.inside_a_selection(row, col) {
            return;
        }
        let inside = self
            .offset_at(row, col)
            .zip(self.selection())
            .is_some_and(|((at, _), (from, to))| from <= at && at < to);
        if !inside {
            self.place_caret(row, col);
        }
    }

    /// The selected bytes, `start` before `end`; none when empty.
    pub fn selection(&self) -> Option<(u64, u64)> {
        let anchor = self.anchor?;
        (anchor != self.caret).then(|| (anchor.min(self.caret), anchor.max(self.caret)))
    }

    /// Runs a move of the caret; with `extend` the selection grows from where
    /// the caret was, without it the selection is gone.
    pub(crate) fn moving(&mut self, extend: bool, step: impl Fn(&mut Self)) {
        if self.is_multi() {
            self.move_each(extend, step);
        } else {
            self.move_one(extend, &step);
        }
    }

    pub(super) fn move_one(&mut self, extend: bool, step: &impl Fn(&mut Self)) {
        let before = self.caret;
        self.upper = None;
        step(self);
        if extend {
            self.anchor.get_or_insert(before);
        } else {
            self.anchor = None;
        }
    }

    /// An arrow left or right with a selection: the caret goes to its start
    /// (`left`) or end and the selection is gone. `false` if there was none.
    pub(crate) fn collapse(&mut self, left: bool) -> bool {
        if self.is_multi() {
            return self.collapse_each(left);
        }
        let Some((start, end)) = self.selection() else {
            return false;
        };
        self.caret = if left { start } else { end };
        self.anchor = None;
        self.moved(false);
        true
    }

    /// Selects the whole text.
    pub fn select_all(&mut self) {
        self.single();
        self.anchor = Some(0);
        self.caret = self.buffer.len();
        self.moved(false);
    }

    /// Something is selected, at any caret.
    pub fn has_selection(&self) -> bool {
        self.selection().is_some() || self.selected_at_carets()
    }

    /// The selected text, for the clipboard. None if nothing is selected or
    /// it is longer than [`COPY_MAX`] (a copy would be the file in memory).
    pub(crate) fn selected_text(&mut self) -> Option<String> {
        if self.shows_bytes() {
            return self.hex_selected_text(COPY_MAX);
        }
        if self.is_multi() {
            return self.selected_texts(COPY_MAX);
        }
        let (start, end) = self.selection()?;
        if end - start > COPY_MAX {
            return None;
        }
        let bytes = self.buffer.read(start, (end - start) as usize);
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Takes the selection out. `false` if there was none (or a save runs).
    pub fn delete_selection(&mut self) -> bool {
        if self.is_multi() {
            return self.delete_selections();
        }
        let Some((start, end)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        if !self.can_edit() {
            return false;
        }
        // Its own step of undo, apart from what is typed after.
        self.buffer.break_typing();
        self.buffer.delete(start, end);
        self.buffer.break_typing();
        self.caret = start;
        self.anchor = None;
        self.want_col = None;
        self.reveal();
        true
    }

    /// After the caret moved: typing starts a step of undo anew, and the
    /// caret is in view. `vertical` keeps the column wanted.
    pub(super) fn moved(&mut self, vertical: bool) {
        if !vertical {
            self.want_col = None;
        }
        self.buffer.break_typing();
        // Not for each of many carets: the main one is shown, once.
        if !self.holds_view() {
            self.reveal();
        }
    }

    /// Where the cluster that ends at `at` starts.
    pub(super) fn cluster_before(&mut self, at: u64) -> u64 {
        if at == 0 {
            return 0;
        }
        let before = self.buffer.read(
            at.saturating_sub(CLUSTER_WINDOW as u64),
            at.min(CLUSTER_WINDOW as u64) as usize,
        );
        let step = if before.ends_with(b"\r\n") {
            2
        } else {
            // The last cluster of the window, from a character's start.
            let from = before
                .iter()
                .take(3)
                .take_while(|&&b| b & 0xC0 == 0x80)
                .count();
            let (mut i, mut last) = (from, from);
            while i < before.len() {
                last = i;
                i += cluster_of_bytes(&before[i..]).0.max(1);
            }
            before.len() - last
        };
        at - step as u64
    }

    /// Where the cluster that starts at `at` ends.
    pub(super) fn cluster_after(&mut self, at: u64) -> u64 {
        let ahead = self.buffer.read(at, CLUSTER_WINDOW);
        let step = if ahead.starts_with(b"\r\n") {
            2
        } else if ahead.is_empty() {
            0
        } else {
            cluster_of_bytes(&ahead).0
        };
        (at + step as u64).min(self.buffer.len())
    }

    pub(crate) fn move_left(&mut self) {
        self.caret = self.cluster_before(self.caret);
        self.moved(false);
    }

    pub(crate) fn move_right(&mut self) {
        self.caret = self.cluster_after(self.caret);
        self.moved(false);
    }

    pub(crate) fn move_up(&mut self) {
        self.move_vertically(true);
    }

    pub(crate) fn move_down(&mut self) {
        self.move_vertically(false);
    }

    /// A row up or down, keeping the column.
    fn move_vertically(&mut self, up: bool) {
        let want = match self.want_col {
            Some(col) => col,
            None => {
                let row = self.row_at(self.caret);
                self.kept_column(&row, self.caret)
            }
        };
        self.step_row(up, want);
        self.want_col = Some(want);
        self.moved(true);
    }

    /// Home: the start of the line; of the row first when the words are
    /// wrapped.
    pub(crate) fn move_line_start(&mut self) {
        let row = self.row_at(self.caret);
        self.caret = if self.wrap && self.caret != row.from {
            row.from
        } else {
            row.line
        };
        self.upper = None;
        self.moved(false);
    }

    /// End: the end of the line; of the row first when the words are wrapped.
    pub(crate) fn move_line_end(&mut self) {
        let row = self.row_at(self.caret);
        let in_row = self.wrap && !row.ends_line && self.caret != row.to;
        self.caret = if in_row { row.to } else { row.end };
        self.upper = in_row.then_some(self.caret);
        self.moved(false);
    }

    pub(crate) fn move_doc_start(&mut self) {
        self.caret = 0;
        self.moved(false);
    }

    pub(crate) fn move_doc_end(&mut self) {
        self.caret = self.buffer.len();
        self.moved(false);
    }

    /// A page up (`up`) or down: as many rows as are shown, less one.
    pub(crate) fn move_page(&mut self, up: bool) {
        for _ in 1..self.visible {
            self.move_vertically(up);
        }
    }

    /// Types `text` at the caret.
    pub(crate) fn type_text(&mut self, text: &str) {
        if !self.can_edit() {
            return;
        }
        if self.is_multi() {
            self.type_at_carets(text);
            return;
        }
        self.delete_selection();
        self.buffer.insert(self.caret, text.as_bytes());
        self.caret += text.len() as u64;
        self.upper = None;
        self.want_col = None;
        self.reveal();
    }

    /// Takes out the character before the caret (`\r\n` as one).
    pub(crate) fn backspace(&mut self) {
        if self.is_multi() {
            self.erase_at_carets(true);
            return;
        }
        if self.can_edit() && self.erase_pair() {
            return;
        }
        if !self.can_edit() || self.delete_selection() || self.caret == 0 {
            return;
        }
        let end = self.caret;
        self.move_left();
        self.buffer.delete(self.caret, end);
        self.reveal();
    }

    /// Takes out the character after the caret (`\r\n` as one).
    pub(crate) fn delete_forward(&mut self) {
        if self.is_multi() {
            self.erase_at_carets(false);
            return;
        }
        if !self.can_edit() || self.delete_selection() || self.caret >= self.buffer.len() {
            return;
        }
        let start = self.caret;
        self.move_right();
        let end = self.caret;
        self.caret = start;
        self.buffer.delete(start, end);
        self.reveal();
    }

    /// Takes back the last step of edits (a run of typing, a block indent),
    /// and puts the caret where it was.
    pub fn undo(&mut self) {
        if let Some(caret) = self.can_edit().then(|| self.buffer.undo()).flatten() {
            self.anchor = None;
            self.caret = caret.min(self.buffer.len());
            self.moved(false);
        }
    }

    /// Does again what [`TextView::undo`] took back.
    pub fn redo(&mut self) {
        if let Some(caret) = self.can_edit().then(|| self.buffer.redo()).flatten() {
            self.anchor = None;
            self.caret = caret.min(self.buffer.len());
            self.moved(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emoji_takes_two_columns_and_a_joiner_none() {
        let columns = |text: &str| {
            let mut view = view_with(text);
            view.move_doc_end();
            view.caret_column()
        };
        assert_eq!(columns("é€"), 2);
        assert_eq!(columns("a\tb"), 6);
        assert_eq!(columns("a😀b"), 4);
        assert_eq!(columns("❤\u{FE0F}"), 2, "made emoji by its selector");
        assert_eq!(columns("e\u{301}"), 1);
    }

    fn view_with(text: &str) -> TextView {
        let mut view = TextView::empty();
        view.type_text(text);
        view.move_doc_start();
        view.rows(10);
        view
    }

    #[test]
    fn shift_moves_grow_a_selection_and_plain_moves_end_it() {
        let mut view = view_with("hello\nworld");
        view.moving(true, TextView::move_right);
        view.moving(true, TextView::move_right);
        assert_eq!(view.selection(), Some((0, 2)));
        assert_eq!(view.selected_text().as_deref(), Some("he"));
        assert!(view.collapse(false));
        assert_eq!(view.selection(), None);
        assert_eq!(view.caret_column(), 2);
        assert!(!view.collapse(true), "nothing to collapse");
    }

    #[test]
    fn typing_or_deleting_replaces_the_selection_and_undo_brings_it_back() {
        let mut view = view_with("hello world");
        view.select_all();
        view.type_text("x");
        assert_eq!(view.buffer.read(0, 20), b"x");
        view.undo();
        view.undo();
        assert_eq!(view.buffer.read(0, 20), b"hello world");
        view.move_doc_start();
        view.moving(true, TextView::move_line_end);
        view.backspace();
        assert_eq!(view.buffer.len(), 0);
    }

    #[test]
    fn the_selection_shows_on_the_rows_it_covers() {
        let mut view = view_with("ab\ncd\nef");
        view.moving(false, TextView::move_right);
        view.moving(true, TextView::move_down);
        view.moving(true, TextView::move_right);
        // From column 1 of the first row to column 2 of the second.
        assert_eq!(
            view.selection_columns(0),
            Some((1, 3)),
            "with the line break"
        );
        assert_eq!(view.selection_columns(1), Some((0, 2)));
        assert_eq!(view.selection_columns(2), None);
    }

    #[test]
    fn dragging_the_mouse_selects_from_where_it_went_down() {
        let mut view = view_with("abcd\nefgh");
        view.start_selection(0, 1);
        view.drag_caret(1, 2);
        assert_eq!(view.selected_text().as_deref(), Some("bcd\nef"));
        view.drag_caret(9, 99);
        assert_eq!(
            view.selected_text().as_deref(),
            Some("bcd\nefgh"),
            "past the last row is its end"
        );
    }

    #[test]
    fn the_caret_steps_over_a_cluster_and_backspace_takes_it_whole() {
        let mut view = view_with("a🇫🇷b👨\u{200D}👩e\u{301}!");
        let mut stops = Vec::new();
        for _ in 0..5 {
            view.move_right();
            stops.push(view.caret);
        }
        // After a, the flag, b, the couple, the accented e.
        assert_eq!(stops, [1, 9, 10, 21, 24]);
        view.move_left();
        assert_eq!(view.caret, 21);
        view.move_left();
        assert_eq!(view.caret, 10, "back over the whole couple");
        view.move_doc_end();
        view.move_left();
        view.backspace();
        assert_eq!(view.buffer.read(0, 40), "a🇫🇷b👨\u{200D}👩!".as_bytes());
    }
}
