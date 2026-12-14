//! The screen rows: a line each, or several when the words are wrapped. The
//! rows shown, moving from one to the next, what a click hits, and keeping the
//! caret in sight, up and down and, without wrapping, across.
//!
//! A cell of the screen is counted from the first column of the text area. A
//! row knows the cell where its first byte is drawn (`x`), which is left of
//! the area (negative) when the text is scrolled across, and right of it for a
//! wrapped row under an indent.

use std::borrow::Cow;

use y_text::encoding::LineEnding;
use y_text::lexer::{Span, State, Syntax, lex_line};

use super::line::{Cells, Line, Wrap};
use super::{Row, TextView};
use crate::document::marks;

/// The colour of the first line shown comes from lexing this many bytes before
/// it at most (0.4 ms for 64 KB): a block comment or a string that starts
/// further back is not known. Checkpoints would know, but an edit moves them
/// all; this costs no memory and cannot go stale.
const LOOKBACK: u64 = 64 * 1024;
/// A line is coloured up to this many bytes.
const LEX_CAP: u64 = 64 * 1024;
/// The cells kept between the caret and the edge it was scrolled from.
const SIDE_ROOM: usize = 4;

/// One row of the screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowSpan {
    /// The line it is of, where the line's text ends, and the next line.
    pub line: u64,
    pub end: u64,
    pub next: u64,
    /// Which of the line's rows it is.
    pub index: usize,
    /// The bytes it shows.
    pub from: u64,
    pub to: u64,
    /// The column of `from`, and the cell it is drawn in.
    col: usize,
    x: i64,
    /// It is the line's last row.
    pub ends_line: bool,
}

impl RowSpan {
    fn whole_line(&self) -> Line {
        Line {
            start: self.line,
            end: self.end,
        }
    }

    /// Where the caret can be on this row ends.
    fn last(&self) -> u64 {
        if self.ends_line { self.end } else { self.to }
    }
}

/// A line's text, lexed once for all its rows.
struct Lexed {
    line: u64,
    bytes: Vec<u8>,
    spans: Vec<Span>,
}

impl Lexed {
    /// The runs that are in `[from, to)` (from the line's start), as offsets
    /// in the text of that part.
    fn part(&self, from: usize, to: usize) -> Vec<Span> {
        if from >= self.bytes.len() {
            return Vec::new();
        }
        // Where `from` is in the text the lexer saw: a stray byte took more.
        let before = match String::from_utf8_lossy(&self.bytes[..from]) {
            Cow::Borrowed(text) => text.len(),
            Cow::Owned(text) => text.len(),
        };
        let length = to - from;
        self.spans
            .iter()
            .filter(|s| s.end > before && s.start < before + length)
            .map(|s| Span {
                start: s.start.saturating_sub(before),
                end: (s.end - before).min(length),
                kind: s.kind,
            })
            .collect()
    }
}

impl TextView {
    fn cells(&self) -> Cells {
        Cells {
            tab: self.tab_width,
            shown: self.shown,
        }
    }

    /// The line that starts at `start`, and where the next one starts.
    pub(super) fn line_at(&mut self, start: u64) -> (Line, u64) {
        let cells = self.cells();
        self.cache.bounds(&mut self.buffer, start, cells)
    }

    /// Where the line holding the byte at `at` starts.
    pub(super) fn start_of(&mut self, at: u64) -> u64 {
        let cells = self.cells();
        self.cache.start_of(&mut self.buffer, at, cells)
    }

    /// The column of the byte at `at` in the line starting at `start`.
    pub(super) fn column_in(&mut self, start: u64, at: u64) -> usize {
        let (line, _) = self.line_at(start);
        let cells = self.cells();
        self.cache.column(&mut self.buffer, line, cells, at)
    }

    /// The byte of column `col` in the line starting at `start`.
    pub(super) fn byte_in(&mut self, start: u64, col: usize) -> u64 {
        let (line, _) = self.line_at(start);
        let cells = self.cells();
        self.cache.byte_near(&mut self.buffer, line, cells, col)
    }

