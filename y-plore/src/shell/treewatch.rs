//! A watcher of a folder **and all under it** that is told which paths changed
//! (`ReadDirectoryChangesW`), so that the changes that do not matter can be
//! passed over. [`super::watch`] only says that something changed in one
//! folder.
//!
//! As there, a thread does everything: [`TreeWatcher::start`] and the drop
//! return at once. While it watches, it holds the folder open.

use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ACTION_MODIFIED, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
    FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::PCWSTR;

use crate::controls::text::wide;

/// Words of the buffer the changes arrive in: 64 KB.
const WORDS: usize = 16 * 1024;
/// After a signal, what changes gathers this long before the next one.
const PAUSE_MS: u32 = 100;

/// An event, closed when its last owner lets go.
struct Event(HANDLE);

// SAFETY: an event handle can be signalled and waited on from any thread.
unsafe impl Send for Event {}
// SAFETY: as above.
unsafe impl Sync for Event {}

impl Event {
    fn new() -> Option<Self> {
        // SAFETY: a plain manual-reset event.
        unsafe { CreateEventW(None, true, false, None) }
            .ok()
            .map(Self)
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and nobody uses it any more.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Watches until dropped.
pub struct TreeWatcher {
    stop: Arc<Event>,
}

impl TreeWatcher {
    /// Watches `dir`. `matters` is asked about each changed path (relative,
    /// with `\`; true: only modified, not created, removed or renamed), and
    /// `signal` is called, on the watcher's thread, after changes that
    /// matter. It is also called when changes were too many to be named, and
    /// when the watch ends by itself.
    pub fn start(
        dir: &str,
        matters: impl Fn(&str, bool) -> bool + Send + 'static,
        signal: impl Fn() + Send + 'static,
    ) -> Option<Self> {
        let stop = Arc::new(Event::new()?);
        let io = Event::new()?;
        let stopped = stop.clone();
        let path = wide(dir);
        std::thread::Builder::new()
            .name("tree-watch".into())
            .spawn(move || watch(&path, &stopped, &io, matters, signal))
            .ok()?;
        Some(Self { stop })
    }
}

impl Drop for TreeWatcher {
    fn drop(&mut self) {
        // SAFETY: the event is open while we hold the `Arc`.
        let _ = unsafe { SetEvent(self.stop.0) };
    }
}

fn watch(
    path: &[u16],
    stop: &Event,
    io: &Event,
    matters: impl Fn(&str, bool) -> bool,
    signal: impl Fn(),
) {
    // SAFETY: a NUL-terminated path; the handle is closed below.
    let Ok(folder) = (unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            None,
        )
    }) else {
        return;
    };
    // Of `u32`, for the alignment the records need.
    let mut buffer = vec![0u32; WORDS];
    loop {
        // SAFETY: the events are open.
        if unsafe { WaitForSingleObject(stop.0, 0) } == WAIT_OBJECT_0 {
            break;
        }
        let mut overlapped = OVERLAPPED {
            hEvent: io.0,
            ..Default::default()
        };
        // SAFETY: `buffer` and `overlapped` live, untouched, until the read
        // has completed or its cancelling has: every path below waits for
        // one of the two before leaving this turn of the loop.
        let asked = unsafe {
            let _ = ResetEvent(io.0);
            ReadDirectoryChangesW(
                folder,
                buffer.as_mut_ptr().cast(),
                (WORDS * size_of::<u32>()) as u32,
                true,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                None,
                Some(&mut overlapped),
                None,
            )
        };
        if asked.is_err() {
            signal();
            break;
        }
        let mut length = 0;
        // SAFETY: open handles, and the read just started on this thread.
        unsafe {
            let woken = WaitForMultipleObjects(&[stop.0, io.0], false, INFINITE);
            if woken.0 != WAIT_OBJECT_0.0 + 1 {
                // Stopped (or the wait failed): the read is ended first.
                let _ = CancelIo(folder);
                let _ = GetOverlappedResult(folder, &overlapped, &mut length, true);
                break;
            }
            if GetOverlappedResult(folder, &overlapped, &mut length, false).is_err() {
                signal();
                break;
            }
        }
        let length = (length as usize).min(WORDS * size_of::<u32>());
        // SAFETY: the read is over; `length` bytes of the buffer's.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length) };
        // Nothing read: more changed than the buffer holds.
        let wanted = length == 0
            || records(bytes)
                .iter()
                .any(|(action, name)| matters(name, *action == FILE_ACTION_MODIFIED.0));
        if wanted {
            signal();
            // SAFETY: the event is open.
            if unsafe { WaitForSingleObject(stop.0, PAUSE_MS) } == WAIT_OBJECT_0 {
                break;
            }
        }
    }
    // SAFETY: our own handle, with no read under way.
    let _ = unsafe { CloseHandle(folder) };
}

