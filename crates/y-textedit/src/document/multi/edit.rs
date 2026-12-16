//! What is done at every caret at once: typing, Enter, Tab, erasing, copying
//! and pasting. Each is one step of undo; so is a run of typing.

use super::{Sel, TextView};

/// What an edit puts in place of a range.
type Change = (u64, u64, Vec<u8>);

impl TextView {
    /// Makes at each caret the change `plan` gives for it (by its place in
    /// the text's order). Each caret ends after what it was given.
    fn edit_carets(&mut self, typing: bool, mut plan: impl FnMut(&mut Self, usize, Sel) -> Change) {
        if !self.can_edit() {
            return;
        }
        let Some((sels, main)) = self.all_sels() else {
            return;
        };
        let before = self.caret;
        let join = typing && self.multi.typed == Some(self.buffer.revision());
        let mut changes: Vec<Change> = Vec::with_capacity(sels.len());
        let mut floor = 0;
        for (i, sel) in sels.into_iter().enumerate() {
            let (from, to, with) = plan(self, i, sel);
            // Two carets close together do not take the same bytes twice.
            let from = from.max(floor);
            floor = to.max(from);
            changes.push((from, floor, with));
        }
        let mut shift = 0i64;
        let after: Vec<Sel> = changes
            .iter()
            .map(|(from, to, with)| {
                let at = (*from as i64 + shift) as u64 + with.len() as u64;
                shift += with.len() as i64 - (to - from) as i64;
                Sel::at(at)
            })
            .collect();
        let caret = after.get(main).map_or(before, |s| s.caret);
        self.buffer.replace_each(&changes, (before, caret), join);
        self.set_sels(after, main);
        self.multi.typed = typing.then(|| self.buffer.revision());
        self.want_col = None;
        self.upper = None;
        self.reveal();
    }

    pub(crate) fn type_at_carets(&mut self, text: &str) {
        self.edit_carets(true, |_, _, sel| {
            (sel.start(), sel.end(), text.as_bytes().to_vec())
        });
    }

    /// As many lines as carets: a line each. Else the whole text at each.
    pub(crate) fn paste_at_carets(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let Some((sels, _)) = self.all_sels() else {
            return;
        };
        let lines: Vec<&str> = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .collect();
        let each = lines.len() == sels.len();
        let whole = text.replace('\n', self.typed_break());
        self.edit_carets(false, |_, i, sel| {
            let with = if each { lines[i] } else { &whole };
            (sel.start(), sel.end(), with.as_bytes().to_vec())
        });
    }

    pub(crate) fn break_at_carets(&mut self, indented: bool) {
        self.edit_carets(false, |view, _, sel| {
            let text = view.break_text(sel.start(), indented);
            (sel.start(), sel.end(), text.into_bytes())
        });
    }

    pub(crate) fn tab_at_carets(&mut self) {
        self.edit_carets(false, |view, _, sel| {
            let text = if view.indent_spaces {
                let line = view.buffer.line_start(sel.start());
                let column = view.column_in(line, sel.start());
                " ".repeat(view.tab_width - column % view.tab_width)
            } else {
                "\t".to_string()
            };
            (sel.start(), sel.end(), text.into_bytes())
        });
    }

    /// Backspace (`back`) or Delete.
    pub(crate) fn erase_at_carets(&mut self, back: bool) {
        self.edit_carets(false, |view, _, sel| {
            let (from, to) = match (sel.anchor == sel.caret, back) {
                (false, _) => (sel.start(), sel.end()),
                (true, true) => (view.cluster_before(sel.caret), sel.caret),
                (true, false) => (sel.caret, view.cluster_after(sel.caret)),
            };
            (from, to, Vec::new())
        });
    }

    pub(crate) fn erase_words_at_carets(&mut self, back: bool) {
        self.edit_carets(false, |view, _, sel| {
            let (from, to) = match (sel.anchor == sel.caret, back) {
                (false, _) => (sel.start(), sel.end()),
                (true, true) => (view.word_left(sel.caret), sel.caret),
                (true, false) => (sel.caret, view.word_right(sel.caret)),
            };
            (from, to, Vec::new())
        });
    }

    /// Takes every selection out. `false` if there was none.
    pub(crate) fn delete_selections(&mut self) -> bool {
        if !self.can_edit() || !self.selected_at_carets() {
            return false;
        }
        self.edit_carets(false, |_, _, sel| (sel.start(), sel.end(), Vec::new()));
        true
    }

    /// The selections, a line each, `most` bytes at most.
    pub(crate) fn selected_texts(&mut self, most: u64) -> Option<String> {
        let (sels, _) = self.all_sels()?;
        let total: u64 = sels.iter().map(|s| s.end() - s.start()).sum();
        if total == 0 || total > most {
            return None;
        }
        let texts: Vec<String> = sels
            .into_iter()
            .map(|s| {
                let bytes = self.buffer.read(s.start(), (s.end() - s.start()) as usize);
                String::from_utf8_lossy(&bytes).into_owned()
            })
            .collect();
        Some(texts.join(self.typed_break()))
    }
}
