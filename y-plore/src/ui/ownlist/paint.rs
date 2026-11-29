//! Painting. **One row high**: one bitmap, drawn into and copied to the
//! screen row after row, made for the paint and freed after it (S19: this is
//! what keeps the list within a megabyte of today's). A row is painted
//! without allocating: its texts go through one buffer.
//!
//! What a row shows is asked of the shared rows ([`Rows`]); the looks copy
//! today's list (selection, hover, spacing).

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_OVER, AlphaBlend, BLENDFUNCTION, BeginPaint, BitBlt, COLOR_3DLIGHT, COLOR_BTNFACE,
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateSolidBrush, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    DeleteDC, DeleteObject, DrawFocusRect, DrawTextW, EndPaint, FillRect, FrameRect, GetSysColor,
    HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY, SelectObject, SetBkMode, SetTextColor,
    SetViewportOrgEx, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    DrawThemeBackground, ILD_BLEND50, ILD_TRANSPARENT, IMAGE_LIST_DRAW_STYLE, ImageList_Draw,
    LISS_HOT, LISS_HOTSELECTED, LISS_SELECTED, LISS_SELECTEDNOTFOCUS, LVP_LISTITEM, OpenThemeData,
};
use windows::core::w;
use y_plore::ui::{COLUMN_MODIFIED, COLUMN_SIZE, scale};

use super::columns::Column;
use super::{Core, State, with};
use crate::ui::listimages;
use crate::ui::view::rows::{Rows, colorref, colors};

/// `0x00BBGGRR`, from `0xRRGGBB`.
const fn rgb(value: u32) -> COLORREF {
    COLORREF((value & 0x00_FF00) | (value >> 16) | ((value & 0xFF) << 16))
}

/// The colours of the rows' states, in a light and a dark theme. The window's
/// own colours and the text's are the list's ([`colors`]).
struct Palette {
    background: COLORREF,
    hover: COLORREF,
    selected: COLORREF,
    /// Selected, while the list does not have the focus.
    selected_away: COLORREF,
    /// The text of a selected row, when the colour of the selection is the
    /// system's (high contrast): its own, so that the text can be read.
    selected_text: Option<COLORREF>,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: colors(true).0,
            hover: rgb(0x2F_2F2F),
            selected: rgb(0x40_4040),
            selected_away: rgb(0x35_3535),
            selected_text: None,
        }
    } else {
        Palette {
            background: colors(false).0,
            hover: rgb(0xE5_F3FF),
            selected: rgb(0xCC_E8FF),
            selected_away: rgb(0xD9_D9D9),
            selected_text: None,
        }
    }
}

/// The colours when the visual style of the list view cannot be had (high
/// contrast, a theme turned off): **the system's own**, which the user chose.
fn system_palette() -> Palette {
    // SAFETY: plain system colour queries.
    let sys = |index| COLORREF(unsafe { GetSysColor(index) });
    Palette {
        background: sys(COLOR_WINDOW),
        hover: sys(COLOR_3DLIGHT),
        selected: sys(COLOR_HIGHLIGHT),
        selected_away: sys(COLOR_BTNFACE),
        selected_text: Some(sys(COLOR_HIGHLIGHTTEXT)),
    }
}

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

/// The rectangle of a selection being drawn, over a row: a translucent fill
/// and a frame of the system's highlight colour. `band` is in the row's own
/// coordinates; what is outside the row's bitmap is cut by it.
fn rubber_band(hdc: HDC, band: RECT, area: RECT) {
    if band.bottom <= area.top || band.top >= area.bottom {
        return;
    }
    // SAFETY: plain query; a 1x1 bitmap and its DC made and freed here.
    unsafe {
        let color = COLORREF(GetSysColor(COLOR_HIGHLIGHT));
        let source = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, 1, 1);
        let old = SelectObject(source, bitmap.into());
        fill(
            source,
            RECT {
                left: 0,
                top: 0,
                right: 1,
                bottom: 1,
            },
            color,
        );
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 70,
            AlphaFormat: 0,
        };
        let _ = AlphaBlend(
            hdc,
            band.left,
            band.top,
            band.right - band.left,
            band.bottom - band.top,
            source,
            0,
            0,
            1,
            1,
            blend,
        );
        SelectObject(source, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(source);
        frame(hdc, band, color);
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

/// The background of a row's state, selected or under the pointer: drawn with
/// the visual style of the list view, as today's list draws it (in light and
/// dark, with the shape the system gives it); the colours of `palette` only if
/// the style cannot be had.
fn highlight(
    s: &State,
    hdc: HDC,
    area: RECT,
    selected: bool,
    hot: bool,
    active: bool,
    palette: &Palette,
) {
    if !selected && !hot {
        return;
    }
    if !s.theme.is_invalid() {
        let state = match (selected, hot) {
            (true, true) => LISS_HOTSELECTED,
            (true, false) if active => LISS_SELECTED,
            (true, false) => LISS_SELECTEDNOTFOCUS,
            _ => LISS_HOT,
        };
        // SAFETY: a style of this window and the DC we paint on.
        let drawn =
            unsafe { DrawThemeBackground(s.theme, hdc, LVP_LISTITEM.0, state.0, &area, None) };
        if drawn.is_ok() {
            return;
        }
    }
    let color = match (selected, active) {
        (true, true) => palette.selected,
        (true, false) => palette.selected_away,
        _ => palette.hover,
    };
    fill(hdc, area, color);
}

/// What a row is painted with besides the state: whether the window is
/// active, the colours, and the rectangle of a selection being drawn, in the
/// row's own coordinates.
struct Paint<'a> {
    active: bool,
    palette: &'a Palette,
    band: Option<RECT>,
}

