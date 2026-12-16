//! Painting. **One row high**: one bitmap, drawn into and copied to the
//! screen row after row, made for the paint and freed after it (S19: this is
//! what keeps the list within a megabyte of today's). A row is painted
//! without allocating: its texts go through one buffer. The grid is painted
//! the same way, **one lane high**: a lane's cells into the bitmap, then the
//! lane to the screen; the list **one column wide**.
//!
//! What a row shows is asked of the shared rows ([`Rows`]); the looks copy
//! Windows' list view (selection, hover, spacing).

use crate::controls::text::scale;
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_OVER, AlphaBlend, BLENDFUNCTION, BeginPaint, BitBlt, COLOR_3DLIGHT, COLOR_BTNFACE,
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateSolidBrush, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject, DrawFocusRect, DrawTextW,
    EndPaint, FillRect, FrameRect, GetSysColor, HBITMAP, HDC, HFONT, HGDIOBJ, InvalidateRect,
    PAINTSTRUCT, SRCCOPY, SelectObject, SetBkMode, SetTextColor, SetViewportOrgEx, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    DrawThemeBackground, ILD_BLEND50, ILD_TRANSPARENT, IMAGE_LIST_DRAW_STYLE, ImageList_Draw,
    LISS_HOT, LISS_HOTSELECTED, LISS_SELECTED, LISS_SELECTEDNOTFOCUS, LVP_LISTITEM, OpenThemeData,
};
use windows::core::w;
use y_core::gdi::{MemoryDc, Owned};

use super::columns::Column;
use super::{Core, GRID_GAP, State, with};
use crate::list::marks::{Bar, MarkColor, MarkIcon, MarkStyle};
use crate::look::Catalog;

use crate::controls::paint::colorref;
use crate::icons::listimages;
use crate::list::clipmarks::{self, Kind};
use crate::list::controller::rows::{Rows, colors};
use crate::look::looks;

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
    /// The mark of a file cut or copied: the accent colour, as the tabs'.
    mark: COLORREF,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: colors(true).0,
            hover: rgb(0x2F_2F2F),
            selected: rgb(0x40_4040),
            selected_away: rgb(0x35_3535),
            selected_text: None,
            mark: rgb(0x4C_C2FF),
        }
    } else {
        Palette {
            background: colors(false).0,
            hover: rgb(0xE5_F3FF),
            selected: rgb(0xCC_E8FF),
            selected_away: rgb(0xD9_D9D9),
            selected_text: None,
            mark: rgb(0x00_67C0),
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
        mark: sys(COLOR_HIGHLIGHT),
    }
}

fn fill(hdc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: a brush of ours, deleted on drop.
    unsafe {
        let brush = Owned::new(CreateSolidBrush(color));
        FillRect(hdc, &area, *brush);
    }
}

fn frame(hdc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: a brush of ours, deleted on drop.
    unsafe {
        let brush = Owned::new(CreateSolidBrush(color));
        FrameRect(hdc, &area, *brush);
    }
}

/// `color` laid over `area` with `alpha` of 255: what is under it shows.
fn blend(hdc: HDC, area: RECT, color: COLORREF, alpha: u8) {
    let Some(source) = MemoryDc::new(Some(hdc)) else {
        return;
    };
    // SAFETY: a 1x1 bitmap of ours, deleted on drop (after it is selected
    // out, as the DC is dropped after it).
    let bitmap = unsafe { Owned::new(CreateCompatibleBitmap(hdc, 1, 1)) };
    let _selected = source.select(*bitmap);
    fill(
        source.handle(),
        RECT {
            left: 0,
            top: 0,
            right: 1,
            bottom: 1,
        },
        color,
    );
    let function = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: 0,
    };
    // SAFETY: the DC painted on and a DC of ours, the bitmap selected in it.
    let _ = unsafe {
        AlphaBlend(
            hdc,
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            source.handle(),
            0,
            0,
            1,
            1,
            function,
        )
    };
}

