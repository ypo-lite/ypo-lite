//! A thread that lists a folder, and again when something in it changes, so
//! that the window never waits for the disk.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::PCWSTR;

use crate::folder::{self, Entry, Show};

/// After a change, what follows gathers this long before the folder is read.
const PAUSE_MS: u32 = 300;

/// An event, closed when its last owner lets go.
struct Event(HANDLE);

// SAFETY: an event handle can be signalled and waited on from any thread.
unsafe impl Send for Event {}
// SAFETY: as above.
unsafe impl Sync for Event {}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and nobody uses it any more.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Lists until dropped.
pub struct Lister {
    dir: PathBuf,
    stop: Arc<Event>,
}

impl Lister {
    /// Starts on `dir`; `report` is called on the thread with each listing.
    /// None if Windows refuses the event or the thread.
    pub fn start(
        dir: &Path,
        show: Show,
        report: impl Fn(PathBuf, Vec<Entry>) + Send + 'static,
    ) -> Option<Lister> {
        // SAFETY: a plain manual-reset event.
        let event = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        let stop = Arc::new(Event(event));
        let stopped = stop.clone();
        let listed = dir.to_path_buf();
        std::thread::Builder::new()
            .name("lister".into())
            .spawn(move || run(&listed, show, &stopped, &report))
            .ok()?;
        Some(Lister {
            dir: dir.into(),
            stop,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Lister {
    fn drop(&mut self) {
        // SAFETY: the event is open while we hold the `Arc`.
        let _ = unsafe { SetEvent(self.stop.0) };
    }
}

fn run(dir: &Path, show: Show, stop: &Event, report: &impl Fn(PathBuf, Vec<Entry>)) {
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    // Asked before the first listing, so that no change falls between them.
    // A folder that cannot be watched (some network ones) is listed once.
    // SAFETY: a NUL-terminated path; the handle is closed below.
    let watch = unsafe {
        FindFirstChangeNotificationW(
            PCWSTR(wide.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_ATTRIBUTES
                | FILE_NOTIFY_CHANGE_SIZE
                | FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    };
    loop {
        report(dir.into(), folder::read(dir, show).unwrap_or_default());
        let Ok(watch) = watch.as_ref() else {
            return;
        };
        // SAFETY: both handles are open.
        let woken = unsafe { WaitForMultipleObjects(&[stop.0, *watch], false, INFINITE) };
        if woken.0 != WAIT_OBJECT_0.0 + 1 {
            break;
        }
        // SAFETY: the event is open.
        if unsafe { WaitForSingleObject(stop.0, PAUSE_MS) } != WAIT_TIMEOUT {
            break;
        }
        // SAFETY: the watch is open.
        if unsafe { FindNextChangeNotification(*watch) }.is_err() {
            break;
        }
    }
    if let Ok(watch) = watch {
        // SAFETY: opened above, closed once.
        let _ = unsafe { FindCloseChangeNotification(watch) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn a_new_picture_brings_a_new_listing() {
        let dir = std::env::temp_dir().join(format!("y-view-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        std::fs::write(dir.join("a.jpg"), "a").expect("write");
        let (sender, listings) = channel();
        let lister = Lister::start(&dir, Show::default(), move |_, entries| {
            let _ = sender.send(entries.len());
        })
        .expect("it starts");
        let wait = Duration::from_secs(10);
        assert_eq!(listings.recv_timeout(wait), Ok(1));
        std::fs::write(dir.join("b.png"), "b").expect("write");
        std::fs::write(dir.join("c.txt"), "c").expect("write");
        assert_eq!(listings.recv_timeout(wait), Ok(2));
        drop(lister);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
