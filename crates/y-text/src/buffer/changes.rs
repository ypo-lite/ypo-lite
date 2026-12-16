//! What a text differs by from its file: the piece list and what was typed.
//! Kept apart from the file, it gives the text back over that same file, so
//! three edits of a gigabyte cost a few bytes.

use super::{Buffer, Edit, Origin, Piece};

/// The changes of a [`Buffer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    /// The bytes of the file left out before the text (a byte-order mark).
    pub skip: u64,
    line_delta: i64,
    pieces: Vec<Piece>,
    added: Vec<u8>,
}

const MAGIC: &[u8; 4] = b"YCH1";
/// The bytes of a piece as written.
const PIECE: usize = 17;

impl Changes {
    /// What was typed or pasted and is still in the text.
    pub fn typed(&self) -> &[u8] {
        &self.added
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(MAGIC);
        for number in [
            self.skip,
            self.line_delta as u64,
            self.pieces.len() as u64,
            self.added.len() as u64,
        ] {
            out.extend_from_slice(&number.to_le_bytes());
        }
        for piece in &self.pieces {
            out.push(u8::from(piece.origin == Origin::Added));
            out.extend_from_slice(&piece.start.to_le_bytes());
            out.extend_from_slice(&piece.len.to_le_bytes());
        }
        out.extend_from_slice(&self.added);
    }

    /// What [`Changes::write`] wrote; `None` if `bytes` are not all of it.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let number = |at: usize| {
            let eight = bytes.get(at..at.checked_add(8)?)?;
            Some(u64::from_le_bytes(eight.try_into().ok()?))
        };
        if !bytes.starts_with(MAGIC) {
            return None;
        }
        let (skip, line_delta) = (number(4)?, number(12)? as i64);
        let count = usize::try_from(number(20)?).ok()?;
        let typed = usize::try_from(number(28)?).ok()?;
        let start = 36usize;
        let added_at = start.checked_add(count.checked_mul(PIECE)?)?;
        if bytes.len() != added_at.checked_add(typed)? {
            return None;
        }
        let mut pieces = Vec::with_capacity(count);
        for at in (start..added_at).step_by(PIECE) {
            let origin = if bytes[at] == 1 {
                Origin::Added
            } else {
                Origin::File
            };
            let (start, len) = (number(at + 1)?, number(at + 9)?);
            if origin == Origin::Added && start.checked_add(len)? > typed as u64 {
                return None;
            }
            pieces.push(Piece { origin, start, len });
        }
        Some(Self {
            skip,
            line_delta,
            pieces,
            added: bytes[added_at..].to_vec(),
        })
    }
}

impl Buffer {
    /// How the text differs from its file. What was typed and taken out again
    /// is left behind.
    pub fn changes(&self) -> Changes {
        let mut added = Vec::new();
        let pieces = self
            .pieces
            .iter()
            .map(|&piece| {
                if piece.origin == Origin::File {
                    return piece;
                }
                let from = piece.start as usize;
                let start = added.len() as u64;
                added.extend_from_slice(&self.added[from..from + piece.len as usize]);
                Piece { start, ..piece }
            })
            .collect();
        Changes {
            skip: self.skip,
            line_delta: self.line_delta,
            pieces,
            added,
        }
    }

    /// Makes the text what `changes` say, over the file this buffer reads (the
    /// one they were made on). There is nothing to undo, and the text counts
    /// as modified: one Ctrl+Z is not to lose all of a former run's work.
    /// `false`, and nothing done, if they ask for bytes the file has not.
    pub fn apply_changes(&mut self, changes: &Changes) -> bool {
        let size = self.source.as_ref().map_or(0, |s| s.size());
        let fits = |p: &Piece| {
            p.origin == Origin::Added || p.start.checked_add(p.len).is_some_and(|end| end <= size)
        };
        if !changes.pieces.iter().all(fits) {
            return false;
        }
        let base = self.added.len() as u64;
        self.added.extend_from_slice(&changes.added);
        let new: Vec<Piece> = changes
            .pieces
            .iter()
            .map(|&piece| match piece.origin {
                Origin::File => piece,
                Origin::Added => Piece {
                    start: piece.start + base,
                    ..piece
                },
            })
            .collect();
        let len: u64 = new.iter().map(|p| p.len).sum();
        let edit = Edit {
            index: 0,
            new_count: new.len(),
            old: self.pieces.clone(),
            len_change: len as i64 - self.len as i64,
            line_change: changes.line_delta - self.line_delta,
            caret_undo: 0,
            caret_redo: 0,
            joined: false,
            marks: Default::default(),
        };
        self.revision += 1;
        self.forget_redo();
        self.typing_end = None;
        self.apply(edit, new);
        self.undo.clear();
        self.restored = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, text: &[u8]) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("y-text-changes-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        path
    }

    fn text(buffer: &mut Buffer) -> Vec<u8> {
        buffer.read(0, buffer.len() as usize)
    }

    #[test]
    fn the_changes_give_the_text_back_over_the_same_file() {
        let path = file("same", b"one\ntwo\nthree\n");
        let mut edited = Buffer::open(&path).unwrap();
        edited.delete(4, 8);
        edited.insert(0, b"zero\n");
        edited.insert(edited.len(), b"gone");
        edited.delete(edited.len() - 4, edited.len());
        let changes = edited.changes();
        assert_eq!(changes.typed(), b"zero\n");

        let mut bytes = Vec::new();
        changes.write(&mut bytes);
        let read = Changes::read(&bytes).unwrap();
        assert_eq!(read, changes);
        assert_eq!(Changes::read(&bytes[..bytes.len() - 1]), None);

        let mut again = Buffer::open(&path).unwrap();
        assert!(again.apply_changes(&read));
        assert_eq!(text(&mut again), b"zero\none\nthree\n");
        assert_eq!(again.line_delta(), edited.line_delta());
        assert!(again.is_modified() && !again.can_undo());
        again.insert(0, b"!");
        again.undo();
        assert_eq!(text(&mut again), b"zero\none\nthree\n");
        assert!(again.is_modified());

        std::fs::write(&path, b"one\n").unwrap();
        let mut shorter = Buffer::open(&path).unwrap();
        assert!(
            !shorter.apply_changes(&read),
            "the file has not those bytes"
        );
        assert_eq!(text(&mut shorter), b"one\n");
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn a_text_with_no_file_is_all_typed() {
        let mut edited = Buffer::empty();
        edited.insert(0, b"hello");
        let mut again = Buffer::empty();
        assert!(again.apply_changes(&edited.changes()));
        assert_eq!(text(&mut again), b"hello");
    }
}