    fn wrapping(&self) -> Wrap {
        Wrap {
            // A cell is left for the caret and for a blank that hangs.
            width: self.width.saturating_sub(1).max(2),
            indent: self.wrap_indents(),
        }
    }

    /// The row `index` (the last one if there are fewer) of the line starting
    /// at `start`.
    fn row(&mut self, start: u64, index: usize) -> RowSpan {
        let (line, next) = self.line_at(start);
        let cells = self.cells();
        let whole = RowSpan {
            line: start,
            end: line.end,
            next,
            index: 0,
            from: line.start,
            to: line.end,
            col: 0,
            x: 0,
            ends_line: true,
        };
        if !self.wrap {
            let (buffer, cache) = (&mut self.buffer, &mut self.cache);
            let (from, col) = cache.step_over(buffer, line, cells, self.left);
            let past = self.left.saturating_add(self.width).saturating_add(1);
            let (to, _) = cache.step_over(buffer, line, cells, past);
            return RowSpan {
                from,
                to,
                col,
                x: col as i64 - self.left as i64,
                ..whole
            };
        }
        let wrap = self.wrapping();
        let rows = self.cache.rows(&mut self.buffer, line, cells, wrap);
        let index = index.min(rows.starts.len() - 1);
        let (from, col) = rows.starts[index];
        let next_row = rows.starts.get(index + 1);
        RowSpan {
            index,
            from: line.start + u64::from(from),
            to: next_row.map_or(line.end, |&(to, _)| line.start + u64::from(to)),
            col: col as usize,
            x: if index == 0 { 0 } else { rows.indent as i64 },
            ends_line: next_row.is_none(),
            ..whole
        }
    }

    /// The row of the line starting at `start` that holds the byte `offset`
    /// of that line.
    fn row_holding(&mut self, start: u64, offset: u64) -> RowSpan {
        if !self.wrap {
            return self.row(start, 0);
        }
        let (line, _) = self.line_at(start);
        let (cells, wrap) = (self.cells(), self.wrapping());
        let index = self
            .cache
            .rows(&mut self.buffer, line, cells, wrap)
            .row_of(offset);
        self.row(start, index)
    }

    /// The row the caret at `at` is shown on: at a byte where a wrapped row
    /// starts it may be the end of the row before (see `upper`).
    pub(super) fn row_at(&mut self, at: u64) -> RowSpan {
        let start = self.start_of(at);
        let row = self.row_holding(start, at - start);
        if row.index > 0 && row.from == at && self.upper == Some(at) {
            return self.row(start, row.index - 1);
        }
        row
    }

    pub(super) fn next_row(&mut self, row: &RowSpan) -> Option<RowSpan> {
        if !row.ends_line {
            return Some(self.row(row.line, row.index + 1));
        }
        // After the last break there is an empty line.
        (row.next < self.buffer.len() || row.next > row.end).then(|| self.row(row.next, 0))
    }

    pub(super) fn prev_row(&mut self, row: &RowSpan) -> Option<RowSpan> {
        if row.index > 0 {
            return Some(self.row(row.line, row.index - 1));
        }
        (row.line > 0).then(|| {
            let previous = self.buffer.prev_line_start(row.line);
            self.row(previous, usize::MAX)
        })
    }

    pub(super) fn top_row(&mut self) -> RowSpan {
        let size = self.buffer.len();
        if self.top > size {
            let last = self.buffer.line_start(size);
            self.set_top(last, 0);
        }
        self.row_holding(self.top, self.top_sub)
    }

    pub(super) fn set_top(&mut self, line: u64, sub: u64) {
        self.top = line;
        self.top_sub = sub;
    }

    pub(super) fn set_top_row(&mut self, row: &RowSpan) {
        self.set_top(row.line, if self.wrap { row.from - row.line } else { 0 });
    }

    /// The cell of the byte at `at`, a byte of the row's line.
    fn cell_of(&mut self, row: &RowSpan, at: u64) -> i64 {
        let cells = self.cells();
        let col = self
            .cache
            .column(&mut self.buffer, row.whole_line(), cells, at);
        row.x + col as i64 - row.col as i64
    }