/// The rectangle of a selection being drawn, over a row: a translucent fill
/// and a frame of the system's highlight colour. `band` is in the row's own
/// coordinates; what is outside the row's bitmap is cut by it.
fn rubber_band(hdc: HDC, band: RECT, area: RECT) {
    if band.bottom <= area.top || band.top >= area.bottom {
        return;
    }
    // SAFETY: a plain query.
    let color = COLORREF(unsafe { GetSysColor(COLOR_HIGHLIGHT) });
    blend(hdc, band, color, 70);
    frame(hdc, band, color);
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
/// the visual style of the list view, as Windows' list view draws it (in light and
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

/// A mark of a file cut or copied (`clipmarks`) as it is drawn: `<marks>`
/// with its colours found, once per paint. By default a bar at the row's left
/// edge, dashed for a cut: not the faded picture Explorer gives a cut file,
/// which looks like a hidden one (that is `style="explorer"`).
struct MarkLook {
    bar: Bar,
    bar_color: COLORREF,
    /// The see-through fill, and its alpha of 255.
    tint: Option<(COLORREF, u8)>,
    /// The name's colour.
    text: Option<COLORREF>,
    icon: MarkIcon,
}

impl MarkLook {
    /// `style`'s colours: the accent is the palette's; a name of `<colors>`
    /// for the theme, the accent if the catalog has not it. With the system's
    /// colours (high contrast), the user's are not used: the bar and the fill
    /// take the system's highlight, the name keeps its colour.
    fn of(style: &MarkStyle, palette: &Palette, dark: bool, catalog: &Catalog) -> Self {
        let system = palette.selected_text.is_some();
        let color = |color: &MarkColor| match color {
            _ if system => palette.mark,
            MarkColor::Accent => palette.mark,
            MarkColor::Named(name) => catalog
                .color(name)
                .map_or(palette.mark, |c| rgb(c.rgb(dark))),
        };
        Self {
            bar: style.bar,
            bar_color: color(&style.color),
            tint: style
                .background
                .as_ref()
                .map(|c| (color(c), (u32::from(style.opacity) * 255 / 100) as u8)),
            text: style.text.as_ref().filter(|_| !system).map(color),
            icon: style.icon,
        }
    }
}

/// The bar of a mark at the row's left edge, before the picture: whole,
/// dashed or dotted.
fn clip_bar(hdc: HDC, area: RECT, bar: Bar, color: COLORREF, dpi: u32) {
    let left = area.left.max(0) + scale(1, dpi);
    let width = scale(2, dpi).max(2);
    let piece = |top: i32, bottom: i32| RECT {
        left,
        top,
        right: left + width,
        bottom,
    };
    let (top, bottom) = (area.top + scale(2, dpi), area.bottom - scale(2, dpi));
    let (on, off) = match bar {
        Bar::None => return,
        Bar::Solid => return fill(hdc, piece(top, bottom), color),
        Bar::Dashed => (scale(3, dpi).max(2), scale(3, dpi).max(2)),
        Bar::Dotted => (width, width),
    };
    let mut y = top;
    while y < bottom {
        fill(hdc, piece(y, (y + on).min(bottom)), color);
        y += on + off;
    }
}

/// What a row is painted with besides the state: whether the window is
/// active, the colours, and the rectangle of a selection being drawn, in the
/// row's own coordinates.
struct Paint<'a> {
    active: bool,
    palette: &'a Palette,
    band: Option<RECT>,
    /// How a cut and a copied file are marked.
    marks: &'a [MarkLook; 2],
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
    // The folder a drop would go into looks selected and hot, as in Explorer.
    let dropping = s.drop == Some(row);
    highlight(
        s,
        hdc,
        whole,
        selected || dropping,
        s.hover == Some(row) || dropping,
        active || dropping,
        palette,
    );
    // The focus of the keyboard, on a row that is not selected (a selected
    // one shows it by its state).
    if s.picker.focus == Some(row) && active && !selected {
        // SAFETY: the DC we paint on.
        let _ = unsafe { DrawFocusRect(hdc, &whole) };
    }
    let mark = marked(s, rows, hdc, (index, entry), whole, area, paint, selected);
    let top = area.top + (area.bottom - area.top - metrics.picture) / 2;
    picture(
        s,
        rows,
        hdc,
        (row, index, entry),
        mark,
        (metrics.indent, top),
    );
    let pad = scale(6, s.dpi);
    let cell = |left: i32, right: i32| RECT {
        left,
        right,
        ..area
    };
    let (color, _) = name_look(rows, row, mark, palette, selected && active, hdc);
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

    let lit = selected && active;
    detail_cells(s, rows, hdc, (row, entry), area, palette, lit);
    if let Some(band) = paint.band {
        rubber_band(hdc, band, area);
    }
}

