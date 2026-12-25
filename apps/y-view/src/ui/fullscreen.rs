//! The window covering its monitor, without its frame, and back.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongW, GetWindowPlacement, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowLongW, SetWindowPlacement, SetWindowPos, WINDOWPLACEMENT,
    WS_OVERLAPPEDWINDOW,
};
use y_core::window;

/// Where the window was.
#[derive(Clone, Copy)]
pub(super) struct Before {
    style: i32,
    place: WINDOWPLACEMENT,
}

/// Covers the monitor. The window is changed after the present message, since
/// that sends messages of its own. None if Windows cannot say where it is.
pub(super) fn enter(hwnd: HWND) -> Option<Before> {
    let mut place = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: our own window and out values of the sizes they state.
    let style = unsafe {
        GetWindowPlacement(hwnd, &mut place).ok()?;
        let near = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(near, &mut monitor).ok().ok()?;
        GetWindowLongW(hwnd, GWL_STYLE)
    };
    let area = monitor.rcMonitor;
    window::defer(move || {
        // SAFETY: our own window.
        unsafe {
            let bare = style & !(WS_OVERLAPPEDWINDOW.0 as i32);
            SetWindowLongW(hwnd, GWL_STYLE, bare);
            let _ = SetWindowPos(
                hwnd,
                None,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        }
    });
    Some(Before { style, place })
}

pub(super) fn leave(hwnd: HWND, before: Before) {
    window::defer(move || {
        // SAFETY: our own window, the placement read from it.
        unsafe {
            SetWindowLongW(hwnd, GWL_STYLE, before.style);
            let _ = SetWindowPlacement(hwnd, &before.place);
            let flags =
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
        }
    });
}
