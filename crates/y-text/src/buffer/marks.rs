//! Marks: places of the text that stay on their bytes through edits (an
//! editor's bookmarks). A mark on a byte that is taken out goes to the next
//! byte that stays. Each step of undo records where the marks were before it,
//! so undo and redo put them back exactly; one added since moves with its
//! byte. With no mark, an edit costs nothing more.

use super::{Buffer, Piece};

#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    /// To know it again after it has moved.
    id: u32,
    at: u64,
}

#[derive(Default)]
pub(super) struct Marks {
    list: Vec<Mark>,
    next: u32,
}

/// Where the marks were before a step of undo, by their `id`.
pub(super) type Places = Vec<(u32, u64)>;

impl Buffer {
    /// Where the marks are, in no order.
    pub fn marks(&self) -> impl Iterator<Item = u64> + '_ {
        self.marks.list.iter().map(|m| m.at)
    }

    /// Puts a mark on the byte at `at` (the end of the text too).
    pub fn add_mark(&mut self, at: u64) {
        let at = at.min(self.len);
        self.marks.next += 1;
        let id = self.marks.next;
        self.marks.list.push(Mark { id, at });
    }

    /// Takes away the marks in `[from, to)`; `true` if there were any.
    pub fn remove_marks(&mut self, from: u64, to: u64) -> bool {
        let before = self.marks.list.len();
        self.marks.list.retain(|m| m.at < from || m.at >= to);
        self.marks.list.len() != before
    }

    /// Takes away every mark.
    pub fn clear_marks(&mut self) {
        self.marks.list.clear();
    }

    /// Where each mark is, to be put back.
    pub(super) fn places(&self) -> Places {
        self.marks.list.iter().map(|m| (m.id, m.at)).collect()
    }

    /// Puts the marks that are still there back at `places`.
    pub(super) fn restore_marks(&mut self, places: &[(u32, u64)]) {
        for &(id, at) in places {
            if let Some(mark) = self.marks.list.iter_mut().find(|m| m.id == id) {
                mark.at = at.min(self.len);
            }
        }
    }

    /// The pieces `old`, that start at `start` of the text, are to be `new`:
    /// the marks move with their bytes.
    pub(super) fn move_marks(&mut self, start: u64, old: &[Piece], new: &[Piece]) {
        if self.marks.list.is_empty() {
            return;
        }
        let old_len: u64 = old.iter().map(|p| p.len).sum();
        let new_len: u64 = new.iter().map(|p| p.len).sum();
        for mark in &mut self.marks.list {
            if mark.at < start {
                continue;
            }
            let inside = mark.at - start;
            mark.at = match inside >= old_len {
                true => mark.at - old_len + new_len,
                false => start + place(old, new, inside),
            };
        }
    }

    /// The same for ranges of the text replaced, in order and apart, each
    /// `(from, to, what)`.
    pub(super) fn move_marks_by(&mut self, edits: &[(u64, u64, Vec<u8>)]) {
        for mark in &mut self.marks.list {
            // What is added and taken away before the mark.
            let (mut added, mut taken) = (0, 0);
            let mut at = mark.at;
            for (from, to, with) in edits {
                if *to <= mark.at {
                    added += with.len() as u64;
                    taken += to - from;
                } else {
                    // On a byte that goes: where what replaces it starts.
                    if *from <= mark.at {
                        at = *from;
                    }
                    break;
                }
            }
            mark.at = at + added - taken;
        }
    }

    /// `len` bytes are typed at `at`, the piece before them made longer.
    pub(super) fn shift_marks(&mut self, at: u64, len: u64) {
        for mark in &mut self.marks.list {
            if mark.at >= at {
                mark.at += len;
            }
        }
    }
}