    /// The cells of `[from, to)` that are on the screen.
    pub(super) fn cells_between(&mut self, row: &RowSpan, from: u64, to: u64) -> (usize, usize) {
        let most = self.width.saturating_add(1) as i64;
        let first = self.cell_of(row, from).clamp(0, most);
        let last = self.cell_of(row, to).clamp(0, most);
        (first as usize, last as usize)
    }

    /// The column of the line that cell `cell` of the row is at.
    fn column_of_cell(row: &RowSpan, cell: i64) -> usize {
        row.col + usize::try_from(cell - row.x).unwrap_or(0)
    }

    /// The byte of column `col` on the row, and whether it is the end of a
    /// wrapped row (the caret is then shown there, not on the next one).
    fn byte_on(&mut self, row: &RowSpan, col: usize) -> (u64, bool) {
        let cells = self.cells();
        let found = self
            .cache
            .byte_near(&mut self.buffer, row.whole_line(), cells, col);
        if !self.wrap {
            return (found, false);
        }
        let at = found.clamp(row.from, row.last());
        (at, !row.ends_line && at == row.to)
    }

    /// The line of the shown row `row` (the last if past it), and the column
    /// of the line at its cell `cell`, which may be past the line's end.
    pub(super) fn cell_column(&mut self, row: usize, cell: usize) -> Option<(u64, usize)> {
        let row = *self.spans.get(row).or_else(|| self.spans.last())?;
        Some((row.line, Self::column_of_cell(&row, cell as i64)))
    }

    /// The byte at cell `cell` of the shown row `row` (the last row if `row`
    /// is past it), and whether it is the end of a wrapped row.
    pub(super) fn offset_at(&mut self, row: usize, cell: usize) -> Option<(u64, bool)> {
        let row = *self.spans.get(row).or_else(|| self.spans.last())?;
        let col = Self::column_of_cell(&row, cell as i64);
        Some(self.byte_on(&row, col))
    }

    /// The columns of a row that Up and Down try to keep: the cell on the
    /// screen for a wrapped row, the line's column else.
    pub(super) fn kept_column(&mut self, row: &RowSpan, at: u64) -> usize {
        if self.wrap {
            self.cell_of(row, at).max(0) as usize
        } else {
            self.column_in(row.line, at)
        }
    }

    /// The caret goes to the row above or below, at the column `want`; to the
    /// start or the end of the text if there is none.
    pub(super) fn step_row(&mut self, up: bool, want: usize) {
        let here = self.row_at(self.caret);
        let there = if up {
            self.prev_row(&here)
        } else {
            self.next_row(&here)
        };
        let (at, upper) = match there {
            Some(row) => {
                let col = if self.wrap {
                    Self::column_of_cell(&row, want as i64)
                } else {
                    want
                };
                self.byte_on(&row, col)
            }
            None => (if up { 0 } else { here.end }, false),
        };
        self.caret = at;
        self.upper = upper.then_some(at);
    }

    /// The lines from the top, `count` rows of them at most, ready to draw
    /// (tabs as spaces, special characters marked). A text that ends with a
    /// break, or is empty, has a last empty line, where the caret can be.
    pub(crate) fn rows(&mut self, count: usize) -> Vec<Row> {
        let mut rows = Vec::with_capacity(count);
        self.spans.clear();
        self.visible = count.max(1);
        let syntax = if self.colours {
            self.language().syntax()
        } else {
            None
        };
        let mut state = match syntax {
            Some(syntax) => self.state_at(syntax, self.top),
            None => State::Normal,
        };
        let mut lexed: Option<Lexed> = None;
        let mut next = Some(self.top_row());
        while let Some(span) = next.filter(|_| rows.len() < count) {
            if let Some(syntax) = syntax
                && lexed.as_ref().is_none_or(|l| l.line != span.line)
            {
                lexed = Some(self.lex(syntax, span.whole_line(), &mut state));
            }
            rows.push(self.shape_row(&span, lexed.as_ref()));
            if !self.wrap {
                let width = self.column_in(span.line, span.end);
                self.widest = self.widest.max(width);
            }
            self.spans.push(span);
            next = self.next_row(&span);
        }
        let end = self
            .spans
            .last()
            .map_or(0, |s| if s.ends_line { s.next } else { s.to });
        self.spanned = end.saturating_sub(self.top_byte());
        rows
    }