/// The actions and names of `FILE_NOTIFY_INFORMATION` records: for each, the
/// offset of the next (0: the last), the action, the name's length in bytes,
/// then the name. What does not fit in `bytes` ends the list.
fn records(bytes: &[u8]) -> Vec<(u32, String)> {
    let word = |at: usize| {
        let four = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(four.try_into().ok()?))
    };
    let mut found = Vec::new();
    let mut at = 0;
    while let (Some(next), Some(action), Some(length)) = (word(at), word(at + 4), word(at + 8)) {
        let Some(name) = bytes.get(at + 12..(at + 12).saturating_add(length as usize)) else {
            break;
        };
        let units: Vec<u16> = name
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        found.push((action, String::from_utf16_lossy(&units)));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    found
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::vcs::refresh::wakes;
    use crate::vcs::testing::Folder;

    fn record(next: u32, action: u32, name: &str) -> Vec<u8> {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut out: Vec<u8> = [next, action, name.len() as u32]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        out.extend(name);
        out.resize(out.len().max(next as usize), 0);
        out
    }

    #[test]
    fn the_records_are_read_and_a_cut_one_ends_them() {
        let mut bytes = record(20, 1, "ab");
        bytes.extend(record(0, 3, r"d\é"));
        let both = [(1, "ab".to_string()), (3, r"d\é".to_string())];
        assert_eq!(records(&bytes), both);
        assert_eq!(records(&bytes[..bytes.len() - 1]), both[..1]);
        assert!(records(&bytes[..11]).is_empty());
        assert!(records(&[]).is_empty());
    }

    #[test]
    fn it_signals_what_matters_deep_down_and_ends_when_dropped() {
        let folder = Folder::new();
        folder.write(".git/objects/keep", "");
        folder.write("a/b/c.txt", "");
        let (sender, signals) = channel();
        let watcher = TreeWatcher::start(
            folder.0.to_str().expect("UTF-8"),
            |path, modified| wakes(path, modified, false),
            move || {
                let _ = sender.send(());
            },
        )
        .expect("it starts");

        // The thread may not be watching yet: written until it is.
        let started = Instant::now();
        loop {
            folder.append("a/b/c.txt", "more\n");
            match signals.recv_timeout(Duration::from_millis(200)) {
                Ok(()) => break,
                Err(RecvTimeoutError::Timeout) => {
                    assert!(started.elapsed() < Duration::from_secs(10), "no signal");
                }
                Err(RecvTimeoutError::Disconnected) => panic!("the watch ended"),
            }
        }
        // Until what those writes did has all been told.
        while signals.recv_timeout(Duration::from_millis(500)).is_ok() {}

        folder.write(".git/objects/new", "x");
        folder.write(".git/index.lock", "x");
        assert_eq!(
            signals.recv_timeout(Duration::from_millis(500)),
            Err(RecvTimeoutError::Timeout)
        );
        folder.write(".git/index", "x");
        assert_eq!(signals.recv_timeout(Duration::from_secs(5)), Ok(()));

        drop(watcher);
        // The thread ends, and drops what it signalled with.
        let ended = Instant::now();
        while signals.recv_timeout(Duration::from_secs(5)) != Err(RecvTimeoutError::Disconnected) {
            assert!(ended.elapsed() < Duration::from_secs(5), "still watching");
        }
    }
}