/// Where the byte at `inside` of the pieces `old` is in `new`; if it is not
/// there, where the next byte of `old` that stays is.
fn place(old: &[Piece], new: &[Piece], inside: u64) -> u64 {
    let mut base = 0;
    for piece in old {
        if inside < base + piece.len {
            // From the mark's byte to the end of its piece, then the others.
            let skip = inside.saturating_sub(base);
            let (from, to) = (piece.start + skip, piece.start + piece.len);
            let mut best: Option<(u64, u64, u64)> = None;
            let mut offset = 0;
            for other in new {
                let (lo, hi) = (from.max(other.start), to.min(other.start + other.len));
                if other.origin == piece.origin && lo < hi {
                    let at = offset + (lo - other.start);
                    // The nearest byte after it, at the place nearest to where
                    // it was (bytes may be there more than once).
                    let key = (lo - from, at.abs_diff(inside), at);
                    best = Some(best.map_or(key, |b| b.min(key)));
                }
                offset += other.len;
            }
            if let Some((_, _, at)) = best {
                return at;
            }
        }
        base += piece.len;
    }
    new.iter().map(|p| p.len).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A buffer of `text` with a mark on each `^`.
    fn marked(text: &str) -> Buffer {
        let mut buffer = Buffer::empty();
        let plain = text.replace('^', "");
        buffer.insert(0, plain.as_bytes());
        buffer.break_typing();
        for (n, (at, _)) in text.match_indices('^').enumerate() {
            buffer.add_mark((at - n) as u64);
        }
        buffer
    }

    fn shown(buffer: &mut Buffer) -> String {
        let mut text = buffer.read(0, buffer.len() as usize);
        let mut at: Vec<u64> = buffer.marks().collect();
        at.sort_unstable();
        for &mark in at.iter().rev() {
            text.insert(mark as usize, b'^');
        }
        String::from_utf8(text).unwrap()
    }

    #[test]
    fn a_mark_stays_on_its_byte_through_typing_above_it_and_on_it() {
        let mut buffer = marked("one\n^two\n");
        buffer.insert(0, b"a\n");
        buffer.insert(2, b"b\n");
        assert_eq!(shown(&mut buffer), "a\nb\none\n^two\n");
        // At the mark, then typing on (the piece grows).
        buffer.insert(8, b"x");
        buffer.insert(9, b"\n");
        assert_eq!(shown(&mut buffer), "a\nb\none\nx\n^two\n");
    }

    #[test]
    fn deleting_the_marked_line_moves_the_mark_and_undo_brings_it_back() {
        let mut buffer = marked("one\n^two\nthree\n");
        buffer.delete(4, 8);
        assert_eq!(shown(&mut buffer), "one\n^three\n");
        buffer.undo();
        assert_eq!(shown(&mut buffer), "one\n^two\nthree\n");
        buffer.redo();
        assert_eq!(shown(&mut buffer), "one\n^three\n");
        buffer.undo();
        assert_eq!(shown(&mut buffer), "one\n^two\nthree\n");
    }

    #[test]
    fn undo_and_redo_of_edits_above_keep_the_mark() {
        let mut buffer = marked("one\ntwo\n^three\n");
        buffer.delete(0, 4);
        buffer.insert(0, b"1\n2\n3\n");
        assert_eq!(shown(&mut buffer), "1\n2\n3\ntwo\n^three\n");
        buffer.undo();
        buffer.undo();
        assert_eq!(shown(&mut buffer), "one\ntwo\n^three\n");
        buffer.redo();
        buffer.redo();
        assert_eq!(shown(&mut buffer), "1\n2\n3\ntwo\n^three\n");
    }

    #[test]
    fn edits_at_many_places_and_repeated_lines_move_the_marks_apart() {
        let mut buffer = marked("^aa\nbb\n^cc\n");
        buffer.replace_each(
            &[(3, 3, b"!".to_vec()), (6, 6, b"!".to_vec())],
            (0, 0),
            false,
        );
        assert_eq!(shown(&mut buffer), "^aa\n!bb\n!^cc\n");
        buffer.undo();
        assert_eq!(shown(&mut buffer), "^aa\nbb\n^cc\n");
        buffer.repeat(0, 3, 3);
        assert_eq!(shown(&mut buffer), "^aa\naa\nbb\n^cc\n");
    }

    #[test]
    fn a_mark_added_after_an_edit_moves_with_its_byte_when_it_is_undone() {
        let mut buffer = marked("one\ntwo\n");
        buffer.insert(0, b"new\n");
        buffer.add_mark(8);
        assert_eq!(shown(&mut buffer), "new\none\n^two\n");
        buffer.undo();
        assert_eq!(shown(&mut buffer), "one\n^two\n");
        buffer.redo();
        assert_eq!(shown(&mut buffer), "new\none\n^two\n");
    }

    #[test]
    fn marks_are_taken_away() {
        let mut buffer = marked("^a\n^b\n");
        assert!(buffer.remove_marks(0, 2));
        assert!(!buffer.remove_marks(0, 2));
        assert_eq!(shown(&mut buffer), "a\n^b\n");
        buffer.clear_marks();
        assert_eq!(buffer.marks().count(), 0);
    }
}
