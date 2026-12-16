//! Several carets: added with Ctrl+click or by selecting the next occurrence,
//! or all down a column (Alt+drag, Alt+Shift+arrows). The main caret is the
//! document's own; the others are kept here. A column is kept as its two
//! corners, whatever its height, and becomes a caret a line when something is
//! done with it. What is done at all of them is in `multi/edit.rs`.
//!
//! The carets hold offsets of one state of the text: an edit made another way
//! (an undo, a command on lines) leaves them out of date, and they are gone.

use std::sync::atomic::AtomicBool;

use y_text::search::{Query, find_next};

use super::TextView;

mod edit;

/// The most carets, and the most lines of a column something is done with.
pub(super) const MAX_CARETS: usize = 10_000;
/// The longest selection whose next occurrence is looked for, in bytes.
const NEEDLE_MAX: u64 = 4096;

/// A caret, and the other end of its selection (the same place without one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sel {
    pub anchor: u64,
    pub caret: u64,
}

impl Sel {
    pub(super) fn at(caret: u64) -> Self {
        Self {
            anchor: caret,
            caret,
        }
    }

    pub(super) fn start(self) -> u64 {
        self.anchor.min(self.caret)
    }

    pub(super) fn end(self) -> u64 {
        self.anchor.max(self.caret)
    }
}

/// A corner of a column: the start of its line, and the column in it, which
/// may be past the line's end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Corner {
    line: u64,
    col: usize,
}

#[derive(Clone, Copy, Debug)]
struct Column {
    anchor: Corner,
    head: Corner,
}

impl Column {
    fn lines(self) -> (u64, u64) {
        (
            self.anchor.line.min(self.head.line),
            self.anchor.line.max(self.head.line),
        )
    }
}

/// Which way Alt+Shift+arrow grows a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Default)]
pub(super) struct Multi {
    others: Vec<Sel>,
    column: Option<Column>,
    /// The revision of the text they were made for.
    revision: u64,
    /// The revision after the last character typed at them: the next one is
    /// the same step of undo.
    typed: Option<u64>,
    /// The word taken as the first occurrence: while it is selected, the next
    /// ones are whole words too.
    word: Option<Sel>,
    /// The carets are moved one after the other: the view stays.
    holding: bool,
    /// More than [`MAX_CARETS`] were asked for.
    refused: Option<&'static str>,
}

/// What a shown row has of the carets that are not the main one: the cells
/// selected, and the cells of the carets.
#[derive(Default)]
pub(crate) struct RowCarets {
    pub selected: Vec<(usize, usize)>,
    pub carets: Vec<usize>,
}

impl TextView {
    /// Back to one caret, the main one.
    pub fn single(&mut self) {
        self.multi.others.clear();
        self.multi.column = None;
        self.multi.typed = None;
        self.multi.word = None;
    }

    fn others(&self) -> &[Sel] {
        if self.multi.revision == self.buffer.revision() {
            &self.multi.others
        } else {
            &[]
        }
    }

    fn column(&self) -> Option<Column> {
        self.multi
            .column
            .filter(|_| self.multi.revision == self.buffer.revision())
    }

    /// There is more than the one caret.
    pub fn is_multi(&self) -> bool {
        self.column().is_some() || !self.others().is_empty()
    }

    /// How many carets there are, outside a column.
    pub fn caret_count(&self) -> usize {
        1 + self.others().len()
    }

    pub fn is_column(&self) -> bool {
        self.column().is_some()
    }

    /// Whether more carets were asked for than there can be, once.
    pub(crate) fn refuse(&mut self, why: &'static str) {
        self.multi.refused = Some(why);
    }

