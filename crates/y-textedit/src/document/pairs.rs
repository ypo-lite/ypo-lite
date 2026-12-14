//! Auto-closing, when the settings ask for it: an opening bracket or a quote
//! brings its closing one, typing that one steps over it, Backspace between
//! the two takes both, and typed on a selection the two go around it. With
//! one caret only.

use super::TextView;

/// The closing character `c` brings.
fn closer(c: u8) -> Option<u8> {
    match c {
        b'(' => Some(b')'),
        b'[' => Some(b']'),
        b'{' => Some(b'}'),
        b'"' | b'\'' | b'`' => Some(c),
        _ => None,
    }
}

fn is_word(b: u8) -> bool {
    // A byte of a letter outside ASCII is one too.
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

impl TextView {
    /// A character typed by hand.
    pub(crate) fn type_char(&mut self, c: char) {
        let text = c.encode_utf8(&mut [0; 4]).to_string();
        let byte = u8::try_from(c).ok().filter(u8::is_ascii);
        match byte {
            Some(b) if self.auto_close && !self.is_multi() && self.can_edit() => {
                if !self.type_paired(b) {
                    self.type_text(&text);
                }
            }
            _ => self.type_text(&text),
        }
    }

    /// What `b` does with its pair. `false`: it is typed as it is.
    fn type_paired(&mut self, b: u8) -> bool {
        let next = self.buffer.read(self.caret, 1).first().copied();
        if let Some((start, end)) = self.selection() {
            let Some(close) = closer(b) else {
                return false;
            };
            let before = self.caret;
            self.buffer.begin_group();
            self.buffer.insert(end, &[close]);
            self.buffer.insert(start, &[b]);
            (self.anchor, self.caret) = (Some(start + 1), end + 1);
            self.end_edit(before);
            return true;
        }
        if next == Some(b) && matches!(b, b')' | b']' | b'}' | b'"' | b'\'' | b'`') {
            self.moving(false, TextView::move_right);
            return true;
        }
        let Some(close) = closer(b) else {
            return false;
        };
        // Not in front of a word, nor a quote right after one (`don't`).
        let room = next.is_none_or(|n| n.is_ascii_whitespace() || b")]}>,;.:".contains(&n));
        let after_word = close == b
            && self.caret > 0
            && self
                .buffer
                .read(self.caret - 1, 1)
                .first()
                .is_some_and(|&p| is_word(p) || p == b);
        if !room || after_word {
            return false;
        }
        let before = self.caret;
        self.buffer.begin_group();
        self.buffer.insert(before, &[b, close]);
        self.caret = before + 1;
        self.anchor = None;
        self.end_edit(before);
        true
    }

    /// Backspace between a pair takes both. `false` if the caret is not there.
    pub(super) fn erase_pair(&mut self) -> bool {
        if !self.auto_close || self.selection().is_some() || self.caret == 0 {
            return false;
        }
        let around = self.buffer.read(self.caret - 1, 2);
        let [open, close] = around[..] else {
            return false;
        };
        if closer(open) != Some(close) {
            return false;
        }
        let before = self.caret;
        self.buffer.begin_group();
        self.buffer.delete(before - 1, before + 1);
        self.caret = before - 1;
        self.end_edit(before);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(view: &mut TextView) -> String {
        String::from_utf8_lossy(&view.buffer.read(0, 1000)).into_owned()
    }

    fn typed(view: &mut TextView, text: &str) {
        for c in text.chars() {
            view.type_char(c);
        }
    }

    #[test]
    fn a_pair_is_brought_stepped_over_and_erased() {
        let mut view = TextView::empty();
        view.auto_close = true;
        typed(&mut view, "f(\"a");
        assert_eq!(text(&mut view), "f(\"a\")");
        typed(&mut view, "\")");
        assert_eq!(text(&mut view), "f(\"a\")", "stepped over");
        typed(&mut view, "[");
        view.backspace();
        assert_eq!(text(&mut view), "f(\"a\")");
        typed(&mut view, " don't");
        assert_eq!(text(&mut view), "f(\"a\") don't");
    }

    #[test]
    fn a_pair_goes_around_a_selection_and_none_in_front_of_a_word() {
        let mut view = TextView::empty();
        view.auto_close = true;
        typed(&mut view, "ab");
        view.select_all();
        view.type_char('(');
        assert_eq!(text(&mut view), "(ab)");
        assert_eq!(view.selected_text().as_deref(), Some("ab"));
        view.moving(false, TextView::move_doc_start);
        view.type_char('[');
        assert_eq!(text(&mut view), "[(ab)", "not in front of an opening one");
    }

    #[test]
    fn without_the_setting_it_is_typed_alone() {
        let mut view = TextView::empty();
        typed(&mut view, "(");
        assert_eq!(text(&mut view), "(");
    }
}
