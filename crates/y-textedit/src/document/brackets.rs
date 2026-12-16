//! The bracket that goes with the one at the caret, to mark both. It is looked
//! for [`REACH`] bytes away at most. Brackets are counted as they are written:
//! one inside a string or a comment counts too.

use super::TextView;

/// How far the other bracket is looked for, in bytes.
const REACH: u64 = 64 * 1024;

const PAIRS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];

/// How far into `bytes` the bracket `end` that closes `start` is, going
/// through them in the order given.
fn closing<'a>(bytes: impl Iterator<Item = &'a u8>, start: u8, end: u8) -> Option<usize> {
    let mut open = 0usize;
    for (n, &b) in bytes.enumerate() {
        if b == start {
            open += 1;
        } else if b == end {
            match open.checked_sub(1) {
                Some(left) => open = left,
                None => return Some(n),
            }
        }
    }
    None
}

impl TextView {
    /// The bracket after the caret (else before it) and the one it goes with.
    pub(crate) fn bracket_pair(&mut self) -> Option<(u64, u64)> {
        if self.selection().is_some() || self.is_multi() {
            return None;
        }
        let after = [Some(self.caret), self.caret.checked_sub(1)];
        for at in after.into_iter().flatten() {
            let Some(&byte) = self.buffer.read(at, 1).first() else {
                continue;
            };
            let Some(&(open, close)) = PAIRS.iter().find(|p| p.0 == byte || p.1 == byte) else {
                continue;
            };
            return if byte == open {
                let ahead = self.buffer.read(at + 1, REACH as usize);
                closing(ahead.iter(), open, close).map(|n| (at, at + 1 + n as u64))
            } else {
                let from = at.saturating_sub(REACH);
                let back = self.buffer.read(from, (at - from) as usize);
                closing(back.iter().rev(), close, open).map(|n| (at, at - 1 - n as u64))
            };
        }
        None
    }

    /// The cells of the byte at `at` on the shown row `row`, if it is there.
    pub(crate) fn cells_of_byte(&mut self, row: usize, at: u64) -> Option<(usize, usize)> {
        let span = *self.spans.get(row)?;
        (span.from <= at && at < span.to).then(|| self.cells_between(&span, at, at + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pair_of_the_bracket_by_the_caret() {
        let mut view = TextView::empty();
        view.type_text("a(b[0], (c))d");
        view.move_doc_start();
        view.rows(10);
        assert_eq!(view.bracket_pair(), None);
        view.moving(false, TextView::move_right);
        assert_eq!(view.bracket_pair(), Some((1, 11)), "before an opening one");
        view.moving(false, TextView::move_line_end);
        view.moving(false, TextView::move_left);
        assert_eq!(view.bracket_pair(), Some((11, 1)), "after a closing one");
        assert_eq!(view.cells_of_byte(0, 11), Some((11, 12)));
    }
}
