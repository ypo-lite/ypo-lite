//! A file read through a small cache of pages, never whole.
//!
//! The file is opened with full sharing (a log being written, or replaced,
//! can still be read) and read with plain `ReadFile` at an offset, not mapped:
//! a mapped file that another program truncates raises an in-page error, and
//! here a truncation is only a read that returns less. Memory is the cache and
//! nothing else: [`PAGES`] pages of [`PAGE`] bytes.
//!
//! The lines are found by looking for `\n`, forwards and backwards, a bounded
//! distance: a line longer than [`MAX_SCAN`] is cut there.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::path::Path;

/// The size of a page of the cache.
pub const PAGE: usize = 64 * 1024;
/// How many pages the cache keeps.
pub const PAGES: usize = 8;
/// How far a search for the end or the start of a line goes.
pub const MAX_SCAN: u64 = 4 * 1024 * 1024;

/// `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`.
const SHARE_ALL: u32 = 7;

/// Opens `path` for reading, leaving it free to every other program.
///
/// # Errors
///
/// The file cannot be opened.
pub fn open_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_ALL)
        .open(path)
}

struct Page {
    number: u64,
    data: Vec<u8>,
    /// When it was last used, for dropping the oldest.
    used: u64,
}

/// How many bytes before the old end must be the same for a longer file to be
/// the same file gone on.
const SAME_TAIL: u64 = 256;

/// What a file that is followed did since it was last looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    Same,
    /// Bytes were added at the end.
    Grown,
    /// It is shorter, or what was read is not there any more: another file.
    Replaced,
}

/// A file read through a cache of pages (see the module's doc).
pub struct Source {
    file: File,
    size: u64,
    pages: Vec<Page>,
    clock: u64,
}

impl Source {
    /// Opens `path` and notes its size.
    ///
    /// # Errors
    ///
    /// The file cannot be opened.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = open_shared(path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            file,
            size,
            pages: Vec::with_capacity(PAGES),
            clock: 0,
        })
    }

    /// Looks at the file now at `path` and, if it is this one with more at
    /// its end, takes its new size.
    ///
    /// # Errors
    ///
    /// The file cannot be opened (being rotated, for a moment).
    pub fn grow(&mut self, path: &Path) -> io::Result<Growth> {
        let file = open_shared(path)?;
        let size = file.metadata()?.len();
        if size < self.size {
            return Ok(Growth::Replaced);
        }
        let from = self.size.saturating_sub(SAME_TAIL);
        let old = self.read(from, (self.size - from) as usize);
        let mut new = vec![0u8; old.len()];
        let mut have = 0;
        while have < new.len() {
            match file.seek_read(&mut new[have..], from + have as u64)? {
                0 => break,
                n => have += n,
            }
        }
        if new != old {
            return Ok(Growth::Replaced);
        }
        if size == self.size {
            return Ok(Growth::Same);
        }
        self.file = file;
        self.size = size;
        // A page that stopped at the old end is read again.
        self.pages.retain(|page| page.data.len() == PAGE);
        Ok(Growth::Grown)
    }

    /// The size the file had when it was opened, or last grown.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The bytes of page `number`: shorter at the end of the file, empty past
    /// it or if the file cannot be read (a truncation: the view shows less).
    fn page(&mut self, number: u64) -> &[u8] {
        self.clock += 1;
        let clock = self.clock;
        if let Some(at) = self.pages.iter().position(|p| p.number == number) {
            self.pages[at].used = clock;
            return &self.pages[at].data;
        }
        let mut data = vec![0u8; PAGE];
        let mut have = 0;
        while have < PAGE {
            match self
                .file
                .seek_read(&mut data[have..], number * PAGE as u64 + have as u64)
            {
                Ok(0) | Err(_) => break,
                Ok(n) => have += n,
            }
        }
        data.truncate(have);
        let page = Page {
            number,
            data,
            used: clock,
        };
        let at = if self.pages.len() < PAGES {
            self.pages.push(page);
            self.pages.len() - 1
        } else {
            let oldest = (0..self.pages.len())
                .min_by_key(|&i| self.pages[i].used)
                .unwrap_or(0);
            self.pages[oldest] = page;
            oldest
        };
        &self.pages[at].data
    }

    /// Gives back the pages kept; they are read again when asked for.
    pub fn drop_cache(&mut self) {
        self.pages = Vec::new();
    }

    /// Up to `len` bytes from `offset`.
    pub fn read(&mut self, offset: u64, len: usize) -> Vec<u8> {
        let end = offset.saturating_add(len as u64).min(self.size);
        let mut out = Vec::with_capacity(end.saturating_sub(offset) as usize);
        let mut at = offset;
        while at < end {
            let (number, inside) = (at / PAGE as u64, (at % PAGE as u64) as usize);
            let page = self.page(number);
            if inside >= page.len() {
                break;
            }
            let take = (page.len() - inside).min((end - at) as usize);
            out.extend_from_slice(&page[inside..inside + take]);
            at += take as u64;
        }
        out
    }

    /// The offset just after the first `\n` at or after `from`; the end of
    /// the file if there is none, or `from + MAX_SCAN` for a longer line.
    pub fn next_line_start(&mut self, from: u64) -> u64 {
        let limit = from.saturating_add(MAX_SCAN).min(self.size);
        let mut at = from;
        while at < limit {
            let (number, inside) = (at / PAGE as u64, (at % PAGE as u64) as usize);
            let page = self.page(number);
            if inside >= page.len() {
                return self.size;
            }
            let room = (limit - at).min((page.len() - inside) as u64) as usize;
            if let Some(found) = page[inside..inside + room].iter().position(|&b| b == b'\n') {
                return at + found as u64 + 1;
            }
            at += room as u64;
        }
        limit
    }

    /// The start of the line that holds the byte at `offset`: just after the
    /// last `\n` before it, or the start of the file; `MAX_SCAN` back at most.
    pub fn line_start(&mut self, offset: u64) -> u64 {
        let offset = offset.min(self.size);
        let limit = offset.saturating_sub(MAX_SCAN);
        let mut end = offset;
        while end > limit {
            let number = (end - 1) / PAGE as u64;
            let start = number * PAGE as u64;
            let from = start.max(limit);
            let page = self.page(number);
            let (lo, hi) = (
                (from - start) as usize,
                ((end - start) as usize).min(page.len()),
            );
            if lo < hi
                && let Some(found) = page[lo..hi].iter().rposition(|&b| b == b'\n')
            {
                return start + (lo + found) as u64 + 1;
            }
            end = from;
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
}

#[cfg(test)]
mod tests;
