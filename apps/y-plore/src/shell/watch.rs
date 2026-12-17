//! A minimal folder watcher: `ReadDirectoryChangesW` on one folder, one
//! thread, posting a message to the window on every change.
//!
//! It says *what* changed too (the names, and whether it was only a write),
//! kept for [`Watcher::take`]: the window debounces, and reads the folder
//! again only if a change concerns a row it shows. Opening the folder can
//! block on a stuck share, so the thread does it, never the caller:
//! [`Watcher::watch`] and [`Watcher::stop`] return at once, and a thread stuck
//! on a dead share ends by itself when it gets free (it sees it was stopped).

use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    ReadDirectoryChangesW,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::PCWSTR;

use crate::controls::text::wide;

/// More names than this in one batch: all of the folder may have changed.
const MAX_NAMES: usize = 256;
/// `FILE_ACTION_MODIFIED`: the others are an add, a remove or a rename.
const ACTION_MODIFIED: u32 = 3;

/// One change in the folder.
pub struct Change {
    pub name: String,
    /// Only written to: the entry is the same one.
    pub modified: bool,
}

/// What changed since the last [`Watcher::take`].
#[derive(Default)]
pub struct Changes {
    /// More than the names tell (an overflow, or too many): read it all.
    pub everything: bool,
    pub items: Vec<Change>,
}

impl Changes {
    /// Whether the rows may be different: a change that is not a write, or a
    /// write to an entry `shown` says is shown.
    pub fn matter(&self, shown: impl Fn(&str) -> bool) -> bool {
        self.everything
            || self
                .items
                .iter()
                .any(|change| !change.modified || shown(&change.name))
    }

    fn add(&mut self, change: Change) {
        if self.items.len() >= MAX_NAMES {
            self.everything = true;
            self.items.clear();
        }
        if !self.everything {
            self.items.push(change);
        }
    }
}

/// The event that tells a watching thread to stop; closed when the last
/// owner (the watcher, the thread) lets go.
struct Stop(HANDLE);

// SAFETY: an event handle can be signalled and waited on from any thread.
unsafe impl Send for Stop {}
// SAFETY: as above.
unsafe impl Sync for Stop {}

impl Drop for Stop {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and nobody uses it any more.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct Watcher {
    window: isize,
    message: u32,
    running: Option<Arc<Stop>>,
    changes: Arc<Mutex<Changes>>,
}

impl Watcher {
    pub fn new(window: HWND, message: u32) -> Self {
        Self {
            window: window.0 as isize,
            message,
            running: None,
            changes: Arc::default(),
        }
    }

    /// What changed since the last call (everything, if nothing is watched).
    pub fn take(&mut self) -> Changes {
        let everything = || Changes {
            everything: true,
            items: Vec::new(),
        };
        if self.running.is_none() {
            return everything();
        }
        self.changes
            .lock()
            .map_or_else(|_| everything(), |mut c| std::mem::take(&mut *c))
    }

    /// Watches `dir` (not its subfolders) instead of what was watched.
    pub fn watch(&mut self, dir: &str) {
        self.stop();
        // SAFETY: a plain manual-reset event.
        let Ok(event) = (unsafe { CreateEventW(None, true, false, None) }) else {
            return;
        };
        let stop = Arc::new(Stop(event));
        self.running = Some(stop.clone());
        self.changes = Arc::default();
        let changes = self.changes.clone();
        let (window, message) = (self.window, self.message);
        let path = wide(dir);
        std::thread::spawn(move || {
            let post = || {
                y_core::window::post(HWND(window as _), message, WPARAM(0), LPARAM(0));
            };
            watch_loop(&path, &stop, &changes, &post);
        });
    }

