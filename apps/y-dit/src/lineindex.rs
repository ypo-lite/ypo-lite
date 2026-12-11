//! Counting the lines of a file on a worker thread, keeping one offset in
//! every [`STEP`] lines: 8 bytes for 1,024 lines, so a gigabyte of 40-byte
//! lines costs about 200 KB. The worker reads the file once, in chunks of
//! [`CHUNK`] bytes that it frees as it goes.
//!
//! While it runs the view knows how far it got ([`Snapshot::scanned`]) and an
//! estimate of the whole; below that point a line number is exact.

use std::io::Read;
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
}

/// What the worker has found so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The bytes looked through.
    pub scanned: u64,
    /// The lines seen: all of them once `done`.
    pub lines: u64,
    pub done: bool,
}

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

    pub fn snapshot(&self) -> Snapshot {
        let p = self.progress.lock().expect("index lock");
        let tail = u64::from(p.scanned > 0 && !p.ends_with_break);
        Snapshot {
            scanned: p.scanned,
            lines: if p.done {
                (p.breaks + tail).max(1)
            } else {
                p.breaks + 1
            },
            done: p.done,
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
            let p = self.progress.lock().expect("index lock");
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
    let mut buffer = vec![0u8; CHUNK];
    let mut breaks = 0u64;
    let mut offset = 0u64;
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
        if let Ok(mut p) = shared.lock() {
            p.checkpoints.extend_from_slice(&found);
            p.scanned = offset;
            p.breaks = breaks;
            p.ends_with_break = buffer[read - 1] == b'\n';
        }
    }
    finish(shared, false);
}

fn finish(shared: &Mutex<Progress>, failed: bool) {
    if let Ok(mut p) = shared.lock() {
        p.done = true;
        p.failed = failed;
    }
}

#[cfg(test)]
mod tests;
