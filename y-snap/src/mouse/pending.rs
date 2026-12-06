//! The drag and resize gestures' hand-off from the hook to the message loop.
//!
//! The hook only records what a gesture wants and posts a message; the
//! `SetWindowPos` (or the monitor move) runs here, on the next pass through
//! the message loop, because it cannot safely run inside the hook.

use std::cell::Cell;

use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos},
};
use y_core::monitor::Monitor;

use crate::messages::{WM_APPLY_GESTURE, WM_GESTURE_MONITOR};

thread_local! {
    /// Set by [`queue_apply`], consumed by [`apply_pending_gesture`]. Always
    /// holds the *latest* rect a gesture has asked for — a burst of
    /// `WM_MOUSEMOVE`s between two passes through the message loop overwrite
    /// each other here rather than queuing up [`WM_APPLY_GESTURE`] messages
    /// one per move.
    static PENDING_APPLY: Cell<Option<(HWND, RECT)>> = const { Cell::new(None) };
}

/// Records `(window, rect)` as the next thing to apply and, unless one is
/// already queued, posts [`WM_APPLY_GESTURE`] to `owner` to go get it.
pub(super) fn queue_apply(owner: HWND, window: HWND, rect: RECT) {
    let already_queued = PENDING_APPLY.with(|cell| cell.replace(Some((window, rect))).is_some());
    if !already_queued {
        let _ = unsafe { PostMessageW(Some(owner), WM_APPLY_GESTURE, WPARAM(0), LPARAM(0)) };
    }
}

/// Handles `WM_APPLY_GESTURE` — applies whatever [`queue_apply`] last
/// recorded, if it hasn't already been superseded by a newer one.
pub fn apply_pending_gesture() {
    let Some((window, rect)) = PENDING_APPLY.with(|cell| cell.take()) else {
        return;
    };
    let _ = unsafe {
        SetWindowPos(
            window,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

thread_local! {
    /// Set by [`queue_monitor`], consumed by [`apply_pending_monitor`]. The
    /// latest crossing wins, as with [`PENDING_APPLY`]. It carries the point
    /// and not a monitor handle: a monitor unplugged meanwhile cannot be
    /// dereferenced, and the point is resolved when it is used.
    static PENDING_MONITOR: Cell<Option<(HWND, POINT)>> = const { Cell::new(None) };
}

pub(super) fn queue_monitor(owner: HWND, window: HWND, pt: POINT) {
    let already_queued = PENDING_MONITOR.with(|cell| cell.replace(Some((window, pt))).is_some());
    if !already_queued {
        let _ = unsafe { PostMessageW(Some(owner), WM_GESTURE_MONITOR, WPARAM(0), LPARAM(0)) };
    }
}

/// Handles `WM_GESTURE_MONITOR`: takes the window to the monitor the pointer
/// is on now. Does nothing when the window is gone or already there, which
/// absorbs a quick wobble across a boundary.
pub fn apply_pending_monitor() {
    let Some((window, pt)) = PENDING_MONITOR.with(|cell| cell.take()) else {
        return;
    };
    if !crate::window::exists(window) {
        return;
    }
    let target = Monitor::from_point(pt);
    if Monitor::from_window(window).handle == target.handle {
        return;
    }
    crate::window::move_to_monitor(window, &target);
}
