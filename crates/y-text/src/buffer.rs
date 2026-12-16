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

mod carry;
mod changes;
#[cfg_attr(not(feature = "marks"), path = "buffer/marks_none.rs")]
mod marks;

pub use changes::Changes;
mod each;
mod unsaved;
pub use unsaved::Unsaved;

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::encoding::{SaveFormat, Scratch};
use crate::lineindex::LineIndex;
use crate::search::Match;
use crate::source::{Growth, MAX_SCAN, Source};

/// Where the bytes of a [`Piece`] are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The original file.
    File,
    /// The append buffer.
    Added,
}

/// A run of bytes of the text: `len` bytes from `start` in the file or in
/// the append buffer, as `origin` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Which of the two the bytes are in.
    pub origin: Origin,
    /// The offset in the file (past a byte-order mark) or in the buffer.
    pub start: u64,
    /// How many bytes.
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
    /// Part of the step of undo of the edit before it (see
    /// [`Buffer::begin_group`]).
    joined: bool,
    /// Where the marks were before it (`marks`), filled in when it is done.
    marks: marks::Places,
}

/// The text of a document: a piece table over the file, with its undo
/// history (see the module's doc).
pub struct Buffer {
    /// The original file; none for a document that has none yet.
    source: Option<Source>,
    /// The bytes of the file left out before the text (a byte-order mark).
    skip: u64,
    /// The scratch copy `source` reads, if the file was converted: deleted
    /// after `source` is closed (fields drop in order).
    _scratch: Option<Scratch>,
    added: Vec<u8>,
    pieces: Vec<Piece>,
    len: u64,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// How many steps of undo there were when the text was the file; none if
    /// no undo or redo leads back to it.
    saved: Option<usize>,
    /// Lines added by edits less lines taken away (the file's own count is
    /// the worker's).
    line_delta: i64,
    /// Where the last typing ended, so the next character extends it (and
    /// the undo is one step for a run of typing).
    typing_end: Option<u64>,
    /// Counts every change of the text (an edit, an undo, a redo), for a
    /// reader to tell that what it read is out of date.
    revision: u64,
    /// Inside a group of edits: whether the group has its first edit.
    group: Option<bool>,
    /// The line breaks of runs of the file already counted, by start and
    /// length. The file does not change under them, so they stay true.
    counted: HashMap<(u64, u64), u64>,
    marks: marks::Marks,
    /// Changes of another run were put in it: it is not its file, whatever
    /// there is to undo.
    restored: bool,
    /// Which buffer it is, of all those made.
    id: u64,
}

/// The next [`Buffer::id`].
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// How many pieces of the file [`Buffer::line_of`] counts in one call before
/// it gives up (what was counted is kept, and costs nothing the next time).
const MAX_PIECES_COUNTED: usize = 64;

