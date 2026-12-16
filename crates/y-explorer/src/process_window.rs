//! The window that gets what is for the whole process rather than for one
//! window: what a background thread read (a settings file, a file's icon).
//! The application names it, the most recently active of its windows.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::HWND;

static RECEIVER: AtomicIsize = AtomicIsize::new(0);

pub fn set_receiver(hwnd: HWND) {
    RECEIVER.store(hwnd.0 as isize, Ordering::Release);
}

/// The window of [`set_receiver`], null before the first one.
pub fn receiver() -> HWND {
    HWND(RECEIVER.load(Ordering::Acquire) as _)
}
