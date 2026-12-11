//! Monitor geometry: where the screens are, how much of them is usable, and
//! at what scale.
//!
//! Anything that puts pixels on screen without a window manager to help —
//! an overlay, a snapping grid, a popup near the cursor — needs this. All
//! coordinates are physical pixels: the manifest declares per-monitor v2 DPI
//! awareness, so Windows does not scale anything on our behalf.

use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, IsWindowVisible,
};
use windows::core::{BOOL, Result};

/// The reference DPI: 100% scaling.
pub const DEFAULT_DPI: u32 = 96;

/// A monitor's geometry, sampled at the time it was queried. Monitors come
/// and go (docking, remote sessions, a projector); re-query rather than cache.
#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    /// The system's handle for this monitor. Only meaningful while the
    /// monitor stays connected: compare it, do not store it.
    pub handle: HMONITOR,
    /// The whole screen, in virtual-desktop coordinates. The primary monitor
    /// starts at (0, 0); others can be negative.
    pub bounds: RECT,
    /// What is left once the taskbar and other appbars have taken their share
    /// — where a window should be placed.
    pub work_area: RECT,
    /// Effective dots per inch, `96` at 100% scaling.
    pub dpi: u32,
}

impl Monitor {
    /// The monitor the mouse pointer is on — where the user is looking, and
    /// so where a popup or an overlay belongs.
    pub fn from_cursor() -> Result<Self> {
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point)? };
        Ok(Self::from_point(point))
    }

    /// The monitor nearest to `point` (never fails: an off-screen point maps
    /// to the closest monitor).
    pub fn from_point(point: POINT) -> Self {
        Self::describe(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) })
    }

    /// The monitor a window is mostly on.
    pub fn from_window(hwnd: windows::Win32::Foundation::HWND) -> Self {
        Self::describe(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
    }

    /// The monitor of the window with the keyboard focus. `None` if that says
    /// nothing about where the user is: no window has it, it is hidden (a tray
    /// app's own window, after its menu), or it is the desktop, which spans
    /// every monitor.
    pub fn from_foreground() -> Option<Self> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() || !unsafe { IsWindowVisible(window) }.as_bool() {
            return None;
        }

        let mut class = [0u16; 16];
        let length = unsafe { GetClassNameW(window, &mut class) };
        let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
        if matches!(class.as_str(), "Progman" | "WorkerW") {
            return None;
        }

        Some(Self::from_window(window))
    }

    pub fn primary() -> Self {
        Self::describe(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) })
    }

    /// Every connected monitor, in spatial order: by left edge, then top (see
    /// [`sort_spatially`]). `EnumDisplayMonitors` order is whatever the driver
    /// happens to report, which a user cannot predict.
    ///
    /// Allocates, so keep it off low-level hook procedures.
    pub fn all() -> Vec<Self> {
        unsafe extern "system" fn collect(
            handle: HMONITOR,
            _: HDC,
            _: *mut RECT,
            data: LPARAM,
        ) -> BOOL {
            // SAFETY: `data` is the `Vec` passed below, alive for the whole
            // enumeration, which runs synchronously on this thread.
            let handles = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
            handles.push(handle);
            BOOL(1)
        }

        let mut handles: Vec<HMONITOR> = Vec::new();
        let _ = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(collect),
                LPARAM(&mut handles as *mut Vec<HMONITOR> as isize),
            )
        };

        let mut monitors: Vec<Self> = handles.into_iter().map(Self::describe).collect();
        sort_spatially(&mut monitors);
        monitors
    }

    /// Scale factor: `1.0` at 96 DPI, `1.5` at 150%.
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / DEFAULT_DPI as f32
    }

    /// Converts a length expressed at 100% scaling to this monitor's pixels.
    pub fn scaled(&self, length: i32) -> i32 {
        (length * self.dpi as i32) / DEFAULT_DPI as i32
    }

    /// Centres a `size` rectangle in the work area.
    pub fn centre(&self, size: (i32, i32)) -> POINT {
        let area = self.work_area;
        POINT {
            x: area.left + ((area.right - area.left) - size.0) / 2,
            y: area.top + ((area.bottom - area.top) - size.1) / 2,
        }
    }

    /// Moves a `size` rectangle at `position` so it fits entirely in the work
    /// area — what a popup near the cursor needs when the cursor is at the
    /// edge of the screen.
    pub fn keep_inside(&self, position: POINT, size: (i32, i32)) -> POINT {
        let area = self.work_area;
        POINT {
            x: position.x.min(area.right - size.0).max(area.left),
            y: position.y.min(area.bottom - size.1).max(area.top),
        }
    }

    /// Where a `size` window goes beside `anchor` (an icon, a button, or a
    /// zero-sized rectangle for a point): centred on it, above when the anchor
    /// is in the lower half of the work area (a bottom taskbar), below
    /// otherwise, `gap` pixels apart, and kept inside the work area. The flag
    /// is `true` when the window sits above its anchor, so it grows upward.
    pub fn beside(&self, anchor: RECT, size: (i32, i32), gap: i32) -> (POINT, bool) {
        let area = self.work_area;
        let x = (anchor.left + anchor.right) / 2 - size.0 / 2;
        let middle = area.top + (area.bottom - area.top) / 2;
        let above = anchor.top >= middle;
        let y = if above {
            anchor.top - size.1 - gap
        } else {
            anchor.bottom + gap
        };
        (self.keep_inside(POINT { x, y }, size), above)
    }

    fn describe(handle: HMONITOR) -> Self {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };

        // A monitor handle is only invalid if the monitor vanished between the
        // two calls; a zeroed rectangle is a harmless answer to that race.
        let _ = unsafe { GetMonitorInfoW(handle, &mut info) };

        let mut dpi = (DEFAULT_DPI, DEFAULT_DPI);
        let _ = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1) };

        Self {
            handle,
            bounds: info.rcMonitor,
            work_area: info.rcWork,
            // Horizontal and vertical DPI differ only on exotic hardware.
            dpi: dpi.0,
        }
    }
}

