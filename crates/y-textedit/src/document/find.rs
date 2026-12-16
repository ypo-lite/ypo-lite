//! What a search in the host needs of the document: a copy to search on a
//! worker, showing what was found, marking it, replacing it, and going to a
//! line.

use std::io;

use y_text::buffer::Buffer;
use y_text::search::{Match, Query};

use super::TextView;
use super::rows::RowSpan;

/// What is read around a row for the matches that cross its ends.
const AROUND: u64 = 1024;

impl TextView {
    /// The text as it is now, for a worker to read.
    ///
    /// # Errors
    ///
    /// The file the text is in cannot be opened.
    pub fn snapshot(&self) -> io::Result<Buffer> {
        let content = self.content.as_deref().or(self.path.as_deref());
        self.buffer.snapshot(content)
    }

    /// A number that changes with every change of the text.
    pub fn revision(&self) -> u64 {
        self.buffer.revision()
    }

    /// A value that differs whenever the text does, a file read again too.
    pub fn version(&self) -> (u64, u64) {
        (self.buffer.id(), self.buffer.revision())
    }

    /// The caret's place in the text.
    pub fn caret_offset(&self) -> u64 {
        self.caret
    }

    /// Marks every match of `query` on the lines shown (`None`: no marks).
    pub fn set_highlight(&mut self, query: Option<Query>) {
        self.highlight = query;
    }

    /// The cells of the shown row `row` that match what is marked.
    pub(crate) fn highlight_columns(&mut self, row: usize) -> Vec<(usize, usize)> {
        let Some(&span) = self.spans.get(row) else {
            return Vec::new();
        };
        let Some(query) = &self.highlight else {
            return Vec::new();
        };
        // A match may start before the row or end after it.
        // A regular expression may also cross lines.
        let (from, to) = if query.is_regex() {
            (
                span.from.saturating_sub(AROUND),
                (span.to + AROUND).min(self.buffer.len()),
            )
        } else {
            (
                span.from.saturating_sub(AROUND).max(span.line),
                (span.to + AROUND).min(span.end),
            )
        };
        let bytes = self.buffer.read(from, (to - from) as usize);
        let found = query.matches_in(&bytes);
        found
            .into_iter()
            .map(|(a, b)| (from + a as u64, from + b as u64))
            .map(|(a, b)| (a.max(span.from), b.min(span.to)))
            .filter(|(a, b)| a < b)
            .map(|(a, b)| self.cells_between(&span, a, b))
            .collect()
    }

    /// Selects `[start, end)` and shows its line in the upper part of the
    /// window, if it is not already on a line above the `covered` last ones
    /// (those under a box of the host).
    pub fn show_match(&mut self, start: u64, end: u64, covered: usize) {
        self.single();
        self.anchor = Some(start.min(self.buffer.len()));
        self.caret = end.min(self.buffer.len());
        self.want_col = None;
        self.upper = None;
        self.buffer.break_typing();
        let start = start.min(self.buffer.len());
        if self.shows_bytes() {
            // Up or down first: the caret is then in sight, and only
            // scrolled to across.
            self.hex_show_match(start, covered);
            return self.hex_reveal();
        }
        // Across: the start of the match has the last word.
        self.reveal_column(self.caret);
        self.reveal_column(start);
        let target = self.row_at(start);
        let room = self.visible.saturating_sub(covered).max(1);
        let is_target = |s: &RowSpan| s.line == target.line && s.index == target.index;
        if self.spans.iter().take(room).any(is_target) {
            return;
        }
        self.scroll_to_byte(start);
        self.scroll_lines(-((self.visible / 3).min(room - 1) as i64));
    }

    /// Puts the caret at column `column` (from 1) of the line that starts at
    /// `line`, nothing selected, and shows it.
    pub fn go_to(&mut self, line: u64, column: usize, covered: usize) {
        let start = self.buffer.line_start(line.min(self.buffer.len()));
        let at = self.byte_in(start, column.saturating_sub(1));
        self.show_match(at, at, covered);
        self.anchor = None;
    }

    /// Puts `with` in place of `[start, end)`, as one step of undo, the caret
    /// after it. `false` while a save runs.
    pub fn replace_range(&mut self, start: u64, end: u64, with: &[u8]) -> bool {
        if !self.can_edit() {
            return false;
        }
        self.buffer.begin_group();
        self.buffer.delete(start, end);
        self.buffer.insert(start, with);
        self.buffer.end_group();
        self.caret = start + with.len() as u64;
        self.anchor = None;
        self.want_col = None;
        self.reveal();
        true
    }

    /// Puts each text in place of its range (in order, apart from each
    /// other), as one step of undo. `false` while a save runs, or if there is
    /// none.
    pub fn replace_each(&mut self, edits: &[(u64, u64, Vec<u8>)]) -> bool {
        let Some((start, _, first)) = edits.first() else {
            return false;
        };
        if !self.can_edit() {
            return false;
        }
        let caret = start + first.len() as u64;
        self.buffer.replace_each(edits, (*start, caret), false);
        self.after_replacing(caret);
        true
    }

    fn after_replacing(&mut self, caret: u64) {
        self.caret = caret;
        self.anchor = None;
        self.want_col = None;
        let top = self.buffer.line_start(self.top.min(self.buffer.len()));
        self.set_top(top, 0);
        self.reveal();
    }

    /// Puts `with` where each of `matches` is, as one step of undo. `false`
    /// while a save runs, or if there is none.
    pub fn replace_all(&mut self, matches: &[Match], with: &str) -> bool {
        let Some(first) = matches.first() else {
            return false;
        };
        if !self.can_edit() {
            return false;
        }
        self.buffer.replace_all(matches, with.as_bytes());
        self.after_replacing(first.start + with.len() as u64);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view_with(text: &str) -> TextView {
        let mut view = TextView::empty();
        view.type_text(text);
        view.move_doc_start();
        view.rows(10);
        view
    }

    #[test]
    fn a_match_under_the_hosts_box_is_brought_up() {
        let mut view = view_with(&"line\n".repeat(30));
        // Line 9 is on the last row, of which 4 are covered.
        view.show_match(40, 44, 4);
        assert_eq!(view.selection(), Some((40, 44)));
        assert_eq!(view.top_byte(), 25, "a third of the window above it");
        view.rows(10);
        view.show_match(30, 34, 4);
        assert_eq!(view.top_byte(), 25, "already in sight: nothing scrolls");
    }

    #[test]
    fn marks_count_the_columns_of_tabs() {
        let mut view = view_with("\tab ab");
        view.set_highlight(Query::new("ab", false, false));
        assert_eq!(view.highlight_columns(0), [(4, 6), (7, 9)]);
        view.set_highlight(None);
        assert!(view.highlight_columns(0).is_empty());
    }

    #[test]
    fn a_replacement_is_one_step_of_undo() {
        let mut view = view_with("one two");
        assert!(view.replace_range(4, 7, b"three"));
        assert_eq!(view.buffer.read(0, 40), b"one three");
        view.undo();
        assert_eq!(view.buffer.read(0, 40), b"one two");
    }

    #[test]
    fn go_to_puts_the_caret_at_a_line_and_column() {
        let mut view = view_with("ab\ncdef\n");
        view.go_to(3, 3, 0);
        assert_eq!((view.caret_offset(), view.selection()), (5, None));
        view.go_to(3, 99, 0);
        assert_eq!(view.caret_offset(), 7, "the end of the line");
    }
}
