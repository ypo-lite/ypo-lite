//! Commands on whole lines and on runs of text: moving and deleting lines,
//! joining, the rewrites of `transform`, the case, Enter keeping the indent,
//! and dragging the selection elsewhere. Each is one step of undo.
//!
//! Moving repeats pieces of the text, whatever its size. A rewrite reads what
//! it changes, so it has a limit ([`REWRITE_MAX`]).

use super::TextView;
use super::transform::{Rewrite, cased, rewrite};

/// The most a command reads and writes anew, in bytes: the file is not to be
/// held in memory.
pub const REWRITE_MAX: u64 = 16 * 1024 * 1024;
/// The indent Enter copies, in bytes at most.
const INDENT_MAX: u64 = 4096;

/// What a command on lines did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edited {
    Changed,
    Same,
    /// Over [`REWRITE_MAX`].
    TooBig,
}

impl TextView {
    /// The lines the selection touches (the caret's with none): where the
    /// first starts and where the one after the last does. A selection that
    /// ends at the start of a line does not touch it.
    pub(super) fn line_span(&mut self) -> (u64, u64) {
        let (start, end) = self.selection().unwrap_or((self.caret, self.caret));
        let first = self.buffer.line_start(start);
        let mut last = self.buffer.line_start(end);
        if end > start && last == end && last > first {
            last = self.buffer.prev_line_start(last);
        }
        (first, self.buffer.next_line_start(last))
    }

    fn broken_at(&mut self, end: u64) -> bool {
        end > 0 && self.buffer.read(end - 1, 1) == b"\n"
    }

    /// Ends a group of edits: undo puts the caret back at `before`, redo where
    /// it is now.
    pub(super) fn end_edit(&mut self, before: u64) {
        self.buffer.end_group();
        self.buffer.group_carets(before, self.caret);
        self.want_col = None;
        self.upper = None;
        self.reveal();
    }

    /// The lines of the selection go above the line before them, or below the
    /// one after. `false` if there is none to pass.
    pub(crate) fn move_lines(&mut self, up: bool) -> bool {
        let (first, after) = self.line_span();
        if !self.can_edit() || first == after {
            return false;
        }
        if (up && first == 0) || (!up && after >= self.buffer.len()) {
            return false;
        }
        let before = self.caret;
        let typed = self.typed_break().as_bytes();
        self.buffer.begin_group();
        // How far the lines went: back if up.
        let by = if up {
            let above = self.buffer.prev_line_start(first);
            if self.broken_at(after) {
                self.buffer.repeat(above, first, after);
            } else {
                // The last line, with no break: it gets the one of the line
                // that now follows it.
                let (line, _) = self.line_at(above);
                self.buffer.insert(after, typed);
                self.buffer
                    .repeat(above, line.end, after + typed.len() as u64);
            }
            self.buffer.delete(above, first);
            first - above
        } else {
            let end = self.buffer.next_line_start(after);
            let length = end - after;
            if self.broken_at(end) {
                self.buffer.repeat(after, end, first);
                self.buffer.delete(after + length, end + length);
                length
            } else {
                let last = self.buffer.prev_line_start(after);
                let (line, _) = self.line_at(last);
                let gap = typed.len() as u64;
                self.buffer.repeat(after, end, first);
                self.buffer.insert(first + length, typed);
                let from = line.end + length + gap;
                self.buffer.delete(from, self.buffer.len());
                length + gap
            }
        };
        let size = self.buffer.len();
        let moved = |at: u64| match up {
            true => at - by,
            false => (at + by).min(size),
        };
        (self.caret, self.anchor) = (moved(self.caret), self.anchor.map(moved));
        self.end_edit(before);
        true
    }

    /// Takes out the lines of the selection, the caret keeping its column.
    pub(crate) fn delete_lines(&mut self) -> bool {
        let (mut first, after) = self.line_span();
        if !self.can_edit() || self.buffer.is_empty() {
            return false;
        }
        let (before, column) = (self.caret, self.caret_column());
        // The last line has no break of its own: the one before it goes.
        if !self.broken_at(after) && first > 0 {
            let above = self.buffer.prev_line_start(first);
            first = self.line_at(above).0.end;
        }
        self.buffer.begin_group();
        self.buffer.delete(first, after);
        let line = self.buffer.line_start(first);
        self.caret = self.byte_in(line, column);
        self.anchor = None;
        self.end_edit(before);
        true
    }

    /// Puts `new` in place of `[from, to)`, `old` being what is there.
    pub(super) fn put(&mut self, from: u64, to: u64, new: &[u8]) {
        self.buffer.delete(from, to);
        self.buffer.insert(from, new);
    }