/// One row in `area` of `hdc`, its background included.
fn row(s: &mut State, rows: &Rows, hdc: HDC, row: usize, area: RECT, paint: &Paint) {
    let (active, palette) = (paint.active, paint.palette);
    fill(hdc, area, palette.background);
    let Some((index, entry)) = rows.listing.row(row) else {
        return;
    };
    let metrics = s.metrics();
    let columns = s.columns;
    let right_edge: i32 = columns.total().min(area.right);
    let whole = RECT {
        left: 0,
        right: right_edge,
        ..area
    };
    let selected = s.picker.selection.has(index);
    highlight(
        s,
        hdc,
        whole,
        selected,
        s.hover == Some(row),
        active,
        palette,
    );
    // The focus of the keyboard, on a row that is not selected (a selected
    // one shows it by its state).
    if s.picker.focus == Some(row) && active && !selected {
        // SAFETY: the DC we paint on.
        let _ = unsafe { DrawFocusRect(hdc, &whole) };
    }
    // The picture, with its badge, faded if it is what a cut would fade.
    let image = rows.image(s.hwnd, row, index, entry);
    let (overlay, faded) = rows.badge(index, entry);
    let style = ILD_TRANSPARENT.0
        | if faded { ILD_BLEND50.0 } else { 0 }
        // `INDEXTOOVERLAYMASK`: the number is in bits 8 to 11.
        | ((overlay << 8) & 0x0F00);
    let top = area.top + (area.bottom - area.top - metrics.picture) / 2;
    // SAFETY: the list's image list (never destroyed) and the DC we paint on.
    let _ = unsafe {
        ImageList_Draw(
            listimages::handle(),
            image,
            hdc,
            metrics.indent,
            top,
            IMAGE_LIST_DRAW_STYLE(style),
        )
    };
    let pad = scale(6, s.dpi);
    let cell = |left: i32, right: i32| RECT {
        left,
        right,
        ..area
    };
    let look = rows.text_look(row, true);
    let (ordinary, struck) = (rows.font, rows.struck);
    let color = look.as_ref().map_or(rows.text_color, |look| look.color);
    let color = colorref(color);
    // On the system's own selection colour, the text is the system's too.
    let color = match palette.selected_text {
        Some(text) if selected && active => text,
        _ => color,
    };
    // SAFETY: fonts of ours, alive as long as the rows.
    unsafe {
        let font = if look.as_ref().is_some_and(|look| look.struck) {
            struck
        } else {
            ordinary
        };
        SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
    }
    let units = &mut s.units;
    units.clear();
    units.extend_from_slice(rows.listing.name(index));
    let name_left = metrics.indent + metrics.picture + pad;
    text(
        hdc,
        units,
        cell(name_left, columns.width(Column::Name) - pad),
        color,
        false,
    );

    // The other columns are never struck through.
    let other = rows
        .text_look(row, false)
        .map_or(rows.text_color, |look| look.color);
    let other = colorref(other);
    let other = match palette.selected_text {
        Some(text) if selected && active => text,
        _ => other,
    };
    // SAFETY: a font of ours.
    unsafe { SelectObject(hdc, ordinary.into()) };
    let (modified, size) = (columns.left(Column::Modified), columns.left(Column::Size));
    units.clear();
    rows.push_cell(entry, COLUMN_MODIFIED, units);
    text(
        hdc,
        units,
        cell(
            modified + pad,
            modified + columns.width(Column::Modified) - pad,
        ),
        other,
        false,
    );
    units.clear();
    rows.push_cell(entry, COLUMN_SIZE, units);
    text(
        hdc,
        units,
        cell(size + pad, size + columns.width(Column::Size) - pad),
        other,
        true,
    );
    // The git column's cell: its symbols or words, over the row.
    if columns.has_git() {
        let left = columns.left(Column::Git);
        let cell = cell(left, left + columns.width(Column::Git));
        rows.draw_git(hdc, cell, row);
    }
    if let Some(band) = paint.band {
        rubber_band(hdc, band, area);
    }
}

