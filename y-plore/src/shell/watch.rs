//! A minimal folder watcher: `FindFirstChangeNotificationW` on one folder,
//! one thread, posting a message to the window on every change.
//!
//! It only says "something changed"; the window debounces and reads the
//! folder again. Opening the notification can block on a stuck share, so the
//! thread does it, never the caller: [`Watcher::watch`] and
//! [`Watcher::stop`] return at once, and a thread stuck on a dead share ends
//! by itself when it gets free (it sees it was stopped).

use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
    FindNextChangeNotification,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::PCWSTR;

use crate::controls::text::wide;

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
}

impl Watcher {
    pub fn new(window: HWND, message: u32) -> Self {
        Self {
            window: window.0 as isize,
            message,
            running: None,
        }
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
        let (window, message) = (self.window, self.message);
        let path = wide(dir);
        std::thread::spawn(move || {
            // SAFETY: a NUL-terminated path.
            let Ok(change) = (unsafe {
                FindFirstChangeNotificationW(
                    PCWSTR(path.as_ptr()),
                    false,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_SIZE
                        | FILE_NOTIFY_CHANGE_LAST_WRITE,
                )
            }) else {
                return;
            };
            // SAFETY: both handles stay open for the whole loop; `stop` is
            // kept alive by this thread's `Arc`.
            unsafe {
                // Stopped while the notification was being opened (a slow
                // share): nobody wants it any more.
                if WaitForSingleObject(stop.0, 0) == WAIT_OBJECT_0 {
                    let _ = FindCloseChangeNotification(change);
                    return;
                }
                while WaitForMultipleObjects(&[change, stop.0], false, INFINITE) == WAIT_OBJECT_0 {
                    let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
                    if FindNextChangeNotification(change).is_err() {
                        break;
                    }
                }
                let _ = FindCloseChangeNotification(change);
            }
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
