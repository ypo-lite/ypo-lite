//! The text of a document: a **piece table** over the file, never loaded.
//!
//! The text is a list of pieces, each a run of bytes of the original file
//! (read through [`Source`]'s cache) or of the append buffer where what was
//! typed goes. An edit replaces a few pieces by a few others, so editing a
//! 1 GB file costs the pieces and what was typed, not the file. Undo puts the
//! replaced pieces back: it is the list of edits, a piece list each.
//!
//! The pieces are searched one after the other: enough for the pieces a
//! session makes (thousands). A tree comes if a measure asks for it.
//!
//! The line functions look at the edited text, at most [`MAX_SCAN`] bytes
//! away, as [`Source`]'s do for the file.

use std::io;
use std::path::Path;

use crate::lineindex::LineIndex;
use crate::source::{MAX_SCAN, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The original file.
    File,
    /// The append buffer.
    Added,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub origin: Origin,
    pub start: u64,
    pub len: u64,
}

/// What an edit changed, and how to change it back: replacing the `new_count`
/// pieces from `index` by `old` undoes it, and gives the edit that redoes it.
struct Edit {
    index: usize,
    old: Vec<Piece>,
    new_count: usize,
    /// The text's length and line count after the edit, less before it.
    len_change: i64,
    line_change: i64,
    /// Where the caret goes when this edit is undone, and when it is done.
    caret_undo: u64,
    caret_redo: u64,
}

pub struct Buffer {
    /// The original file; none for a document that has none yet.
    source: Option<Source>,
    added: Vec<u8>,
    pieces: Vec<Piece>,
    len: u64,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// Lines added by edits less lines taken away (the file's own count is
    /// the worker's).
    line_delta: i64,
    /// Where the last typing ended, so the next character extends it (and
    /// the undo is one step for a run of typing).
    typing_end: Option<u64>,
}

/// How many pieces of the file [`Buffer::line_of`] adds up before it gives up.
const MAX_PIECES_COUNTED: usize = 64;

impl Buffer {
    /// A document with no file and no text.
    pub fn empty() -> Self {
        Self {
            source: None,
            added: Vec::new(),
            pieces: Vec::new(),
            len: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            line_delta: 0,
            typing_end: None,
        }
    }

