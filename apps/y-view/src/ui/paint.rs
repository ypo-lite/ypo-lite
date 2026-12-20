//! What is drawn: the picture or a few lines in its place, and the status
//! bar. Each pixel is painted once, so nothing blinks and no second buffer of
//! the window is kept.

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, CreateSolidBrush, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, ExcludeClipRect, FillRect, HALFTONE, HDC, IntersectClipRect,
    RestoreDC, SRCCOPY, STRETCH_BLT_MODE, SaveDC, SelectObject, SetBkMode, SetBrushOrgEx,
    SetStretchBltMode, SetTextColor, SetViewportOrgEx, StretchDIBits, TRANSPARENT,
};
use y_core::paint::{Align, Font, Gdi, Rect, Rgba};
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
    pub status: u8,
    /// A thumbnail not read yet.
    hollow: u8,
    /// The scroll bar's thumb, and the same under the pointer.
    thumb: u8,
    held: u8,
}

pub(super) fn greys(dark: bool) -> Greys {
    if dark {
        Greys {
            back: 0x20,
            ink: 0xC8,
            status: 0x2C,
            hollow: 0x3A,
            thumb: 0x60,
            held: 0x90,
        }
    } else {
        Greys {
            back: 0xF3,
            ink: 0x40,
            status: 0xE5,
            hollow: 0xD8,
            thumb: 0xC0,
            held: 0x90,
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

/// A glyph and a name, in place of a thumbnail.
pub(super) struct Label {
    pub glyph: char,
    pub name: String,
    /// A hidden entry.
    pub dim: bool,
}

/// A thumbnail's place.
pub(super) struct Cell<'a> {
    pub x: i32,
    pub y: i32,
    pub side: i32,
    pub pad: i32,
    /// For what has no thumbnail: a folder, another file.
    pub label: Option<Label>,
    /// The name under a picture's thumbnail.
    pub caption: Option<Label>,
    /// None until it is read.
    pub picture: Option<&'a Picture>,
    /// The file the window is on: framed.
    pub current: bool,
}

/// The grid's scroll bar.
pub(super) struct Bar {
    pub area: (i32, i32, i32, i32),
    /// The thumb's start down the area, and its length.
    pub thumb: (i32, i32),
    /// Under the pointer, or held.
    pub lit: bool,
}

/// The thumbnails seen, and the area that is theirs.
pub(super) struct Shelf<'a> {
    pub area: (i32, i32, i32, i32),
    /// It takes the window; else it is the strip under the picture.
    pub grid: bool,
    pub cells: Vec<Cell<'a>>,
    pub bar: Option<Bar>,
}

/// What the window shows.
pub(super) struct Scene<'a> {
    pub dark: bool,
    pub picture: Option<Placed<'a>>,
    /// Shown when there is no picture.
    pub lines: &'a [String],
    pub shelf: Option<Shelf<'a>>,
    /// What a strip at a side takes at the picture's left and right.
    pub beside: (i32, i32),
    /// The status bar's text; none, no bar.
    pub status: Option<&'a str>,
    /// The width at the bar's right end that is another's to paint.
    pub status_taken: i32,
}

