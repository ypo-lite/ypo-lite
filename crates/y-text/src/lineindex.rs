//! Counting the lines of a file on a worker thread, keeping one offset in
//! every [`STEP`] lines: 8 bytes for 1,024 lines, so a gigabyte of 40-byte
//! lines costs about 200 KB. The worker reads the file once, in chunks of
//! [`CHUNK`] bytes that it frees as it goes. Since it sees every byte, it also
//! says whether they are all UTF-8: the format was found in the file's start
//! alone.
//!
//! While it runs the view knows how far it got ([`Snapshot::scanned`]) and an
//! estimate of the whole; below that point a line number is exact.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::source::{Source, open_shared};

/// One offset is kept for every `STEP` lines.
pub const STEP: u64 = 1024;
/// What the worker reads at a time.
const CHUNK: usize = 1024 * 1024;

#[derive(Default)]
struct Progress {
    /// `checkpoints[k]` is the start of line `k * STEP` (0-based).
    checkpoints: Vec<u64>,
    scanned: u64,
    /// Line breaks seen in `[0, scanned)`.
    breaks: u64,
    ends_with_break: bool,
    done: bool,
    failed: bool,
    invalid_utf8: bool,
    /// Where the check of the bytes stands, to go on from if the file grows.
    utf8: Utf8Check,
}

/// What the worker has found so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The bytes looked through.
    pub scanned: u64,
    /// The lines seen: all of them once `done`.
    pub lines: u64,
    /// The worker has reached the end of the file.
    pub done: bool,
    /// Some of what was looked through is not UTF-8.
    pub invalid_utf8: bool,
}

/// The line count of a file and a checkpoint every [`STEP`] lines, kept by a
/// worker thread (see the module's doc).
pub struct LineIndex {
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    size: u64,
}

