//! Custom draw: the **content** rows, painted whole by us (question 9), with
//! the rename box moved to the name; and the look of our own headings (way C).
//!
//! Spike limits: no hover look, flat selection colours.

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawFocusRect, DrawTextW, FillRect, HDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW,
    CDRF_SKIPDEFAULT, ILD_BLEND50, ILD_TRANSPARENT, IMAGE_LIST_DRAW_STYLE, ImageList_Draw,
    LVIR_BOUNDS, LVIS_FOCUSED, LVIS_SELECTED, LVM_GETEDITCONTROL, LVM_GETITEMRECT,
    LVM_GETITEMSTATE, NMLVCUSTOMDRAW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    MoveWindow, SWP_NOMOVE, SWP_NOSIZE, WINDOWPOS, WM_WINDOWPOSCHANGING,
};
use y_plore::ui::scale;

use crate::notify::facts_line;
use crate::options::Layout;
use crate::state::{Line, Spike, send, with};

/// Where the picture and the two lines of text go in a row of `bounds`.
pub struct Places {
    pub picture: (i32, i32),
    pub name: RECT,
    pub facts: RECT,
}

pub fn places(bounds: RECT, canvas: (i32, i32), dpi: u32) -> Places {
    let left = bounds.left + scale(6, dpi);
    let top = bounds.top + (bounds.bottom - bounds.top - canvas.1) / 2;
    let text_left = left + canvas.0 + scale(10, dpi);
    let middle = (bounds.top + bounds.bottom) / 2;
    let line = scale(18, dpi);
    let text = |top: i32| RECT {
        left: text_left,
        top,
        right: bounds.right - scale(6, dpi),
        bottom: top + line,
    };
    Places {
        picture: (left, top),
        name: text(middle - line),
        facts: text(middle),
    }
}

fn bounds_of(list: HWND, at: usize) -> RECT {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    send(list, LVM_GETITEMRECT, at, &mut area as *mut _ as isize);
    area
}