    /// The lines of the selection (the caret's and the next with none) made
    /// one, the caret where the first ended.
    pub(crate) fn join_lines(&mut self) -> Edited {
        let (first, mut after) = self.line_span();
        if self.buffer.next_line_start(first) == after {
            after = self.buffer.next_line_start(after);
        }
        if !self.can_edit() {
            return Edited::Same;
        }
        if after - first > REWRITE_MAX {
            return Edited::TooBig;
        }
        let old = self.buffer.read(first, (after - first) as usize);
        let new = rewrite(Rewrite::Join, &old, self.tab_width);
        if new == old {
            return Edited::Same;
        }
        let before = self.caret;
        let (line, _) = self.line_at(first);
        self.buffer.begin_group();
        self.put(first, after, &new);
        let join = old[..(line.end - first) as usize]
            .iter()
            .rev()
            .skip_while(|&&b| b == b' ' || b == b'\t')
            .count();
        self.caret = first + join as u64;
        self.anchor = None;
        self.end_edit(before);
        Edited::Changed
    }

    /// Rewrites the lines of the selection, the whole text with none. A
    /// selection stays on the lines; the caret keeps its line and column.
    pub(crate) fn rewrite_lines(&mut self, how: Rewrite) -> Edited {
        let selected = self.selection().is_some();
        let (from, to) = if selected {
            self.line_span()
        } else {
            (0, self.buffer.len())
        };
        if !self.can_edit() || from == to {
            return Edited::Same;
        }
        if to - from > REWRITE_MAX {
            return Edited::TooBig;
        }
        let old = self.buffer.read(from, (to - from) as usize);
        let new = rewrite(how, &old, self.tab_width);
        if new == old {
            return Edited::Same;
        }
        let (before, column) = (self.caret, self.caret_column());
        let line = old[..(before.max(from) - from).min(to - from) as usize]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        self.buffer.begin_group();
        self.put(from, to, &new);
        if selected {
            self.anchor = Some(from);
            self.caret = from + new.len() as u64;
        } else {
            let start: usize = new
                .split_inclusive(|&b| b == b'\n')
                .take(line)
                .map(<[u8]>::len)
                .sum();
            let start = self.buffer.line_start(from + start as u64);
            self.caret = self.byte_in(start, column);
            self.anchor = None;
        }
        self.end_edit(before);
        Edited::Changed
    }

    /// The selection, or the word at the caret, in upper or lower case.
    pub(crate) fn change_case(&mut self, upper: bool) -> Edited {
        let selected = self.selection();
        let Some((from, to)) = selected.or_else(|| self.word_around(self.caret)) else {
            return Edited::Same;
        };
        if !self.can_edit() {
            return Edited::Same;
        }
        if to - from > REWRITE_MAX {
            return Edited::TooBig;
        }
        let old = self.buffer.read(from, (to - from) as usize);
        let new = cased(&old, upper);
        if new == old {
            return Edited::Same;
        }
        let before = self.caret;
        let end = from + new.len() as u64;
        self.buffer.begin_group();
        self.put(from, to, &new);
        if selected.is_some() {
            (self.anchor, self.caret) = (Some(from), end);
        } else if new.len() != old.len() {
            self.caret = end;
        }
        self.end_edit(before);
        Edited::Changed
    }

    /// Enter: a break, followed with `indented` by the blanks that start the
    /// line, as far as the caret.
    pub(crate) fn type_break(&mut self, indented: bool) {
        if self.is_multi() {
            self.break_at_carets(indented);
            return;
        }
        // Shift+Enter is a plain break in a list too.
        if indented && self.continue_list() {
            return;
        }
        let at = self.selection().map_or(self.caret, |(start, _)| start);
        let typed = self.break_text(at, indented);
        self.type_text(&typed);
    }

    /// What Enter types at `at`.
    pub(super) fn break_text(&mut self, at: u64, indented: bool) -> String {
        let mut typed = self.typed_break().to_string();
        if indented {
            let line = self.buffer.line_start(at);
            let head = self.buffer.read(line, (at - line).min(INDENT_MAX) as usize);
            typed.extend(
                head.iter()
                    .take_while(|&&b| b == b' ' || b == b'\t')
                    .map(|&b| char::from(b)),
            );
        }
        typed
    }

    /// Moves the selection to `at`, or with `copy` puts a copy of it there;
    /// it is selected where it lands. `false` if `at` is where it is.
    pub(crate) fn drop_selection(&mut self, at: u64, copy: bool) -> bool {
        let Some((from, to)) = self.selection() else {
            return false;
        };
        let inside = if copy {
            from < at && at < to
        } else {
            from <= at && at <= to
        };
        if !self.can_edit() || inside {
            return false;
        }
        let (before, length) = (self.caret, to - from);
        self.buffer.begin_group();
        self.buffer.repeat(from, to, at);
        let mut start = at;
        if !copy && at < from {
            self.buffer.delete(from + length, to + length);
        } else if !copy {
            self.buffer.delete(from, to);
            start -= length;
        }
        (self.anchor, self.caret) = (Some(start), start + length);
        self.end_edit(before);
        true
    }
}

#[cfg(test)]
mod tests;
