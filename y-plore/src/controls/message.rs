//! Messages sent to our own windows and controls.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;

/// Sends `message` to `hwnd`, one of our own windows or controls, and gives
/// its answer. What `lparam` points to, if anything, must live over the call.
pub fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own windows and controls; what is pointed to
    // lives over the call (the caller's part).
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}