/// Current mouse position, in virtual-desktop coordinates.
pub fn cursor_position() -> Result<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point)? };
    Ok(point)
}

/// The handle of the monitor nearest to `point`: a bare `MonitorFromPoint`
/// that allocates nothing and sends no message, so a low-level hook may call
/// it to notice the pointer changing monitor.
pub fn handle_at(point: POINT) -> HMONITOR {
    unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) }
}

/// Orders monitors by left edge, then top edge — the order a user sees them
/// in, left to right. Ties beyond that keep their enumeration order.
pub fn sort_spatially(monitors: &mut [Monitor]) {
    monitors.sort_by_key(|monitor| (monitor.bounds.left, monitor.bounds.top));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(left: i32, top: i32) -> Monitor {
        let bounds = RECT {
            left,
            top,
            right: left + 1920,
            bottom: top + 1080,
        };
        Monitor {
            handle: HMONITOR(std::ptr::null_mut()),
            bounds,
            work_area: bounds,
            dpi: DEFAULT_DPI,
        }
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_window_goes_above_an_anchor_in_the_lower_half_and_grows_up() {
        let monitor = at(0, 0);
        let icon = rect(1000, 1040, 1024, 1064);
        let (point, above) = monitor.beside(icon, (200, 100), 8);
        assert!(above);
        assert_eq!((point.x, point.y), (912, 1040 - 100 - 8));
    }

    #[test]
    fn a_window_goes_below_an_anchor_in_the_upper_half() {
        let monitor = at(0, 0);
        let (point, above) = monitor.beside(rect(500, 10, 524, 34), (200, 100), 8);
        assert!(!above);
        assert_eq!((point.x, point.y), (412, 34 + 8));
    }

    #[test]
    fn a_point_is_an_anchor_of_no_size() {
        let monitor = at(0, 0);
        let pointer = rect(600, 700, 600, 700);
        let (point, above) = monitor.beside(pointer, (100, 50), 4);
        assert!(above);
        assert_eq!((point.x, point.y), (550, 700 - 50 - 4));
    }

    #[test]
    fn beside_stays_inside_the_work_area() {
        let monitor = at(0, 0);
        let (point, _) = monitor.beside(rect(1900, 10, 1920, 30), (300, 100), 8);
        assert_eq!(point.x, 1920 - 300);
    }

    #[test]
    fn monitors_sort_left_to_right_then_top_to_bottom() {
        let mut monitors = [at(1920, 0), at(0, 1080), at(-1920, 0), at(0, 0)];
        sort_spatially(&mut monitors);
        let order: Vec<_> = monitors
            .iter()
            .map(|m| (m.bounds.left, m.bounds.top))
            .collect();
        assert_eq!(order, [(-1920, 0), (0, 0), (0, 1080), (1920, 0)]);
    }
}
