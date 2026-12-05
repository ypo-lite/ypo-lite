//! The tip over a name: **the whole name when it is cut off** by its column,
//! and what git knows (*Renamed from …*), as Windows' list view shows them.
//!
//! One tooltip control, one tool: its place is the name's cell of the row the
//! pointer is on (it follows the pointer from row to row, [`track`]), and **its
//! text is made when it is about to show** ([`TTN_GETDISPINFOW`]), from what
//! the shared rows say then: nothing is kept for a row, and a name that fits
//! with no note has no tip.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    NMHDR, NMTTDISPINFOW, SetWindowTheme, TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW,
    TTM_NEWTOOLRECTW, TTM_POP, TTM_SETMAXTIPWIDTH, TTN_GETDISPINFOW, TTS_ALWAYSTIP, TTS_NOPREFIX,
    TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_THEMECHANGED, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{PCWSTR, PWSTR};
use y_plore::controls::dark::UxDark;
use y_plore::controls::text::wide;

use super::columns::Column;
use super::rename::{lines_of, width_of};
use super::{Core, State, with};

/// The tool's number: there is one.
const TOOL: usize = 1;

/// The tool's text, to be asked for when the tip is about to show (the
/// control's `LPSTR_TEXTCALLBACK`).
fn on_demand() -> PWSTR {
    PWSTR(-1isize as *mut u16)
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own tooltip; what is pointed to lives over the call.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// Makes the tooltip of the list `list`, and gives it to the state.
pub(super) fn create(core: &Core, list: HWND) {
    // SAFETY: plain window creation, owned by our list.
    let tip = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0),
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WS_POPUP | WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP),
            0,
            0,
            0,
            0,
            Some(list),
            None,
            None,
            None,
        )
    };
    let Ok(tip) = tip else { return };
    let tool = TTTOOLINFOW {
        cbSize: size_of::<TTTOOLINFOW>() as u32,
        // The tooltip hears our mouse messages by itself.
        uFlags: TTF_SUBCLASS,
        hwnd: list,
        uId: TOOL,
        lpszText: on_demand(),
        ..Default::default()
    };
    send(tip, TTM_ADDTOOLW, 0, &tool as *const _ as isize);
    // A long name wraps rather than runs across the screen.
    send(tip, TTM_SETMAXTIPWIDTH, 0, 700);
    with(core, |s| s.tip = tip);
}

/// The dark or light look of the tip.
pub(super) fn apply_theme(core: &Core, ux: &UxDark, dark: bool) {
    let Some(tip) = with(core, |s| s.tip).filter(|tip| !tip.is_invalid()) else {
        return;
    };
    ux.allow_for_window(tip, dark);
    let name = wide(if dark {
        "DarkMode_Explorer"
    } else {
        "Explorer"
    });
    // SAFETY: our own tooltip; a NUL-terminated name.
    unsafe {
        let _ = SetWindowTheme(tip, PCWSTR(name.as_ptr()), PCWSTR::null());
        SendMessageW(tip, WM_THEMECHANGED, None, None);
    }
}

/// The pointer is on another row (or none): the tip's place is its name's
/// cell, and a tip showing for the row before goes.
pub(super) fn track(core: &Core) {
    let Some((tip, list, cell)) = with(core, |s| {
        let cell = s.hover.and_then(|row| {
            let g = s.geometry();
            if !s.has_columns() {
                return g.cell(row);
            }
            let left = s.columns.left(Column::Name) - s.scroll_x;
            Some(RECT {
                left,
                top: g.row_top(row).max(g.top),
                right: left + s.columns.width(Column::Name),
                bottom: g.row_top(row) + g.row,
            })
        });
        (s.tip, s.hwnd, cell.unwrap_or_default())
    }) else {
        return;
    };
    if tip.is_invalid() {
        return;
    }
    let tool = TTTOOLINFOW {
        cbSize: size_of::<TTTOOLINFOW>() as u32,
        hwnd: list,
        uId: TOOL,
        rect: cell,
        ..Default::default()
    };
    send(tip, TTM_POP, 0, 0);
    send(tip, TTM_NEWTOOLRECTW, 0, &tool as *const _ as isize);
}

/// What the tip of the hovered row says, if it has something to say: the whole
/// name if its column cuts it off, and the note git has on it.
pub(super) fn text(s: &State) -> Option<String> {
    let row = s.hover?;
    let rows = s.rows.try_borrow().ok()?;
    let (entry, _) = rows.listing.row(row)?;
    let name = rows.name(entry);
    let area = s.name_area(row)?;
    let room = area.right - area.left;
    let mut lines = Vec::new();
    let cut = if s.grid() {
        lines_of(s.hwnd, rows.font, &name, room) > 2
    } else {
        width_of(s.hwnd, s.name_font(rows.font), &name) > room
    };
    if cut {
        lines.push(name);
    }
    lines.extend(rows.tip_note(row));
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// `WM_NOTIFY` of the window, if it is the tip asking for its text; `None`
/// if it is not.
pub(super) fn on_notify(core: &Core, lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let from = unsafe { &*(lparam.0 as *const NMHDR) };
    let tip = with(core, |s| s.tip)?;
    if tip.is_invalid() || from.hwndFrom != tip || from.code != TTN_GETDISPINFOW {
        return None;
    }
    // SAFETY: this code carries an NMTTDISPINFOW.
    let ask = unsafe { &mut *(lparam.0 as *mut NMTTDISPINFOW) };
    // The text stays in the state until the next time: the tip reads it now.
    let given = with(core, |s| {
        let mut units: Vec<u16> = text(s).unwrap_or_default().encode_utf16().collect();
        units.push(0);
        s.tip_text = units;
        s.tip_text.as_mut_ptr()
    });
    ask.lpszText = PWSTR(given.unwrap_or(std::ptr::null_mut()));
    Some(LRESULT(0))
}
