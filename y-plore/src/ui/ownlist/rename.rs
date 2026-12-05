//! The rename box: an edit control over the name it replaces, placed so that
//! **the first letter lands on the name's first letter** (S18's approved
//! placement), as wide as the text typed. In the grid it is **centred on the
//! cell, on the name's first line**, and may grow to twice the cell's width:
//! S18's box had the name's lines, but only a single-line box shows the error
//! tip (below), so the grid's keeps one line and scrolls a long name.
//!
//! It is a **single-line** edit control: only that kind shows the error tip
//! (`EM_SHOWBALLOONTIP`, `ui/rename.rs`) the app shows when a name is refused.
//! The view puts that subclass on it (it checks the characters and Enter
//! against the folder's names); this file's own subclass is behind it:
//!
//! * Enter ends the box **with** the name typed, Esc **without**, and so does
//!   the box losing the keyboard (a click elsewhere), as Explorer's does. What
//!   is typed is then the view's to check: it renames, or does nothing.
//! * Ending is told to the view by [`Notice::EditEnded`]; **a box the view
//!   ends itself** (the row moved, another folder) is taken away without a
//!   word ([`cancel`]).
//!
//! The box is of the item (its entry and the listing it was made in), not of a
//! row number: it follows the item when the rows scroll, and ends silently if
//! the item is no longer there.

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, GetDC, GetTextExtentPoint32W, HBRUSH, HDC, ReleaseDC, SelectObject,
    SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{EM_POSFROMCHAR, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, ES_AUTOHSCROLL, ES_CENTER, GetWindowTextLengthW,
    GetWindowTextW, MoveWindow, SendMessageW, SetWindowTextW, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CHAR, WM_KEYDOWN, WM_KILLFOCUS, WM_NCDESTROY, WM_SETFONT, WS_BORDER, WS_CHILD, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};
use y_plore::controls::text::{scale, wide};

use super::{Core, notify, show_row, with};
use crate::ui::view::control::Notice;
use crate::ui::view::rows::colors as list_colors;

/// Sets the room left and right of the text; the `windows` crate has no name
/// for it.
const EM_SETMARGINS: u32 = 0x00D3;
const EC_MARGINS: usize = 0x3; // EC_LEFTMARGIN | EC_RIGHTMARGIN
/// The border `WS_BORDER` draws.
const BORDER: i32 = 1;

/// The box, in the window's state.
pub struct Edit {
    pub hwnd: HWND,
    /// The item it is for, and the listing that item is of.
    entry: usize,
    generation: u64,
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own edit control; what is pointed to lives over the call.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn text_of(edit: HWND) -> String {
    // SAFETY: our own edit control, and a buffer of the length it says.
    unsafe {
        let length = GetWindowTextLengthW(edit).max(0) as usize;
        let mut units = vec![0u16; length + 1];
        let got = GetWindowTextW(edit, &mut units).max(0) as usize;
        String::from_utf16_lossy(&units[..got])
    }
}

/// The width of `text` in the font of `edit`.
pub(super) fn width_of(edit: HWND, font: windows::Win32::Graphics::Gdi::HFONT, text: &str) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: the DC of our own control, given back at once with its font put back.
    unsafe {
        let dc = GetDC(Some(edit));
        let old = SelectObject(dc, font.into());
        let _ = GetTextExtentPoint32W(dc, &units, &mut size);
        SelectObject(dc, old);
        ReleaseDC(Some(edit), dc);
    }
    size.cx
}

