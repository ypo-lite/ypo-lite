//! The caret and the edits: moving by character, line and page, typing,
//! deleting, undo and redo. A character is a UTF-8 sequence (a stray byte
//! counts as one); a tab is shown as four columns; `\r\n` is one step.

use super::{LINE_CAP, TextView};

/// The length of the character that starts `bytes` (a stray byte counts 1).
fn char_len(bytes: &[u8]) -> usize {
    let n = match bytes.first() {
        Some(0xC2..=0xDF) => 2,
        Some(0xE0..=0xEF) => 3,
        Some(0xF0..=0xF4) => 4,
        _ => 1,
    };
    n.min(bytes.len().max(1))
}

/// The columns `bytes` take, as the window draws them.
fn columns(bytes: &[u8]) -> usize {
    let (mut i, mut cols) = (0, 0);
    while i < bytes.len() {
        cols += if bytes[i] == b'\t' { 4 } else { 1 };
        i += char_len(&bytes[i..]);
    }
    cols
}

/// The byte of `bytes` where column `col` is, or the end if it is shorter.
fn offset_of_column(bytes: &[u8], col: usize) -> usize {
    let (mut i, mut cols) = (0, 0);
    while i < bytes.len() {
        let width = if bytes[i] == b'\t' { 4 } else { 1 };
        // A click in the second half of a tab is after it.
        if cols + width / 2 >= col && cols + width > col {
            break;
        }
        cols += width;
        i += char_len(&bytes[i..]);
    }
    i
}

impl TextView {
    /// Edits are refused while a save runs: the text it writes is the one
    /// it was given.
    pub fn can_edit(&self) -> bool {
        self.saving.is_none()
    }

    fn line_bytes(&mut self, start: u64) -> Vec<u8> {
        let end = self.buffer.line_end(start);
        self.buffer
            .read(start, ((end - start) as usize).min(LINE_CAP))
    }

    /// The column of the caret in its line.
    pub fn caret_column(&mut self) -> usize {
        let start = self.buffer.line_start(self.caret);
        let bytes = self
            .buffer
            .read(start, ((self.caret - start) as usize).min(LINE_CAP));
        columns(&bytes)
    }

    /// The row of the lines shown that holds the caret, and its column.
    pub fn caret_cell(&mut self) -> Option<(usize, usize)> {
        let line = self.buffer.line_start(self.caret);
        let row = self.row_starts.iter().position(|&start| start == line)?;
        let bytes = self
            .buffer
            .read(line, ((self.caret - line) as usize).min(LINE_CAP));
        Some((row, columns(&bytes)))
    }

    /// The caret goes to column `col` of the shown row `row` (a click).
    pub fn place_caret(&mut self, row: usize, col: usize) {
        let Some(&start) = self.row_starts.get(row) else {
            return;
        };
        let bytes = self.line_bytes(start);
        self.caret = start + offset_of_column(&bytes, col) as u64;
        self.moved(false);
    }

    /// After the caret moved: typing starts a step of undo anew, and the
    /// caret is in view. `vertical` keeps the column wanted.
    fn moved(&mut self, vertical: bool) {
        if !vertical {
            self.want_col = None;
        }
        self.buffer.break_typing();
        self.reveal();
    }

    /// Scrolls, if need be, so the caret's line is shown.
    pub fn reveal(&mut self) {
        let line = self.buffer.line_start(self.caret);
        if line < self.top {
            self.top = line;
            return;
        }
        let size = self.buffer.len();
        let mut start = self.top;
        for _ in 0..self.visible {
            if start == line {
                return;
            }
            let next = self.buffer.next_line_start(start);
            if next >= size || next <= start {
                // The last line; after its break there is an empty one.
                let broken = next > self.buffer.line_end(start);
                if broken && line == size {
                    return;
                }
                break;
            }
            start = next;
        }
        // Not shown: the caret's line goes at the bottom.
        self.top = line;
        for _ in 1..self.visible {
            if self.top == 0 {
                break;
            }
            self.top = self.buffer.prev_line_start(self.top);
        }
    }

    pub fn move_left(&mut self) {
        if self.caret > 0 {
            let before = self
                .buffer
                .read(self.caret.saturating_sub(4), self.caret.min(4) as usize);
            let mut step = 1;
            if before.ends_with(b"\r\n") {
                step = 2;
            } else {
                while step < before.len() && before[before.len() - step] & 0xC0 == 0x80 {
                    step += 1;
                }
            }
            self.caret -= step as u64;
        }
        self.moved(false);
    }

