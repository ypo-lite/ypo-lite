//! Words and lines: moving and deleting by word, selecting a word or a line
//! (double and triple click), indenting a block of lines. Each looks at a
//! window of at most [`WINDOW`] bytes around the caret, never at the file.

use super::TextView;
use crate::document::width::cell_width;

/// How far a word is looked for, in bytes.
const WINDOW: u64 = 1024;
/// The most lines an indent changes at once; more are refused.
const MAX_LINES: usize = 200_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Other,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Other
    }
}

/// A character of a window: where it starts, its length and what it is (a
/// stray byte is one byte of "other").
struct Glyph {
    start: u64,
    len: u64,
    class: Class,
}

fn glyphs(bytes: &[u8], base: u64) -> Vec<Glyph> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let n = match bytes[i] {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => 1,
        }
        .min(bytes.len() - i);
        let c = std::str::from_utf8(&bytes[i..i + n])
            .ok()
            .and_then(|s| s.chars().next());
        let (len, class) = match c {
            // A mark, a joiner, a selector: part of the character before.
            Some(c) if cell_width(c) == 0 && !out.is_empty() => {
                (n, out.last().map_or(Class::Other, |g: &Glyph| g.class))
            }
            Some(c) => (n, class(c)),
            None => (1, Class::Other),
        };
        out.push(Glyph {
            start: base + i as u64,
            len: len as u64,
            class,
        });
        i += len;
    }
    out
}

impl TextView {
    /// The characters in the window before `at` (a window cut in the middle
    /// of a character starts after it).
    fn glyphs_before(&mut self, at: u64) -> Vec<Glyph> {
        let from = at.saturating_sub(WINDOW);
        let bytes = self.buffer.read(from, (at - from) as usize);
        let skip = bytes
            .iter()
            .take(3)
            .take_while(|&&b| b & 0xC0 == 0x80)
            .count();
        glyphs(&bytes[skip..], from + skip as u64)
    }

    fn glyphs_after(&mut self, at: u64) -> Vec<Glyph> {
        let bytes = self.buffer.read(at, WINDOW as usize);
        glyphs(&bytes, at)
    }

    /// Where Ctrl+Left goes: back over the spaces, then over the word (or the
    /// run of signs) before them.
    pub(super) fn word_left(&mut self, at: u64) -> u64 {
        let before = self.glyphs_before(at);
        let mut i = before.len();
        while i > 0 && before[i - 1].class == Class::Space {
            i -= 1;
        }
        if i > 0 {
            let kind = before[i - 1].class;
            while i > 0 && before[i - 1].class == kind {
                i -= 1;
            }
        }
        before.get(i).map_or(at, |g| g.start)
    }

    /// Where Ctrl+Right goes: over the word (or the run of signs), then over
    /// the spaces after it, to the start of the next.
    pub(super) fn word_right(&mut self, at: u64) -> u64 {
        let after = self.glyphs_after(at);
        let mut i = 0;
        if let Some(first) = after.first().map(|g| g.class)
            && first != Class::Space
        {
            while i < after.len() && after[i].class == first {
                i += 1;
            }
        }
        while i < after.len() && after[i].class == Class::Space {
            i += 1;
        }
        after
            .get(i)
            .map_or_else(|| after.last().map_or(at, |g| g.start + g.len), |g| g.start)
    }

    pub(crate) fn move_word_left(&mut self) {
        self.caret = self.word_left(self.caret);
        self.moved(false);
    }

    pub(crate) fn move_word_right(&mut self) {
        self.caret = self.word_right(self.caret);
        self.moved(false);
    }

    /// Ctrl+Backspace: the selection, or back to the start of the word.
    pub(crate) fn delete_word_left(&mut self) {
        if self.is_multi() {
            self.erase_words_at_carets(true);
            return;
        }
        if !self.can_edit() || self.delete_selection() || self.caret == 0 {
            return;
        }
        let start = self.word_left(self.caret);
        let end = self.caret;
        self.buffer.delete(start, end);
        self.caret = start;
        self.want_col = None;
        self.reveal();
    }

