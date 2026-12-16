//! Measuring a line, however long: the column of a byte, the byte of a column,
//! and where word wrap breaks it. A line is walked in chunks, never read
//! whole; for a long one, what was found is kept until the text changes, so
//! that a paint does not walk it again.

use y_text::buffer::Buffer;

use crate::document::marks::{Shown, step};
use crate::document::width::CLUSTER_WINDOW;

/// What is read at a time.
const CHUNK: usize = 64 * 1024;
/// A line longer than this has checkpoints, one for this many bytes.
const STRIDE: u64 = 4096;
/// The most lines whose measures are kept, of each kind: more than a screen
/// shows.
const KEPT: usize = 128;
/// The most points (checkpoints, rows) those of one kind hold together, a few
/// of them aside: what bounds their memory when the lines are huge.
const POINTS: usize = 32 * 1024;
/// The lines kept whatever their weight.
const ALWAYS: usize = 4;

/// What decides the cells a character takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cells {
    pub tab: usize,
    pub shown: Shown,
}

/// A line without its break: `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub start: u64,
    pub end: u64,
}

/// How a line is wrapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wrap {
    /// The cells of a row (2 at least).
    pub width: usize,
    /// The rows after the first start under the line's indent.
    pub indent: bool,
}

/// Where the rows of a wrapped line start.
#[derive(Debug)]
pub(super) struct Rows {
    /// For each row, its first byte from the line's start and the column of
    /// that byte. There is one row at least.
    pub starts: Vec<(u32, u32)>,
    /// The cells the rows after the first are moved in.
    pub indent: usize,
}

impl Rows {
    /// The row holding the byte `offset` of the line: a byte where a row
    /// starts is that row's.
    pub(super) fn row_of(&self, offset: u64) -> usize {
        self.starts
            .partition_point(|&(from, _)| u64::from(from) <= offset)
            .saturating_sub(1)
    }
}

/// The measures of the lines last looked at, for one state of the text.
#[derive(Default)]
pub(super) struct Cache {
    /// The text's revision and the cells they were measured with.
    state: Option<(u64, Cells)>,
    /// A long line's checkpoints: a byte and its column.
    marked: Vec<(Line, Vec<(u64, usize)>)>,
    wrapped: Vec<(Line, Wrap, std::rc::Rc<Rows>)>,
    /// Where long lines end, and the next starts: finding it reads them.
    bounds: Vec<(Line, u64)>,
}

/// Adds `entry`, the oldest leaving while there are too many or too heavy.
fn keep<T>(list: &mut Vec<T>, entry: T, weight: impl Fn(&T) -> usize) {
    let mut points: usize = list.iter().map(&weight).sum::<usize>() + weight(&entry);
    let mut gone = 0;
    while list.len() - gone >= KEPT || (points > POINTS && list.len() - gone >= ALWAYS) {
        points -= weight(&list[gone]);
        gone += 1;
    }
    list.drain(..gone);
    list.push(entry);
}

/// Calls `each` with every step of `[from, end)`: where it starts, its length,
/// its cells and its first byte; until it returns `false`.
fn walk(
    buffer: &mut Buffer,
    from: u64,
    end: u64,
    cells: Cells,
    mut each: impl FnMut(u64, usize, usize, u8) -> bool,
) {
    let mut at = from;
    while at < end {
        let chunk = buffer.read(at, (end - at).min(CHUNK as u64) as usize);
        let last = at + chunk.len() as u64 >= end;
        let mut i = 0;
        // A step is not cut by the chunk's end: it starts far enough from it.
        while i < chunk.len() && (last || i + CLUSTER_WINDOW <= chunk.len()) {
            let (len, width) = step(&chunk[i..], cells.tab, cells.shown);
            if !each(at + i as u64, len, width, chunk[i]) {
                return;
            }
            i += len;
        }
        // Nothing more can be read (the file was cut short).
        if i == 0 {
            return;
        }
        at += i as u64;
    }
}

