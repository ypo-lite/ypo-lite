//! A binary file as rows of a fixed number of bytes: where the view and the
//! caret are comes from arithmetic alone. No line is looked for, and only the
//! rows shown are read. A row has the digits and the characters of its bytes,
//! or, as the text view, the characters only and more of them.
//!
//! The caret and the selection are the text view's: byte offsets, the
//! selection from the anchor up to the caret. A search, "select all" and a
//! session so work on both views. The row at the top is kept in `top`.

use std::fmt::Write;

use super::{BinaryView, TextView};

/// The bytes a row shows with their digits.
const WITH_DIGITS: u64 = 16;
/// And as characters only.
const PLAIN: u64 = 64;
/// The digits of an offset at least.
const OFFSET_DIGITS: usize = 8;
/// What is read around a row for the matches that cross its ends.
const AROUND: u64 = 256;

/// The cells of a row: the offset, two blanks, the bytes in two groups of
/// eight, two blanks, the characters; or, `plain`, the characters right after
/// the offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub digits: usize,
    pub plain: bool,
}

impl Layout {
    pub(crate) fn per_row(self) -> u64 {
        if self.plain { PLAIN } else { WITH_DIGITS }
    }

    /// The first cell of the digits of byte `col` of a row that has them.
    pub(crate) fn hex_cell(self, col: usize) -> usize {
        self.digits + 2 + 3 * col + usize::from(col >= 8)
    }

    /// The cell of the character of byte `col`.
    pub(crate) fn ascii_cell(self, col: usize) -> usize {
        if self.plain {
            return self.digits + 2 + col;
        }
        // After the last pair of digits, two blanks.
        self.hex_cell(WITH_DIGITS as usize - 1) + 4 + col
    }

    /// The cells of a row.
    pub(crate) fn cells(self) -> usize {
        self.ascii_cell(self.per_row() as usize)
    }

    /// Whether `cell` is in the column of the characters.
    pub(crate) fn is_ascii(self, cell: usize) -> bool {
        self.plain || cell + 1 >= self.ascii_cell(0)
    }

    /// The byte of the row at cell `cell`, the nearest.
    pub(crate) fn column_at(self, cell: usize) -> usize {
        let col = if self.is_ascii(cell) {
            cell.saturating_sub(self.ascii_cell(0))
        } else {
            let mut at = cell.saturating_sub(self.hex_cell(0));
            // The blank between the groups.
            if at >= 3 * 8 {
                at -= 1;
            }
            at / 3
        };
        col.min(self.per_row() as usize - 1)
    }
}

/// A row to draw.
pub(crate) struct HexRow {
    /// The offset of its first byte.
    pub at: u64,
    pub bytes: Vec<u8>,
    /// What the host's search marks, as columns of the row.
    pub found: Vec<(usize, usize)>,
}

/// The digits of `bytes`, at their cells from the first pair's.
pub(crate) fn hex_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(3 * WITH_DIGITS as usize);
    for (i, byte) in bytes.iter().enumerate() {
        if i > 0 {
            out.push_str(if i == 8 { "  " } else { " " });
        }
        // Writing to a `String` does not fail.
        let _ = write!(out, "{byte:02X}");
    }
    out
}

/// The characters of `bytes`: printable ASCII, else a middle dot.
pub(crate) fn ascii_text(bytes: &[u8]) -> String {
    printable(bytes, '\u{B7}')
}

/// Each byte as its ASCII character, `other` for one that has none to print.
fn printable(bytes: &[u8], other: char) -> String {
    bytes
        .iter()
        .map(|&b| {
            if (b' '..=b'~').contains(&b) {
                char::from(b)
            } else {
                other
            }
        })
        .collect()
}

/// `4D 5A 90`, on one line.
fn digits_of(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(3 * bytes.len());
    for byte in bytes {
        // Writing to a `String` does not fail.
        let _ = write!(out, "{byte:02X} ");
    }
    out.pop();
    out
}

impl TextView {
    /// The document is shown as rows of bytes: it is binary, the view is
    /// built, and it is not read as lines of text.
    pub fn shows_bytes(&self) -> bool {
        self.binary_view()
            .is_some_and(|view| view != BinaryView::Plain)
    }

    /// How a binary file is looked at; `None` for a document with one view.
    pub fn binary_view(&self) -> Option<BinaryView> {
        (cfg!(feature = "hex") && self.is_binary()).then_some(self.binary_view)
    }

    /// Looks at a binary file as `view`, the same bytes staying at the top.
    /// `false` for a document that has one view only.
    pub fn set_binary_view(&mut self, view: BinaryView) -> bool {
        match self.binary_view() {
            None => return false,
            Some(now) if now == view => return true,
            Some(_) => {}
        }
        let top = self.top_byte();
        self.single();
        self.binary_view = view;
        (self.top, self.top_sub, self.left) = (0, 0, 0);
        (self.upper, self.want_col, self.widest) = (None, None, 0);
        self.spans.clear();
        self.scroll_to_byte(top);
        true
    }