/// How many lines `text` takes in `font`, broken at words to `width` pixels
/// as the grid writes its names.
pub(super) fn lines_of(
    edit: HWND,
    font: windows::Win32::Graphics::Gdi::HFONT,
    text: &str,
    width: i32,
) -> i32 {
    use windows::Win32::Graphics::Gdi::{
        DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_NOPREFIX, DT_WORDBREAK, DrawTextW,
        GetTextMetricsW, TEXTMETRICW,
    };
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() || width <= 0 {
        return 1;
    }
    let mut area = windows::Win32::Foundation::RECT {
        right: width,
        ..Default::default()
    };
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: the DC of our own control, given back at once with its font put back.
    unsafe {
        let dc = GetDC(Some(edit));
        let old = SelectObject(dc, font.into());
        let _ = GetTextMetricsW(dc, &mut metrics);
        DrawTextW(
            dc,
            &mut units,
            &mut area,
            DT_CALCRECT | DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(Some(edit), dc);
    }
    (area.bottom / metrics.tmHeight.max(1)).max(1)
}

/// The subclass of the box: it ends it. `core` is the list's, in a box the
/// subclass frees with the control.
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    core: usize,
) -> LRESULT {
    // SAFETY: made by `Box::into_raw` in `start`, freed once, below.
    let core = unsafe { &*(core as *const Core) };
    let key = wparam.0 as u16;
    if msg == WM_KEYDOWN && key == VK_RETURN.0 {
        finish(core, hwnd, true);
        return LRESULT(0);
    }
    if msg == WM_KEYDOWN && key == VK_ESCAPE.0 {
        finish(core, hwnd, false);
        return LRESULT(0);
    }
    // Their characters would beep, or put a second line in the name.
    if msg == WM_CHAR && matches!(wparam.0, 10 | 13 | 27) {
        return LRESULT(0);
    }
    if msg == WM_KILLFOCUS {
        // A click elsewhere: what is typed is the name asked for.
        finish(core, hwnd, true);
    }
    if msg == WM_NCDESTROY {
        // SAFETY: the box the control was given, taken back once, here.
        drop(unsafe { Box::from_raw(core as *const Core as *mut Core) });
        // SAFETY: our own subclass, on the control that is going.
        let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass), id) };
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// The box ends: with the name typed (`commit`) or without. The state lets go
/// of it first, so that it ends once, whatever follows (destroying a control
/// that has the keyboard says it lost it).
fn finish(core: &Core, hwnd: HWND, commit: bool) {
    let Some(Some((list, parent))) = with(core, |s| {
        let ours = s.edit.as_ref().is_some_and(|edit| edit.hwnd == hwnd);
        ours.then(|| {
            s.edit = None;
            (s.hwnd, s.parent)
        })
    }) else {
        return;
    };
    let typed = commit.then(|| text_of(hwnd));
    // SAFETY: our own box, which the state no longer holds, and our list.
    unsafe {
        let _ = DestroyWindow(hwnd);
        // The keyboard goes back to the list, whatever ended the box (but a
        // click on another window keeps what it took).
        if commit && typed.is_some() {
            let _ = SetFocus(Some(list));
        }
    }
    notify(list, parent, Notice::EditEnded(typed));
}

/// Takes the box away without a word (the view ended the edit, the item is
/// gone, the rows are another folder's).
pub(super) fn cancel(core: &Core) {
    let edit = with(core, |s| s.edit.take()).flatten();
    if let Some(edit) = edit {
        // SAFETY: our own box, which the state no longer holds. Its loss of the
        // keyboard finds nothing to end.
        let _ = unsafe { DestroyWindow(edit.hwnd) };
    }
}

/// Opens the box on the item at `row`, its name selected but for the
/// extension. The box, if it could be made.
pub(super) fn start(core: &Core, row: usize) -> Option<HWND> {
    cancel(core);
    show_row(core, row);
    let (list, entry, generation, name, font, dpi) = with(core, |s| {
        let rows = s.rows.try_borrow().ok()?;
        let (entry, _) = rows.listing.row(row)?;
        let name = rows.name(entry);
        Some((
            s.hwnd,
            entry,
            s.generation,
            name,
            s.name_font(rows.font),
            s.dpi,
        ))
    })
    .flatten()?;
    let grid = with(core, |s| s.grid()) == Some(true);
    let centred = if grid { ES_CENTER as u32 } else { 0 };
    let style = WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | centred);
    // SAFETY: plain child creation.
    let edit = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            PCWSTR::null(),
            style,
            0,
            0,
            scale(80, dpi),
            scale(20, dpi),
            Some(list),
            None,
            None,
            None,
        )
    }
    .ok()?;
    // The box's own subclass, with the list's state to end it by.
    let boxed = Box::into_raw(Box::new(core.clone()));
    // SAFETY: our own control, and a procedure that outlives it; the box is
    // freed with the control.
    let set = unsafe { SetWindowSubclass(edit, Some(subclass), 1, boxed as usize) };
    if !set.as_bool() {
        // SAFETY: not taken by anyone.
        drop(unsafe { Box::from_raw(boxed) });
        // SAFETY: our own control.
        let _ = unsafe { DestroyWindow(edit) };
        return None;
    }
    send(edit, WM_SETFONT, font.0 as usize, 1);
    // No margin of its own: the text's place is ours to say.
    send(edit, EM_SETMARGINS, EC_MARGINS, 0);
    let units = wide(&name);
    // SAFETY: our own edit control; a NUL-terminated text.
    let _ = unsafe { SetWindowTextW(edit, PCWSTR(units.as_ptr())) };
    with(core, |s| {
        s.edit = Some(Edit {
            hwnd: edit,
            entry,
            generation,
        });
    })?;
    fit(core);
    // The name without its extension is selected.
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].encode_utf16().count(),
        _ => name.encode_utf16().count(),
    };
    send(edit, EM_SETSEL, 0, stem as isize);
    // SAFETY: our own box.
    let _ = unsafe { SetFocus(Some(edit)) };
    Some(edit)
}

/// What [`fit`] needs, read from the state.
struct Place {
    edit: HWND,
    /// The line the name is written on: its top and height.
    row_top: i32,
    row: i32,
    /// Where the name's first letter is (client x), and where the column ends.
    name_left: i32,
    column_right: i32,
    /// The grid: the box is centred here, and never wider than this.
    centre: Option<(i32, i32)>,
    line: i32,
    dpi: u32,
    font: windows::Win32::Graphics::Gdi::HFONT,
    /// Whether the row is wholly in sight.
    in_sight: bool,
}

