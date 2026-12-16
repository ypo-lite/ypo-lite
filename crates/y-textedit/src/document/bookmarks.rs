//! Bookmarks: lines marked to come back to. The buffer keeps a mark on the
//! first byte of each, so they follow the edits, undo and redo.

use super::TextView;

/// A bookmark as a host lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    /// Where its line starts.
    pub at: u64,
    /// The line's number; `None` while the lines above are not counted.
    pub number: Option<u64>,
    /// The line, cut if it is long.
    pub text: String,
}

/// The bytes of a line a list shows.
const SHOWN: u64 = 200;

impl TextView {
    /// Where the bookmarked lines start, in order, each once.
    pub fn bookmarks(&mut self) -> Vec<u64> {
        let marks: Vec<u64> = self.buffer.marks().collect();
        let mut lines: Vec<u64> = marks.into_iter().map(|at| self.start_of(at)).collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    /// Bookmarks the caret's line, or takes its bookmark away.
    pub fn toggle_bookmark(&mut self) {
        let start = self.start_of(self.caret);
        let next = self.buffer.next_line_start(start);
        // The last line holds the end of the text too.
        let ended = next > start && self.buffer.read(next - 1, 1) == b"\n";
        let to = if ended { next } else { next + 1 };
        if !self.buffer.remove_marks(start, to) {
            self.buffer.add_mark(start);
        }
    }

    /// Takes every bookmark away; `false` if there was none.
    pub fn clear_bookmarks(&mut self) -> bool {
        let any = self.buffer.marks().next().is_some();
        self.buffer.clear_marks();
        any
    }

    /// Bookmarks the lines that hold the offsets `at`, in place of those
    /// there are. What is past the end of the text is left out.
    pub fn restore_bookmarks(&mut self, at: &[u64]) {
        self.buffer.clear_marks();
        let len = self.buffer.len();
        for &offset in at.iter().filter(|&&offset| offset <= len) {
            let start = self.start_of(offset);
            self.buffer.add_mark(start);
        }
    }

    /// Puts the caret on the bookmarked line after the caret's, or before it,
    /// going round at the ends; `false` if there is no bookmark.
    pub fn next_bookmark(&mut self, forward: bool) -> bool {
        let lines = self.bookmarks();
        let here = self.start_of(self.caret);
        let found = match forward {
            true => lines.iter().find(|&&l| l > here).or(lines.first()),
            false => lines.iter().rev().find(|&&l| l < here).or(lines.last()),
        };
        let Some(&line) = found else {
            return false;
        };
        self.go_to(line, 1, 0);
        true
    }

    /// The bookmarks with their line's number and text, to choose from.
    pub fn bookmark_list(&mut self) -> Vec<Bookmark> {
        self.bookmarks()
            .into_iter()
            .map(|at| {
                let end = self.buffer.line_end(at);
                let bytes = self.buffer.read(at, (end - at).min(SHOWN) as usize);
                let text = String::from_utf8_lossy(&bytes)
                    .replace('\t', " ")
                    .trim()
                    .to_string();
                let number = self.buffer.line_of(self.index.as_ref(), at);
                Bookmark { at, number, text }
            })
            .collect()
    }

    /// Which of the rows shown begin a bookmarked line.
    pub(crate) fn row_bookmarks(&mut self) -> Vec<bool> {
        let lines = self.bookmarks();
        self.spans
            .iter()
            .map(|span| span.index == 0 && lines.binary_search(&span.line).is_ok())
            .collect()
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
    fn a_line_is_marked_and_unmarked_from_anywhere_in_it() {
        let mut view = view_with("one\ntwo\nthree");
        view.caret = 6;
        view.toggle_bookmark();
        view.caret = 13;
        view.toggle_bookmark();
        assert_eq!(view.bookmarks(), [4, 8]);
        view.toggle_bookmark();
        assert_eq!(view.bookmarks(), [4]);
    }

    #[test]
    fn next_and_previous_go_round() {
        let mut view = view_with("a\nb\nc\nd\n");
        assert!(!view.next_bookmark(true));
        view.restore_bookmarks(&[2, 6, 99]);
        assert_eq!(view.bookmarks(), [2, 6]);
        let mut at = |forward| {
            view.next_bookmark(forward);
            view.caret
        };
        assert_eq!([at(true), at(true), at(true), at(false)], [2, 6, 2, 6]);
    }

    #[test]
    fn the_rows_and_the_list_show_them() {
        let mut view = view_with("a\n\tb \nc");
        view.restore_bookmarks(&[3]);
        view.rows(10);
        assert_eq!(view.row_bookmarks(), [false, true, false]);
        let listed = view.bookmark_list();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].at, listed[0].number, listed[0].text.as_str()),
            (2, Some(2), "b")
        );
    }
}
