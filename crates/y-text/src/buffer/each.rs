//! Many replacements at once: typing at several carets, or down a column.
//! The pieces are gone through once, and it is one step of undo.
//!
//! A run of typing at the same places stays one step, and does not grow the
//! history: the step keeps the pieces that were there before the run.

use super::{Buffer, Edit, Origin, Piece};

/// A piece typed just before, this short, is written again with what follows
/// it, so that a run of typing at many places stays one piece at each.
const SHORT: u64 = 16;

impl Buffer {
    /// Puts each text in place of its range. The ranges are in order and do
    /// not overlap. Undo puts the caret at `caret_undo`, redo at
    /// `caret_redo`. With `join` it is part of the step of the edit before.
    pub fn replace_each(
        &mut self,
        edits: &[(u64, u64, Vec<u8>)],
        (caret_undo, caret_redo): (u64, u64),
        join: bool,
    ) {
        if edits
            .iter()
            .all(|(from, to, with)| from == to && with.is_empty())
        {
            return;
        }
        let (Some(&(first_at, _, _)), Some(&(_, last_at, _))) = (edits.first(), edits.last())
        else {
            return;
        };
        let mut lines = -(self.breaks_removed(edits) as i64);
        let mut len_change = 0i64;
        for (from, to, with) in edits {
            lines += with.iter().filter(|&&b| b == b'\n').count() as i64;
            len_change += with.len() as i64 - (to - from) as i64;
        }
        // The pieces the edits touch, and the one before them, to add to.
        let (mut index, inner) = self.locate(first_at);
        let mut base = first_at - inner;
        if inner == 0 && index > 0 {
            index -= 1;
            base -= self.pieces[index].len;
        }
        let (mut stop, mut end) = (index, base);
        while stop < self.pieces.len() && end < last_at {
            end += self.pieces[stop].len;
            stop += 1;
        }
        let old = self.pieces[index..stop].to_vec();
        let new = self.pieces_with(&old, base, end, edits);

        self.revision += 1;
        self.forget_redo();
        self.typing_end = None;
        // Within the run's own pieces: the step before is made to hold it.
        if join
            && let Some(before) = self.undo.last_mut()
            && index >= before.index
            && stop <= before.index + before.new_count
        {
            before.new_count = before.new_count - old.len() + new.len();
            before.len_change += len_change;
            before.line_change += lines;
            before.caret_redo = caret_redo;
            self.move_marks_by(edits);
            self.pieces.splice(index..stop, new);
            self.len = (self.len as i64 + len_change) as u64;
            self.line_delta += lines;
            return;
        }
        let joined = join && !self.undo.is_empty();
        let marks = self.places();
        self.move_marks_by(edits);
        self.record(
            Edit {
                index,
                new_count: new.len(),
                old,
                len_change,
                line_change: lines,
                caret_undo,
                caret_redo,
                joined,
                marks,
            },
            new,
        );
    }

    /// The line breaks in the ranges replaced. The pieces are gone through
    /// once: a search from the start for each range would cost their square.
    fn breaks_removed(&mut self, edits: &[(u64, u64, Vec<u8>)]) -> u64 {
        let (mut i, mut start, mut count) = (0, 0, 0);
        for &(from, to, _) in edits {
            while i < self.pieces.len() && start + self.pieces[i].len <= from {
                start += self.pieces[i].len;
                i += 1;
            }
            let (mut k, mut at) = (i, start);
            while k < self.pieces.len() && at < to {
                let piece = self.pieces[k];
                let (mut lo, hi) = (from.max(at), to.min(at + piece.len));
                while lo < hi {
                    let offset = piece.start + (lo - at);
                    let take = ((hi - lo) as usize).min(64 * 1024);
                    let read;
                    let bytes = match (piece.origin, self.source.as_mut()) {
                        (Origin::Added, _) => &self.added[offset as usize..offset as usize + take],
                        (Origin::File, Some(source)) => {
                            read = source.read(offset, take);
                            &read[..]
                        }
                        (Origin::File, None) => break,
                    };
                    if bytes.is_empty() {
                        break;
                    }
                    count += bytes.iter().filter(|&&b| b == b'\n').count() as u64;
                    lo += bytes.len() as u64;
                }
                at += piece.len;
                k += 1;
            }
        }
        count
    }

