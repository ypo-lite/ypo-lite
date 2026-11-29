//! The rename box: an edit control **whose text lands on the name** it
//! replaces ([`List::name_box`](super::List)). In the grid it has the name's
//! whole width and **as many lines as the whole name needs**; elsewhere one
//! line, as wide as the name. Both grow as one types. **The name typed is
//! thrown away**: the trial writes nothing.
//!
//! It is a *multiline* edit control in every layout: only that one lets the
//! place of its text be set (`EM_SETRECTNP`).

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, GetDC, HBRUSH, HDC, ReleaseDC, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{
    EM_GETFIRSTVISIBLELINE, EM_GETLINECOUNT, EM_LINESCROLL, EM_SETRECTNP, EM_SETSEL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, EC_LEFTMARGIN, EC_RIGHTMARGIN, ES_AUTOHSCROLL, ES_AUTOVSCROLL,
    ES_CENTER, ES_MULTILINE, GetWindowTextLengthW, GetWindowTextW, MoveWindow, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CHAR, WM_KEYDOWN, WM_KILLFOCUS, WM_SETFONT, WS_BORDER, WS_CHILD, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};
use y_plore::ui::scale;

use crate::lines::Line;
use crate::state_send::send;

use super::names::NameBox;
use super::{paint, show_line, update_scroll, with};

/// Sets the room left and right of the text; the `windows` crate has no name
/// for it.
const EM_SETMARGINS: u32 = 0x00D3;
const EM_GETRECT: u32 = 0x00B2;
/// The border `WS_BORDER` draws.
const BORDER: i32 = 1;

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let key = wparam.0 as u16;
    if msg == WM_KEYDOWN && (key == VK_RETURN.0 || key == VK_ESCAPE.0) {
        if let Some(list) = with(|l| l.hwnd) {
            // SAFETY: our own window; losing the focus ends the box.
            let _ = unsafe { SetFocus(Some(list)) };
        }
        return LRESULT(0);
    }
    // Their characters would beep, or put a second line in the name.
    if msg == WM_CHAR && matches!(wparam.0, 10 | 13 | 27) {
        return LRESULT(0);
    }
    // SAFETY: the default for everything else.
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if msg == WM_KILLFOCUS {
        end();
    }
    result
}

/// Takes the box away, if it is there.
pub fn end() {
    let edit = with(|l| {
        l.edited = None;
        std::mem::take(&mut l.edit)
    })
    .unwrap_or_default();
    if !edit.is_invalid() {
        // SAFETY: our own child, which the state no longer holds.
        let _ = unsafe { DestroyWindow(edit) };
    }
}

/// What the box is made from.
struct Target {
    edit: HWND,
    name: NameBox,
    dpi: u32,
    client: (i32, i32),
}