    /// Ctrl+Delete: the selection, or up to the start of the next word.
    pub(crate) fn delete_word_right(&mut self) {
        if self.is_multi() {
            self.erase_words_at_carets(false);
            return;
        }
        if !self.can_edit() || self.delete_selection() || self.caret >= self.buffer.len() {
            return;
        }
        let end = self.word_right(self.caret);
        self.buffer.delete(self.caret, end);
        self.want_col = None;
        self.reveal();
    }

    /// The word at `at`, or the one that ends there.
    pub(super) fn word_around(&mut self, at: u64) -> Option<(u64, u64)> {
        let before = self.glyphs_before(at);
        let after = self.glyphs_after(at);
        let is_word = |g: &&Glyph| g.class == Class::Word;
        let start = before
            .iter()
            .rev()
            .take_while(is_word)
            .last()
            .map_or(at, |g| g.start);
        let end = after
            .iter()
            .take_while(is_word)
            .last()
            .map_or(at, |g| g.start + g.len);
        (start < end).then_some((start, end))
    }

    /// A double click on the shown row `row`, column `col`: the word there
    /// (or the run of spaces or signs) is selected.
    pub(crate) fn select_word_at(&mut self, row: usize, col: usize) {
        self.single();
        let Some((at, _)) = self.offset_at(row, col) else {
            return;
        };
        let start_of_line = self.buffer.line_start(at);
        let end_of_line = self.buffer.line_end(at);
        let from = at.saturating_sub(WINDOW).max(start_of_line);
        let to = (at + WINDOW).min(end_of_line);
        let bytes = self.buffer.read(from, (to - from) as usize);
        let line = glyphs(&bytes, from);
        // The character at `at`, or the last one when the click is past the end.
        let Some(hit) = line
            .iter()
            .position(|g| at < g.start + g.len)
            .or(line.len().checked_sub(1))
        else {
            return;
        };
        let kind = line[hit].class;
        let (mut first, mut last) = (hit, hit);
        while first > 0 && line[first - 1].class == kind {
            first -= 1;
        }
        while last + 1 < line.len() && line[last + 1].class == kind {
            last += 1;
        }
        self.anchor = Some(line[first].start);
        self.caret = line[last].start + line[last].len;
        self.moved(false);
    }

    /// A triple click: the whole line, its break included.
    pub(crate) fn select_line_at(&mut self, row: usize) {
        self.single();
        let Some((at, _)) = self.offset_at(row, 0) else {
            return;
        };
        let start = self.buffer.line_start(at);
        self.anchor = Some(start);
        self.caret = self.buffer.next_line_start(start);
        self.moved(false);
    }

    /// Where the line of the shown row `row` starts.
    pub(crate) fn line_of_row(&mut self, row: usize) -> Option<u64> {
        let (at, _) = self.offset_at(row, 0)?;
        Some(self.buffer.line_start(at))
    }

    /// Selects the whole lines from the one starting at `first` to the one of
    /// the shown row `row`, above or below it (the margin's numbers).
    pub(crate) fn select_lines(&mut self, first: u64, row: usize) {
        self.single();
        let Some(line) = self.line_of_row(row) else {
            return;
        };
        if line >= first {
            self.anchor = Some(first);
            self.caret = self.buffer.next_line_start(line);
        } else {
            self.anchor = Some(self.buffer.next_line_start(first));
            self.caret = line;
        }
        self.moved(false);
    }

    /// The start of the line the selection grew from, or of the caret's.
    pub(crate) fn selection_anchor_line(&mut self) -> u64 {
        let at = self.anchor.unwrap_or(self.caret);
        self.buffer.line_start(at)
    }

    /// A click with Shift: the selection grows to there (from the caret if
    /// there was none).
    pub(crate) fn extend_selection_to(&mut self, row: usize, col: usize) {
        self.single();
        let before = self.caret;
        if let Some((at, upper)) = self.offset_at(row, col) {
            self.anchor.get_or_insert(before);
            self.caret = at;
            self.upper = upper.then_some(at);
            self.moved(false);
        }
    }