    /// `old` (the text from `base` to `end`) with the edits made.
    fn pieces_with(
        &mut self,
        old: &[Piece],
        base: u64,
        end: u64,
        edits: &[(u64, u64, Vec<u8>)],
    ) -> Vec<Piece> {
        let mut new = Vec::with_capacity(old.len() + 2 * edits.len());
        // The piece being read, and the text's offset where it starts.
        let (mut i, mut start) = (0, base);
        let mut copy = |new: &mut Vec<Piece>, from: u64, to: u64| {
            while i < old.len() && start + old[i].len <= from {
                start += old[i].len;
                i += 1;
            }
            let (mut k, mut at) = (i, start);
            while k < old.len() && at < to {
                let piece = old[k];
                let (lo, hi) = (from.max(at), to.min(at + piece.len));
                if lo < hi {
                    new.push(Piece {
                        start: piece.start + (lo - at),
                        len: hi - lo,
                        ..piece
                    });
                }
                at += piece.len;
                k += 1;
            }
        };
        let mut at = base;
        for (from, to, with) in edits {
            copy(&mut new, at, *from);
            self.add_after(&mut new, with);
            at = *to;
        }
        copy(&mut new, at, end);
        new
    }

    /// Puts `text` after the pieces of `new`.
    fn add_after(&mut self, new: &mut Vec<Piece>, text: &[u8]) {
        if text.is_empty() {
            return;
        }
        let n = text.len() as u64;
        if let Some(last) = new.last_mut()
            && last.origin == Origin::Added
            && last.len <= SHORT
        {
            if last.start + last.len != self.added.len() as u64 {
                let from = last.start as usize;
                last.start = self.added.len() as u64;
                self.added
                    .extend_from_within(from..from + last.len as usize);
            }
            self.added.extend_from_slice(text);
            last.len += n;
            return;
        }
        new.push(Piece {
            origin: Origin::Added,
            start: self.added.len() as u64,
            len: n,
        });
        self.added.extend_from_slice(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(buffer: &mut Buffer) -> String {
        String::from_utf8_lossy(&buffer.read(0, 1000)).into_owned()
    }

    #[test]
    fn a_run_of_typing_at_several_places_is_one_step() {
        let mut buffer = Buffer::empty();
        buffer.insert(0, b"ab\ncd\n");
        buffer.break_typing();
        buffer.replace_each(
            &[(0, 0, b"x".to_vec()), (3, 3, b"x".to_vec())],
            (0, 1),
            false,
        );
        assert_eq!(text(&mut buffer), "xab\nxcd\n");
        let steps = buffer.undo.len();
        buffer.replace_each(
            &[(1, 1, b"y".to_vec()), (5, 5, b"y".to_vec())],
            (1, 2),
            true,
        );
        buffer.replace_each(&[(1, 2, Vec::new()), (6, 7, Vec::new())], (2, 1), true);
        buffer.replace_each(
            &[(1, 1, b"z".to_vec()), (5, 5, b"z".to_vec())],
            (1, 2),
            true,
        );
        assert_eq!(text(&mut buffer), "xzab\nxzcd\n");
        assert_eq!(
            (buffer.len(), buffer.undo.len()),
            (10, steps),
            "the history did not grow"
        );
        assert_eq!(buffer.undo(), Some(0), "the caret of before the run");
        assert_eq!(text(&mut buffer), "ab\ncd\n");
        assert_eq!(buffer.redo(), Some(2));
        assert_eq!(text(&mut buffer), "xzab\nxzcd\n");
    }

    #[test]
    fn ranges_are_replaced_by_their_own_texts() {
        let mut buffer = Buffer::empty();
        buffer.insert(0, b"one\ntwo\n");
        let lines = buffer.line_delta();
        buffer.replace_each(
            &[(0, 4, b"1 ".to_vec()), (4, 7, b"2\n".to_vec())],
            (0, 0),
            false,
        );
        assert_eq!(text(&mut buffer), "1 2\n\n");
        assert_eq!(buffer.line_delta(), lines);
        buffer.undo();
        assert_eq!(text(&mut buffer), "one\ntwo\n");
    }

    #[test]
    fn it_works_on_an_empty_text() {
        let mut buffer = Buffer::empty();
        buffer.replace_each(&[(0, 0, b"a".to_vec())], (0, 1), false);
        assert_eq!(text(&mut buffer), "a");
    }
}