    fn lex(&mut self, syntax: &Syntax, line: Line, state: &mut State) -> Lexed {
        let length = (line.end - line.start).min(LEX_CAP);
        let bytes = self.buffer.read(line.start, length as usize);
        let mut spans = Vec::new();
        *state = lex_line(syntax, *state, &String::from_utf8_lossy(&bytes), &mut spans);
        Lexed {
            line: line.start,
            bytes,
            spans,
        }
    }

    fn shape_row(&mut self, span: &RowSpan, lexed: Option<&Lexed>) -> Row {
        let bytes = self.buffer.read(span.from, (span.to - span.from) as usize);
        let text = String::from_utf8_lossy(&bytes);
        let ending = (span.to == span.end && span.next > span.end).then_some(
            // A CR file is read with its breaks made LF.
            match (self.format.line_ending, span.next - span.end) {
                (LineEnding::Cr, _) => "CR",
                (_, 2) => "CRLF",
                _ => "LF",
            },
        );
        let shaped = marks::shape(&text, ending, self.tab_width, self.shown);
        let mut spans = lexed.map_or_else(Vec::new, |l| {
            l.part(
                (span.from - span.line) as usize,
                (span.to - span.line) as usize,
            )
        });
        for run in &mut spans {
            (run.start, run.end) = (shaped.place(run.start), shaped.place(run.end));
        }
        Row {
            text: shaped.text,
            spans,
            marks: shaped.marks,
            x: span.x,
        }
    }

    /// The lexer's state at the start of the line at `at`: lexed from a line
    /// start [`LOOKBACK`] bytes back (or the start of the text).
    fn state_at(&mut self, syntax: &Syntax, at: u64) -> State {
        let from = self.buffer.line_start(at.saturating_sub(LOOKBACK));
        let mut state = State::Normal;
        if from >= at {
            return state;
        }
        let bytes = self.buffer.read(from, (at - from) as usize);
        let text = String::from_utf8_lossy(&bytes);
        let mut spans = Vec::new();
        for line in text.split_inclusive('\n') {
            let line = line.trim_end_matches(['\n', '\r']);
            let line = &line[..line.floor_char_boundary(LEX_CAP as usize)];
            spans.clear();
            state = lex_line(syntax, state, line, &mut spans);
        }
        state
    }

    /// The row of the rows shown that holds the caret, and its cell there.
    pub(crate) fn caret_cell(&mut self) -> Option<(usize, usize)> {
        let at = self.row_at(self.caret);
        let row = self
            .spans
            .iter()
            .position(|s| s.line == at.line && s.index == at.index)?;
        let span = self.spans[row];
        let cell = usize::try_from(self.cell_of(&span, self.caret)).ok()?;
        Some((row, cell))
    }

    /// The shown row and the cell of the drop's place, while a selection is
    /// dragged.
    pub(crate) fn drop_cell(&mut self) -> Option<(usize, usize)> {
        let at = self.drop?;
        let target = self.row_at(at);
        let row = self
            .spans
            .iter()
            .position(|s| s.line == target.line && s.index == target.index)?;
        let span = self.spans[row];
        let cell = usize::try_from(self.cell_of(&span, at)).ok()?;
        Some((row, cell))
    }

    /// The selection dragged would land at cell `cell` of the shown row
    /// `row`.
    pub(crate) fn drag_drop_to(&mut self, row: usize, cell: usize) {
        self.drop = self.offset_at(row, cell).map(|(at, _)| at);
    }