    /// Whether the selection starts and ends on different lines.
    pub(crate) fn selection_spans_lines(&mut self) -> bool {
        match self.selection() {
            Some((start, end)) => self.buffer.line_start(start) != self.buffer.line_start(end),
            None => false,
        }
    }

    /// Tab on a block of lines (`outdent` false) or Shift+Tab (true): an
    /// indent (a tab, or spaces as the settings say) is put at the start of
    /// each line the selection touches, or taken out (a tab, or up to an
    /// indent of spaces). One step of undo. With no selection, the
    /// caret's line. `true` if the text changed.
    pub(crate) fn indent(&mut self, outdent: bool) -> bool {
        if !self.can_edit() {
            return false;
        }
        let (start, end) = self.selection().unwrap_or((self.caret, self.caret));
        let first = self.buffer.line_start(start);
        // A selection that ends at the start of a line does not touch it.
        let mut last = self.buffer.line_start(end);
        if end > start && last == end && last > first {
            last = self.buffer.prev_line_start(last);
        }
        let Some((lines, indents)) = self.block_lines(first, last) else {
            self.refuse("Too many lines to indent at once: 200,000 at most");
            return false;
        };
        let unit = if self.indent_spaces {
            " ".repeat(self.tab_width)
        } else {
            "\t".to_string()
        };
        // What each line gains or loses (outdent: the bytes taken out).
        let changes: Vec<usize> = if outdent {
            indents
        } else {
            vec![unit.len(); lines.len()]
        };
        if changes.iter().all(|&n| n == 0) {
            return false;
        }
        let with = if outdent { "" } else { unit.as_str() };
        let edits: Vec<(u64, u64, Vec<u8>)> = lines
            .iter()
            .zip(&changes)
            .filter(|&(_, &n)| n > 0)
            .map(|(&at, &n)| {
                let to = if outdent { at + n as u64 } else { at };
                (at, to, with.as_bytes().to_vec())
            })
            .collect();
        let sign: i64 = if outdent { -1 } else { 1 };
        let total: i64 = changes.iter().map(|&n| sign * n as i64).sum();
        let before_last: i64 = changes[..changes.len() - 1]
            .iter()
            .map(|&n| sign * n as i64)
            .sum();
        let last_start = (lines[lines.len() - 1] as i64 + before_last) as u64;
        let moved_end = ((end as i64 + total).max(last_start as i64)) as u64;
        if self.selection().is_some() {
            self.anchor = Some(first);
        }
        self.buffer
            .replace_each(&edits, (self.caret, moved_end), false);
        self.caret = moved_end;
        self.want_col = None;
        self.reveal();
        true
    }

    /// Where the lines from `first` to the one at `last` start, and the bytes
    /// an outdent would take out of each (a tab, or up to an indent of
    /// spaces): one pass over the block, however cut up the text is. `None`
    /// if there are more than [`MAX_LINES`].
    fn block_lines(&mut self, first: u64, last: u64) -> Option<(Vec<u64>, Vec<usize>)> {
        let (mut lines, mut indents) = (vec![first], vec![0]);
        let end = (last + self.tab_width as u64).min(self.buffer.len());
        // Whether the indent of the last line found may go on.
        let mut open = true;
        let mut at = first;
        while at < end {
            let chunk = self.buffer.read(at, ((end - at) as usize).min(64 * 1024));
            if chunk.is_empty() {
                break;
            }
            for (i, &byte) in chunk.iter().enumerate() {
                let next = at + i as u64 + 1;
                if let Some(indent) = indents.last_mut().filter(|_| open) {
                    match byte {
                        b'\t' if *indent == 0 => (*indent, open) = (1, false),
                        b' ' if *indent < self.tab_width => *indent += 1,
                        _ => open = false,
                    }
                }
                if byte == b'\n' && next <= last {
                    if lines.len() >= MAX_LINES {
                        return None;
                    }
                    lines.push(next);
                    indents.push(0);
                    open = true;
                }
            }
            at += chunk.len() as u64;
        }
        Some((lines, indents))
    }
}

#[cfg(test)]
mod tests;
