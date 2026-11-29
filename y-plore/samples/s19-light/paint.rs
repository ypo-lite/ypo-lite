//! The light list's painting. **One row high**: one bitmap, drawn into and
//! copied to the screen row after row, made for the paint and freed after it.
//! With [`Buffer::Window`], the other way (S18's): a bitmap of the whole
//! window at each paint, to see what that costs.
//!
//! A row is painted without allocating: its texts go through one buffer.

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT,
    SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{ILD_TRANSPARENT, ImageList_Draw};
use y_plore::ui::{push_size, push_time, scale};

use crate::light::{Light, with};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Buffer {
    Row,
    Window,
}

/// `0x00BBGGRR`, from `0xRRGGBB`.
const fn rgb(value: u32) -> COLORREF {
    COLORREF((value & 0x00_FF00) | (value >> 16) | ((value & 0xFF) << 16))
}

// S18's light colours.
const BACKGROUND: COLORREF = rgb(0xFF_FFFF);
const TEXT: COLORREF = rgb(0x1A_1A1A);
const DIMMED: COLORREF = rgb(0x5C_5C5C);
const HOVER: COLORREF = rgb(0xE5_F3FF);
const SELECTED: COLORREF = rgb(0xCC_E8FF);
const SELECTED_AWAY: COLORREF = rgb(0xD9_D9D9);
const FOCUS: COLORREF = rgb(0x7A_9CC0);

fn fill(hdc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: a brush made and freed here.
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

fn frame(hdc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: a brush made and freed here.
    unsafe {
        let brush = CreateSolidBrush(color);
        FrameRect(hdc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

fn text(hdc: HDC, units: &mut [u16], area: RECT, color: COLORREF, right: bool) {
    // `DrawTextW` reads past an empty text when asked for an ellipsis.
    if units.is_empty() || area.right <= area.left {
        return;
    }
    let mut area = area;
    let align = if right { DT_RIGHT } else { DT_LEFT };
    // SAFETY: the DC we paint on, with our font selected; a text not empty.
    unsafe {
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            units,
            &mut area,
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

/// One row of the listing in `area` of `hdc`, its background included.
pub fn row(list: &mut Light, hdc: HDC, row: usize, area: RECT, active: bool) {
    fill(hdc, area, BACKGROUND);
    let listing = list.listing.clone();
    let Some((index, entry)) = listing.row(row) else {
        return;
    };
    let metrics = list.metrics();
    let right_edge: i32 = list.widths.iter().sum::<i32>().min(area.right);
    let highlight = RECT {
        left: area.left + scale(2, list.dpi),
        right: right_edge,
        ..area
    };
    if list.selection.has(index) {
        fill(
            hdc,
            highlight,
            if active { SELECTED } else { SELECTED_AWAY },
        );
    } else if list.hover == Some(row) {
        fill(hdc, highlight, HOVER);
    }
    if list.focus == Some(row) && active {
        frame(hdc, highlight, FOCUS);
    }
    let picture_top = area.top + (area.bottom - area.top - metrics.picture) / 2;
    // SAFETY: the system's image list (never destroyed) and the DC we paint on.
    let _ = unsafe {
        ImageList_Draw(
            list.images,
            entry.icon,
            hdc,
            metrics.indent,
            picture_top,
            ILD_TRANSPARENT,
        )
    };
    let pad = scale(6, list.dpi);
    let cell = |left: i32, right: i32| RECT {
        left,
        right,
        ..area
    };
    // SAFETY: a font of ours, alive as long as the list.
    unsafe {
        SelectObject(hdc, list.font.into());
        SetBkMode(hdc, TRANSPARENT);
    }
    let units = &mut list.units;
    units.clear();
    units.extend_from_slice(listing.name(index));
    let name_left = metrics.indent + metrics.picture + pad;
    text(
        hdc,
        units,
        cell(name_left, list.widths[0] - pad),
        TEXT,
        false,
    );

    let modified = list.widths[0];
    let size = modified + list.widths[1];
    units.clear();
    push_time(units, entry.modified);
    text(hdc, units, cell(modified + pad, size - pad), DIMMED, false);
    units.clear();
    if !entry.is_dir() {
        push_size(units, entry.size);
    }
    text(
        hdc,
        units,
        cell(size + pad, size + list.widths[2] - pad),
        DIMMED,
        true,
    );
}

/// A bitmap of our own in a memory DC, both freed when dropped.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Surface {
    pub fn new(like: HDC, width: i32, height: i32) -> Self {
        // SAFETY: a DC and a bitmap of our own, freed in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(Some(like));
            let bitmap = CreateCompatibleBitmap(like, width.max(1), height.max(1));
            let old = SelectObject(dc, bitmap.into());
            Self { dc, bitmap, old }
        }
    }

    pub fn copy(&self, to: HDC, x: i32, y: i32, width: i32, height: i32, from_y: i32) {
        // SAFETY: both DCs live over the call.
        let _ = unsafe { BitBlt(to, x, y, width, height, Some(self.dc), 0, from_y, SRCCOPY) };
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: what `new` made, deselected first.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Paints what `dirty` covers of the list, through the buffer asked for.
pub fn draw(list: &mut Light, screen: HDC, dirty: RECT, active: bool) {
    let (width, height) = list.client();
    let top = list.top_edge();
    let row_height = list.metrics().row;
    let rows = list.listing.rows();
    match list.buffer {
        Buffer::Row => {
            let from = dirty.top.max(top);
            if from >= dirty.bottom {
                return;
            }
            let first = ((from - top + list.scroll) / row_height).max(0) as usize;
            let surface = Surface::new(screen, width, row_height);
            let area = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: row_height,
            };
            let mut at = first;
            let mut y = top + first as i32 * row_height - list.scroll;
            while y < dirty.bottom && at < rows {
                row(list, surface.dc, at, area, active);
                // The part of a row under the header is not copied.
                let cut = (top - y).max(0);
                surface.copy(screen, 0, y + cut, width, row_height - cut, cut);
                at += 1;
                y += row_height;
            }
            // Below the last row, straight on the screen: nothing to flicker.
            if y < dirty.bottom {
                let rest = RECT {
                    left: 0,
                    top: y.max(top),
                    right: width,
                    bottom: dirty.bottom,
                };
                fill(screen, rest, BACKGROUND);
            }
        }
        Buffer::Window => {
            let surface = Surface::new(screen, width, height);
            let whole = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            fill(surface.dc, whole, BACKGROUND);
            let first = (list.scroll / row_height).max(0) as usize;
            let mut y = top + first as i32 * row_height - list.scroll;
            for at in first..rows {
                if y >= height {
                    break;
                }
                let area = RECT {
                    left: 0,
                    top: y,
                    right: width,
                    bottom: y + row_height,
                };
                row(list, surface.dc, at, area, active);
                y += row_height;
            }
            // The header is a child and paints itself: leave its place.
            surface.copy(screen, 0, top, width, height - top, top);
        }
    }
}

/// `WM_PAINT`.
pub fn on_paint(hwnd: HWND, active: bool) {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: our own window, in its WM_PAINT.
    let screen = unsafe { BeginPaint(hwnd, &mut paint) };
    with(|list| draw(list, screen, paint.rcPaint, active));
    // SAFETY: ends what BeginPaint started.
    let _ = unsafe { EndPaint(hwnd, &paint) };
}
