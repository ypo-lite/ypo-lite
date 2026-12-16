//! Where the text differs from its file, told by the pieces alone: a byte of
//! the append buffer was written, a break in the run of the file's pieces is
//! something gone. No diff and no reading of the file but a byte at a place
//! that changed. So text typed again as it was stays told as written.

use super::{Buffer, Origin};

/// A difference, by its place in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsaved {
    /// The lines holding the bytes `[from, to)` are not the file's; with none,
    /// the line holding `from`.
    Written { from: u64, to: u64 },
    /// Whole lines of the file are gone from before the line that starts at
    /// `at`.
    Gone { at: u64 },
}

impl Buffer {
    /// The differences that touch `[from, to]`, in the order of the text.
    /// Nothing for a text with no file: there is nothing it differs from.
    pub fn unsaved_in(&mut self, from: u64, to: u64) -> Vec<Unsaved> {
        let Some(size) = self.source.as_ref().map(|source| source.size()) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        // Where the text is, and where the file's next piece would start.
        let (mut at, mut expected) = (0, self.skip);
        // Something was written since the file's last piece: what is gone
        // there was replaced, which the writing already tells.
        let mut written = false;
        for index in 0..self.pieces.len() {
            let piece = self.pieces[index];
            if at > to {
                return found;
            }
            let end = at + piece.len;
            match piece.origin {
                Origin::Added => {
                    written = true;
                    if end >= from {
                        found.push(self.lines_written(at, end));
                    }
                }
                // Moved or copied from before: as good as written.
                Origin::File if piece.start < expected => {
                    written = true;
                    if end >= from {
                        found.push(Unsaved::Written { from: at, to: end });
                    }
                }
                Origin::File => {
                    if piece.start > expected && !written && at >= from {
                        found.push(self.gone(at, piece.start));
                    }
                    expected = piece.start + piece.len;
                    written = false;
                }
            }
            at = end;
        }
        if expected < size && !written && at >= from && at <= to {
            found.push(self.gone(at, size));
        }
        found
    }

    fn byte(&mut self, at: u64) -> Option<u8> {
        self.read(at, 1).first().copied()
    }

    fn starts_line(&mut self, at: u64) -> bool {
        at == 0 || self.byte(at - 1) == Some(b'\n')
    }

    /// The lines of the bytes added at `[from, to)`. A break added after a
    /// whole line starts a new one: the line before is as it was.
    fn lines_written(&mut self, from: u64, to: u64) -> Unsaved {
        let head = self.read(from, 2);
        let broken = match head.as_slice() {
            [b'\n', ..] => 1,
            [b'\r', b'\n'] => 2,
            _ => 0,
        };
        let complete = broken > 0
            && !self.starts_line(from)
            && matches!(self.byte(to), None | Some(b'\n' | b'\r'));
        let shift = if complete { broken } else { 0 };
        Unsaved::Written {
            from: (from + shift).min(self.len),
            to: (to + shift).min(self.len),
        }
    }

    /// The file's bytes up to `end` are gone at `at`: whole lines if they
    /// ended one and `at` starts one, else the line there is another.
    fn gone(&mut self, at: u64, end: u64) -> Unsaved {
        let last = self
            .source
            .as_mut()
            .and_then(|source| source.read(end - 1, 1).first().copied());
        let text_ends_open = at == self.len && !self.starts_line(at);
        if last == Some(b'\n') && !text_ends_open && self.starts_line(at) {
            Unsaved::Gone { at }
        } else {
            Unsaved::Written { from: at, to: at }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Unsaved::{Gone, Written};

    fn over(name: &str, text: &str) -> Buffer {
        let path =
            std::env::temp_dir().join(format!("y-text-unsaved-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        Buffer::open(&path).unwrap()
    }

    fn all(buffer: &mut Buffer) -> Vec<Unsaved> {
        buffer.unsaved_in(0, u64::MAX)
    }

    #[test]
    fn what_was_written_is_told_until_undone() {
        let mut buffer = over("written", "one\ntwo\nthree\n");
        assert_eq!(all(&mut buffer), []);
        buffer.insert(5, b"X");
        assert_eq!(all(&mut buffer), [Written { from: 5, to: 6 }]);
        assert_eq!(buffer.unsaved_in(8, 14), []);
        buffer.undo();
        assert_eq!(all(&mut buffer), []);
    }

    #[test]
    fn a_new_line_after_a_whole_one_leaves_that_one() {
        for (name, at, typed, expected) in [
            ("enter", 3, "\n", Written { from: 4, to: 5 }),
            ("more", 3, "\nfoo", Written { from: 4, to: 8 }),
            // Breaking a line in two changes both.
            ("split", 2, "\n", Written { from: 2, to: 3 }),
        ] {
            let mut buffer = over(name, "one\ntwo\n");
            buffer.insert(at, typed.as_bytes());
            assert_eq!(all(&mut buffer), [expected], "{name}");
        }
    }

    #[test]
    fn whole_lines_gone_are_told_apart_from_a_line_changed() {
        for (name, from, to, expected) in [
            ("line", 4, 8, Gone { at: 4 }),
            ("first", 0, 4, Gone { at: 0 }),
            ("end", 8, 14, Gone { at: 8 }),
            ("inside", 5, 6, Written { from: 5, to: 5 }),
            ("start", 4, 5, Written { from: 4, to: 4 }),
            ("joined", 3, 4, Written { from: 3, to: 3 }),
        ] {
            let mut buffer = over(name, "one\ntwo\nthree\n");
            buffer.delete(from, to);
            assert_eq!(all(&mut buffer), [expected], "{name}");
        }
    }

    #[test]
    fn a_replacement_is_only_written_and_a_copy_is_too() {
        let mut buffer = over("replaced", "one\ntwo\n");
        buffer.delete(0, 3);
        buffer.insert(0, b"uno");
        assert_eq!(all(&mut buffer), [Written { from: 0, to: 3 }]);

        let mut buffer = over("copied", "one\ntwo\n");
        buffer.repeat(0, 4, 8);
        assert_eq!(all(&mut buffer), [Written { from: 8, to: 12 }]);
        assert_eq!(Buffer::empty().unsaved_in(0, 10), []);
    }
}