impl Buffer {
    /// A document with no file and no text.
    pub fn empty() -> Self {
        Self {
            source: None,
            skip: 0,
            _scratch: None,
            added: Vec::new(),
            pieces: Vec::new(),
            len: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            saved: Some(0),
            line_delta: 0,
            typing_end: None,
            revision: 0,
            group: None,
            counted: HashMap::new(),
            marks: Default::default(),
            restored: false,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// The text as it is now, in a buffer of its own that reads `content`
    /// (the file this one reads): for a worker to search while this one stays
    /// with the window. It has no history.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn snapshot(&self, content: Option<&Path>) -> io::Result<Self> {
        let source = match content {
            Some(path) if self.pieces.iter().any(|p| p.origin == Origin::File) => {
                Some(Source::open(path)?)
            }
            _ => None,
        };
        Ok(Self {
            source,
            added: self.added.clone(),
            pieces: self.pieces.clone(),
            len: self.len,
            revision: self.revision,
            ..Self::empty()
        })
    }

    /// Puts `with` where each of `matches` is, as one step of undo. They are
    /// in order, apart from each other, and hold no line break (what a search
    /// for one line finds). The pieces are gone through once, whatever the
    /// number of matches, and `with` is kept once.
    pub fn replace_all(&mut self, matches: &[Match], with: &[u8]) {
        let (Some(first), false) = (matches.first(), self.pieces.is_empty()) else {
            return;
        };
        let added = Piece {
            origin: Origin::Added,
            start: self.added.len() as u64,
            len: with.len() as u64,
        };
        self.added.extend_from_slice(with);
        let old = self.pieces.clone();
        let mut new = Vec::with_capacity(old.len() + 2 * matches.len());
        // The piece being read, and the text's offset where it starts.
        let (mut i, mut base) = (0, 0);
        let mut copy = |new: &mut Vec<Piece>, from: u64, to: u64| {
            while i < old.len() && base + old[i].len <= from {
                base += old[i].len;
                i += 1;
            }
            let (mut k, mut at) = (i, base);
            let mut pieces = 0;
            while k < old.len() && at < to {
                let piece = old[k];
                let (lo, hi) = (from.max(at), to.min(at + piece.len));
                if lo < hi {
                    new.push(Piece {
                        start: piece.start + (lo - at),
                        len: hi - lo,
                        ..piece
                    });
                    pieces += 1;
                }
                at += piece.len;
                k += 1;
            }
            pieces
        };
        let (mut at, mut taken) = (0, 0);
        for (n, m) in matches.iter().enumerate() {
            // A gap that is one run of the file has its breaks known.
            if copy(&mut new, at, m.start) == 1
                && n > 0
                && let Some(piece) = new.last()
                && piece.origin == Origin::File
            {
                self.counted
                    .insert((piece.start, piece.len), m.breaks_before);
            }
            if added.len > 0 {
                new.push(added);
            }
            at = m.end;
            taken += m.end - m.start;
        }
        copy(&mut new, at, self.len);
        let count = matches.len() as u64;
        let lines = with.iter().filter(|&&b| b == b'\n').count() as i64;
        self.revision += 1;
        self.forget_redo();
        self.typing_end = None;
        let joined = self.joined();
        self.apply(
            Edit {
                index: 0,
                new_count: new.len(),
                old,
                len_change: (count * added.len) as i64 - taken as i64,
                line_change: lines * count as i64,
                caret_undo: first.start,
                caret_redo: first.start + added.len,
                joined,
                marks: Default::default(),
            },
            new,
        );
    }

    /// The text of the file at `path`, as it is now.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_skipping(path, 0, None)
    }