impl Cache {
    /// Forgets what was measured of a text that has since changed.
    fn sync(&mut self, buffer: &Buffer, cells: Cells) {
        let state = Some((buffer.revision(), cells));
        if self.state != state {
            *self = Self {
                state,
                ..Self::default()
            };
        }
    }

    /// The line starting at `start`, and where the next one starts.
    pub(super) fn bounds(&mut self, buffer: &mut Buffer, start: u64, cells: Cells) -> (Line, u64) {
        self.sync(buffer, cells);
        if let Some(&found) = self.bounds.iter().find(|(line, _)| line.start == start) {
            return found;
        }
        let next = buffer.next_line_start(start);
        let from = next.saturating_sub(2).max(start);
        let tail = buffer.read(from, (next - from) as usize);
        let breaks = if tail.ends_with(b"\r\n") {
            2
        } else {
            u64::from(tail.ends_with(b"\n"))
        };
        let line = Line {
            start,
            end: next - breaks,
        };
        if line.end - start > STRIDE {
            keep(&mut self.bounds, (line, next), |_| 1);
        }
        (line, next)
    }

    /// Where the line holding the byte at `at` starts.
    pub(super) fn start_of(&mut self, buffer: &mut Buffer, at: u64, cells: Cells) -> u64 {
        self.sync(buffer, cells);
        let holds = |&(line, _): &(Line, u64)| line.start <= at && at <= line.end;
        match self.bounds.iter().copied().find(holds) {
            Some((line, _)) => line.start,
            None => buffer.line_start(at),
        }
    }

    /// The last checkpoint of `line` for which `before` holds, the line's
    /// start if it is short.
    fn checkpoint(
        &mut self,
        buffer: &mut Buffer,
        line: Line,
        cells: Cells,
        before: impl Fn(u64, usize) -> bool,
    ) -> (u64, usize) {
        if line.end - line.start <= STRIDE {
            return (line.start, 0);
        }
        self.sync(buffer, cells);
        let found = match self.marked.iter().position(|(l, _)| *l == line) {
            Some(found) => found,
            None => {
                let mut marks = vec![(line.start, 0)];
                let (mut col, mut next) = (0, line.start + STRIDE);
                walk(buffer, line.start, line.end, cells, |at, _, width, _| {
                    if at >= next {
                        marks.push((at, col));
                        next = at + STRIDE;
                    }
                    col += width;
                    true
                });
                keep(&mut self.marked, (line, marks), |(_, marks)| marks.len());
                self.marked.len() - 1
            }
        };
        let marks = &self.marked[found].1;
        let held = marks.partition_point(|&(at, col)| before(at, col));
        marks[held.saturating_sub(1)]
    }

    /// The column of the byte at `at` (the line's end if `at` is past it).
    pub(super) fn column(
        &mut self,
        buffer: &mut Buffer,
        line: Line,
        cells: Cells,
        at: u64,
    ) -> usize {
        let at = at.clamp(line.start, line.end);
        let (from, mut col) = self.checkpoint(buffer, line, cells, |mark, _| mark <= at);
        walk(buffer, from, at, cells, |_, _, width, _| {
            col += width;
            true
        });
        col
    }

    /// The first step of `line` for which `stop` holds, given its column and
    /// width: where it starts and its column. The line's end if none does.
    fn seek(
        &mut self,
        buffer: &mut Buffer,
        line: Line,
        cells: Cells,
        col: usize,
        stop: impl Fn(usize, usize) -> bool,
    ) -> (u64, usize) {
        let (from, mut at_col) = self.checkpoint(buffer, line, cells, |_, mark| mark <= col);
        let mut found = None;
        walk(buffer, from, line.end, cells, |at, _, width, _| {
            if stop(at_col, width) {
                found = Some(at);
                return false;
            }
            at_col += width;
            true
        });
        (found.unwrap_or(line.end), at_col)
    }

