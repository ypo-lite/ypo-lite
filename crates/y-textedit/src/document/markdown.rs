//! Writing helpers for Markdown documents: what the toolbar's buttons and
//! their keys do to the text, the list that Enter goes on with, and the URL
//! pasted over words. Each is one step of undo, done with one caret.
//!
//! The text is worked out by pure functions (`inline`, `blocks`, `table`);
//! here they are read from and written to the document.

mod blocks;
mod inline;
mod table;

pub use table::CellEdit;

use super::lines::REWRITE_MAX;
use super::{Edited, TextView};
use crate::document::language::Language;

/// What a Markdown command writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Markup {
    Bold,
    Italic,
    Strike,
    /// Inline code; over several lines, a fenced block.
    Code,
    Link,
    Image,
    /// Level 1 to 6; 0: plain text again.
    Heading(u8),
    List,
    Numbered,
    Task,
    Quote,
    /// A table after the caret's line: two columns and two rows. A host that
    /// asks for the size calls [`TextView::insert_table`].
    Table,
    /// The rows and columns of the table at the caret.
    Cells(CellEdit),
    /// The columns of the table at the caret lined up.
    AlignTable,
}

/// The most of a line that is read around the caret, on each side.
const LINE_MAX: u64 = 4096;
/// The most lines of a table looked at on each side of the caret.
const TABLE_LINES: usize = 500;