    /// The text of the file at `path` without its first `skip` bytes (a
    /// byte-order mark); `scratch` is a temporary file that is `path`, kept
    /// until the buffer is dropped.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn open_skipping(path: &Path, skip: u64, scratch: Option<Scratch>) -> io::Result<Self> {
        let source = Source::open(path)?;
        let skip = skip.min(source.size());
        let len = source.size() - skip;
        let pieces = if len == 0 {
            Vec::new()
        } else {
            vec![Piece {
                origin: Origin::File,
                start: skip,
                len,
            }]
        };
        Ok(Self {
            source: Some(source),
            skip,
            _scratch: scratch,
            pieces,
            len,
            ..Self::empty()
        })
    }

    /// Takes what was added at the end of the file at `path`, for a text that
    /// was not edited (an edited one is left as it is). Its history is gone.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn grow(&mut self, path: &Path) -> io::Result<Growth> {
        if self.is_modified() {
            return Ok(Growth::Same);
        }
        let Some(source) = &mut self.source else {
            return Ok(Growth::Same);
        };
        let growth = source.grow(path)?;
        if growth == Growth::Grown {
            self.len = source.size() - self.skip;
            self.pieces = vec![Piece {
                origin: Origin::File,
                start: self.skip,
                len: self.len,
            }];
            self.undo.clear();
            self.redo.clear();
            self.saved = Some(0);
            self.typing_end = None;
            self.revision += 1;
        }
        Ok(growth)
    }

    /// Gives back the pages of the file kept in memory.
    pub fn drop_cache(&mut self) {
        if let Some(source) = &mut self.source {
            source.drop_cache();
        }
    }

    /// The size of the file under the text, as last looked at.
    pub fn file_size(&self) -> u64 {
        self.source.as_ref().map_or(0, Source::size)
    }

    /// The text's length in bytes.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// The text has no byte.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// A number that changes with every change of the text.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Which buffer it is: a file read again is another one, whose revisions
    /// start over.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// There is an edit to take back.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// There is an undone edit to do again.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Whether anything was changed since the file was read (or saved).
    pub fn is_modified(&self) -> bool {
        self.restored || self.saved != Some(self.undo.len())
    }

    /// Lines the edits added, less those they took away.
    pub fn line_delta(&self) -> i64 {
        self.line_delta
    }

    /// The edits made until [`Buffer::end_group`] are one step of undo (an
    /// indent of many lines).
    pub fn begin_group(&mut self) {
        self.group = Some(false);
        self.typing_end = None;
    }

    /// Ends the group [`Buffer::begin_group`] began.
    pub fn end_group(&mut self) {
        self.group = None;
        self.typing_end = None;
    }

    /// Whether the edit being made joins the one before it.
    fn joined(&mut self) -> bool {
        match self.group {
            Some(started) => {
                self.group = Some(true);
                started
            }
            None => false,
        }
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

    /// Where the piece `index` starts in the text.
    fn offset_of(&self, index: usize) -> u64 {
        self.pieces[..index].iter().map(|p| p.len).sum()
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
        self.revision += 1;
        let (n, lines) = (
            text.len() as u64,
            text.iter().filter(|&&b| b == b'\n').count() as i64,
        );
        self.forget_redo();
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
        let joined = self.joined();
        self.apply(
            Edit {
                index: i,
                new_count: new.len(),
                old,
                len_change: n as i64,
                line_change: lines,
                caret_undo: at,
                caret_redo: at + n,
                joined,
                marks: Default::default(),
            },
            new,
        );
        self.typing_end = Some(at + n);
    }

    /// Puts a second copy of the bytes `[from, to)` at `at`, one step of
    /// undo; the caret goes after it. The pieces are repeated, not the text:
    /// a copy of a gigabyte costs a few pieces.
    pub fn repeat(&mut self, from: u64, to: u64, at: u64) {
        let to = to.min(self.len);
        if from >= to {
            return;
        }
        let at = at.min(self.len);
        let lines = self.count_breaks_in(from, to) as i64;
        let mut copy = Vec::new();
        let (mut index, mut inner) = self.locate(from);
        let mut left_to_copy = to - from;
        while left_to_copy > 0 && index < self.pieces.len() {
            let piece = self.pieces[index];
            let len = (piece.len - inner).min(left_to_copy);
            copy.push(Piece {
                start: piece.start + inner,
                len,
                ..piece
            });
            left_to_copy -= len;
            index += 1;
            inner = 0;
        }
        self.revision += 1;
        self.forget_redo();
        self.typing_end = None;
        let (i, inner) = self.locate(at);
        let (old, new) = if i == self.pieces.len() || inner == 0 {
            (Vec::new(), copy)
        } else {
            let whole = self.pieces[i];
            let mut new = vec![Piece {
                len: inner,
                ..whole
            }];
            new.extend(copy);
            new.push(Piece {
                start: whole.start + inner,
                len: whole.len - inner,
                ..whole
            });
            (vec![whole], new)
        };
        let joined = self.joined();
        self.apply(
            Edit {
                index: i,
                new_count: new.len(),
                old,
                len_change: (to - from) as i64,
                line_change: lines,
                caret_undo: at,
                caret_redo: at + (to - from),
                joined,
                marks: Default::default(),
            },
            new,
        );
    }

    /// The last step of undo leaves the caret at `at`, undone or done again:
    /// for an edit that does not move it.
    pub fn keep_caret(&mut self, at: u64) {
        self.group_carets(at, at);
    }

    /// Where the caret goes when the last step of undo is undone, and when it
    /// is done again: for a step of several edits, after them.
    pub fn group_carets(&mut self, undone: u64, redone: u64) {
        for edit in self.undo.iter_mut().rev() {
            (edit.caret_undo, edit.caret_redo) = (undone, redone);
            if !edit.joined {
                break;
            }
        }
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
        self.shift_marks(at, n);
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
        self.revision += 1;
        self.forget_redo();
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
        let joined = self.joined();
        self.apply(
            Edit {
                index: first,
                new_count: new.len(),
                old,
                len_change: -((end - start) as i64),
                line_change: -lines,
                caret_undo: end,
                caret_redo: start,
                joined,
                marks: Default::default(),
            },
            new,
        );
    }

    /// Does `edit`, whose `old` is what it replaces, with `new`; records it.
    fn apply(&mut self, mut edit: Edit, new: Vec<Piece>) {
        let start = self.offset_of(edit.index);
        edit.marks = self.places();
        self.move_marks(start, &edit.old, &new);
        self.record(edit, new);
    }

    /// What was undone cannot be done again: an edit is being made.
    fn forget_redo(&mut self) {
        // The file's text was among it.
        if self.saved.is_some_and(|depth| depth > self.undo.len()) {
            self.saved = None;
        }
        self.redo.clear();
    }

    /// [`Buffer::apply`] with the marks seen to already.
    fn record(&mut self, edit: Edit, new: Vec<Piece>) {
        let old_count = edit.old.len();
        self.pieces.splice(edit.index..edit.index + old_count, new);
        self.len = (self.len as i64 + edit.len_change) as u64;
        self.line_delta += edit.line_change;
        self.undo.push(edit);
    }

    /// Takes back the last edit; where the caret goes, if there was one.
    pub fn undo(&mut self) -> Option<u64> {
        let mut caret = None;
        while let Some(edit) = self.undo.pop() {
            let joined = edit.joined;
            let (at, back) = self.swap(edit);
            self.redo.push(back);
            caret = Some(at);
            if !joined {
                break;
            }
        }
        caret
    }

    /// Does again what was taken back; where the caret goes, if there was
    /// something.
    pub fn redo(&mut self) -> Option<u64> {
        let mut caret = None;
        while let Some(edit) = self.redo.pop() {
            let (at, back) = self.swap(edit);
            self.undo.push(back);
            caret = Some(at);
            // The rest of the group, if the next one is part of it.
            if !self.redo.last().is_some_and(|next| next.joined) {
                break;
            }
        }
        caret
    }

    /// Puts `edit.old` where its `new_count` pieces are, and gives the edit
    /// that puts them back, and the caret of this one.
    fn swap(&mut self, edit: Edit) -> (u64, Edit) {
        self.typing_end = None;
        self.revision += 1;
        let range = edit.index..edit.index + edit.new_count;
        let new_count = edit.old.len();
        let start = self.offset_of(edit.index);
        let restored = edit.old.clone();
        let removed: Vec<Piece> = self.pieces.splice(range, edit.old).collect();
        let marks = self.places();
        self.move_marks(start, &removed, &restored);
        self.len = (self.len as i64 - edit.len_change) as u64;
        self.restore_marks(&edit.marks);
        self.line_delta -= edit.line_change;
        let back = Edit {
            index: edit.index,
            old: removed,
            new_count,
            len_change: -edit.len_change,
            line_change: -edit.line_change,
            caret_undo: edit.caret_redo,
            caret_redo: edit.caret_undo,
            joined: edit.joined,
            marks,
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
                    let run = (piece.start, take);
                    if let Some(&known) = self.counted.get(&run) {
                        breaks += known;
                    } else {
                        of_file += 1;
                        if of_file > MAX_PIECES_COUNTED {
                            return None;
                        }
                        let (index, source) = (index?, self.source.as_mut()?);
                        let before = index.line_number(source, piece.start)?;
                        let after = index.line_number(source, piece.start + take)?;
                        breaks += after - before;
                        // A run that ends inside a piece is where the caret
                        // is: it changes at each move, not worth keeping.
                        if take == piece.len {
                            self.counted.insert(run, after - before);
                        }
                    }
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
            format: SaveFormat::default(),
        }
    }
}

#[cfg(test)]
mod tests;
