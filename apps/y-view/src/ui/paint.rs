//! What is drawn: the picture or a few lines in its place, and the status
//! bar. Each pixel is painted once, so nothing blinks and no second buffer of
//! the window is kept.

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, CreateSolidBrush, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, ExcludeClipRect, FillRect, HALFTONE, HDC, IntersectClipRect,
    RestoreDC, SRCCOPY, STRETCH_BLT_MODE, SaveDC, SelectObject, SetBkMode, SetBrushOrgEx,
    SetStretchBltMode, SetTextColor, StretchDIBits, TRANSPARENT,
};
use y_core::{font, window};
use y_view::decode::Picture;
use y_view::view::Layout;

/// Heights at 96 DPI: a line of the text, the status bar.
const LINE: i32 = 22;
const STATUS: i32 = 26;
/// Space at the left of the status bar's text.
const INDENT: i32 = 8;

/// Grey levels of a theme.
#[derive(Clone, Copy)]
pub(super) struct Greys {
    pub back: u8,
    ink: u8,
    status: u8,
}

pub(super) fn greys(dark: bool) -> Greys {
    if dark {
        Greys {
            back: 0x20,
            ink: 0xC8,
            status: 0x2C,
        }
    } else {
        Greys {
            back: 0xF3,
            ink: 0x40,
            status: 0xE5,
        }
    }
}

/// A picture and where it goes.
pub(super) struct Placed<'a> {
    pub picture: &'a Picture,
    pub layout: Layout,
    /// The whole picture, smaller, where `picture` does not reach.
    pub under: Option<&'a Picture>,
    /// Enlarged pixels are smoothed.
    pub smooth: bool,
}

/// What the window shows.
pub(super) struct Scene<'a> {
    pub dark: bool,
    pub picture: Option<Placed<'a>>,
    /// Shown when there is no picture.
    pub lines: &'a [String],
    /// The status bar's text; none, no bar.
    pub status: Option<&'a str>,
}

/// The height of the status bar, if `shown`.
pub(super) fn status_height(hwnd: HWND, shown: bool) -> i32 {
    if shown {
        font::scale(STATUS, window::dpi(hwnd))
    } else {
        0
    }
}

/// The pixels there are for a picture.
pub(super) fn room(hwnd: HWND, status_bar: bool) -> (u32, u32) {
    let (width, height) = window::client_size(hwnd);
    let height = height - status_height(hwnd, status_bar);
    (width.max(0) as u32, height.max(0) as u32)
}

fn grey(level: u8) -> COLORREF {
    COLORREF(u32::from(level) * 0x01_01_01)
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

fn fill(hdc: HDC, areas: &[RECT], level: u8) {
    // SAFETY: the DC is the paint's; the brush is ours and deleted here.
    unsafe {
        let brush = CreateSolidBrush(grey(level));
        for area in areas {
            FillRect(hdc, area, brush);
        }
        let _ = DeleteObject(brush.into());
    }
}

pub(super) fn draw(hwnd: HWND, hdc: HDC, scene: &Scene) {
    let (width, height) = window::client_size(hwnd);
    let dpi = window::dpi(hwnd);
    let greys = greys(scene.dark);
    let bottom = height - status_height(hwnd, scene.status.is_some());
    let font = font::message_font(dpi);
    // SAFETY: the font is ours, unselected below before it is deleted.
    let old = unsafe {
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, grey(greys.ink));
        SelectObject(hdc, font.into())
    };
    match &scene.picture {
        Some(placed) => draw_picture(hdc, placed, (width, bottom), greys.back),
        None => {
            let area = rect(0, 0, width, bottom);
            fill(hdc, &[area], greys.back);
            draw_lines(hdc, scene.lines, area, font::scale(LINE, dpi));
        }
    }
    if let Some(status) = scene.status {
        fill(hdc, &[rect(0, bottom, width, height)], greys.status);
        let mut area = rect(font::scale(INDENT, dpi), bottom, width, height);
        draw_text(hdc, status, &mut area, DT_VCENTER);
    }
    // SAFETY: what was there is put back.
    unsafe {
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
    }
}

/// One line of `text` in `area`, placed as `place` says.
fn draw_text(hdc: HDC, text: &str, area: &mut RECT, place: DRAW_TEXT_FORMAT) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    // `DrawTextW` reads the pointer of an empty slice, which points nowhere.
    if wide.is_empty() {
        return;
    }
    let style = place | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
    // SAFETY: our text and rectangle.
    unsafe { DrawTextW(hdc, &mut wide, area, style) };
}

/// The lines in the middle of `area`.
fn draw_lines(hdc: HDC, lines: &[String], mut area: RECT, line: i32) {
    area.top = (area.bottom - line * lines.len() as i32) / 2;
    for text in lines {
        area.bottom = area.top + line;
        draw_text(hdc, text, &mut area, DT_CENTER);
        area.top += line;
    }
}

/// The part of the picture that was decoded, where its layout puts it, the
/// copy of the whole under it if there is one, and the background around.
/// Each is kept off what is drawn already, so that nothing blinks.
fn draw_picture(hdc: HDC, placed: &Placed, (right, bottom): (i32, i32), back: u8) {
    let mode = if placed.layout.scale > 1.0 && !placed.smooth {
        COLORONCOLOR
    } else {
        HALFTONE
    };
    // SAFETY: the clipping, which also keeps the status bar clean, is undone
    // by the restore.
    unsafe {
        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, 0, 0, right, bottom);
        for picture in std::iter::once(placed.picture).chain(placed.under) {
            let area = placed.layout.on_screen(picture.rect);
            stretch(hdc, picture, area, mode);
            let (x, y, w, h) = area;
            ExcludeClipRect(hdc, x, y, x + w, y + h);
        }
        fill(hdc, &[rect(0, 0, right, bottom)], back);
        let _ = RestoreDC(hdc, saved);
    }
}

/// `picture` over `x`, `y`, `w`, `h`.
fn stretch(
    hdc: HDC,
    picture: &Picture,
    (x, y, w, h): (i32, i32, i32, i32),
    mode: STRETCH_BLT_MODE,
) {
    let (from_w, from_h) = (picture.size.0 as i32, picture.size.1 as i32);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: from_w,
            // Negative: the rows are from the top.
            biHeight: -from_h,
            biPlanes: 1,
            biBitCount: picture.depth.bits(),
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the pixels are `from_h` rows of `from_w` pixels of the header's
    // bits, each row a multiple of 4 bytes.
    unsafe {
        SetStretchBltMode(hdc, mode);
        let _ = SetBrushOrgEx(hdc, 0, 0, None);
        StretchDIBits(
            hdc,
            x,
            y,
            w,
            h,
            0,
            0,
            from_w,
            from_h,
            Some(picture.pixels.as_ptr().cast()),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC};

    use super::*;

    /// The status bar's text is empty until a first picture is decoded.
    #[test]
    fn an_empty_text_is_drawn_without_a_fault() {
        // SAFETY: a memory DC of our own, deleted below.
        let hdc = unsafe { CreateCompatibleDC(None) };
        draw_text(hdc, "", &mut rect(0, 0, 100, 20), DT_VCENTER);
        // SAFETY: the DC made above.
        let _ = unsafe { DeleteDC(hdc) };
    }
}