    /// The text of the file at `path`, as it is now.
    pub fn open(path: &Path) -> io::Result<Self> {
        let source = Source::open(path)?;
        let len = source.size();
        let pieces = if len == 0 {
            Vec::new()
        } else {
            vec![Piece {
                origin: Origin::File,
                start: 0,
                len,
            }]
        };
        Ok(Self {
            source: Some(source),
            pieces,
            len,
            ..Self::empty()
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether anything was changed since the file was read (or saved).
    pub fn is_modified(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Lines the edits added, less those they took away.
    pub fn line_delta(&self) -> i64 {
        self.line_delta
    }

    /// Typing goes on from here: the next character starts a step of undo of
    /// its own (the caret moved, something else was done).
    pub fn break_typing(&mut self) {
        self.typing_end = None;
    }

    /// The piece holding the byte at `offset` and where in it; past the end,
    /// the end of the list.
    fn locate(&self, offset: u64) -> (usize, u64) {
        let mut pos = 0;
        for (i, piece) in self.pieces.iter().enumerate() {
            if offset < pos + piece.len {
                return (i, offset - pos);
            }
            pos += piece.len;
        }
        (self.pieces.len(), 0)
    }

    /// Up to `len` bytes from `offset`.
    pub fn read(&mut self, offset: u64, len: usize) -> Vec<u8> {
        let end = offset.saturating_add(len as u64).min(self.len);
        let mut out = Vec::with_capacity(end.saturating_sub(offset) as usize);
        let (mut i, mut inner) = self.locate(offset);
        let mut at = offset;
        while at < end && i < self.pieces.len() {
            let piece = self.pieces[i];
            let take = (piece.len - inner).min(end - at);
            let from = piece.start + inner;
            match piece.origin {
                Origin::Added => {
                    out.extend_from_slice(&self.added[from as usize..(from + take) as usize])
                }
                Origin::File => match self.source.as_mut() {
                    Some(source) => out.extend_from_slice(&source.read(from, take as usize)),
                    None => break,
                },
            }
            at += take;
            i += 1;
            inner = 0;
        }
        out
    }

    fn count_breaks_in(&mut self, from: u64, to: u64) -> u64 {
        let mut count = 0;
        let mut at = from;
        while at < to {
            let chunk = self.read(at, ((to - at) as usize).min(64 * 1024));
            if chunk.is_empty() {
                break;
            }
            count += chunk.iter().filter(|&&b| b == b'\n').count() as u64;
            at += chunk.len() as u64;
        }
        count
    }

    /// Puts `text` at `at`; the caret goes after it (undo puts it back at
    /// `at`).
    pub fn insert(&mut self, at: u64, text: &[u8]) {
        if text.is_empty() {
            return;
        }
        let at = at.min(self.len);
        let (n, lines) = (
            text.len() as u64,
            text.iter().filter(|&&b| b == b'\n').count() as i64,
        );
        self.redo.clear();
        if self.extend_typing(at, text, lines) {
            return;
        }
        let new_piece = Piece {
            origin: Origin::Added,
            start: self.added.len() as u64,
            len: n,
        };
        self.added.extend_from_slice(text);
        let (i, inner) = self.locate(at);
        let (old, new) = if i == self.pieces.len() || inner == 0 {
            (Vec::new(), vec![new_piece])
        } else {
            let whole = self.pieces[i];
            let left = Piece {
                len: inner,
                ..whole
            };
            let right = Piece {
                start: whole.start + inner,
                len: whole.len - inner,
                ..whole
            };
            (vec![whole], vec![left, new_piece, right])
        };
        self.apply(
            Edit {
                index: i,
                new_count: new.len(),
                old,
                len_change: n as i64,
                line_change: lines,
                caret_undo: at,
                caret_redo: at + n,
            },
            new,
        );
        self.typing_end = Some(at + n);
    }

    /// The text goes on from the last typing: the added piece that ends there
    /// is made longer. `false` if it was not so.
    fn extend_typing(&mut self, at: u64, text: &[u8], lines: i64) -> bool {
        if self.typing_end != Some(at) || self.undo.is_empty() {
            return false;
        }
        let mut pos = 0;
        let Some(index) = self.pieces.iter().position(|p| {
            pos += p.len;
            pos == at
        }) else {
            return false;
        };
        let piece = &mut self.pieces[index];
        if piece.origin != Origin::Added || piece.start + piece.len != self.added.len() as u64 {
            return false;
        }
        let n = text.len() as u64;
        piece.len += n;
        self.added.extend_from_slice(text);
        self.len += n;
        self.line_delta += lines;
        if let Some(last) = self.undo.last_mut() {
            last.len_change += n as i64;
            last.line_change += lines;
            last.caret_redo += n;
        }
        self.typing_end = Some(at + n);
        true
    }

    /// Takes out the bytes `[start, end)`; the caret goes to `start`.
    pub fn delete(&mut self, start: u64, end: u64) {
        let end = end.min(self.len);
        if start >= end {
            return;
        }
        let lines = self.count_breaks_in(start, end) as i64;
        self.redo.clear();
        self.typing_end = None;
        let (first, first_inner) = self.locate(start);
        let (last, last_inner) = self.locate(end - 1);
        let old = self.pieces[first..=last].to_vec();
        let mut new = Vec::with_capacity(2);
        if first_inner > 0 {
            new.push(Piece {
                len: first_inner,
                ..self.pieces[first]
            });
        }
        let tail = self.pieces[last];
        if last_inner + 1 < tail.len {
            new.push(Piece {
                start: tail.start + last_inner + 1,
                len: tail.len - last_inner - 1,
                ..tail
            });
        }
        self.apply(
            Edit {
                index: first,
                new_count: new.len(),
                old,
                len_change: -((end - start) as i64),
                line_change: -lines,
                caret_undo: end,
                caret_redo: start,
            },
            new,
        );
    }

    /// Does `edit`, whose `old` is what it replaces, with `new`; records it.
    fn apply(&mut self, edit: Edit, new: Vec<Piece>) {
        let old_count = edit.old.len();
        self.pieces.splice(edit.index..edit.index + old_count, new);
        self.len = (self.len as i64 + edit.len_change) as u64;
        self.line_delta += edit.line_change;
        self.undo.push(edit);
    }

    /// Takes back the last edit; where the caret goes, if there was one.
    pub fn undo(&mut self) -> Option<u64> {
        let edit = self.undo.pop()?;
        let (caret, back) = self.swap(edit);
        self.redo.push(back);
        Some(caret)
    }

    /// Does again what was taken back; where the caret goes, if there was
    /// something.
    pub fn redo(&mut self) -> Option<u64> {
        let edit = self.redo.pop()?;
        let (caret, back) = self.swap(edit);
        self.undo.push(back);
        Some(caret)
    }

    /// Puts `edit.old` where its `new_count` pieces are, and gives the edit
    /// that puts them back, and the caret of this one.
    fn swap(&mut self, edit: Edit) -> (u64, Edit) {
        self.typing_end = None;
        let range = edit.index..edit.index + edit.new_count;
        let new_count = edit.old.len();
        let removed: Vec<Piece> = self.pieces.splice(range, edit.old).collect();
        self.len = (self.len as i64 - edit.len_change) as u64;
        self.line_delta -= edit.line_change;
        let back = Edit {
            index: edit.index,
            old: removed,
            new_count,
            len_change: -edit.len_change,
            line_change: -edit.line_change,
            caret_undo: edit.caret_redo,
            caret_redo: edit.caret_undo,
        };
        (edit.caret_undo, back)
    }

    /// The offset just after the first `\n` at or after `from`; the end of
    /// the text if there is none, or `from + MAX_SCAN` for a longer line.
    pub fn next_line_start(&mut self, from: u64) -> u64 {
        let limit = from.saturating_add(MAX_SCAN).min(self.len);
        let (mut at, mut step) = (from, 512usize);
        while at < limit {
            let chunk = self.read(at, step.min((limit - at) as usize));
            if chunk.is_empty() {
                return self.len;
            }
            if let Some(found) = chunk.iter().position(|&b| b == b'\n') {
                return at + found as u64 + 1;
            }
            at += chunk.len() as u64;
            step = (step * 2).min(64 * 1024);
        }
        limit
    }

    /// The start of the line that holds the byte at `offset`: just after the
    /// last `\n` before it, or the start of the text; `MAX_SCAN` back at most.
    pub fn line_start(&mut self, offset: u64) -> u64 {
        let offset = offset.min(self.len);
        let limit = offset.saturating_sub(MAX_SCAN);
        let (mut end, mut step) = (offset, 512u64);
        while end > limit {
            let from = end.saturating_sub(step).max(limit);
            let chunk = self.read(from, (end - from) as usize);
            if let Some(found) = chunk.iter().rposition(|&b| b == b'\n') {
                return from + found as u64 + 1;
            }
            end = from;
            step = (step * 2).min(64 * 1024);
        }
        limit
    }

    /// The start of the line before the one that starts at `start`.
    pub fn prev_line_start(&mut self, start: u64) -> u64 {
        if start == 0 {
            0
        } else {
            self.line_start(start - 1)
        }
    }

    /// The offset where the line holding `offset` ends, before its break.
    pub fn line_end(&mut self, offset: u64) -> u64 {
        let start = self.line_start(offset);
        let next = self.next_line_start(start);
        let tail = self.read(
            next.saturating_sub(2).max(start),
            (next - next.saturating_sub(2).max(start)) as usize,
        );
        let mut end = next;
        if tail.last() == Some(&b'\n') {
            end -= 1;
            if tail.len() >= 2 && tail[tail.len() - 2] == b'\r' && end > start {
                end -= 1;
            }
        }
        end
    }

    /// The 1-based number of the line holding `offset`, of the edited text:
    /// the pieces before it are added up, those of the file by the worker's
    /// index. `None` where the worker has not got to, or after too many
    /// pieces (a number shown is exact).
    pub fn line_of(&mut self, index: Option<&LineIndex>, offset: u64) -> Option<u64> {
        let mut breaks = 0u64;
        let (mut pos, mut of_file) = (0, 0);
        for i in 0..self.pieces.len() {
            if pos >= offset {
                break;
            }
            let piece = self.pieces[i];
            let take = piece.len.min(offset - pos);
            match piece.origin {
                Origin::Added => {
                    let from = piece.start as usize;
                    let slice = &self.added[from..from + take as usize];
                    breaks += slice.iter().filter(|&&b| b == b'\n').count() as u64;
                }
                Origin::File => {
                    of_file += 1;
                    if of_file > MAX_PIECES_COUNTED {
                        return None;
                    }
                    let (index, source) = (index?, self.source.as_mut()?);
                    let before = index.line_number(source, piece.start)?;
                    let after = index.line_number(source, piece.start + take)?;
                    breaks += after - before;
                }
            }
            pos += take;
        }
        Some(breaks + 1)
    }

    /// What a save needs, to be done on another thread while this stays as
    /// it is.
    pub fn save_plan(&self, original: Option<&Path>, target: &Path) -> crate::save::SavePlan {
        crate::save::SavePlan {
            original: original.map(Path::to_path_buf),
            pieces: self.pieces.clone(),
            added: self.added.clone(),
            target: target.to_path_buf(),
        }
    }
}

#[cfg(test)]
mod tests;