    /// The bytes of a row.
    pub(crate) fn per_row(&self) -> u64 {
        self.hex_layout().per_row()
    }

    /// The caret is in the column of the characters.
    pub(crate) fn hex_in_ascii(&self) -> bool {
        self.in_ascii || self.binary_view == BinaryView::Binary
    }

    /// Takes the caret to the other column.
    pub(crate) fn hex_switch_column(&mut self) {
        self.in_ascii = !self.in_ascii;
        self.reveal();
    }

    /// Goes to the byte at `at`, shown above the `covered` last rows. `false`
    /// past the end.
    pub(crate) fn go_to_byte(&mut self, at: u64, covered: usize) -> bool {
        if at >= self.buffer.len() {
            return false;
        }
        self.show_match(at, at, covered);
        self.anchor = None;
        true
    }

    /// What is selected, as the column of the caret shows it: the digits, or
    /// the characters. `None` over `most` characters of it.
    pub(super) fn hex_selected_text(&mut self, most: u64) -> Option<String> {
        let (from, to) = self.selection()?;
        // Three characters a byte in digits.
        let ascii = self.hex_in_ascii();
        let most = if ascii { most } else { most / 3 };
        if to - from > most {
            return None;
        }
        let bytes = self.buffer.read(from, (to - from) as usize);
        Some(if ascii {
            printable(&bytes, '.')
        } else {
            digits_of(&bytes)
        })
    }

    pub(crate) fn hex_layout(&self) -> Layout {
        let last = self.buffer.len().saturating_sub(1);
        let needed = (64 - last.leading_zeros() as usize).div_ceil(4);
        Layout {
            digits: needed.max(OFFSET_DIGITS),
            plain: self.binary_view == BinaryView::Binary,
        }
    }

    fn hex_last_row(&self) -> u64 {
        self.buffer.len().saturating_sub(1) / self.per_row()
    }

    /// The row that shows the byte at `at`: the end of the text is after the
    /// last byte, on its row.
    pub(crate) fn hex_row_of(&self, at: u64) -> u64 {
        (at / self.per_row()).min(self.hex_last_row())
    }

    fn hex_top(&self) -> u64 {
        self.hex_row_of(self.top)
    }

    fn hex_set_top(&mut self, row: u64) {
        let row = row.min(self.hex_last_row());
        self.set_top(row * self.per_row(), 0);
    }

    /// The top row when the last one is at the bottom.
    fn hex_last_top(&self) -> u64 {
        (self.hex_last_row() + 1).saturating_sub(self.visible as u64)
    }

    pub(super) fn hex_scroll_to_byte(&mut self, byte: u64) {
        self.hex_set_top(byte / self.per_row());
    }

    pub(super) fn hex_scroll_lines(&mut self, rows: i64) {
        self.hex_set_top(self.hex_top().saturating_add_signed(rows));
    }

    pub(super) fn hex_scroll_to_fraction(&mut self, f: f64) {
        let row = (f.clamp(0.0, 1.0) * self.hex_last_top() as f64).round();
        self.hex_set_top(row as u64);
    }

    pub(super) fn hex_fraction(&self) -> f64 {
        match self.hex_last_top() {
            0 => 0.0,
            last => (self.hex_top() as f64 / last as f64).min(1.0),
        }
    }

    pub(super) fn hex_shown_fraction(&self) -> f64 {
        (self.visible as f64 / (self.hex_last_row() + 1) as f64).min(1.0)
    }

    pub(super) fn hex_at_end(&self) -> bool {
        self.hex_top() >= self.hex_last_top()
    }

    pub(super) fn hex_show_end(&mut self) {
        self.hex_set_top(self.hex_last_top());
    }

    /// Scrolls, if need be, so the caret is shown.
    pub(super) fn hex_reveal(&mut self) {
        let row = self.hex_row_of(self.caret);
        let visible = self.visible as u64;
        if row < self.hex_top() {
            self.hex_set_top(row);
        } else if row >= self.hex_top() + visible {
            self.hex_set_top(row + 1 - visible);
        }
        // Across, the caret's byte in its column.
        let layout = self.hex_layout();
        let per_row = layout.per_row();
        let col = (self.caret - row * per_row).min(per_row - 1) as usize;
        let (cell, wide) = if self.hex_in_ascii() {
            (layout.ascii_cell(col), 1)
        } else {
            (layout.hex_cell(col), 2)
        };
        if col == 0 && cell + wide <= self.width {
            self.left = 0;
        } else if cell < self.left {
            self.left = cell;
        } else if cell + wide > self.left.saturating_add(self.width) {
            self.left = (cell + wide).saturating_sub(self.width);
        }
    }