fn target() -> Option<Target> {
    with(|l| {
        let line = l.lines.line_of(l.edited?)?;
        let name = l.name_box(l.line_rect(line));
        Some(Target {
            edit: l.edit,
            name,
            dpi: l.dpi,
            client: l.client(),
        })
    })
    .flatten()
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

/// Puts the box where its text is the area `text`, with `pad` around it.
fn place(edit: HWND, text: RECT, pad: (i32, i32)) {
    let (width, height) = (text.right - text.left, text.bottom - text.top);
    // SAFETY: our own child.
    let _ = unsafe {
        MoveWindow(
            edit,
            text.left - pad.0 - BORDER,
            text.top - pad.1 - BORDER,
            width + 2 * (pad.0 + BORDER),
            height + 2 * (pad.1 + BORDER),
            true,
        )
    };
    // After the move, which resets it: where the text goes in the box.
    let inside = RECT {
        left: pad.0,
        top: pad.1,
        right: pad.0 + width,
        bottom: pad.1 + height,
    };
    send(edit, EM_SETRECTNP, 0, &inside as *const _ as isize);
    // The control draws its text area further in than asked (2 pixels a side
    // where this was tried): read it back and ask that much wider.
    let mut got = RECT::default();
    send(edit, EM_GETRECT, 0, &mut got as *mut _ as isize);
    let wider = RECT {
        left: inside.left - (got.left - inside.left),
        right: inside.right + (inside.right - got.right),
        top: inside.top - (got.top - inside.top),
        bottom: inside.bottom + (got.top - inside.top),
    };
    send(edit, EM_SETRECTNP, 0, &wider as *const _ as isize);
}

/// Sizes the box to the name in it: at the start, and as one types.
pub fn fit() {
    let Some(Target {
        edit,
        name,
        dpi,
        client,
    }) = target()
    else {
        return;
    };
    let pad = (scale(3, dpi), scale(1, dpi));
    let mut text = name.area;
    if name.wraps {
        // As high as it may get, so that the control wraps all of it; then
        // as high as the lines it made.
        let room = (client.1 - text.top - pad.1 - BORDER).max(name.line);
        text.bottom = text.top + room.max(name.line * 2);
        place(edit, text, pad);
        let lines = send(edit, EM_GETLINECOUNT, 0, 0).max(1) as i32;
        let height = (lines * name.line).min((room / name.line).max(1) * name.line);
        text.bottom = text.top + height;
    } else {
        let value = text_of(edit);
        // SAFETY: the DC of our own window, given back at once.
        let wide = unsafe {
            let dc = GetDC(Some(edit));
            let wide = paint::text_width(dc, &value, name.font);
            ReleaseDC(Some(edit), dc);
            wide
        };
        // Room for the caret and a letter to come.
        // A one-line box stays in the name's own place (its column).
        let room = (name.area.right - text.left).max(scale(40, dpi));
        text.right = text.left + (wide + scale(14, dpi)).min(room);
    }
    place(edit, text, pad);
    // The control may have scrolled while the box was too small.
    let first = send(edit, EM_GETFIRSTVISIBLELINE, 0, 0);
    if name.wraps
        && first > 0
        && send(edit, EM_GETLINECOUNT, 0, 0) * name.line as isize
            <= (text.bottom - text.top) as isize
    {
        send(edit, EM_LINESCROLL, 0, -first);
    }
}

/// Opens the box on the focused item; a heading has no name to change.
pub fn start() {
    end();
    let Some(line) = with(|l| l.focus_line()).flatten() else {
        return;
    };
    show_line(line);
    let Some((list, name, text)) = with(|l| {
        let what = l.lines.get(line)?;
        let Line::Item(row) = what else { return None };
        l.edited = Some(what);
        let name = l.name_box(l.line_rect(line));
        Some((l.hwnd, name, l.rows[row].text()))
    })
    .flatten() else {
        return;
    };
    let kind = if name.wraps {
        ES_CENTER | ES_AUTOVSCROLL
    } else {
        ES_AUTOHSCROLL
    };
    let style = WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE((ES_MULTILINE | kind) as u32);
    // SAFETY: plain child creation, and a procedure that outlives it.
    let edit = unsafe {
        let Ok(edit) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            PCWSTR::null(),
            style,
            name.area.left,
            name.area.top,
            name.area.right - name.area.left,
            name.line,
            Some(list),
            None,
            None,
            None,
        ) else {
            return;
        };
        let _ = SetWindowSubclass(edit, Some(subclass), 1, 0);
        edit
    };
    with(|l| l.edit = edit);
    send(edit, WM_SETFONT, name.font.0 as usize, 1);
    // No margin of its own: the text's place is ours to say.
    send(
        edit,
        EM_SETMARGINS,
        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
        0,
    );
    // Placed before the text goes in, so that it wraps at the right width.
    fit();
    let units = y_plore::ui::wide(&text);
    // SAFETY: our own edit control; a NUL-terminated text.
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(edit, PCWSTR(units.as_ptr()))
    };
    fit();
    scroll_into_view();
    // The name without its extension is selected.
    let stem = match text.rfind('.') {
        Some(dot) if dot > 0 => text[..dot].encode_utf16().count(),
        _ => text.encode_utf16().count(),
    };
    send(edit, EM_SETSEL, 0, stem as isize);
    // SAFETY: our own window.
    let _ = unsafe { SetFocus(Some(edit)) };
}

/// A long name at the bottom of a grid: the list scrolls up so that the whole
/// box shows.
fn scroll_into_view() {
    let Some(Target {
        edit, name, client, ..
    }) = target()
    else {
        return;
    };
    if !name.wraps {
        return;
    }
    // What the whole name needs, whatever room there is now.
    let lines = send(edit, EM_GETLINECOUNT, 0, 0).max(1) as i32;
    let over = name.area.top + lines * name.line + 2 * BORDER + 2 - client.1;
    if over > 0 {
        with(|l| l.scroll += over);
        update_scroll();
        fit();
    }
}

/// `WM_CTLCOLOREDIT`: a dark box in the dark theme.
pub fn colors(wparam: WPARAM, dark: bool) -> Option<LRESULT> {
    if !dark {
        return None;
    }
    thread_local! {
        static BRUSH: RefCell<Option<HBRUSH>> = const { RefCell::new(None) };
    }
    let background = COLORREF(0x0019_1919);
    let dc = HDC(wparam.0 as _);
    // SAFETY: the DC the edit control paints with.
    unsafe {
        SetTextColor(dc, COLORREF(0x00F0_F0F0));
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