    pub fn move_right(&mut self) {
        let ahead = self.buffer.read(self.caret, 4);
        let step = if ahead.starts_with(b"\r\n") {
            2
        } else {
            char_len(&ahead)
        };
        self.caret =
            (self.caret + if ahead.is_empty() { 0 } else { step as u64 }).min(self.buffer.len());
        self.moved(false);
    }

    pub fn move_up(&mut self) {
        let col = self.want_col.unwrap_or_else(|| self.caret_column());
        let start = self.buffer.line_start(self.caret);
        if start == 0 {
            self.caret = 0;
        } else {
            let previous = self.buffer.prev_line_start(start);
            let bytes = self.line_bytes(previous);
            self.caret = previous + offset_of_column(&bytes, col) as u64;
        }
        self.want_col = Some(col);
        self.moved(true);
    }

    pub fn move_down(&mut self) {
        let col = self.want_col.unwrap_or_else(|| self.caret_column());
        let end = self.buffer.line_end(self.caret);
        let next = self.buffer.next_line_start(self.caret);
        // No break after this line: it is the last.
        if next > end {
            let bytes = if next < self.buffer.len() {
                self.line_bytes(next)
            } else {
                Vec::new()
            };
            self.caret = next + offset_of_column(&bytes, col) as u64;
        } else {
            self.caret = end;
        }
        self.want_col = Some(col);
        self.moved(true);
    }

    pub fn move_line_start(&mut self) {
        self.caret = self.buffer.line_start(self.caret);
        self.moved(false);
    }

    pub fn move_line_end(&mut self) {
        self.caret = self.buffer.line_end(self.caret);
        self.moved(false);
    }

    pub fn move_doc_start(&mut self) {
        self.caret = 0;
        self.moved(false);
    }

    pub fn move_doc_end(&mut self) {
        self.caret = self.buffer.len();
        self.moved(false);
    }

    /// A page up (`up`) or down: as many lines as are shown, less one.
    pub fn move_page(&mut self, up: bool) {
        let col = self.want_col.unwrap_or_else(|| self.caret_column());
        for _ in 1..self.visible {
            if up {
                self.move_up();
            } else {
                self.move_down();
            }
            self.want_col = Some(col);
        }
    }

    /// Types `text` at the caret.
    pub fn type_text(&mut self, text: &str) {
        if !self.can_edit() {
            return;
        }
        self.buffer.insert(self.caret, text.as_bytes());
        self.caret += text.len() as u64;
        self.want_col = None;
        self.reveal();
    }

    /// Takes out the character before the caret (`\r\n` as one).
    pub fn backspace(&mut self) {
        if !self.can_edit() || self.caret == 0 {
            return;
        }
        let end = self.caret;
        self.move_left();
        self.buffer.delete(self.caret, end);
        self.reveal();
    }

    /// Takes out the character after the caret (`\r\n` as one).
    pub fn delete_forward(&mut self) {
        if !self.can_edit() || self.caret >= self.buffer.len() {
            return;
        }
        let start = self.caret;
        self.move_right();
        let end = self.caret;
        self.caret = start;
        self.buffer.delete(start, end);
        self.reveal();
    }

    pub fn undo(&mut self) {
        if let Some(caret) = self.can_edit().then(|| self.buffer.undo()).flatten() {
            self.caret = caret.min(self.buffer.len());
            self.moved(false);
        }
    }

    pub fn redo(&mut self) {
        if let Some(caret) = self.can_edit().then(|| self.buffer.redo()).flatten() {
            self.caret = caret.min(self.buffer.len());
            self.moved(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_count_characters_and_tabs() {
        assert_eq!(columns(b"abc"), 3);
        assert_eq!(columns("é€".as_bytes()), 2);
        assert_eq!(columns(b"a\tb"), 6);
    }

    #[test]
    fn a_column_is_found_in_a_line() {
        assert_eq!(offset_of_column(b"hello", 0), 0);
        assert_eq!(offset_of_column(b"hello", 3), 3);
        assert_eq!(offset_of_column(b"hello", 99), 5);
        assert_eq!(offset_of_column("é€x".as_bytes(), 2), 5);
        // After a tab, in its second half; before it, in its first.
        assert_eq!(offset_of_column(b"\tx", 1), 0);
        assert_eq!(offset_of_column(b"\tx", 3), 1);
    }

    #[test]
    fn a_stray_byte_is_a_character() {
        assert_eq!(char_len(&[0xFF, b'a']), 1);
        assert_eq!(char_len("€".as_bytes()), 3);
        assert_eq!(char_len(&[0xE2]), 1);
    }
}
