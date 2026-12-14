//! Selected text: what of a run it covers, where a point of a run is in the
//! source, and how far a Markdown copy reaches to keep the marks.
//!
//! A selection is two byte offsets of the source. Laying the page out again,
//! for another width or theme, leaves it where it was.

use std::ops::Range;

use crate::layout::{Item, Layout, Span, TextRun};

/// The end of a piece of `run` in its text.
fn piece_end(run: &TextRun, index: usize) -> usize {
    run.map
        .get(index + 1)
        .map_or(run.text.len(), |p| p.at as usize)
}

/// The bytes of `run`'s text that the source range `selected` (in the run's
/// segment) covers. `Some` of an empty range is an empty line it crosses.
pub(crate) fn covered(run: &TextRun, selected: &Range<u32>) -> Option<Range<usize>> {
    let mut out: Option<Range<usize>> = None;
    for (i, piece) in run.map.iter().enumerate() {
        let (from, to) = (piece.at as usize, piece_end(run, i));
        let source = piece.src..piece.src + piece.len.max(1);
        if selected.start >= source.end || selected.end <= source.start {
            continue;
        }
        let exact = piece.len as usize == to - from;
        let part = if exact {
            let start = selected.start.saturating_sub(piece.src) as usize;
            let end = (selected.end - piece.src) as usize;
            let start = run.text.floor_char_boundary(from + start.min(to - from));
            let end = run.text.ceil_char_boundary(from + end.min(to - from));
            start..end
        } else {
            from..to
        };
        out = Some(match out {
            Some(all) => all.start.min(part.start)..all.end.max(part.end),
            None => part,
        });
    }
    out
}

/// The source offset (in the segment) of byte `index` of `run`'s text.
pub(crate) fn source_at(run: &TextRun, index: usize) -> u32 {
    let Some(first) = run.map.first() else {
        return 0;
    };
    let i = run
        .map
        .partition_point(|p| p.at as usize <= index)
        .saturating_sub(1);
    let piece = run.map.get(i).unwrap_or(first);
    let inside = index.saturating_sub(piece.at as usize);
    let len = piece_end(run, i) - piece.at as usize;
    if piece.len as usize == len {
        piece.src + inside.min(len) as u32
    } else if inside == 0 {
        piece.src
    } else {
        piece.src + piece.len
    }
}

/// Adds the selected text of a segment's `layout` to `out`, joined as the
/// page shows it.
pub(crate) fn copy_text(layout: &Layout, selected: &Range<u32>, out: &mut String) {
    for item in &layout.items {
        let Item::Text(run) = item else {
            continue;
        };
        let Some(range) = covered(run, selected) else {
            continue;
        };
        if !out.is_empty() {
            out.push_str(run.join.text());
        }
        out.push_str(&run.text[range]);
    }
}

/// `selected` grown over the marks of the elements it takes whole, or goes
/// out of: a copy of "bold" alone is `**bold**`, a part of it is the part.
pub(crate) fn with_marks(spans: &[Span], mut selected: Range<u32>) -> Range<u32> {
    loop {
        let mut grown = selected.clone();
        for span in spans {
            let touches = grown.start < span.inner.end && grown.end > span.inner.start;
            let whole = grown.start <= span.inner.start && grown.end >= span.inner.end;
            let leaves = grown.start < span.outer.start || grown.end > span.outer.end;
            if touches && (whole || leaves) {
                grown.start = grown.start.min(span.outer.start);
                grown.end = grown.end.max(span.outer.end);
            }
        }
        if grown == selected {
            return grown;
        }
        selected = grown;
    }
}

/// Whether `prefix`, the start of a line, holds only what marks a block: a
/// heading, a quote, a list item, a task box, a table's edge.
pub(crate) fn is_block_marks(prefix: &str) -> bool {
    let mut rest = prefix;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        if rest.is_empty() {
            return true;
        }
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let after = if let Some(after) = rest.strip_prefix(['>', '|']) {
            Some(after)
        } else if let Some(after) = rest.strip_prefix('#') {
            Some(after.trim_start_matches('#'))
        } else if digits > 0 {
            rest[digits..]
                .strip_prefix(['.', ')'])
                .filter(|a| a.starts_with(' '))
        } else if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
            after.starts_with(' ').then_some(after)
        } else {
            ["[ ]", "[x]", "[X]"]
                .iter()
                .find_map(|b| rest.strip_prefix(b))
        };
        match after {
            Some(after) => rest = after,
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests;
