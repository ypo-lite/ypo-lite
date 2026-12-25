//! A tab dragged out of the strip (phase 2, slice 6): the floating copy that
//! follows the pointer, finding the y-plore strip under the pointer (of this
//! process or another), the marker that strip shows, and handing the tab
//! over.
//!
//! The source window keeps the mouse capture for the whole drag. It tells
//! the window whose strip is under the pointer with a posted
//! the identity's `hover_message` (that window draws the marker), and on release gives it
//! the tab as `WM_COPYDATA` (the text of `model::tabs::encode`), whether that
//! window is ours or another process's: one way for both. A window of our own
//! thread gets it as a direct call to its window procedure.

use crate::overlay::{self, Overlay, OverlaySpec, TextAlign};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDNEXT, GWL_EXSTYLE, GetClassNameW, GetTopWindow, GetWindow, GetWindowLongPtrW,
    GetWindowRect, IsIconic, IsWindowVisible, IsZoomed, SMTO_ABORTIFHUNG, SW_RESTORE, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageTimeoutW, SetWindowPos, WM_COPYDATA, WS_EX_TRANSPARENT,
};

use super::layout::STRIP_H;
use super::{Palette, TabLabel, identity};
use crate::paint::{Rgba, icon_face};

fn to_color(c: Rgba) -> overlay::Color {
    overlay::Color::rgba(c.0, c.1, c.2, c.3)
}

/// The floating copy of a tab, `width` wide (pixels), shown while the tab is
/// out of the strip.
pub fn ghost(label: &TabLabel, width: f32, scale: f32, colors: &Palette) -> Option<Overlay> {
    let s = |v: f32| (v * scale) as i32;
    let (w, h) = ((width.min(220.0 * scale)) as i32, s(34.0));
    let mut ghost = Overlay::new(&OverlaySpec::new(identity().ghost_class, (w, h))).ok()?;
    let ui = overlay::Font::new("Segoe UI", s(12.0), false).ok()?;
    let icons = overlay::Font::new(icon_face(), s(13.0), false).ok()?;
    let (pad, glyph_w) = (s(12.0), s(16.0));
    let canvas = ghost.canvas_mut();
    canvas.clear(to_color(colors.body));
    let drawn = (identity().tab_icon)(&label.path, label.icon_key, colors.dark, glyph_w);
    match drawn.image.as_ref().and_then(|i| i.to_pixels(glyph_w)) {
        Some(pixels) => canvas.blit(pad, (h - glyph_w) / 2, glyph_w, glyph_w, &pixels),
        None => {
            let _ = canvas.draw_text(
                &drawn.glyph,
                RECT {
                    left: pad,
                    top: 0,
                    right: pad + glyph_w,
                    bottom: h,
                },
                &icons,
                to_color(drawn.color.unwrap_or(colors.text)),
                TextAlign::Centre,
            );
        }
    }
    let _ = canvas.draw_text_ellipsis(
        &label.title,
        RECT {
            left: pad + glyph_w + s(8.0),
            top: 0,
            right: w - pad,
            bottom: h,
        },
        &ui,
        to_color(colors.text),
        TextAlign::Left,
    );
    canvas.round_corners(s(7.0));
    ghost.set_opacity(225);
    Some(ghost)
}

/// Where a window made or moved for a tab dropped at screen `at` goes, so that
/// its first tab is under the pointer as it was held, `grab_dx` pixels from its
/// left. The window's own side border is not counted.
pub fn dropped_at(at: (i32, i32), grab_dx: i32, scale: f32) -> (i32, i32) {
    let s = |v: f32| (v * scale) as i32;
    (at.0 - grab_dx.min(s(36.0)) - s(8.0), at.1 - s(20.0))
}

