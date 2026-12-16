//! Commenting the lines of the selection (the caret's with none) out, or back
//! in if they all are. A language with no line comment gets each line wrapped
//! in its block comment (XML, HTML, CSS).

use super::lines::REWRITE_MAX;
use super::{Edited, TextView};

/// `text` without its break.
fn body(line: &[u8]) -> &[u8] {
    let end = line
        .iter()
        .rposition(|&b| b != b'\n' && b != b'\r')
        .map_or(0, |n| n + 1);
    &line[..end]
}

fn indent_of(line: &[u8]) -> usize {
    line.iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count()
}

fn is_blank(line: &[u8]) -> bool {
    indent_of(line) == body(line).len()
}

/// Whether the line is commented out by `open` and `close`.
fn commented(line: &[u8], open: &str, close: &str) -> bool {
    let text = &body(line)[indent_of(line)..];
    let text = text.trim_ascii_end();
    text.len() >= open.len() + close.len()
        && text[..open.len()].eq_ignore_ascii_case(open.as_bytes())
        && text.ends_with(close.as_bytes())
}

/// The lines of `old` with their marks taken out, or put at `column`.
fn toggled(old: &[u8], open: &str, close: &str) -> Vec<u8> {
    let lines = || old.split_inclusive(|&b| b == b'\n');
    let written = || lines().filter(|l| !is_blank(l));
    let out = written().all(|l| commented(l, open, close));
    let column = written().map(indent_of).min().unwrap_or(0);
    let mut new = Vec::with_capacity(old.len());
    for line in lines() {
        if is_blank(line) {
            new.extend_from_slice(line);
            continue;
        }
        let text = body(line);
        let end = &line[text.len()..];
        if out {
            let indent = indent_of(line);
            let mut rest = &text[indent + open.len()..];
            rest = rest.strip_prefix(b" ").unwrap_or(rest);
            if !close.is_empty() {
                let trimmed = rest.trim_ascii_end();
                rest = &trimmed[..trimmed.len() - close.len()];
                rest = rest.strip_suffix(b" ").unwrap_or(rest);
            }
            new.extend_from_slice(&text[..indent]);
            new.extend_from_slice(rest);
        } else {
            new.extend_from_slice(&text[..column]);
            new.extend_from_slice(open.as_bytes());
            new.push(b' ');
            new.extend_from_slice(&text[column..]);
            if !close.is_empty() {
                new.push(b' ');
                new.extend_from_slice(close.as_bytes());
            }
        }
        new.extend_from_slice(end);
    }
    new
}

impl TextView {
    /// Comments the lines out, or back in. Nothing where the language has no
    /// comments.
    pub(crate) fn toggle_comment(&mut self) -> Edited {
        let Some(syntax) = self.language().syntax() else {
            return Edited::Same;
        };
        let marks = syntax
            .line_comment()
            .map(|token| (token, ""))
            .or_else(|| syntax.block_comment());
        let Some((open, close)) = marks else {
            return Edited::Same;
        };
        let (from, to) = self.line_span();
        if !self.can_edit() || from == to {
            return Edited::Same;
        }
        if to - from > REWRITE_MAX {
            return Edited::TooBig;
        }
        let old = self.buffer.read(from, (to - from) as usize);
        let new = toggled(&old, open, close);
        if new == old {
            return Edited::Same;
        }
        let (before, selected) = (self.caret, self.selection().is_some());
        self.buffer.begin_group();
        self.put(from, to, &new);
        if selected {
            (self.anchor, self.caret) = (Some(from), from + new.len() as u64);
        } else {
            // The caret stays by the same text: what changed is before it.
            let at = (before - from) as i64;
            let change = body(&new).len() as i64 - body(&old).len() as i64;
            let indent = indent_of(&old) as i64;
            let moved = if at >= indent {
                (at + change).max(indent)
            } else {
                at
            };
            self.caret = from + moved.min(body(&new).len() as i64) as u64;
            self.anchor = None;
        }
        self.end_edit(before);
        Edited::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    fn view_with(language: &str, text: &str) -> TextView {
        let mut view = TextView::empty();
        view.type_pasted(text);
        view.set_language(Language::named(language));
        view.move_doc_start();
        view.rows(10);
        view
    }

    fn text(view: &mut TextView) -> String {
        String::from_utf8_lossy(&view.buffer.read(0, 1000)).into_owned()
    }

    #[test]
    fn lines_go_out_at_the_same_column_and_come_back() {
        let mut view = view_with("Rust", "  a\n\n    b\n");
        view.select_all();
        assert_eq!(view.toggle_comment(), Edited::Changed);
        assert_eq!(text(&mut view), "  // a\r\n\r\n  //   b\r\n");
        view.toggle_comment();
        assert_eq!(text(&mut view), "  a\r\n\r\n    b\r\n");
    }

    #[test]
    fn markup_wraps_the_line_and_the_caret_stays_by_its_text() {
        let mut view = view_with("XML", "  <a/>");
        view.moving(false, TextView::move_line_end);
        view.toggle_comment();
        assert_eq!(text(&mut view), "  <!-- <a/> -->");
        view.toggle_comment();
        assert_eq!(text(&mut view), "  <a/>");
        view.undo();
        assert_eq!(text(&mut view), "  <!-- <a/> -->");
    }

    #[test]
    fn prose_has_no_comments() {
        let mut view = view_with("Plain text", "a");
        assert_eq!(view.toggle_comment(), Edited::Same);
    }
}