impl LineIndex {
    /// Starts counting the lines of `path`, which has `size` bytes.
    pub fn start(path: &Path, size: u64) -> Self {
        let progress = Arc::new(Mutex::new(Progress {
            checkpoints: vec![0],
            ..Progress::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (shared, stop, path) = (progress.clone(), cancel.clone(), path.to_path_buf());
        let spawned = std::thread::Builder::new()
            .name("y-dit line index".into())
            .spawn(move || scan(&path, &shared, &stop));
        if spawned.is_err()
            && let Ok(mut p) = progress.lock()
        {
            p.failed = true;
            p.done = true;
        }
        Self {
            progress,
            cancel,
            size,
        }
    }

    /// Counts on to `size`, the file at `path` having grown to it. A little
    /// is counted at once; more goes to a worker again.
    pub fn extend(&mut self, path: &Path, size: u64) {
        self.size = size;
        let added = {
            let mut p = self.progress();
            // A worker still running reads to the end by itself.
            if !p.done || p.failed || p.scanned >= size {
                return;
            }
            let added = size - p.scanned;
            p.done = added <= CHUNK as u64;
            added
        };
        if added <= CHUNK as u64 {
            scan(path, &self.progress, &self.cancel);
            return;
        }
        let (shared, stop, path) = (
            self.progress.clone(),
            self.cancel.clone(),
            path.to_path_buf(),
        );
        let spawned = std::thread::Builder::new()
            .name("y-dit line index".into())
            .spawn(move || scan(&path, &shared, &stop));
        if spawned.is_err() {
            finish(&self.progress, true);
        }
    }

    /// The worker's progress. If the worker panicked while it held the lock,
    /// what it had counted is still plain, usable numbers: the view keeps
    /// showing them, it does not panic with it.
    fn progress(&self) -> std::sync::MutexGuard<'_, Progress> {
        self.progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// What the worker has found so far.
    pub fn snapshot(&self) -> Snapshot {
        let p = self.progress();
        let tail = u64::from(p.scanned > 0 && !p.ends_with_break);
        Snapshot {
            scanned: p.scanned,
            lines: if p.done {
                (p.breaks + tail).max(1)
            } else {
                p.breaks + 1
            },
            done: p.done,
            invalid_utf8: p.invalid_utf8,
        }
    }

    /// The lines of the whole file, estimated from what was seen if the
    /// worker is not done.
    pub fn estimate(&self) -> u64 {
        let seen = self.snapshot();
        if seen.done || seen.scanned == 0 {
            return seen.lines;
        }
        (seen.lines as f64 * self.size as f64 / seen.scanned as f64).round() as u64
    }

    /// The 1-based number of the line starting at `start`, if the worker
    /// has passed it (it is `None` before). Reads at most the lines between
    /// two checkpoints.
    pub fn line_number(&self, source: &mut Source, start: u64) -> Option<u64> {
        let (base, k) = {
            let p = self.progress();
            if start > p.scanned {
                return None;
            }
            let k = p
                .checkpoints
                .partition_point(|&c| c <= start)
                .saturating_sub(1);
            (p.checkpoints[k], k as u64)
        };
        let mut breaks = 0u64;
        let mut at = base;
        while at < start {
            let chunk = source.read(at, ((start - at) as usize).min(64 * 1024));
            if chunk.is_empty() {
                break;
            }
            breaks += chunk.iter().filter(|&&b| b == b'\n').count() as u64;
            at += chunk.len() as u64;
        }
        Some(k * STEP + breaks + 1)
    }
}

impl Drop for LineIndex {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn scan(path: &Path, shared: &Mutex<Progress>, cancel: &AtomicBool) {
    let Ok(mut file) = open_shared(path) else {
        finish(shared, true);
        return;
    };
    // From where the count stopped: the start, unless the file grew since.
    let (mut offset, mut breaks, mut utf8) = match shared.lock() {
        Ok(p) => (p.scanned, p.breaks, p.utf8),
        Err(_) => return,
    };
    if file.seek(SeekFrom::Start(offset)).is_err() {
        finish(shared, true);
        return;
    }
    let mut buffer = vec![0u8; CHUNK];
    let mut found = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => {
                finish(shared, true);
                return;
            }
        };
        found.clear();
        for (i, &byte) in buffer[..read].iter().enumerate() {
            if byte == b'\n' {
                breaks += 1;
                if breaks.is_multiple_of(STEP) {
                    found.push(offset + i as u64 + 1);
                }
            }
        }
        offset += read as u64;
        utf8.push(&buffer[..read]);
        if let Ok(mut p) = shared.lock() {
            p.checkpoints.extend_from_slice(&found);
            p.scanned = offset;
            p.breaks = breaks;
            p.ends_with_break = buffer[read - 1] == b'\n';
            p.invalid_utf8 = utf8.invalid;
            p.utf8 = utf8;
        }
    }
    // A character the file ends in the middle of (a writer may still finish
    // it: the check goes on from there).
    if utf8.held > 0
        && let Ok(mut p) = shared.lock()
    {
        p.invalid_utf8 = true;
    }
    finish(shared, false);
}

/// Checks that a text given in pieces is UTF-8.
#[derive(Clone, Copy, Default)]
struct Utf8Check {
    /// The start of a character a piece ended in the middle of.
    cut: [u8; 4],
    held: usize,
    invalid: bool,
}

impl Utf8Check {
    fn push(&mut self, mut bytes: &[u8]) {
        if self.invalid {
            return;
        }
        while self.held > 0 {
            let Some((&first, rest)) = bytes.split_first() else {
                return;
            };
            self.cut[self.held] = first;
            self.held += 1;
            bytes = rest;
            match std::str::from_utf8(&self.cut[..self.held]) {
                Ok(_) => self.held = 0,
                Err(e) if e.error_len().is_none() => {}
                Err(_) => {
                    self.invalid = true;
                    return;
                }
            }
        }
        if let Err(e) = std::str::from_utf8(bytes) {
            if e.error_len().is_some() {
                self.invalid = true;
            } else {
                let tail = &bytes[e.valid_up_to()..];
                self.cut[..tail.len()].copy_from_slice(tail);
                self.held = tail.len();
            }
        }
    }
}

fn finish(shared: &Mutex<Progress>, failed: bool) {
    if let Ok(mut p) = shared.lock() {
        p.done = true;
        p.failed = failed;
    }
}

#[cfg(test)]
mod tests;