fn text_at(hdc: HDC, text: &str, mut area: RECT, color: COLORREF) {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    // `DrawTextW` reads past an empty text when asked for an ellipsis.
    if units.is_empty() {
        return;
    }
    // SAFETY: the DC the control draws with; a text that is not empty.
    unsafe {
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            &mut units,
            &mut area,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

/// What one content row needs, taken out of the state: painting asks the
/// control things, and it may answer by asking us.
struct RowPaint {
    list: HWND,
    images: windows::Win32::UI::Controls::HIMAGELIST,
    canvas: (i32, i32),
    dpi: u32,
    dark: bool,
    background: COLORREF,
    text: COLORREF,
    font: windows::Win32::Graphics::Gdi::HFONT,
    bold: windows::Win32::Graphics::Gdi::HFONT,
    line: Line,
    name: String,
    facts: String,
    slot: i32,
    overlay: u32,
    cut: bool,
}

fn row_paint(s: &mut Spike, at: usize) -> Option<RowPaint> {
    let line = *s.lines.get(at)?;
    let (name, facts, icon, (overlay, cut)) = match line {
        Line::Item(row) => {
            let data = &s.rows[row];
            (data.text(), facts_line(data), Some(data.icon), s.marks(row))
        }
        Line::Heading(section) => {
            let section = &s.sections.list[section];
            let title = format!("{} ({})", section.title, section.count);
            (title, String::new(), None, (0, false))
        }
    };
    let (background, text) = s.colors();
    let images = s.images.as_mut()?;
    let slot = icon.map_or(-1, |icon| images.slot(icon));
    Some(RowPaint {
        list: s.list,
        images: images.list,
        canvas: (images.width, images.height),
        dpi: s.dpi,
        dark: s.options.dark,
        background,
        text,
        font: s.font,
        bold: s.bold,
        line,
        name,
        facts,
        slot,
        overlay,
        cut,
    })
}

fn paint_row(hdc: HDC, at: usize, row: &RowPaint) {
    let bounds = bounds_of(row.list, at);
    let state = send(
        row.list,
        LVM_GETITEMSTATE,
        at,
        (LVIS_SELECTED.0 | LVIS_FOCUSED.0) as isize,
    ) as u32;
    // SAFETY: only asks which window has the keyboard.
    let active = unsafe { GetFocus() } == row.list;
    let fill = if state & LVIS_SELECTED.0 == 0 {
        row.background
    } else {
        match (row.dark, active) {
            (false, true) => COLORREF(0x00FF_E8CC),
            (false, false) => COLORREF(0x00E5_E5E5),
            (true, true) => COLORREF(0x0070_4A26),
            (true, false) => COLORREF(0x0044_4444),
        }
    };
    // SAFETY: the DC the control draws with; a brush made and freed here.
    unsafe {
        let brush = CreateSolidBrush(fill);
        FillRect(hdc, &bounds, brush);
        let _ = DeleteObject(brush.into());
        SetBkMode(hdc, TRANSPARENT);
        SelectObject(hdc, row.bold.into());
    }
    if let Line::Heading(_) = row.line {
        text_at(hdc, &row.name, bounds, row.text);
        return;
    }
    let where_to = places(bounds, row.canvas, row.dpi);
    let mut style = ILD_TRANSPARENT.0 | (row.overlay << 8);
    if row.cut {
        style |= ILD_BLEND50.0;
    }
    // SAFETY: our own image list and the DC.
    let _ = unsafe {
        ImageList_Draw(
            row.images,
            row.slot,
            hdc,
            where_to.picture.0,
            where_to.picture.1,
            IMAGE_LIST_DRAW_STYLE(style),
        )
    };
    text_at(hdc, &row.name, where_to.name, row.text);
    // SAFETY: our own font.
    unsafe { SelectObject(hdc, row.font.into()) };
    let dimmed = COLORREF(if row.dark { 0x00A0_A0A0 } else { 0x0070_7070 });
    text_at(hdc, &row.facts, where_to.facts, dimmed);
    if state & LVIS_FOCUSED.0 != 0 && active {
        // SAFETY: the DC, a rectangle of ours.
        let _ = unsafe { DrawFocusRect(hdc, &bounds) };
    }
}

/// `NM_CUSTOMDRAW` of the list.
pub fn on_custom_draw(lparam: LPARAM) -> LRESULT {
    // SAFETY: a list view sends an NMLVCUSTOMDRAW with this code.
    let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
    let stage = draw.nmcd.dwDrawStage;
    if stage == CDDS_PREPAINT {
        return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
    }
    if stage != CDDS_ITEMPREPAINT {
        return LRESULT(CDRF_DODEFAULT as isize);
    }
    let at = draw.nmcd.dwItemSpec;
    let Some((layout, heading, bold, text)) = with(|s| {
        let heading = matches!(s.lines.get(at), Some(Line::Heading(_)));
        (s.options.layout, heading, s.bold, s.colors().1)
    }) else {
        return LRESULT(CDRF_DODEFAULT as isize);
    };
    if layout == Layout::Content {
        if let Some(row) = with(|s| row_paint(s, at)).flatten() {
            paint_row(draw.nmcd.hdc, at, &row);
            return LRESULT(CDRF_SKIPDEFAULT as isize);
        }
    } else if heading {
        // SAFETY: the DC the control draws with, our own font.
        unsafe { SelectObject(draw.nmcd.hdc, bold.into()) };
        draw.clrText = text;
        return LRESULT(CDRF_NEWFONT as isize);
    }
    LRESULT(CDRF_DODEFAULT as isize)
}

thread_local! {
    /// Where the rename box is to stay, while it is open on a content row.
    static BOX: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
}

/// Keeps the control from putting the box back where details would have it.
unsafe extern "system" fn edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING {
        // SAFETY: this message carries a WINDOWPOS.
        let place = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
        let wanted = BOX.get();
        if !place.flags.contains(SWP_NOMOVE) {
            (place.x, place.y) = (wanted.left, wanted.top);
        }
        if !place.flags.contains(SWP_NOSIZE) {
            place.cx = wanted.right - wanted.left;
            place.cy = wanted.bottom - wanted.top;
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// A rename has started on `at`: in a content row, the box goes on the name.
pub fn place_edit_box(at: usize) {
    let Some((list, layout, canvas, dpi)) = with(|s| {
        let canvas = s.images.as_ref().map_or((16, 16), |i| (i.width, i.height));
        (s.list, s.options.layout, canvas, s.dpi)
    }) else {
        return;
    };
    if layout != Layout::Content {
        return;
    }
    let name = places(bounds_of(list, at), canvas, dpi).name;
    let edit = HWND(send(list, LVM_GETEDITCONTROL, 0, 0) as _);
    if edit.is_invalid() {
        return;
    }
    BOX.set(name);
    // SAFETY: the control's own edit box, and a procedure that outlives it.
    unsafe {
        let _ = SetWindowSubclass(edit, Some(edit_subclass), 1, 0);
        let _ = MoveWindow(
            edit,
            name.left,
            name.top,
            name.right - name.left,
            name.bottom - name.top,
            true,
        );
    }
}
