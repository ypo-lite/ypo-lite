//! The history of edits kept across a save. The file is replaced by the text,
//! so the history must not need the old one: before the save, what only it
//! holds (text since taken out) is copied to the append buffer; after it, the
//! pieces of the file are found again at their places in the new one. A piece
//! of the history may be cut in several on the way: the places the steps give
//! are counted again as they are gone through.

use std::collections::BTreeMap;

use super::{Buffer, Edit, Origin, Piece};

/// The most of the old file copied to memory for the history; the steps that
/// would need more are forgotten, the oldest first.
const MOST_COPIED: u64 = 16 * 1024 * 1024;
/// What is read of the file at a time.
const CHUNK: u64 = 64 * 1024;

/// A run of the file that the text holds, and where in the text.
#[derive(Clone, Copy)]
struct Kept {
    start: u64,
    end: u64,
    at: u64,
}

/// What has been copied: the file's start of a run, to its end and its place
/// in the append buffer.
type Copied = BTreeMap<u64, (u64, u64)>;

impl Buffer {
    /// The runs of the file in the text, in the file's order, apart from each
    /// other.
    fn kept(&self) -> Vec<Kept> {
        let mut runs = Vec::new();
        let mut at = 0;
        for piece in &self.pieces {
            if piece.origin == Origin::File {
                runs.push(Kept {
                    start: piece.start,
                    end: piece.start + piece.len,
                    at,
                });
            }
            at += piece.len;
        }
        runs.sort_unstable_by_key(|run| run.start);
        let mut apart: Vec<Kept> = Vec::with_capacity(runs.len());
        for mut run in runs {
            if let Some(last) = apart.last_mut() {
                let over = last.end.min(run.end).saturating_sub(run.start);
                run.start += over;
                run.at += over;
                if run.start == run.end {
                    continue;
                }
                if run.start == last.end && run.at == last.at + (last.end - last.start) {
                    last.end = run.end;
                    continue;
                }
            }
            apart.push(run);
        }
        apart
    }

    /// Makes the history need nothing of the file but what the text holds of
    /// it: to be called before the file is written over. The text, and what
    /// undo and redo do, are as they were.
    pub fn detach_history(&mut self) {
        let kept = self.kept();
        let mut copied = Copied::new();
        let mut budget = MOST_COPIED;
        self.typing_end = None;
        for redo in [false, true] {
            let stack = if redo { &mut self.redo } else { &mut self.undo };
            let mut stack = std::mem::take(stack);
            // What each piece has become, as the steps are gone through.
            let mut counts = vec![1; self.pieces.len()];
            for i in (0..stack.len()).rev() {
                let edit = &mut stack[i];
                let replaced = edit.index..edit.index + edit.new_count;
                let mut old = Vec::with_capacity(edit.old.len());
                let mut old_counts = Vec::with_capacity(edit.old.len());
                let whole = edit.old.iter().all(|&piece| {
                    let before = old.len();
                    let done = self.detach(piece, &kept, &mut copied, &mut budget, &mut old);
                    old_counts.push(old.len() - before);
                    done
                });
                if !whole {
                    let dropped = forget(&mut stack, i, redo);
                    if !redo {
                        self.saved = self.saved.and_then(|depth| depth.checked_sub(dropped));
                    }
                    break;
                }
                edit.index = counts[..replaced.start].iter().sum();
                edit.new_count = counts[replaced.clone()].iter().sum();
                edit.old = old;
                counts.splice(replaced, old_counts);
            }
            *(if redo { &mut self.redo } else { &mut self.undo }) = stack;
        }
        let steps = self.undo.len() + self.redo.len();
        self.saved = self.saved.filter(|&depth| depth <= steps);
    }

    /// `piece` as pieces of what the text holds of the file and of the append
    /// buffer, put at the end of `out`. `false` if it cannot be, for more
    /// than `budget` would be copied or the file cannot be read.
    fn detach(
        &mut self,
        piece: Piece,
        kept: &[Kept],
        copied: &mut Copied,
        budget: &mut u64,
        out: &mut Vec<Piece>,
    ) -> bool {
        if piece.origin == Origin::Added {
            out.push(piece);
            return true;
        }
        let (mut from, end) = (piece.start, piece.start + piece.len);
        let mut run = kept.partition_point(|k| k.end <= from);
        while from < end {
            let to = match kept.get(run) {
                Some(k) if k.start <= from => {
                    let to = k.end.min(end);
                    out.push(Piece {
                        origin: Origin::File,
                        start: from,
                        len: to - from,
                    });
                    run += 1;
                    to
                }
                next => {
                    let gap = next.map_or(end, |k| k.start.min(end));
                    let (to, start) = match self.copy(from, gap, copied, budget) {
                        Some(found) => found,
                        None => return false,
                    };
                    out.push(Piece {
                        origin: Origin::Added,
                        start,
                        len: to - from,
                    });
                    to
                }
            };
            from = to;
        }
        true
    }

    /// The bytes of the file from `from`, up to `to` at most, in the append
    /// buffer: up to where, and where they are there. Copied once.
    fn copy(
        &mut self,
        from: u64,
        to: u64,
        copied: &mut Copied,
        budget: &mut u64,
    ) -> Option<(u64, u64)> {
        if let Some((&start, &(end, at))) = copied.range(..=from).next_back()
            && from < end
        {
            return Some((to.min(end), at + (from - start)));
        }
        let to = copied
            .range(from..)
            .next()
            .map_or(to, |(&next, _)| to.min(next));
        *budget = budget.checked_sub(to - from)?;
        let at = self.added.len() as u64;
        let mut read = from;
        while read < to {
            let chunk = self
                .source
                .as_mut()?
                .read(read, (to - read).min(CHUNK) as usize);
            if chunk.is_empty() {
                self.added.truncate(at as usize);
                return None;
            }
            read += chunk.len() as u64;
            self.added.extend_from_slice(&chunk);
        }
        copied.insert(from, (to, at));
        Some((to, at))
    }