    /// Shows the row of `start`, in the upper part of the window, unless it is
    /// above the `covered` last rows already.
    pub(super) fn hex_show_match(&mut self, start: u64, covered: usize) {
        let row = self.hex_row_of(start);
        let room = self.visible.saturating_sub(covered).max(1);
        let top = self.hex_top();
        if !(top..top + room as u64).contains(&row) {
            let above = (self.visible / 3).min(room - 1) as u64;
            self.hex_set_top(row.saturating_sub(above));
        }
    }

    /// Prepares a paint: how wide the rows are, and the cell at the left edge.
    pub(crate) fn hex_measure(&mut self) -> (Layout, usize) {
        let layout = self.hex_layout();
        self.spans.clear();
        self.widest = layout.cells() - 1;
        self.left = self.left.min(layout.cells().saturating_sub(self.width));
        (layout, self.left)
    }

    /// The rows from the top, `count` at most.
    pub(crate) fn hex_rows(&mut self, count: usize) -> Vec<HexRow> {
        self.visible = count.max(1);
        let (top, last) = (self.hex_top(), self.hex_last_row());
        let per_row = self.per_row();
        let rows: Vec<HexRow> = (top..=last)
            .take(count)
            .map(|row| {
                let at = row * per_row;
                HexRow {
                    at,
                    bytes: self.buffer.read(at, per_row as usize),
                    found: self.hex_found(at),
                }
            })
            .collect();
        self.spanned = rows.iter().map(|r| r.bytes.len() as u64).sum();
        rows
    }

    /// The columns of the row at `at` that match what is marked.
    fn hex_found(&mut self, at: u64) -> Vec<(usize, usize)> {
        let Some(query) = &self.highlight else {
            return Vec::new();
        };
        let from = at.saturating_sub(AROUND);
        let per_row = self.per_row();
        let bytes = self
            .buffer
            .read(from, (at + per_row + AROUND - from) as usize);
        query
            .matches_in(&bytes)
            .into_iter()
            .filter_map(|(a, b)| columns_of(at, per_row, from + a as u64, from + b as u64))
            .collect()
    }

    /// The columns of the row at `at` that are selected.
    pub(crate) fn hex_selected(&self, at: u64) -> Option<(usize, usize)> {
        let (from, to) = self.selection()?;
        columns_of(at, self.per_row(), from, to)
    }

    /// The caret goes to `at`.
    pub(crate) fn hex_to(&mut self, at: u64) {
        self.caret = at.min(self.buffer.len());
        self.moved(false);
    }

    /// A press on the byte at `at`, in the column of the characters or of the
    /// digits; with `extend` the selection grows to it. The byte the selection
    /// is from, for [`TextView::hex_drag`].
    pub(crate) fn hex_press(&mut self, at: u64, ascii: bool, extend: bool) -> u64 {
        self.in_ascii = ascii;
        self.single();
        self.buffer.break_typing();
        if !extend {
            self.anchor = None;
            self.caret = at.min(self.buffer.len());
            return self.caret;
        }
        let anchor = self.anchor.unwrap_or(self.caret);
        // A selection made backwards ends before its anchor.
        let from = if anchor > self.caret {
            anchor - 1
        } else {
            anchor
        };
        self.hex_drag(from, at);
        from
    }

    /// The pointer is on the byte at `at`: the bytes from `from` to it, both
    /// included, are selected. Staying on `from` selects nothing.
    pub(crate) fn hex_drag(&mut self, from: u64, at: u64) {
        if at == from && self.selection().is_none() {
            return;
        }
        let size = self.buffer.len();
        let (anchor, caret) = if at >= from {
            (from, at + 1)
        } else {
            (from + 1, at)
        };
        (self.anchor, self.caret) = (Some(anchor.min(size)), caret.min(size));
    }

    /// A right click on the byte at `at`: the caret goes there unless it is
    /// selected.
    pub(crate) fn hex_click_for_menu(&mut self, at: u64, ascii: bool) {
        // What "Copy" of the menu takes is what was clicked on.
        self.in_ascii = ascii;
        let inside = self
            .selection()
            .is_some_and(|(from, to)| from <= at && at < to);
        if !inside {
            self.anchor = None;
            self.hex_to(at);
        }
    }

    /// What the status bar says of where the caret is.
    pub(super) fn hex_position(&self) -> String {
        let at = format!("Offset {:X} ({})", self.caret, super::grouped(self.caret));
        match self.selection() {
            Some((from, to)) => format!("{at}    {} selected", super::grouped(to - from)),
            None => at,
        }
    }
}

/// The columns of the row of `per_row` bytes at `at` that `[from, to)` covers.
fn columns_of(at: u64, per_row: u64, from: u64, to: u64) -> Option<(usize, usize)> {
    let (first, last) = (from.max(at), to.min(at + per_row));
    (first < last).then(|| ((first - at) as usize, (last - at) as usize))
}

#[cfg(all(test, feature = "hex"))]
mod tests;
