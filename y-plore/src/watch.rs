//! A minimal folder watcher (spike S4): `FindFirstChangeNotificationW` on one
//! folder, one thread, posting a message to the window on every change.
//!
//! It only says "something changed"; the window debounces and re-lists. Just
//! enough to see the effect of operations done elsewhere (Explorer, a drop).

use std::thread::JoinHandle;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
    FindNextChangeNotification,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::PCWSTR;

use crate::ui::wide;

pub struct Watcher {
    window: isize,
    message: u32,
    running: Option<(isize, JoinHandle<()>)>,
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
        let path = wide(dir);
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
        // SAFETY: a plain manual-reset event.
        let Ok(stop) = (unsafe { CreateEventW(None, true, false, None) }) else {
            // SAFETY: the handle was just opened.
            let _ = unsafe { FindCloseChangeNotification(change) };
            return;
        };
        let (window, message) = (self.window, self.message);
        let (change_id, stop_id) = (change.0 as isize, stop.0 as isize);
        let thread = std::thread::spawn(move || {
            let change = HANDLE(change_id as _);
            let stop = HANDLE(stop_id as _);
            // SAFETY: both handles stay open until this thread is joined.
            unsafe {
                while WaitForMultipleObjects(&[change, stop], false, INFINITE) == WAIT_OBJECT_0 {
                    let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
                    if FindNextChangeNotification(change).is_err() {
                        break;
                    }
                }
                let _ = FindCloseChangeNotification(change);
            }
        });
        self.running = Some((stop_id, thread));
    }

    fn stop(&mut self) {
        if let Some((stop, thread)) = self.running.take() {
            let stop = HANDLE(stop as _);
            // SAFETY: the event is ours; the thread is done with it once joined.
            unsafe {
                let _ = SetEvent(stop);
                let _ = thread.join();
                let _ = CloseHandle(stop);
            }
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}