    /// Takes over the history of `old`, this buffer being the file `old` was
    /// saved as, read again. `old` has had [`Buffer::detach_history`]. `false`,
    /// and nothing done, if this is not its text.
    pub fn carry_history(&mut self, old: Buffer) -> bool {
        if self.len != old.len {
            return false;
        }
        let kept = old.kept();
        let skip = self.skip;
        let place = |piece: &mut Piece| {
            if piece.origin == Origin::Added {
                return true;
            }
            let run = kept.partition_point(|k| k.end <= piece.start);
            let Some(k) = kept.get(run) else {
                return false;
            };
            if k.start > piece.start || k.end < piece.start + piece.len {
                return false;
            }
            piece.start = skip + k.at + (piece.start - k.start);
            true
        };
        let (mut undo, mut redo): (Vec<Edit>, Vec<Edit>) = (old.undo, old.redo);
        let steps = undo.iter_mut().chain(&mut redo);
        if !steps.flat_map(|edit| &mut edit.old).all(place) {
            return false;
        }
        self.marks = old.marks;
        self.revision = old.revision + 1;
        // With no history, nothing of what was typed is needed any more.
        if undo.is_empty() && redo.is_empty() {
            return true;
        }
        let mut at = skip;
        self.pieces = old
            .pieces
            .iter()
            .map(|piece| {
                let start = at;
                at += piece.len;
                Piece {
                    origin: Origin::File,
                    start,
                    len: piece.len,
                }
            })
            .collect();
        self.added = old.added;
        self.saved = Some(undo.len());
        (self.undo, self.redo) = (undo, redo);
        true
    }
}

/// Forgets step `i` of `stack`, the older ones and the rest of its group; how
/// many went.
fn forget(stack: &mut Vec<Edit>, i: usize, redo: bool) -> usize {
    // A group's first step is the one not joined: under the others in the
    // undo stack, over them in the redo stack.
    let from = if redo { i } else { i + 1 };
    let head = stack[from..].iter().position(|edit| !edit.joined);
    let gone = head.map_or(stack.len(), |at| from + at + usize::from(redo));
    stack.drain(..gone);
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn file(name: &str, text: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("y-text-carry-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        path
    }

    fn text(buffer: &mut Buffer) -> String {
        String::from_utf8(buffer.read(0, buffer.len() as usize)).unwrap()
    }

    /// Writes the buffer over `path` and gives the buffer that reads it.
    fn saved(mut buffer: Buffer, path: &Path) -> Buffer {
        buffer.detach_history();
        let now = text(&mut buffer);
        let other = path.with_extension("new");
        std::fs::write(&other, &now).unwrap();
        std::fs::rename(&other, path).unwrap();
        let mut read = Buffer::open(path).unwrap();
        assert!(read.carry_history(buffer));
        assert_eq!(text(&mut read), now);
        read
    }

    #[test]
    fn every_step_is_undone_and_done_again_over_the_saved_file() {
        let path = file("steps", "one\ntwo\nthree\nfour\n");
        let mut buffer = Buffer::open(&path).unwrap();
        let mut states = vec![text(&mut buffer)];
        let steps: [&dyn Fn(&mut Buffer); 5] = [
            &|b| b.insert(16, b"5"),
            &|b| b.delete(4, 8),
            &|b| b.insert(0, b">"),
            &|b| b.delete(2, 9),
            &|b| b.repeat(0, 3, 3),
        ];
        for step in steps {
            step(&mut buffer);
            states.push(text(&mut buffer));
        }
        // One step waits to be done again.
        buffer.undo();
        let redone = states.pop().unwrap();

        let mut buffer = saved(buffer, &path);
        assert!(!buffer.is_modified() && buffer.unsaved_in(0, 99).is_empty());
        for state in states.iter().rev().skip(1) {
            buffer.undo();
            assert_eq!(&text(&mut buffer), state);
            assert!(buffer.is_modified());
        }
        assert!(!buffer.can_undo());
        for state in states.iter().skip(1).chain([&redone]) {
            buffer.redo();
            assert_eq!(&text(&mut buffer), state);
        }
        // Saved again from there, the history still holds.
        let mut buffer = saved(buffer, &path);
        while buffer.can_undo() {
            buffer.undo();
        }
        assert_eq!(text(&mut buffer), states[0]);
    }

    #[test]
    fn the_saved_text_is_the_one_that_is_not_modified() {
        let path = file("point", "abc\n");
        let mut buffer = Buffer::open(&path).unwrap();
        buffer.insert(0, b"x");
        buffer.insert(1, b"y");
        let mut buffer = saved(buffer, &path);
        // Typing goes on in a step of its own.
        buffer.insert(2, b"z");
        assert!(buffer.is_modified());
        buffer.undo();
        assert!(!buffer.is_modified() && buffer.can_undo());
        // Edited from before the save: that text cannot be reached again.
        buffer.undo();
        buffer.insert(0, b"w");
        assert!(buffer.is_modified());
        buffer.undo();
        assert!(buffer.is_modified());
    }

    #[test]
    fn a_step_that_would_need_too_much_of_the_file_is_forgotten() {
        let long = "x".repeat(MOST_COPIED as usize + 1);
        let path = file("long", &long);
        let mut buffer = Buffer::open(&path).unwrap();
        buffer.delete(0, long.len() as u64);
        buffer.insert(0, b"short");
        let mut buffer = saved(buffer, &path);
        buffer.undo();
        assert_eq!(text(&mut buffer), "");
        assert!(!buffer.can_undo());
    }
}