    /// The drag ended: the selection lands (moved, or copied) if `dropped`.
    /// `true` if the text changed.
    pub(crate) fn end_drag(&mut self, dropped: bool, copy: bool) -> bool {
        match self.drop.take() {
            Some(at) if dropped => self.drop_selection(at, copy),
            _ => false,
        }
    }

    /// Where the caret's line starts, to mark it; not with a selection or
    /// several carets.
    pub(crate) fn caret_line(&mut self) -> Option<u64> {
        (self.selection().is_none() && !self.is_multi()).then(|| self.start_of(self.caret))
    }

    /// Whether the shown row `row` is of the line starting at `line`.
    pub(crate) fn row_is_of(&self, row: usize, line: u64) -> bool {
        self.spans.get(row).is_some_and(|s| s.line == line)
    }

    /// The cells of the shown row `row` that are selected, from and up to; a
    /// selection that goes past the line's end takes one more cell, for the
    /// line break.
    pub(crate) fn selection_columns(&mut self, row: usize) -> Option<(usize, usize)> {
        let (from, to) = self.selection()?;
        let span = *self.spans.get(row)?;
        self.range_columns(&span, from, to)
    }

    /// The cells of the row that `[from, to)` covers.
    pub(super) fn range_columns(
        &mut self,
        span: &RowSpan,
        from: u64,
        to: u64,
    ) -> Option<(usize, usize)> {
        let start = if self.wrap { span.from } else { span.line };
        let after = if span.ends_line {
            span.next.max(span.line + 1)
        } else {
            span.to
        };
        if to <= start || from >= after {
            return None;
        }
        let end = span.last();
        let (first, mut last) =
            self.cells_between(span, from.clamp(start, end), to.clamp(start, end));
        if span.ends_line && to > span.end {
            last += 1;
        }
        (last > first).then_some((first, last))
    }

    /// The number of each row shown ([`TextView::rows`]): `None` for a row
    /// that is not the first of its line, and for all of them while the lines
    /// above are not counted yet.
    pub(crate) fn row_numbers(&mut self) -> Vec<Option<u64>> {
        let Some(mut number) = self.buffer.line_of(self.index.as_ref(), self.top) else {
            return vec![None; self.spans.len()];
        };
        let mut numbers = Vec::with_capacity(self.spans.len());
        for row in 0..self.spans.len() {
            let span = self.spans[row];
            // A line too long to be one is cut in pieces with no break between.
            let starts_line =
                span.index == 0 && (span.line == 0 || self.buffer.read(span.line - 1, 1) == b"\n");
            number += u64::from(row > 0 && starts_line);
            numbers.push(starts_line.then_some(number));
        }
        numbers
    }

    /// Where the top is between the start (0) and the last page (1).
    pub(crate) fn fraction(&self) -> f64 {
        if self.shows_bytes() {
            return self.hex_fraction();
        }
        let room = self.buffer.len().saturating_sub(self.spanned);
        if room == 0 {
            0.0
        } else {
            (self.top_byte() as f64 / room as f64).min(1.0)
        }
    }

    /// How much of the text the rows shown are (for the thumb's length).
    pub(crate) fn shown_fraction(&self) -> f64 {
        if self.shows_bytes() {
            return self.hex_shown_fraction();
        }
        match self.buffer.len() {
            0 => 1.0,
            size => (self.spanned as f64 / size as f64).min(1.0),
        }
    }

    /// Puts the top where the fraction `f` of the text is, at a row's start.
    pub(crate) fn scroll_to_fraction(&mut self, f: f64) {
        if self.shows_bytes() {
            return self.hex_scroll_to_fraction(f);
        }
        let room = self.buffer.len().saturating_sub(self.spanned);
        let target = (f.clamp(0.0, 1.0) * room as f64) as u64;
        self.scroll_to_byte(target);
    }

    /// Puts the top at the row holding `byte`.
    pub fn scroll_to_byte(&mut self, byte: u64) {
        let byte = byte.min(self.buffer.len());
        if self.shows_bytes() {
            return self.hex_scroll_to_byte(byte);
        }
        let start = self.start_of(byte);
        let row = self.row_holding(start, byte - start);
        self.set_top_row(&row);
    }