/// Moves `window`, restored first if maximized: what dropping the only tab of a
/// window on no strip does.
pub fn move_window(window: HWND, (x, y): (i32, i32)) {
    // SAFETY: a window of the caller's; only where it goes is at stake.
    unsafe {
        if IsZoomed(window).as_bool() {
            crate::window::show(window, SW_RESTORE);
        }
        let _ = SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
}

/// Where the floating tab's top-left corner goes, from the pointer.
pub fn ghost_offset(grab_dx: f32, scale: f32) -> (i32, i32) {
    (grab_dx.min(36.0 * scale) as i32, (17.0 * scale) as i32)
}

fn class_of(window: HWND) -> String {
    let mut buffer = [0u16; 64];
    // SAFETY: a plain query into a buffer of ours.
    let length = unsafe { GetClassNameW(window, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

/// The y-plore window (of any process) whose tab strip is under `point`.
/// The first visible window under the point decides: a strip covered by
/// another window is not a target. Click-through windows (the floating tab,
/// y-snap's overlays) are looked through.
pub fn strip_under(point: POINT) -> Option<HWND> {
    let window = ours_under(point)?;
    // SAFETY: read-only queries on a window that may vanish meanwhile.
    unsafe {
        let mut client = point;
        let _ = ScreenToClient(window, &mut client);
        let strip = (STRIP_H * crate::window::dpi_scale(window)) as i32;
        (client.y >= 0 && client.y < strip).then_some(window)
    }
}

/// The y-plore window (of any process) that is the first visible window
/// under `point` (the same looking-through as [`strip_under`]).
pub fn ours_under(point: POINT) -> Option<HWND> {
    let window = window_under(point)?;
    (class_of(window) == identity().window_class).then_some(window)
}

/// The first visible top-level window under `point`, whatever it is.
fn window_under(point: POINT) -> Option<HWND> {
    // SAFETY: read-only queries on top-level windows, which may vanish
    // meanwhile; every failure just ends the search.
    unsafe {
        let mut window = GetTopWindow(None).ok()?;
        loop {
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as _,
                size_of::<u32>() as u32,
            );
            let click_through =
                GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            let candidate = IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
                && cloaked == 0
                && !click_through;
            if candidate {
                let mut rect = RECT::default();
                let known = DwmGetWindowAttribute(
                    window,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    &mut rect as *mut RECT as _,
                    size_of::<RECT>() as u32,
                )
                .is_ok()
                    || GetWindowRect(window, &mut rect).is_ok();
                let inside = point.x >= rect.left
                    && point.x < rect.right
                    && point.y >= rect.top
                    && point.y < rect.bottom;
                if known && inside {
                    return Some(window);
                }
            }
            window = GetWindow(window, GW_HWNDNEXT).ok()?;
        }
    }
}

/// Tells `target` where a dragged tab is over its strip (see
/// the identity's `hover_message`); `state` 0 when it left.
pub fn post_hover(target: HWND, state: usize, x: i32) {
    crate::window::post(
        target,
        identity().hover_message,
        WPARAM(state),
        LPARAM(x as isize),
    );
}

/// Gives `target` (any process) the carried tabs `text`; whether it took
/// them. A window that does not answer within two seconds is given up on.
pub fn send(from: HWND, target: HWND, text: &str) -> bool {
    let data = COPYDATASTRUCT {
        dwData: identity().carry_magic,
        cbData: text.len() as u32,
        lpData: text.as_ptr() as _,
    };
    let mut accepted = 0usize;
    // SAFETY: `data` and `text` outlive the call.
    let sent = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(from.0 as usize),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            2000,
            Some(&mut accepted),
        )
    };
    sent.0 != 0 && accepted != 0
}

/// The text of carried tabs, if this `WM_COPYDATA` is one.
///
/// # Safety
/// `lparam` is the `lParam` of a `WM_COPYDATA` being handled.
pub unsafe fn received(lparam: LPARAM) -> Option<String> {
    // SAFETY: with WM_COPYDATA, lParam is a COPYDATASTRUCT valid for the
    // duration of the call.
    let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
    if data.dwData != identity().carry_magic || data.lpData.is_null() {
        return None;
    }
    // SAFETY: as above, cbData bytes at lpData.
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
    std::str::from_utf8(bytes).ok().map(str::to_string)
}