/// The height of the line a thumbnail's name takes.
pub(super) fn caption_height(dpi: u32) -> i32 {
    font::scale(LINE, dpi)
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
pub(super) fn room(hwnd: HWND, top: i32, status_bar: bool) -> (u32, u32) {
    let (width, height) = window::client_size(hwnd);
    let height = height - top - status_height(hwnd, status_bar);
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

/// Paints what is under the title bar, `top` rows down the window, and right
/// of what the sidebar takes, `left`. The status bar is under both.
pub(super) fn draw(hwnd: HWND, hdc: HDC, (left, top): (i32, i32), scene: &Scene) {
    let (width, height) = window::client_size(hwnd);
    let (width, height) = (width - left, height - top);
    let mut was = POINT::default();
    // Everything is placed from under the title bar; put back below.
    // SAFETY: the DC of this paint.
    let _ = unsafe { SetViewportOrgEx(hdc, left, top, Some(&mut was)) };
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
    let grid = scene.shelf.as_ref().is_some_and(|shelf| shelf.grid);
    // The strip at a side starts at the top; only the one below is lower.
    let above = match &scene.shelf {
        Some(shelf) if !shelf.grid && shelf.area.1 > 0 => shelf.area.1,
        _ => bottom,
    };
    let (near, far) = (scene.beside.0, width - scene.beside.1);
    match &scene.picture {
        Some(placed) if !grid => {
            draw_picture(hdc, placed, (near, far, above), greys.back);
        }
        // A grid with something in it needs no words.
        _ if scene
            .shelf
            .as_ref()
            .is_some_and(|s| s.grid && !s.cells.is_empty()) => {}
        _ => {
            let area = rect(near, 0, far, above);
            fill(hdc, &[area], greys.back);
            draw_lines(hdc, scene.lines, area, font::scale(LINE, dpi));
        }
    }
    if let Some(shelf) = &scene.shelf
        && !(shelf.grid && shelf.cells.is_empty())
    {
        let back = if shelf.grid { greys.back } else { greys.status };
        draw_shelf(hdc, shelf, back, &greys, dpi);
        if let Some(bar) = &shelf.bar {
            draw_bar(hdc, bar, &greys);
        }
    }
    if let Some(status) = scene.status {
        let end = width - scene.status_taken;
        fill(hdc, &[rect(-left, bottom, end, height)], greys.status);
        let mut area = rect(font::scale(INDENT, dpi) - left, bottom, end, height);
        draw_text(hdc, status, &mut area, DT_VCENTER);
    }
    // SAFETY: what was there is put back.
    unsafe {
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
        let _ = SetViewportOrgEx(hdc, was.x, was.y, None);
    }
}

/// The thumb, inset in its lane, then the lane around it: each pixel once.
fn draw_bar(hdc: HDC, bar: &Bar, greys: &Greys) {
    let (left, top, width, height) = bar.area;
    let (start, length) = bar.thumb;
    let inset = width / 4;
    let thumb = rect(
        left + inset,
        top + start + 1,
        left + width - inset,
        top + start + length - 1,
    );
    let level = if bar.lit { greys.held } else { greys.thumb };
    fill(hdc, &[thumb], level);
    // SAFETY: the clipping is undone by the restore.
    unsafe {
        let saved = SaveDC(hdc);
        ExcludeClipRect(hdc, thumb.left, thumb.top, thumb.right, thumb.bottom);
        fill(
            hdc,
            &[rect(left, top, left + width, top + height)],
            greys.back,
        );
        let _ = RestoreDC(hdc, saved);
    }
}

/// The colour that frames the current thumbnail (BGR).
const FRAME: COLORREF = COLORREF(0x00D4_7800);

/// The thumbnails, then what is left of their area around them: each pixel
/// once.
fn draw_shelf(hdc: HDC, shelf: &Shelf, back: u8, greys: &Greys, dpi: u32) {
    let hollow = greys.hollow;
    // Made if a name has to be drawn, for this painting only.
    let mut painter = None;
    let (left, top, width, height) = shelf.area;
    let area = rect(left, top, left + width, top + height);
    // SAFETY: the clipping is undone by the restore; the brush is ours.
    unsafe {
        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, area.left, area.top, area.right, area.bottom);
        let frame = CreateSolidBrush(FRAME);
        for cell in &shelf.cells {
            let (x, y, side, pad) = (cell.x, cell.y, cell.side, cell.pad);
            let inner = rect(x + pad, y + pad, x + side - pad, y + side - pad);
            let shown = match cell.picture {
                _ if cell.label.is_some() => {
                    if let Some(label) = &cell.label {
                        let painter = painter.get_or_insert_with(Gdi::new);
                        draw_label(painter, hdc, label, inner, (back, greys.ink), dpi);
                    }
                    inner
                }
                Some(picture) => {
                    let (w, h) = (picture.size.0 as i32, picture.size.1 as i32);
                    let under = cell.caption.as_ref().map_or(0, |_| caption_height(dpi));
                    let (px, py) = (x + (side - w) / 2, y + (side - under - h) / 2);
                    stretch(hdc, picture, (px, py, w, h), COLORONCOLOR);
                    rect(px, py, px + w, py + h)
                }
                None => {
                    fill(hdc, &[inner], hollow);
                    inner
                }
            };
            ExcludeClipRect(hdc, shown.left, shown.top, shown.right, shown.bottom);
            if let Some(caption) = &cell.caption {
                let painter = painter.get_or_insert_with(Gdi::new);
                let line = rect(
                    inner.left,
                    inner.bottom - caption_height(dpi),
                    inner.right,
                    inner.bottom,
                );
                draw_caption(painter, hdc, caption, line, (back, greys.ink), dpi);
                ExcludeClipRect(hdc, line.left, line.top, line.right, line.bottom);
            }
            if cell.current {
                let ring = pad / 2;
                let framed = rect(x + ring, y + ring, x + side - ring, y + side - ring);
                FillRect(hdc, &framed, frame);
                ExcludeClipRect(hdc, framed.left, framed.top, framed.right, framed.bottom);
            }
        }
        fill(hdc, &[area], back);
        let _ = DeleteObject(frame.into());
        let _ = RestoreDC(hdc, saved);
    }
}

/// A name alone, in the middle of `area`.
fn draw_caption(p: &mut Gdi, hdc: HDC, label: &Label, area: RECT, grey: (u8, u8), dpi: u32) {
    let shade = |level: u8| Rgba::rgb(u32::from(level) * 0x01_01_01);
    let (back, ink) = (shade(grey.0), shade(grey.1));
    let ink = if label.dim { ink.with_alpha(110) } else { ink };
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    p.begin(width, height, back);
    p.clear(back);
    p.text(
        Rect::new(0.0, 0.0, width as f32, height as f32),
        &label.name,
        Font::Ui,
        font::message_font_height(dpi),
        ink,
        Align::Center,
    );
    p.end_at(hdc, area.left, area.top);
}

/// The glyph over the name, filling `area`.
fn draw_label(p: &mut Gdi, hdc: HDC, label: &Label, area: RECT, grey: (u8, u8), dpi: u32) {
    let shade = |level: u8| Rgba::rgb(u32::from(level) * 0x01_01_01);
    let (back, ink) = (shade(grey.0), shade(grey.1));
    let ink = if label.dim { ink.with_alpha(110) } else { ink };
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let line = font::scale(LINE, dpi) as f32;
    p.begin(width, height, back);
    p.clear(back);
    let (w, above) = (width as f32, height as f32 - line);
    let glyph = label.glyph.to_string();
    p.text(
        Rect::new(0.0, 0.0, w, above),
        &glyph,
        Font::Icon,
        above * 0.5,
        ink,
        Align::Center,
    );
    p.text(
        Rect::new(0.0, above, w, line),
        &label.name,
        Font::Ui,
        font::message_font_height(dpi),
        ink,
        Align::Center,
    );
    p.end_at(hdc, area.left, area.top);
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
fn draw_picture(hdc: HDC, placed: &Placed, (left, right, bottom): (i32, i32, i32), back: u8) {
    let mode = if placed.layout.scale > 1.0 && !placed.smooth {
        COLORONCOLOR
    } else {
        HALFTONE
    };
    // SAFETY: the clipping, which also keeps the status bar clean, is undone
    // by the restore.
    unsafe {
        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, left, 0, right, bottom);
        for picture in std::iter::once(placed.picture).chain(placed.under) {
            let (x, y, w, h) = placed.layout.on_screen(picture.rect);
            let area = (x + left, y, w, h);
            stretch(hdc, picture, area, mode);
            let (x, y, w, h) = area;
            ExcludeClipRect(hdc, x, y, x + w, y + h);
        }
        fill(hdc, &[rect(left, 0, right, bottom)], back);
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