    /// Moves by `rows` screen rows (negative: up), stopping at the ends.
    pub(crate) fn scroll_lines(&mut self, rows: i64) {
        if self.shows_bytes() {
            return self.hex_scroll_lines(rows);
        }
        let size = self.buffer.len();
        let mut top = self.top_row();
        for _ in 0..rows.unsigned_abs() {
            let there = if rows > 0 {
                // The empty line after the last break is not put at the top.
                self.next_row(&top).filter(|r| r.line < size)
            } else {
                self.prev_row(&top)
            };
            match there {
                Some(row) => top = row,
                None => break,
            }
        }
        self.set_top_row(&top);
    }

    /// Scrolls, if need be, so the caret is shown.
    pub(crate) fn reveal(&mut self) {
        if self.shows_bytes() {
            return self.hex_reveal();
        }
        let caret = self.row_at(self.caret);
        self.reveal_row(&caret);
        self.reveal_column(self.caret);
    }

    fn reveal_row(&mut self, target: &RowSpan) {
        let top = self.top_row();
        if (target.line, target.index) < (top.line, top.index) {
            self.set_top_row(target);
            return;
        }
        let mut row = Some(top);
        for _ in 0..self.visible {
            match row {
                Some(r) if r.line == target.line && r.index == target.index => return,
                Some(r) => row = self.next_row(&r),
                None => break,
            }
        }
        // Not shown: the row goes at the bottom.
        let mut top = *target;
        for _ in 1..self.visible {
            match self.prev_row(&top) {
                Some(above) => top = above,
                None => break,
            }
        }
        self.set_top_row(&top);
    }

    /// Without wrapping, scrolls across so that the byte at `at` is shown.
    pub(super) fn reveal_column(&mut self, at: u64) {
        if self.wrap {
            return;
        }
        let start = self.start_of(at);
        let col = self.column_in(start, at);
        self.widest = self.widest.max(col);
        let room = SIDE_ROOM.min(self.width / 4);
        if col < self.left {
            self.left = col.saturating_sub(room);
        } else if col >= self.left.saturating_add(self.width) {
            self.left = col + 1 + room - self.width;
        }
    }

    /// The cells the text area holds, set before [`TextView::rows`].
    pub(crate) fn set_width(&mut self, cells: usize) {
        self.width = cells.max(1);
    }

    /// Whether there is something to scroll across. The widest line is the
    /// widest seen: the file is not read whole to know.
    pub(crate) fn wider_than_shown(&self) -> bool {
        !self.wraps() && (self.left > 0 || self.widest >= self.width)
    }

    /// The farthest the text can be scrolled across by hand.
    fn last_left(&self) -> usize {
        (self.widest + 1).saturating_sub(self.width)
    }

    /// Scrolls across by `cells` (negative: left).
    pub(crate) fn scroll_columns(&mut self, cells: i64) {
        if self.wraps() {
            return;
        }
        let back = usize::try_from(cells.unsigned_abs()).unwrap_or(usize::MAX);
        self.left = if cells < 0 {
            self.left.saturating_sub(back)
        } else {
            let most = self.last_left().max(self.left);
            self.left.saturating_add(back).min(most)
        };
    }

    /// Puts the left edge at the fraction `f` of the way across.
    pub(crate) fn scroll_across_to(&mut self, f: f64) {
        self.left = (f.clamp(0.0, 1.0) * self.last_left() as f64).round() as usize;
    }

    /// Where the left edge is between the first column (0) and the last (1),
    /// and how much of the widest line is shown.
    pub(crate) fn across(&self) -> (f64, f64) {
        let shown = (self.width as f64 / (self.widest + 1) as f64).min(1.0);
        let at = match self.last_left() {
            0 => 0.0,
            last => (self.left as f64 / last as f64).min(1.0),
        };
        (at, shown)
    }
}

#[cfg(test)]
mod tests;
