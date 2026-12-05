//! The overlay of a hovered drive (phase 4, slice 13, D15): a small window
//! beside the sidebar's row with the drive's name, its file system and kind,
//! a bar of the space used and "120 GB free of 476 GB". The sidebar's rows no
//! longer carry the free space (it hid the total and took the name's room).
//!
//! Nothing is read when it opens: the figures are the ones the places worker
//! read (`places::drives`). The window is click-through and never takes the
//! focus; it is shown after the pointer rests on the row (the app's timer)
//! and hidden as soon as it moves off.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, HWND_TOP, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, WINDOW_EX_STYLE, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_PAINT,
    WS_BORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};
use y_core::monitor::Monitor;
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::places::drives::{Drive, DriveKind};
use y_plore::places::{space_text, used_fraction};

use crate::ui::frame::Palette;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba};

// Geometry in device-independent pixels.
const WIDTH: f32 = 250.0;
const PAD: f32 = 12.0;
const TITLE_H: f32 = 22.0;
const SUB_H: f32 = 18.0;
const GAP: f32 = 10.0;
const BAR_H: f32 = 6.0;
const FREE_H: f32 = 18.0;
/// A bar this full is drawn as a warning.
const FULL: f32 = 0.9;

thread_local! {
    /// The overlay that is open, if one is.
    static OPEN: Cell<isize> = const { Cell::new(0) };
}

/// What kind of drive, in words.
fn kind_text(kind: DriveKind) -> &'static str {
    match kind {
        DriveKind::Fixed => "Local disk",
        DriveKind::Removable => "Removable drive",
        DriveKind::Network => "Network drive",
        DriveKind::Optical => "Optical drive",
        DriveKind::Other => "Drive",
    }
}

/// The second line: the file system and the kind, or why there is no more.
fn sub_text(drive: &Drive) -> String {
    if !drive.ready {
        return format!("{} · not ready", kind_text(drive.kind));
    }
    if drive.fs.is_empty() {
        kind_text(drive.kind).to_string()
    } else {
        format!("{} · {}", drive.fs, kind_text(drive.kind))
    }
}

/// The overlay's size: it has a bar and its figures only when the drive said
/// how big it is.
fn size(has_space: bool) -> (f32, f32) {
    let text = PAD + TITLE_H + SUB_H;
    let height = if has_space {
        text + GAP + BAR_H + GAP - 2.0 + FREE_H + PAD
    } else {
        text + PAD
    };
    (WIDTH, height)
}

struct Tip {
    name: String,
    drive: Drive,
    colors: Palette,
    scale: f32,
    painter: Gdi,
}

/// Shows the overlay for `drive` (`name` as its row says) with its top-left
/// corner at the screen point `at`, replacing one that is open.
pub fn show(owner: HWND, at: POINT, name: &str, drive: &Drive, colors: Palette) {
    hide();
    // SAFETY: a plain query on a window of ours.
    let scale = unsafe { GetDpiForWindow(owner) }.max(96) as f32 / 96.0;
    let space = drive.free.zip(drive.total);
    let tip = Tip {
        name: name.to_string(),
        drive: drive.clone(),
        colors,
        scale,
        painter: Gdi::new(),
    };
    let spec = WindowSpec::new("YpoLite.YPlore.DriveTip", "")
        .with_style(
            WS_POPUP | WS_BORDER,
            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0),
        )
        .with_owner(owner);
    let Ok(hwnd) = window::create(&spec, Box::new(tip)) else {
        return;
    };
    let (w, h) = size(space.is_some());
    let (w, h) = (
        (w * scale).round() as i32 + 2,
        (h * scale).round() as i32 + 2,
    );
    let spot = Monitor::from_point(at).keep_inside(at, (w, h));
    OPEN.set(hwnd.0 as isize);
    // SAFETY: our own new window; never activated.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            spot.x,
            spot.y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };
}

/// Closes the overlay, if it is open.
pub fn hide() {
    let open = OPEN.replace(0);
    if open != 0 {
        // SAFETY: a window of ours, or one already gone (then this fails).
        let _ = unsafe { DestroyWindow(HWND(open as _)) };
    }
}

impl Tip {
    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let (w, h) = (client.right, client.bottom);
        let (colors, s) = (self.colors, self.scale);
        let space = self.drive.free.zip(self.drive.total);
        let sub = sub_text(&self.drive);
        let p = &mut self.painter;
        p.begin(w, h, colors.body);
        p.clear(colors.body);
        let inner_w = w as f32 - 2.0 * s * PAD;
        let mut y = s * PAD;
        p.text(
            Rect::new(s * PAD, y, inner_w, s * TITLE_H),
            &self.name,
            Font::Ui,
            s * 13.0,
            colors.text,
            Align::Left,
        );
        y += s * TITLE_H;
        p.text(
            Rect::new(s * PAD, y, inner_w, s * SUB_H),
            &sub,
            Font::Ui,
            s * 11.0,
            colors.dim,
            Align::Left,
        );
        y += s * SUB_H;
        if let Some((free, total)) = space {
            let used = used_fraction(free, total);
            y += s * GAP;
            let track = Rect::new(s * PAD, y, inner_w, s * BAR_H);
            p.fill(track, s * BAR_H / 2.0, colors.border);
            // A bar that is full says so in red; at least a sliver is drawn
            // for a drive that is used at all.
            let fill_w = if used > 0.0 {
                (inner_w * used).max(s * BAR_H)
            } else {
                0.0
            };
            if fill_w > 0.0 {
                let color = if used >= FULL {
                    Rgba::rgb(0xC42B1C)
                } else {
                    colors.accent
                };
                p.fill(
                    Rect::new(s * PAD, y, fill_w, s * BAR_H),
                    s * BAR_H / 2.0,
                    color,
                );
            }
            y += s * BAR_H + s * (GAP - 2.0);
            p.text(
                Rect::new(s * PAD, y, inner_w, s * FREE_H),
                &space_text(free, total),
                Font::Ui,
                s * 12.0,
                colors.text,
                Align::Left,
            );
        }
        p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

impl WindowHandler for Tip {
    fn handle_message(&mut self, hwnd: HWND, msg: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_NCDESTROY => {
                OPEN.with(|open| {
                    if open.get() == hwnd.0 as isize {
                        open.set(0);
                    }
                });
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(kind: DriveKind, fs: &str, ready: bool) -> Drive {
        Drive {
            root: r"C:\".into(),
            kind,
            label: String::new(),
            free: None,
            total: None,
            fs: fs.into(),
            ready,
        }
    }

    #[test]
    fn the_second_line_says_the_file_system_and_the_kind_or_that_it_is_not_ready() {
        assert_eq!(
            sub_text(&drive(DriveKind::Fixed, "NTFS", true)),
            "NTFS · Local disk"
        );
        assert_eq!(
            sub_text(&drive(DriveKind::Removable, "", true)),
            "Removable drive"
        );
        assert_eq!(
            sub_text(&drive(DriveKind::Optical, "", false)),
            "Optical drive · not ready"
        );
        assert_eq!(
            sub_text(&drive(DriveKind::Network, "", false)),
            "Network drive · not ready"
        );
    }

    #[test]
    fn the_overlay_is_taller_only_when_it_has_a_bar() {
        let (w1, with_bar) = size(true);
        let (w2, without) = size(false);
        assert_eq!(w1, w2);
        assert!(with_bar > without);
        assert!(
            without > PAD + TITLE_H + SUB_H,
            "the margin below the second line"
        );
    }
}