/// `line` without its break.
fn body(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

impl TextView {
    /// The document is Markdown: the helpers apply.
    pub fn is_markdown(&self) -> bool {
        self.language() == Language::MARKDOWN
    }

    /// Writes `markup` at the caret or around the selection; each takes it
    /// away again where it already is. Nothing in another kind of document.
    pub(crate) fn markup(&mut self, markup: Markup) -> Edited {
        if !self.is_markdown() || !self.can_edit() {
            return Edited::Same;
        }
        self.single();
        match markup {
            Markup::Bold => self.emphasis("**"),
            Markup::Italic => self.emphasis("*"),
            Markup::Strike => self.emphasis("~~"),
            Markup::Code if self.spans_lines() => self.rewrite_block(blocks::fence),
            Markup::Code => self.emphasis("`"),
            Markup::Link => self.link(false),
            Markup::Image => self.link(true),
            Markup::Heading(level) => self.block(blocks::Block::Heading(level.min(6))),
            Markup::List => self.block(blocks::Block::Bullet),
            Markup::Numbered => self.block(blocks::Block::Number),
            Markup::Task => self.block(blocks::Block::Task),
            Markup::Quote => self.block(blocks::Block::Quote),
            Markup::Table => self.new_table(2, 2),
            Markup::Cells(edit) => self.edit_cells(edit),
            Markup::AlignTable => self.align_table(),
        }
    }

    /// Puts a table of `columns` and `rows`, the titles' row among them.
    pub fn insert_table(&mut self, columns: usize, rows: usize) -> bool {
        if !self.is_markdown() || !self.can_edit() {
            return false;
        }
        self.single();
        self.new_table(columns, rows) == Edited::Changed
    }

    /// The caret is in a table.
    pub fn in_table(&mut self) -> bool {
        self.is_markdown() && self.table_block().is_some()
    }

    /// Puts an image of `path`, the selection as its text.
    pub fn insert_image(&mut self, path: &str) -> bool {
        if !self.is_markdown() || !self.can_edit() {
            return false;
        }
        self.single();
        let (start, end) = self.selection().unwrap_or((self.caret, self.caret));
        if end - start > LINE_MAX {
            return false;
        }
        let alt = self.text_of(start, end);
        let new = inline::image(&alt, path);
        let at = start + new.len() as u64;
        self.splice(start, end, &new, (at, at));
        true
    }

    /// The URL `pasted` over selected words makes a link of them. `false` if
    /// it is not that: the text is then pasted as it is.
    pub(crate) fn paste_link(&mut self, pasted: &str) -> bool {
        if !self.paste_link || !self.is_markdown() || self.is_multi() || !self.can_edit() {
            return false;
        }
        let url = pasted.trim();
        let Some((start, end)) = self.selection() else {
            return false;
        };
        if !inline::is_url(url) || end - start > LINE_MAX {
            return false;
        }
        let words = self.text_of(start, end);
        if words.contains(['\n', '[', ']']) || inline::is_url(&words) {
            return false;
        }
        let new = format!("[{words}]({url})");
        let at = start + new.len() as u64;
        self.splice(start, end, &new, (at, at));
        true
    }

    /// Enter in a list or a quote: the next item's mark comes with the break,
    /// and on an empty item the mark goes and the list ends. `false` if the
    /// caret is in neither.
    pub(super) fn continue_list(&mut self) -> bool {
        if !self.continue_lists || !self.is_markdown() || self.selection().is_some() {
            return false;
        }
        let line = self.buffer.line_start(self.caret);
        let end = self.buffer.line_end(self.caret);
        if self.caret - line > LINE_MAX {
            return false;
        }
        let head = self.text_of(line, self.caret);
        let tail = self.text_of(self.caret, end.min(self.caret + LINE_MAX));
        match blocks::after_enter(&head, body(&tail)) {
            None => false,
            Some(blocks::Next::Item(mark)) => {
                let typed = format!("{}{mark}", self.typed_break());
                self.type_text(&typed);
                true
            }
            Some(blocks::Next::Done) => {
                let caret = self.caret;
                self.splice(line, caret, "", (line, line));
                true
            }
        }
    }

    fn text_of(&mut self, from: u64, to: u64) -> String {
        String::from_utf8_lossy(&self.buffer.read(from, (to - from) as usize)).into_owned()
    }

    fn spans_lines(&mut self) -> bool {
        let Some((start, end)) = self.selection() else {
            return false;
        };
        self.buffer.line_start(start) != self.buffer.line_start(end)
    }

    /// Puts `new` in place of `[from, to)` as one step of undo, then selects
    /// from `select.0` to `select.1` (the caret there if they are the same).
    fn splice(&mut self, from: u64, to: u64, new: &str, select: (u64, u64)) {
        // The commands work on the lines as characters: bytes that are none
        // would be written back as something else.
        let line = self.buffer.line_start(from);
        let end = self.buffer.line_end(to).max(to);
        let old = self.buffer.read(line, (end - line) as usize);
        if std::str::from_utf8(&old).is_err() {
            self.refuse("These lines are not valid UTF-8: left as they are");
            return;
        }
        let before = self.caret;
        self.buffer.begin_group();
        self.put(from, to, new.as_bytes());
        let (anchor, caret) = select;
        self.anchor = (anchor != caret).then_some(anchor);
        self.caret = caret;
        self.end_edit(before);
    }

    /// Bold, italic, strikethrough or code, on the selection, the word at the
    /// caret, or nothing: an empty pair with the caret inside.
    fn emphasis(&mut self, mark: &str) -> Edited {
        if self.spans_lines() {
            return self.rewrite_block(|text, _| blocks::each_line(text, mark));
        }
        let selected = self.selection();
        let caret = self.caret;
        let (start, end) = selected
            .or_else(|| self.word_around(caret))
            .unwrap_or((caret, caret));
        if end - start > LINE_MAX {
            return Edited::TooBig;
        }
        let line = self.buffer.line_start(start);
        let stop = self.buffer.line_end(end).min(end + LINE_MAX);
        let before = self.text_of(line.max(start.saturating_sub(LINE_MAX)), start);
        let words = self.text_of(start, end);
        let after = self.text_of(end, stop.max(end));
        let splice = inline::toggle(&before, &words, body(&after), mark);
        let from = start - splice.cut_before as u64;
        let to = end + splice.cut_after as u64;
        let at = |offset: usize| from + offset as u64;
        let select = if selected.is_some() || words.is_empty() {
            (at(splice.select.0), at(splice.select.1))
        } else {
            // A word taken at the caret: the caret stays by its letter.
            let inside = (caret - start).min((splice.select.1 - splice.select.0) as u64);
            let place = at(splice.select.0) + inside;
            (place, place)
        };
        self.splice(from, to, &splice.new, select);
        Edited::Changed
    }

    fn link(&mut self, image: bool) -> Edited {
        let caret = self.caret;
        let (mut start, mut end) = self.selection().unwrap_or((caret, caret));
        let line = self.buffer.line_start(start);
        let stop = self.buffer.line_end(end).max(end);
        if stop - line > 2 * LINE_MAX {
            return Edited::TooBig;
        }
        let text = self.text_of(line, stop);
        let text = body(&text);
        let range = ((start - line) as usize, (end - line) as usize);
        // Already a link there: its words are left.
        if let Some(found) = inline::link_at(text, range, image) {
            let (from, to) = (line + found.start as u64, line + found.end as u64);
            let words = found.words;
            self.splice(from, to, &words, (from, from + words.len() as u64));
            return Edited::Changed;
        }
        if start == end
            && !image
            && let Some((a, b)) = self.word_around(caret)
        {
            (start, end) = (a, b);
        }
        let words = self.text_of(start, end);
        let (new, place) = inline::link(&words, image);
        let at = start + place as u64;
        self.splice(start, end, &new, (at, at));
        Edited::Changed
    }

    /// Rewrites the lines of the selection (the caret's with none) with `how`,
    /// which is given the document's line break.
    fn rewrite_block(&mut self, how: impl Fn(&str, &str) -> String) -> Edited {
        let (from, to) = self.line_span();
        if to - from > REWRITE_MAX {
            return Edited::TooBig;
        }
        let breaks = self.typed_break();
        let old = self.text_of(from, to);
        let new = how(&old, breaks);
        if new == old {
            return Edited::Same;
        }
        if self.selection().is_some() {
            let select = (from, from + new.len() as u64);
            self.splice(from, to, &new, select);
        } else {
            // The caret stays by the same text: what changed is before it.
            let at = (self.caret - from) as i64;
            let change = body(&new).len() as i64 - body(&old).len() as i64;
            let place = from + (at + change).clamp(0, body(&new).len() as i64) as u64;
            self.splice(from, to, &new, (place, place));
        }
        Edited::Changed
    }

    fn block(&mut self, block: blocks::Block) -> Edited {
        self.rewrite_block(|text, _| blocks::toggle(text, block))
    }

    /// A table on lines of its own, its first title selected.
    fn new_table(&mut self, columns: usize, rows: usize) -> Edited {
        let (start, end) = self.selection().unwrap_or((self.caret, self.caret));
        let line = self.buffer.line_start(start.max(end));
        let stop = self.buffer.line_end(line);
        let breaks = self.typed_break();
        let table = table::new(columns, rows, breaks);
        // On an empty line it takes the line; else it goes below, apart.
        let (from, lead) = if stop == line {
            (line, String::new())
        } else {
            (stop, format!("{breaks}{breaks}"))
        };
        let new = format!("{lead}{table}");
        let at = from + lead.len() as u64 + table::FIRST_TITLE.0 as u64;
        self.splice(from, from, &new, (at, at + table::FIRST_TITLE.1 as u64));
        Edited::Changed
    }

    /// The lines of the table the caret is in: where they start and end, and
    /// their text.
    fn table_block(&mut self) -> Option<(u64, u64, String)> {
        let here = self.buffer.line_start(self.caret);
        let has_bar = |view: &mut Self, at: u64| {
            let end = view.buffer.line_end(at);
            end - at <= LINE_MAX && view.buffer.read(at, (end - at) as usize).contains(&b'|')
        };
        if !has_bar(self, here) {
            return None;
        }
        let mut from = here;
        for _ in 0..TABLE_LINES {
            if from == 0 {
                break;
            }
            let above = self.buffer.prev_line_start(from);
            if !has_bar(self, above) {
                break;
            }
            from = above;
        }
        let mut to = self.buffer.next_line_start(here);
        for _ in 0..TABLE_LINES {
            if to >= self.buffer.len() || !has_bar(self, to) {
                break;
            }
            to = self.buffer.next_line_start(to);
        }
        let text = self.text_of(from, to);
        table::is_table(&text).then_some((from, to, text))
    }

    /// Puts `new` where the table is, the caret at `place` of it.
    fn replace_table(&mut self, block: (u64, u64, String), new: &str, place: usize) -> Edited {
        let (from, to, old) = block;
        if new == old {
            return Edited::Same;
        }
        let at = from + place as u64;
        self.splice(from, to, new, (at, at));
        Edited::Changed
    }

    fn align_table(&mut self) -> Edited {
        let Some(block) = self.table_block() else {
            return Edited::Same;
        };
        match table::align(&block.2, (self.caret - block.0) as usize) {
            Some((new, place)) => self.replace_table(block, &new, place),
            None => Edited::Same,
        }
    }

    fn edit_cells(&mut self, edit: CellEdit) -> Edited {
        let Some(block) = self.table_block() else {
            return Edited::Same;
        };
        let breaks = self.typed_break();
        match table::edit(&block.2, (self.caret - block.0) as usize, edit, breaks) {
            Some((new, place)) => self.replace_table(block, &new, place),
            None => Edited::Same,
        }
    }
}

#[cfg(test)]
mod tests;