    pub fn take_refused(&mut self) -> Option<&'static str> {
        self.multi.refused.take()
    }

    pub(super) fn holds_view(&self) -> bool {
        self.multi.holding
    }

    /// Something is selected at a caret other than the main one, or the
    /// column has a width.
    pub(super) fn selected_at_carets(&self) -> bool {
        match self.column() {
            Some(column) => column.anchor.col != column.head.col,
            None => self.others().iter().any(|s| s.anchor != s.caret),
        }
    }

    /// The main caret and its selection.
    fn main_sel(&self) -> Sel {
        Sel {
            anchor: self.anchor.unwrap_or(self.caret),
            caret: self.caret,
        }
    }

    /// The carets of a column, one a line, and which is the main one.
    fn column_sels(&mut self, column: Column) -> Option<(Vec<Sel>, usize)> {
        let (first, last) = column.lines();
        let mut sels = Vec::new();
        let (mut line, mut main) = (first, 0);
        loop {
            if sels.len() == MAX_CARETS {
                self.refuse("Too many carets: 10,000 at most");
                return None;
            }
            if line == column.head.line {
                main = sels.len();
            }
            sels.push(Sel {
                anchor: self.byte_in(line, column.anchor.col),
                caret: self.byte_in(line, column.head.col),
            });
            if line >= last {
                break;
            }
            let next = self.buffer.next_line_start(line);
            if next <= line {
                break;
            }
            line = next;
        }
        Some((sels, main))
    }

    /// Every caret, in the text's order, and which is the main one. None for
    /// a column too tall.
    pub(super) fn all_sels(&mut self) -> Option<(Vec<Sel>, usize)> {
        if let Some(column) = self.column() {
            return self.column_sels(column);
        }
        let main = self.main_sel();
        let mut sels = self.others().to_vec();
        sels.push(main);
        sels.sort_by_key(|s| (s.start(), s.end()));
        let at = sels.iter().position(|&s| s == main).unwrap_or(0);
        Some((sels, at))
    }

    /// Takes these carets (in order), those that meet made one.
    pub(super) fn set_sels(&mut self, sels: Vec<Sel>, main: usize) {
        let chosen = sels.get(main).copied().unwrap_or(Sel::at(self.caret));
        let mut kept: Vec<Sel> = Vec::with_capacity(sels.len());
        for sel in sels {
            match kept.last() {
                Some(last) if sel.start() < last.end() || sel.start() == last.start() => {}
                _ => kept.push(sel),
            }
        }
        // The main one may have been taken into its neighbour.
        let at = kept
            .iter()
            .rposition(|s| s.start() <= chosen.start())
            .unwrap_or(0);
        let main = if kept.is_empty() {
            chosen
        } else {
            kept.remove(at)
        };
        self.caret = main.caret;
        self.anchor = (main.anchor != main.caret).then_some(main.anchor);
        self.multi.others = kept;
        self.multi.column = None;
        self.multi.revision = self.buffer.revision();
    }

    /// Ctrl+click: a caret more where the pointer is, which becomes the main
    /// one (a drag from there selects); on one of the carets, that one goes.
    pub(crate) fn add_caret(&mut self, row: usize, col: usize) {
        let Some((at, upper)) = self.offset_at(row, col) else {
            return;
        };
        let Some((mut sels, mut main)) = self.all_sels() else {
            return;
        };
        if sels.len() > 1
            && let Some(on) = sels.iter().position(|&s| s == Sel::at(at))
        {
            sels.remove(on);
            main = if on < main {
                main - 1
            } else {
                main.min(sels.len() - 1)
            };
            self.set_sels(sels, main);
            self.anchor = None;
            return;
        }
        if sels.len() >= MAX_CARETS {
            self.refuse("Too many carets: 10,000 at most");
            return;
        }
        let place = sels.partition_point(|s| s.start() < at);
        sels.insert(place, Sel::at(at));
        self.set_sels(sels, place);
        self.anchor = Some(self.caret);
        self.upper = upper.then_some(at);
        self.multi.typed = None;
    }

    /// Selects the word at the caret, then each time the next occurrence of
    /// the selection, with a caret of its own.
    pub(crate) fn select_next(&mut self) {
        let Some((mut sels, mut main)) = self.all_sels() else {
            return;
        };
        let current = sels[main];
        if current.anchor == current.caret {
            if let Some((start, end)) = self.word_around(current.caret) {
                let word = Sel {
                    anchor: start,
                    caret: end,
                };
                sels[main] = word;
                self.set_sels(sels, main);
                self.multi.word = Some(word);
                self.reveal();
            }
            return;
        }
        let length = current.end() - current.start();
        if length > NEEDLE_MAX || sels.len() >= MAX_CARETS {
            return;
        }
        let needle = self.buffer.read(current.start(), length as usize);
        let query = std::str::from_utf8(&needle).ok().and_then(|text| {
            let words = self.multi.word.is_some_and(|word| sels.contains(&word));
            Query::new(text, true, words)
        });
        let Some(query) = query else {
            return;
        };
        let (mut from, size) = (current.end(), self.buffer.len());
        // Those selected already are passed over, once round at most.
        for _ in 0..=sels.len() {
            let never = AtomicBool::new(false);
            let Some(Some((a, b))) = find_next(&mut self.buffer, &query, (0, size), from, &never)
            else {
                return;
            };
            if sels.iter().any(|s| s.start() < b && a < s.end()) {
                from = b;
                continue;
            }
            main = sels.partition_point(|s| s.start() < a);
            sels.insert(
                main,
                Sel {
                    anchor: a,
                    caret: b,
                },
            );
            self.set_sels(sels, main);
            self.reveal();
            return;
        }
    }

    /// Alt+press: a column starts here.
    pub(crate) fn start_column(&mut self, row: usize, col: usize) {
        let Some((line, col)) = self.cell_column(row, col) else {
            return;
        };
        let corner = Corner { line, col };
        self.take_column(Column {
            anchor: corner,
            head: corner,
        });
    }

    /// Alt+Shift+press: a column from the caret (from where the selection or
    /// the column already there started) to the pointer.
    pub(crate) fn extend_column(&mut self, row: usize, col: usize) {
        let Some((line, col)) = self.cell_column(row, col) else {
            return;
        };
        let anchor = match self.column() {
            Some(column) => column.anchor,
            None => self.corner_at(self.anchor.unwrap_or(self.caret)),
        };
        self.take_column(Column {
            anchor,
            head: Corner { line, col },
        });
    }

    /// The corner at the byte `at`.
    fn corner_at(&mut self, at: u64) -> Corner {
        let line = self.buffer.line_start(at);
        Corner {
            line,
            col: self.column_in(line, at),
        }
    }

    /// The other corner goes where the pointer is.
    pub(crate) fn drag_column(&mut self, row: usize, col: usize) {
        let (Some(mut column), Some((line, col))) = (self.column(), self.cell_column(row, col))
        else {
            return;
        };
        column.head = Corner { line, col };
        self.take_column(column);
    }

    /// Alt+Shift+arrow: the column grows from the caret.
    pub(crate) fn grow_column(&mut self, way: Direction) {
        let mut column = match self.column() {
            Some(column) => column,
            None => {
                let corner = self.corner_at(self.caret);
                Column {
                    anchor: corner,
                    head: corner,
                }
            }
        };
        let head = &mut column.head;
        match way {
            Direction::Left => head.col = head.col.saturating_sub(1),
            Direction::Right => head.col += 1,
            Direction::Up => {
                if head.line > 0 {
                    head.line = self.buffer.prev_line_start(head.line);
                }
            }
            Direction::Down => {
                let next = self.buffer.next_line_start(head.line);
                // There is a line after the last break, not after a last
                // line that has none.
                if self.buffer.line_start(next) == next {
                    head.line = next;
                }
            }
        }
        self.take_column(column);
    }

    fn take_column(&mut self, column: Column) {
        self.single();
        self.caret = self.byte_in(column.head.line, column.head.col);
        self.anchor = None;
        self.upper = None;
        self.want_col = None;
        self.multi.column = Some(column);
        self.multi.revision = self.buffer.revision();
        self.buffer.break_typing();
        self.reveal();
    }

    /// A move of the caret, made at each.
    pub(super) fn move_each(&mut self, extend: bool, step: impl Fn(&mut Self)) {
        let Some((sels, main)) = self.all_sels() else {
            return;
        };
        self.multi.column = None;
        self.multi.holding = true;
        let mut moved = Vec::with_capacity(sels.len());
        for sel in sels {
            self.caret = sel.caret;
            self.anchor = (sel.anchor != sel.caret).then_some(sel.anchor);
            self.move_one(extend, &step);
            moved.push(self.main_sel());
        }
        self.multi.holding = false;
        let chosen = moved.get(main).copied();
        moved.sort_by_key(|s| (s.start(), s.end()));
        let main = moved.iter().position(|&s| Some(s) == chosen).unwrap_or(0);
        self.set_sels(moved, main);
        self.multi.typed = None;
        self.reveal();
    }

    /// Left or Right with selections: each caret to its start or end.
    pub(super) fn collapse_each(&mut self, left: bool) -> bool {
        let Some((mut sels, main)) = self.all_sels() else {
            return true;
        };
        if sels.iter().all(|s| s.anchor == s.caret) {
            return false;
        }
        for sel in &mut sels {
            *sel = Sel::at(if left { sel.start() } else { sel.end() });
        }
        self.set_sels(sels, main);
        self.multi.typed = None;
        self.reveal();
        true
    }

    /// Whether the pointer is on a selection of one of the carets.
    pub(super) fn inside_a_selection(&mut self, row: usize, col: usize) -> bool {
        let others = self.carets_on(row);
        others
            .selected
            .into_iter()
            .chain(self.selection_columns(row))
            .any(|(from, to)| from <= col && col < to)
    }

    /// What the shown row `row` has of the column or the other carets.
    pub(crate) fn carets_on(&mut self, row: usize) -> RowCarets {
        let mut found = RowCarets::default();
        let Some(&span) = self.spans.get(row) else {
            return found;
        };
        let sels = if let Some(column) = self.column() {
            let (first, last) = column.lines();
            if span.line < first || span.line > last {
                return found;
            }
            vec![Sel {
                anchor: self.byte_in(span.line, column.anchor.col),
                caret: self.byte_in(span.line, column.head.col),
            }]
        } else {
            self.others().to_vec()
        };
        let end = if span.ends_line { span.end } else { span.to };
        for sel in sels {
            if sel.anchor != sel.caret {
                found
                    .selected
                    .extend(self.range_columns(&span, sel.start(), sel.end()));
            }
            // At a wrapped row's end it is the next row's.
            let here =
                sel.caret >= span.from && (sel.caret < end || span.ends_line && sel.caret == end);
            if here {
                found
                    .carets
                    .push(self.cells_between(&span, sel.caret, sel.caret).0);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests;