    /// Stops watching. Does not wait for the thread.
    pub fn stop(&mut self) {
        if let Some(stop) = self.running.take() {
            // SAFETY: the event is open while we hold the `Arc`.
            let _ = unsafe { SetEvent(stop.0) };
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The folder opened for reading its changes, and what a read needs. Closes
/// both handles when dropped.
struct Folder {
    dir: HANDLE,
    /// Signalled when a read is done.
    io: HANDLE,
    /// `u32`s: the records are aligned to four bytes.
    buffer: Vec<u32>,
}

impl Folder {
    fn open(path: &[u16]) -> Option<Self> {
        // SAFETY: a NUL-terminated path.
        let dir = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                None,
            )
        }
        .ok()?;
        // SAFETY: a plain manual-reset event.
        let Ok(io) = (unsafe { CreateEventW(None, true, false, None) }) else {
            // SAFETY: the handle is ours.
            let _ = unsafe { CloseHandle(dir) };
            return None;
        };
        Some(Self {
            dir,
            io,
            buffer: vec![0; 4096],
        })
    }

    /// Reads one batch of changes, waiting for it; `None` when stopped, or
    /// when the folder cannot be read any more. The bytes of the batch.
    fn next_batch(&mut self, stop: &Stop) -> Option<usize> {
        // SAFETY: our own event.
        let _ = unsafe { ResetEvent(self.io) };
        // Lives until the read is over: this function does not return before.
        let mut overlapped = OVERLAPPED {
            hEvent: self.io,
            ..Default::default()
        };
        // SAFETY: the buffer and `overlapped` outlive the read: it is finished,
        // or cancelled and waited for, before this function returns.
        let asked = unsafe {
            ReadDirectoryChangesW(
                self.dir,
                self.buffer.as_mut_ptr().cast(),
                (self.buffer.len() * 4) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                None,
                Some(&raw mut overlapped),
                None,
            )
        };
        asked.ok()?;
        let mut got = 0u32;
        // SAFETY: both handles are open.
        let done = unsafe { WaitForMultipleObjects(&[self.io, stop.0], false, INFINITE) };
        if done != WAIT_OBJECT_0 {
            // Stopped: the read is cancelled, and waited for, as the buffer
            // is about to go.
            // SAFETY: the read above is the one on `overlapped`.
            unsafe {
                let _ = CancelIoEx(self.dir, Some(&raw const overlapped));
                let _ = GetOverlappedResult(self.dir, &raw const overlapped, &mut got, true);
            }
            return None;
        }
        // SAFETY: the read is done, `overlapped` is its.
        unsafe { GetOverlappedResult(self.dir, &raw const overlapped, &mut got, false) }.ok()?;
        Some(got as usize)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // SAFETY: both handles are ours, and no read is under way.
        unsafe {
            let _ = CloseHandle(self.io);
            let _ = CloseHandle(self.dir);
        }
    }
}

/// The thread: reads the folder's changes until `stop` is signalled.
fn watch_loop(path: &[u16], stop: &Stop, changes: &Mutex<Changes>, post: &dyn Fn()) {
    let Some(mut folder) = Folder::open(path) else {
        return;
    };
    // Stopped while the folder was being opened (a slow share): nobody wants
    // it any more, and the loop does not begin.
    // SAFETY: our own event.
    while unsafe { WaitForSingleObject(stop.0, 0) } != WAIT_OBJECT_0 {
        let Some(got) = folder.next_batch(stop) else {
            break;
        };
        if let Ok(mut all) = changes.lock() {
            if got == 0 {
                // The buffer overflowed: the names are lost.
                all.everything = true;
            } else {
                parse(&folder.buffer, got, &mut all);
            }
        }
        post();
    }
}

/// The `FILE_NOTIFY_INFORMATION` records in the first `len` bytes of `buffer`.
fn parse(buffer: &[u32], len: usize, into: &mut Changes) {
    let words = len.div_ceil(4).min(buffer.len());
    let mut at = 0usize; // in words
    // A record: next offset (bytes), action, name length (bytes), the name.
    while at + 3 <= words {
        let (next, action, bytes) = (
            buffer[at] as usize,
            buffer[at + 1],
            buffer[at + 2] as usize,
        );
        let name_words = bytes.div_ceil(4);
        if at + 3 + name_words > buffer.len() {
            into.everything = true;
            return;
        }
        let units: Vec<u16> = buffer[at + 3..at + 3 + name_words]
            .iter()
            .flat_map(|word| [*word as u16, (*word >> 16) as u16])
            .take(bytes / 2)
            .collect();
        into.add(Change {
            name: String::from_utf16_lossy(&units),
            modified: action == ACTION_MODIFIED,
        });
        if next == 0 {
            return;
        }
        at += next / 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record as Windows lays it out.
    fn record(next: u32, action: u32, name: &str) -> Vec<u32> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut words = vec![next, action, (units.len() * 2) as u32];
        for pair in units.chunks(2) {
            words.push(u32::from(pair[0]) | u32::from(*pair.get(1).unwrap_or(&0)) << 16);
        }
        words
    }

    #[test]
    fn the_names_and_the_kind_of_each_change_are_read() {
        let first = record(0, ACTION_MODIFIED, "a.txt");
        let next = (first.len() * 4) as u32;
        let mut buffer = record(next, ACTION_MODIFIED, "a.txt");
        buffer.extend(record(0, 1, "bc"));
        let mut changes = Changes::default();
        parse(&buffer, buffer.len() * 4, &mut changes);
        assert_eq!(changes.items.len(), 2);
        assert_eq!(changes.items[0].name, "a.txt");
        assert!(changes.items[0].modified);
        assert_eq!(changes.items[1].name, "bc");
        assert!(!changes.items[1].modified);
    }

    #[test]
    fn a_write_to_a_row_not_shown_does_not_matter() {
        let mut changes = Changes::default();
        changes.add(Change {
            name: ".hidden".into(),
            modified: true,
        });
        assert!(!changes.matter(|_| false));
        assert!(changes.matter(|_| true));
        changes.add(Change {
            name: "new.txt".into(),
            modified: false,
        });
        assert!(changes.matter(|_| false));
    }
}