    /// Where the caret goes for column `col`: a click in the second half of a
    /// wide step (a tab) is after it.
    pub(super) fn byte_near(
        &mut self,
        buffer: &mut Buffer,
        line: Line,
        cells: Cells,
        col: usize,
    ) -> u64 {
        let stop = |at, width| at + width / 2 >= col && at + width > col;
        self.seek(buffer, line, cells, col, stop).0
    }

    /// The step that covers column `col`, and the column where it starts.
    pub(super) fn step_over(
        &mut self,
        buffer: &mut Buffer,
        line: Line,
        cells: Cells,
        col: usize,
    ) -> (u64, usize) {
        self.seek(buffer, line, cells, col, |at, width| at + width > col)
    }

    /// The rows of `line` wrapped as `wrap` says.
    pub(super) fn rows(
        &mut self,
        buffer: &mut Buffer,
        line: Line,
        cells: Cells,
        wrap: Wrap,
    ) -> std::rc::Rc<Rows> {
        self.sync(buffer, cells);
        if let Some((_, _, rows)) = self
            .wrapped
            .iter()
            .find(|(l, w, _)| *l == line && *w == wrap)
        {
            return rows.clone();
        }
        let rows = std::rc::Rc::new(wrap_line(buffer, line, cells, wrap));
        let entry = (line, wrap, rows.clone());
        keep(&mut self.wrapped, entry, |(_, _, rows)| rows.starts.len());
        rows
    }
}

fn is_blank(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// The cells of the blanks that start `line`, `most` at most.
fn indent_of(buffer: &mut Buffer, line: Line, cells: Cells, most: usize) -> usize {
    let mut indent = 0;
    walk(buffer, line.start, line.end, cells, |_, _, width, byte| {
        if is_blank(byte) && indent < most {
            indent += width;
            true
        } else {
            false
        }
    });
    indent.min(most)
}

/// Breaks `line` into rows: after the last blank that fits, else (a word, or
/// data, wider than a row) where the row is full. The first blank after a
/// word may hang past the edge, so that a word ending there is not moved.
fn wrap_line(buffer: &mut Buffer, line: Line, cells: Cells, wrap: Wrap) -> Rows {
    // More than half a row of indent would leave no room to read.
    let indent = if wrap.indent {
        indent_of(buffer, line, cells, wrap.width / 2)
    } else {
        0
    };
    let mut starts: Vec<(u32, u32)> = vec![(0, 0)];
    // The column, the start of the current row, the last place to break at.
    let (mut col, mut row) = (0, (line.start, 0));
    let mut after_blank: Option<(u64, usize)> = None;
    let mut was_blank = false;
    walk(
        buffer,
        line.start,
        line.end,
        cells,
        |at, len, width, byte| {
            let blank = is_blank(byte);
            loop {
                let room = if starts.len() == 1 {
                    wrap.width
                } else {
                    wrap.width - indent
                };
                if col - row.1 + width <= room || col == row.1 || (blank && !was_blank) {
                    break;
                }
                row = match after_blank {
                    Some(place) if place.0 > row.0 => place,
                    _ => (at, col),
                };
                starts.push(((row.0 - line.start) as u32, row.1 as u32));
            }
            col += width;
            if blank {
                after_blank = Some((at + len as u64, col));
            }
            was_blank = blank;
            true
        },
    );
    Rows { starts, indent }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod keep_tests {
    use super::*;

    #[test]
    fn the_oldest_leave_when_there_are_too_many_or_too_heavy() {
        let mut list = Vec::new();
        for n in 0..KEPT + 3 {
            keep(&mut list, n, |_| 1);
        }
        assert_eq!((list.len(), list[0]), (KEPT, 3));
        let mut list = Vec::new();
        for n in 0..10 {
            keep(&mut list, n, |_| POINTS);
        }
        assert_eq!(list, [6, 7, 8, 9], "a few stay whatever they weigh");
    }
}