/// The details' cells after the name: modified and size (never struck
/// through), and git's. `lit`: the row is selected in the active list.
fn detail_cells(
    s: &mut State,
    rows: &Rows,
    hdc: HDC,
    (row, entry): (usize, &crate::list::read::Entry),
    area: RECT,
    palette: &Palette,
    lit: bool,
) {
    let columns = s.columns;
    let pad = scale(6, s.dpi);
    let cell = |left: i32, right: i32| RECT {
        left,
        right,
        ..area
    };
    let ordinary = rows.font;
    let units = &mut s.units;
    // The other columns are never struck through.
    let other = rows
        .text_look(row, false)
        .map_or(rows.text_color, |look| look.color);
    let other = colorref(other);
    let other = match palette.selected_text {
        Some(text) if lit => text,
        _ => other,
    };
    // SAFETY: a font of ours.
    unsafe { SelectObject(hdc, ordinary.into()) };
    let (modified, size) = (columns.left(Column::Modified), columns.left(Column::Size));
    units.clear();
    rows.push_cell(entry, Column::Modified, units);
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
    rows.push_cell(entry, Column::Size, units);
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
}

/// An item of the listing, as a row gives it: its entry's number and the
/// entry.
type Item<'a> = (usize, &'a crate::list::read::Entry);

/// A file cut or copied (never a deleted row: it is not on the clipboard), as
/// `<marks>` says: a fill over the item (`whole`), a bar at the left of
/// `area`. Its look, for the picture and the name.
#[allow(clippy::too_many_arguments)]
fn marked<'a>(
    s: &State,
    rows: &Rows,
    hdc: HDC,
    (index, entry): Item,
    whole: RECT,
    area: RECT,
    paint: &Paint<'a>,
    selected: bool,
) -> Option<&'a MarkLook> {
    let mark = (!entry.ghost)
        .then(|| clipmarks::of(&rows.dir, rows.listing.name(index)))
        .flatten()
        .map(|kind| &paint.marks[usize::from(kind == Kind::Copied)])?;
    if let Some((color, alpha)) = mark.tint {
        blend(hdc, whole, color, alpha);
    }
    let color = match paint.palette.selected_text {
        Some(text) if selected && paint.active => text,
        _ => mark.bar_color,
    };
    clip_bar(hdc, area, mark.bar, color, s.dpi);
    Some(mark)
}

/// The picture of the item at `row`, with its badge, faded if it is what a
/// cut would fade, its top left corner at `at`.
fn picture(
    s: &State,
    rows: &Rows,
    hdc: HDC,
    (row, index, entry): (usize, usize, &crate::list::read::Entry),
    mark: Option<&MarkLook>,
    at: (i32, i32),
) {
    let mut image = rows.image(s.hwnd, row, index, entry);
    let (overlay, mut faded) = rows.badge(index, entry);
    match mark.map(|mark| mark.icon) {
        Some(MarkIcon::Faded) => faded = true,
        Some(MarkIcon::Own) => image = listimages::faded(rows.pixels, image),
        _ => {}
    }
    let style = ILD_TRANSPARENT.0
        | if faded { ILD_BLEND50.0 } else { 0 }
        // `INDEXTOOVERLAYMASK`: the number is in bits 8 to 11.
        | ((overlay << 8) & 0x0F00);
    // SAFETY: the list's image list (alive while the rows hold its size) and
    // the DC we paint on.
    let _ = unsafe {
        ImageList_Draw(
            listimages::handle(rows.pixels),
            image,
            hdc,
            at.0,
            at.1,
            IMAGE_LIST_DRAW_STYLE(style),
        )
    };
}

/// The name's colour (git's, a mark's, the selection's in high contrast) and
/// font (struck for a deleted item), the font selected into `hdc`.
fn name_look(
    rows: &Rows,
    row: usize,
    mark: Option<&MarkLook>,
    palette: &Palette,
    selected_active: bool,
    hdc: HDC,
) -> (COLORREF, HFONT) {
    let look = rows.text_look(row, true);
    let color = look.as_ref().map_or(rows.text_color, |look| look.color);
    // A mark's colour wins over git's.
    let color = mark.and_then(|mark| mark.text).unwrap_or(colorref(color));
    // On the system's own selection colour, the text is the system's too.
    let color = match palette.selected_text {
        Some(text) if selected_active => text,
        _ => color,
    };
    let font = if look.as_ref().is_some_and(|look| look.struck) {
        rows.struck
    } else {
        rows.font
    };
    // SAFETY: fonts of ours, alive as long as the rows.
    unsafe {
        SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
    }
    (color, font)
}