fn place_of(core: &Core) -> Option<Place> {
    with(core, |s| {
        let edit = s.edit.as_ref()?;
        if edit.generation != s.generation {
            return Some(None);
        }
        let rows = s.rows.try_borrow().ok()?;
        let row = rows.listing.row_of(edit.entry)?;
        let g = s.geometry();
        let area = s.name_area(row)?;
        let (row_top, height) = if s.grid() {
            (area.top, s.font_height)
        } else {
            (area.top, area.bottom - area.top)
        };
        let cell = g.cell(row)?;
        let centre = s.grid().then(|| {
            let width = (2 * (cell.right - cell.left)).min(g.width);
            ((cell.left + cell.right) / 2, width)
        });
        Some(Some(Place {
            edit: edit.hwnd,
            row_top,
            row: height,
            name_left: area.left,
            column_right: area.right,
            centre,
            line: if s.content() {
                s.large.height
            } else {
                s.font_height
            },
            dpi: s.dpi,
            font: s.name_font(rows.font),
            in_sight: cell.top >= g.top
                && cell.bottom <= g.height
                // The list's column wholly in sight (or at the left, if it
                // is wider than the window).
                && cell.left >= 0
                && (cell.right <= g.width || cell.left == 0),
        }))
    })
    .flatten()
    .flatten()
}

/// Sizes the box to what is typed and puts it on the item's name: at the
/// start, as one types, and as the rows scroll. **The box ends if the item is
/// out of sight or no longer there**: it would be somewhere it is not.
pub(super) fn fit(core: &Core) {
    let has_box = with(core, |s| s.edit.is_some()) == Some(true);
    if !has_box {
        return;
    }
    let Some(place) = place_of(core) else {
        cancel(core);
        return;
    };
    if !place.in_sight {
        cancel(core);
        return;
    }
    let pad = scale(3, place.dpi);
    let typed = text_of(place.edit);
    let wide = width_of(place.edit, place.font, &typed);
    // Room for the caret and a letter to come, never past the column.
    let room = match place.centre {
        Some((_, room)) => room,
        None => place.column_right - place.name_left + pad,
    }
    .max(scale(40, place.dpi));
    let width = (wide + scale(14, place.dpi)).clamp(scale(40, place.dpi), room) + 2 * BORDER;
    let height = place.line + 2 * BORDER + 2;
    let top = place.row_top + (place.row - height) / 2;
    if let Some((centre, _)) = place.centre {
        // The text is centred in the box, as the name was in its cell.
        let want_y = place.row_top + (place.row - place.line) / 2;
        let left = (centre - width / 2).max(0);
        // SAFETY: our own box.
        let _ = unsafe { MoveWindow(place.edit, left, top, width, height, true) };
        let first = send(place.edit, EM_POSFROMCHAR, 0, 0);
        let y = (first >> 16) as i16 as i32;
        // SAFETY: our own box.
        let _ = unsafe {
            MoveWindow(
                place.edit,
                left,
                top + (want_y - (top + BORDER + y)),
                width,
                height,
                true,
            )
        };
        return;
    }
    let left = place.name_left - BORDER - 1;
    // SAFETY: our own box.
    let _ = unsafe { MoveWindow(place.edit, left, top, width, height, true) };
    // Where the control put its first letter, and so how far to move: its
    // first letter lands on the name's, at the name's height.
    let first = send(place.edit, EM_POSFROMCHAR, 0, 0);
    let (x, y) = ((first & 0xFFFF) as i16 as i32, (first >> 16) as i16 as i32);
    let (at_x, at_y) = (left + BORDER + x, top + BORDER + y);
    let want_y = place.row_top + (place.row - place.line) / 2;
    // SAFETY: our own box.
    let _ = unsafe {
        MoveWindow(
            place.edit,
            left + (place.name_left - at_x),
            top + (want_y - at_y),
            width,
            height,
            true,
        )
    };
}

/// `WM_CTLCOLOREDIT`: a dark box in the dark theme, else the system's.
pub(super) fn colors(wparam: WPARAM, dark: bool) -> Option<LRESULT> {
    if !dark {
        return None;
    }
    thread_local! {
        static BRUSH: RefCell<Option<HBRUSH>> = const { RefCell::new(None) };
    }
    let (background, text) = (COLORREF(0x0019_1919), list_colors(true).1);
    let dc = HDC(wparam.0 as _);
    // SAFETY: the DC the edit control paints with.
    unsafe {
        SetTextColor(dc, text);
        SetBkColor(dc, background);
    }
    let brush = BRUSH.with(|cell| {
        *cell
            .borrow_mut()
            // SAFETY: one brush for the life of the process.
            .get_or_insert_with(|| unsafe { CreateSolidBrush(background) })
    });
    Some(LRESULT(brush.0 as isize))
}