/// A bitmap of our own in a memory DC, both freed when dropped.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Surface {
    fn new(like: HDC, width: i32, height: i32) -> Self {
        // SAFETY: a DC and a bitmap of our own, freed in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(Some(like));
            let bitmap = CreateCompatibleBitmap(like, width.max(1), height.max(1));
            let old = SelectObject(dc, bitmap.into());
            Self { dc, bitmap, old }
        }
    }

    fn copy(&self, to: HDC, x: i32, y: i32, width: i32, height: i32, from_y: i32) {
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

/// Paints what `dirty` covers of the list.
fn draw(s: &mut State, screen: HDC, dirty: RECT, active: bool) {
    if s.theme.is_invalid() {
        // SAFETY: our own window; a literal list of classes, as the common
        // controls ask for (the Explorer's, else the plain one).
        s.theme = unsafe { OpenThemeData(Some(s.hwnd), w!("Explorer::ListView;ListView")) };
    }
    let g = s.geometry();
    let palette = if s.theme.is_invalid() && !s.dark {
        system_palette()
    } else {
        palette(s.dark)
    };
    let from = dirty.top.max(g.top);
    if from >= dirty.bottom {
        return;
    }
    let shared = s.rows.clone();
    let Ok(rows) = shared.try_borrow() else {
        // The rows are being changed: what is painted next will be right.
        let area = RECT { top: from, ..dirty };
        fill(screen, area, palette.background);
        return;
    };
    let first = ((from - g.top + g.scroll) / g.row).max(0) as usize;
    let surface = Surface::new(screen, g.width, g.row);
    // A row is drawn among the columns, from their left edge: the origin of
    // its bitmap is moved by what is scrolled sideways, and the area is the part
    // of the row that shows.
    let shift = s.scroll_x;
    let area = RECT {
        left: shift,
        top: 0,
        right: shift + g.width,
        bottom: g.row,
    };
    let band = s.rubber_client();
    let mut at = first;
    let mut y = g.row_top(first);
    while y < dirty.bottom && at < s.count {
        let paint = Paint {
            active,
            palette: &palette,
            // The rectangle, as this row's bitmap sees it.
            band: band.map(|band| RECT {
                left: band.left + shift,
                top: band.top - y,
                right: band.right + shift,
                bottom: band.bottom - y,
            }),
        };
        // SAFETY: our own bitmap's DC; the origin is put back before it is copied.
        unsafe {
            let _ = SetViewportOrgEx(surface.dc, -shift, 0, None);
        }
        row(s, &rows, surface.dc, at, area, &paint);
        // SAFETY: as above.
        unsafe {
            let _ = SetViewportOrgEx(surface.dc, 0, 0, None);
        }
        // The part of a row under the header is not copied.
        let cut = (g.top - y).max(0);
        surface.copy(screen, 0, y + cut, g.width, g.row - cut, cut);
        at += 1;
        y += g.row;
    }
    // Below the last row, straight on the screen: nothing to flicker.
    if y < dirty.bottom {
        let rest = RECT {
            left: 0,
            top: y.max(g.top),
            right: g.width,
            bottom: dirty.bottom,
        };
        fill(screen, rest, palette.background);
    }
}

/// `WM_PRINTCLIENT`: the rows into `hdc`, as a screen shot or a test asks.
pub fn print(core: &Core, hdc: HDC) {
    with(core, |s| {
        let g = s.geometry();
        let all = RECT {
            left: 0,
            top: 0,
            right: g.width,
            bottom: g.height,
        };
        draw(s, hdc, all, true);
    });
}

/// `WM_PAINT`.
pub fn on_paint(hwnd: HWND, core: &Core, active: bool) {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: our own window, in its WM_PAINT.
    let screen = unsafe { BeginPaint(hwnd, &mut paint) };
    with(core, |s| draw(s, screen, paint.rcPaint, active));
    // SAFETY: ends what BeginPaint started.
    let _ = unsafe { EndPaint(hwnd, &paint) };
}