/// A grid's cell, `cell` of the lane's bitmap: its state, the picture, the
/// name under it on two lines, centred, cut with an ellipsis.
fn tile(s: &mut State, rows: &Rows, hdc: HDC, row: usize, cell: RECT, paint: &Paint) {
    let Some((index, entry)) = rows.listing.row(row) else {
        return;
    };
    let (active, palette) = (paint.active, paint.palette);
    let one = scale(1, s.dpi);
    let body = RECT {
        left: cell.left + one,
        top: cell.top + one,
        right: cell.right - one,
        bottom: cell.bottom - one,
    };
    let selected = s.picker.selection.has(index);
    let dropping = s.drop == Some(row);
    highlight(
        s,
        hdc,
        body,
        selected || dropping,
        s.hover == Some(row) || dropping,
        active || dropping,
        palette,
    );
    if s.picker.focus == Some(row) && active && !selected {
        // SAFETY: the DC we paint on.
        let _ = unsafe { DrawFocusRect(hdc, &body) };
    }
    let mark = marked(s, rows, hdc, (index, entry), body, body, paint, selected);
    let at = s.grid_picture(cell);
    picture(s, rows, hdc, (row, index, entry), mark, (at.left, at.top));
    let (color, _) = name_look(rows, row, mark, palette, selected && active, hdc);
    let mut label = s.grid_label(cell);
    let units = &mut s.units;
    units.clear();
    units.extend_from_slice(rows.listing.name(index));
    if units.is_empty() || label.right <= label.left {
        return;
    }
    // SAFETY: the DC we paint on, the name's font selected; a text not empty.
    unsafe {
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            units,
            &mut label,
            DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

/// The colour of the content rows' second lines and labels, and of the thin
/// line between rows (S18's, after Explorer's).
fn dimmed(dark: bool) -> (COLORREF, COLORREF) {
    if dark {
        (rgb(0xC4_C4C4), rgb(0x33_3333))
    } else {
        (rgb(0x5C_5C5C), rgb(0xE5_E5E5))
    }
}

/// `label` then `value` into `units`.
fn labelled(units: &mut Vec<u16>, label: &str, value: impl FnOnce(&mut Vec<u16>)) {
    units.clear();
    units.extend(label.encode_utf16());
    let before = units.len();
    value(units);
    if units.len() == before {
        units.clear();
    }
}

/// A content row, `area` of the row's bitmap: the picture, the name large
/// with its type (and git's words) under it, and at the right, at the same
/// place in every row, the date and the size, labelled. A thin line under it,
/// inset at both ends, but under a highlighted row and the last.
fn content_row(s: &mut State, rows: &Rows, hdc: HDC, row: usize, area: RECT, paint: &Paint) {
    let (active, palette) = (paint.active, paint.palette);
    fill(hdc, area, palette.background);
    let Some((index, entry)) = rows.listing.row(row) else {
        return;
    };
    let places = s.content_places(area);
    let whole = RECT {
        left: places.highlight.0,
        right: places.highlight.1,
        ..area
    };
    let selected = s.picker.selection.has(index);
    let dropping = s.drop == Some(row);
    let hot = s.hover == Some(row) || dropping;
    highlight(
        s,
        hdc,
        whole,
        selected || dropping,
        hot,
        active || dropping,
        palette,
    );
    if s.picker.focus == Some(row) && active && !selected {
        // SAFETY: the DC we paint on.
        let _ = unsafe { DrawFocusRect(hdc, &whole) };
    }
    let (dim, rule) = dimmed(s.dark);
    if !selected && !hot && row + 1 < s.count {
        let line = RECT {
            left: places.highlight.0,
            top: area.bottom - 1,
            right: places.highlight.1,
            bottom: area.bottom,
        };
        fill(hdc, line, rule);
    }
    let mark = marked(s, rows, hdc, (index, entry), whole, whole, paint, selected);
    let metrics = s.metrics();
    let top = area.top + (area.bottom - area.top - metrics.picture) / 2;
    picture(
        s,
        rows,
        hdc,
        (row, index, entry),
        mark,
        (places.picture, top),
    );
    let (color, font) = name_look(rows, row, mark, palette, selected && active, hdc);
    let large = if font == rows.struck {
        s.large.struck
    } else {
        s.large.plain
    };
    let dim = match palette.selected_text {
        Some(text) if selected && active => text,
        _ => dim,
    };
    // SAFETY: a font of ours, alive as long as the list.
    unsafe { SelectObject(hdc, large.into()) };
    let folder = entry.is_dir();
    let mut units = std::mem::take(&mut s.units);
    units.clear();
    units.extend_from_slice(rows.listing.name(index));
    text(hdc, &mut units, places.name, color, false);
    // SAFETY: as above.
    unsafe { SelectObject(hdc, rows.font.into()) };
    // Under the name: the type (a folder says none), then git's words.
    units.clear();
    if !folder && !entry.ghost {
        let name = rows.name(index);
        let kind = crate::icons::system::type_name(&name, false);
        if !kind.is_empty() {
            units.extend("Type: ".encode_utf16());
            units.extend(kind.encode_utf16());
        }
    }
    let git = rows.git_text(index);
    if !git.is_empty() {
        if !units.is_empty() {
            units.extend("  ·  ".encode_utf16());
        }
        units.extend(git.encode_utf16());
    }
    text(hdc, &mut units, places.second, dim, false);
    labelled(&mut units, "Date modified: ", |out| {
        rows.push_cell(entry, Column::Modified, out)
    });
    text(hdc, &mut units, places.right_first, dim, false);
    labelled(&mut units, "Size: ", |out| {
        rows.push_cell(entry, Column::Size, out)
    });
    text(hdc, &mut units, places.right_second, dim, false);
    s.units = units;
    if let Some(band) = paint.band {
        rubber_band(hdc, band, area);
    }
}

/// An item of the list, `area` of its column's bitmap: as a row of details
/// with its name alone.
fn list_item(s: &mut State, rows: &Rows, hdc: HDC, row: usize, area: RECT, paint: &Paint) {
    let Some((index, entry)) = rows.listing.row(row) else {
        return;
    };
    let (active, palette) = (paint.active, paint.palette);
    let px = |value| scale(value, s.dpi);
    let whole = RECT {
        left: area.left + px(2),
        right: area.right - px(4),
        ..area
    };
    let selected = s.picker.selection.has(index);
    let dropping = s.drop == Some(row);
    highlight(
        s,
        hdc,
        whole,
        selected || dropping,
        s.hover == Some(row) || dropping,
        active || dropping,
        palette,
    );
    if s.picker.focus == Some(row) && active && !selected {
        // SAFETY: the DC we paint on.
        let _ = unsafe { DrawFocusRect(hdc, &whole) };
    }
    let mark = marked(s, rows, hdc, (index, entry), whole, whole, paint, selected);
    let metrics = s.metrics();
    let top = area.top + (area.bottom - area.top - metrics.picture) / 2;
    let left = area.left + metrics.indent;
    picture(s, rows, hdc, (row, index, entry), mark, (left, top));
    let (color, _) = name_look(rows, row, mark, palette, selected && active, hdc);
    let name = RECT {
        left: left + metrics.picture + px(6),
        right: area.right - px(6),
        ..area
    };
    let units = &mut s.units;
    units.clear();
    units.extend_from_slice(rows.listing.name(index));
    text(hdc, units, name, color, false);
}

/// Paints what `dirty` covers of the list, column by column: a column into
/// one bitmap, then to the screen.
#[allow(clippy::too_many_arguments)]
fn draw_list(
    s: &mut State,
    rows: &Rows,
    screen: HDC,
    dirty: RECT,
    active: bool,
    palette: &Palette,
    marks: &[MarkLook; 2],
) {
    let g = s.geometry();
    let (per, width) = (g.per_lane(), g.list.unwrap_or(1));
    let surface = Surface::new(screen, width, g.height);
    let column = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: g.height,
    };
    let band = s.rubber_client();
    let paint = Paint {
        active,
        palette,
        marks,
        band: None,
    };
    let mut first = g.shown().start;
    let mut x = 0;
    while first < s.count {
        let Some(cell) = g.cell(first) else {
            break;
        };
        x = cell.left;
        if x >= dirty.right {
            break;
        }
        if x + width > dirty.left {
            fill(surface.dc, column, palette.background);
            for item in first..(first + per).min(s.count) {
                if let Some(cell) = g.cell(item) {
                    let area = RECT {
                        left: 0,
                        right: width,
                        ..cell
                    };
                    list_item(s, rows, surface.dc, item, area, &paint);
                }
            }
            if let Some(band) = band {
                let band = RECT {
                    left: band.left - x,
                    right: band.right - x,
                    ..band
                };
                rubber_band(surface.dc, band, column);
            }
            surface.copy(screen, x, 0, width, g.height, 0);
        }
        first += per;
        x += width;
    }
    // Right of the last column.
    if x < dirty.right {
        let rest = RECT {
            left: x.max(dirty.left),
            top: dirty.top,
            right: dirty.right,
            bottom: dirty.bottom,
        };
        fill(screen, rest, palette.background);
    }
}

/// Paints what `dirty` covers of the grid, lane by lane.
#[allow(clippy::too_many_arguments)]
fn draw_grid(
    s: &mut State,
    rows: &Rows,
    screen: HDC,
    dirty: RECT,
    active: bool,
    palette: &Palette,
    marks: &[MarkLook; 2],
) {
    let g = s.geometry();
    let per = g.per_lane();
    let surface = Surface::new(screen, g.width, g.row);
    let lane = RECT {
        left: 0,
        top: 0,
        right: g.width,
        bottom: g.row,
    };
    let band = s.rubber_client();
    let mut first = g.shown().start;
    // Where the first lane goes, so that with no item at all the whole view
    // is still filled below: nothing else erases what was there.
    let mut y = g.row_top(first);
    while first < s.count {
        y = g.row_top(first);
        if y >= dirty.bottom {
            break;
        }
        let paint = Paint {
            active,
            palette,
            marks,
            band: None,
        };
        if y + g.row > dirty.top {
            fill(surface.dc, lane, palette.background);
            for item in first..(first + per).min(s.count) {
                if let Some(cell) = g.cell(item) {
                    let cell = RECT {
                        top: 0,
                        bottom: g.row,
                        ..cell
                    };
                    tile(s, rows, surface.dc, item, cell, &paint);
                }
            }
            if let Some(band) = band {
                let band = RECT {
                    top: band.top - y,
                    bottom: band.bottom - y,
                    ..band
                };
                rubber_band(surface.dc, band, lane);
            }
            surface.copy(screen, 0, y, g.width, g.row, 0);
        }
        first += per;
        y += g.row;
    }
    if y < dirty.bottom {
        let rest = RECT {
            left: 0,
            top: y.max(0),
            right: g.width,
            bottom: dirty.bottom,
        };
        fill(screen, rest, palette.background);
    }
    let opened = s.opening(rows, surface.dc);
    if let Some((row, area)) = opened {
        open_name(s, rows, screen, row, area, active, palette);
    }
    if opened != s.opened {
        // Where it was, and where it is now (this paint may not cover all
        // of it): painted again.
        for (_, area) in [s.opened, opened].into_iter().flatten() {
            // SAFETY: our own window.
            let _ = unsafe { InvalidateRect(Some(s.hwnd), Some(&area), false) };
        }
        s.opened = opened;
    }
}

/// The grid's focused name, whole, over the cells below its own (`area`,
/// client): the selection's colour behind it, the name centred, line after
/// line. A cut mark's colour is not shown there.
fn open_name(
    s: &State,
    rows: &Rows,
    screen: HDC,
    row: usize,
    area: RECT,
    active: bool,
    palette: &Palette,
) {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let surface = Surface::new(screen, width, height);
    let local = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    fill(surface.dc, local, palette.background);
    highlight(
        s,
        surface.dc,
        local,
        true,
        s.hover == Some(row),
        active,
        palette,
    );
    let (color, _) = name_look(rows, row, None, palette, active, surface.dc);
    let Some((index, _)) = rows.listing.row(row) else {
        return;
    };
    let mut name = rows.listing.name(index).to_vec();
    let pad = scale(GRID_GAP, s.dpi);
    let mut text = RECT {
        left: pad,
        top: pad,
        right: width - pad,
        bottom: height,
    };
    // SAFETY: the DC we paint on, the name's font selected; a text not empty
    // (an empty name opens nothing).
    unsafe {
        SetTextColor(surface.dc, color);
        DrawTextW(
            surface.dc,
            &mut name,
            &mut text,
            DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    surface.copy(screen, area.left, area.top, width, height, 0);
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
    let (style, catalog) = (clipmarks::style(), looks::catalog());
    let marks = [
        MarkLook::of(&style.cut, &palette, s.dark, &catalog),
        MarkLook::of(&style.copied, &palette, s.dark, &catalog),
    ];
    if s.list() {
        draw_list(s, &rows, screen, dirty, active, &palette, &marks);
        return;
    }
    if s.grid() {
        draw_grid(s, &rows, screen, dirty, active, &palette, &marks);
        return;
    }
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
            marks: &marks,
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
        if s.content() {
            content_row(s, &rows, surface.dc, at, area, &paint);
        } else {
            row(s, &rows, surface.dc, at, area, &paint);
        }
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
