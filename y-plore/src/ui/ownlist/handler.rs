//! The window procedure: a message becomes a change of the state (inside
//! `with`), then the calls to Windows that follow it, then, if the user did
//! something the view should hear of, the notice. **No borrow of the state is
//! held across any of the last two.**

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect, ScreenToClient};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_F2, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTARROWS, DLGC_WANTCHARS, GetCursorPos, GetScrollInfo, GetSystemMetrics, KillTimer,
    PostMessageW, SB_HORZ, SB_LINEDOWN, SB_LINELEFT, SB_LINERIGHT, SB_LINEUP, SB_PAGEDOWN,
    SB_PAGELEFT, SB_PAGERIGHT, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT, SCROLLINFO,
    SIF_TRACKPOS, SM_CXDOUBLECLK, SM_CXDRAG, SM_CYDOUBLECLK, SM_CYDRAG, SPI_GETWHEELSCROLLCHARS,
    SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SystemParametersInfoW,
    WM_CANCELMODE, WM_CAPTURECHANGED, WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_GETOBJECT, WM_HSCROLL, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NOTIFY, WM_PAINT, WM_PRINTCLIENT, WM_RBUTTONDOWN, WM_SETFOCUS, WM_SIZE, WM_THEMECHANGED,
    WM_TIMER, WM_VSCROLL,
};
use y_core::window::{WindowHandler, hiword, loword, lparam_point};
use y_plore::msgs::{WM_LIST_MIDDLE, WM_LIST_ROW_REDRAW, WM_LIST_ROW_SHOWN};

use super::gesture::{Gesture, is_drag, scroll_step};
use super::select::Keys;
use super::{
    Core, Key, RENAME_TIMER, SCROLL_TIMER, State, access, header, layout, notify, paint, rename,
    repaint, scroll_to, scroll_x_to, show_row, tip, with,
};
use crate::ui::view::control::Notice;

const MK_SHIFT: usize = 0x4;
const MK_CONTROL: usize = 0x8;
const MK_LBUTTON: usize = 0x1;
/// The edit control's notification that its text changed.
const EN_CHANGE: usize = 0x0300;

pub struct Handler {
    pub core: Core,
}

fn held(key: u16) -> bool {
    // SAFETY: only reads the keyboard's state.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// What the view is told after the user changed the selection or the focus.
pub(super) fn selection_changed(core: &Core) {
    access::announce(core);
    if let Some((hwnd, parent)) = with(core, |s| (s.hwnd, s.parent)) {
        notify(hwnd, parent, Notice::SelectionChanged);
    }
}

/// A click: the row under it, with what the keys say, and a double click
/// opens.
fn press(core: &Core, hwnd: HWND, x: i32, y: i32, flags: usize) {
    // SAFETY: our own window; nothing is borrowed. A second click ends the wait
    // for one.
    let _ = unsafe { SetFocus(Some(hwnd)) };
    let _ = unsafe { KillTimer(Some(hwnd), RENAME_TIMER) };
    let keys = Keys {
        shift: flags & MK_SHIFT != 0,
        control: flags & MK_CONTROL != 0,
    };
    // SAFETY: plain system queries.
    let within = unsafe {
        (
            Duration::from_millis(u64::from(GetDoubleClickTime())),
            GetSystemMetrics(SM_CXDOUBLECLK) / 2,
            GetSystemMetrics(SM_CYDOUBLECLK) / 2,
        )
    };
    let Some((row, double, parent, gesture)) = with(core, |s| {
        let row = s.row_at(x, y);
        let double = row.is_some_and(|row| s.clicks.click(row, x, y, Instant::now(), within));
        s.gesture = Gesture::None;
        match row {
            Some(row) => {
                let selected = s.pick(|picker, order| picker.is_selected(row, order));
                let again = selected
                    && s.picker.selection.count() == 1
                    && s.picker.focus == Some(row)
                    && s.on_label(row, x, y);
                if selected && !keys.control && !keys.shift && !double {
                    // On a selected row the selection stays until the button
                    // is up: the others may be dragged with it.
                    s.picker.focus = Some(row);
                    s.picker.anchor = Some(row);
                    s.gesture = Gesture::Press {
                        row,
                        at: (x, y),
                        deferred: true,
                        again,
                    };
                } else {
                    s.pick(|picker, order| picker.click(row, keys, order));
                    if !double {
                        s.gesture = Gesture::Press {
                            row,
                            at: (x, y),
                            deferred: false,
                            again: false,
                        };
                    }
                }
            }
            // On nothing: a rectangle starts.
            None => {
                let base = if keys.control {
                    Some(s.picker.selection.clone())
                } else {
                    s.picker.clear();
                    None
                };
                let from = (x + s.scroll_x, s.geometry().content_y(y));
                s.gesture = Gesture::Rubber {
                    from,
                    to: (x, y),
                    base,
                };
            }
        }
        (row, double, s.parent, !matches!(s.gesture, Gesture::None))
    }) else {
        return;
    };
    if gesture {
        // The pointer is followed outside the window, up to the release.
        // SAFETY: our own window; nothing is borrowed.
        let _ = unsafe { SetCapture(hwnd) };
    }
    if let Some(row) = row {
        show_row(core, row);
    }
    repaint(core);
    selection_changed(core);
    // Last: the view may show another folder.
    if let (true, Some(row)) = (double, row) {
        notify(hwnd, parent, Notice::Activated(row));
    }
}

/// The left button went up: a click that was waiting for it is done, a
/// rectangle ends.
fn release(core: &Core, hwnd: HWND) {
    // SAFETY: only asks which window has the mouse.
    if unsafe { GetCapture() } == hwnd {
        // The gesture is taken first: this sends `WM_CAPTURECHANGED`.
        let gesture = with(core, |s| std::mem::take(&mut s.gesture));
        // SAFETY: our own capture.
        let _ = unsafe { ReleaseCapture() };
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(hwnd), SCROLL_TIMER) };
        match gesture {
            Some(Gesture::Press {
                row,
                deferred: true,
                again,
                ..
            }) => {
                // It was a click on this row alone.
                with(core, |s| {
                    s.pick(|picker, order| picker.go(row, Keys::default(), order));
                });
                repaint(core);
                selection_changed(core);
                if again {
                    // Another click in the time of a double click would open
                    // it: if none comes, the name is edited.
                    // SAFETY: our own timer; a plain query.
                    unsafe {
                        SetTimer(
                            Some(hwnd),
                            RENAME_TIMER,
                            GetDoubleClickTime().saturating_add(50),
                            None,
                        );
                    }
                }
            }
            Some(Gesture::Rubber { .. }) => {
                repaint(core);
                selection_changed(core);
            }
            _ => {}
        }
    }
}

/// Something took the mouse, or a menu started: what the button was doing
/// is over, and what a rectangle selected stays.
fn cancel(core: &Core, hwnd: HWND) {
    let gesture = with(core, |s| std::mem::take(&mut s.gesture));
    if matches!(gesture, Some(Gesture::Rubber { .. })) {
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(hwnd), SCROLL_TIMER) };
        repaint(core);
    }
}

/// The pointer moved with the left button down: a press that goes far enough
/// becomes a drag of the selection; a rectangle follows the pointer, and
/// scrolls the rows when it is past the top or the bottom.
fn drag_move(core: &Core, hwnd: HWND, x: i32, y: i32) {
    // SAFETY: plain system queries.
    let half = unsafe {
        (
            GetSystemMetrics(SM_CXDRAG) / 2,
            GetSystemMetrics(SM_CYDRAG) / 2,
        )
    };
    enum Next {
        Nothing,
        Drag(HWND),
        Rubber { outside: bool },
    }
    let Some(next) = with(core, |s| match &s.gesture {
        Gesture::Press { at, .. } if is_drag(*at, (x, y), half) => {
            s.gesture = Gesture::None;
            Next::Drag(s.parent)
        }
        Gesture::Rubber { .. } => {
            s.update_rubber((x, y));
            let g = s.geometry();
            Next::Rubber {
                outside: y < g.top || y >= g.height,
            }
        }
        _ => Next::Nothing,
    }) else {
        return;
    };
    match next {
        Next::Nothing => {}
        Next::Drag(parent) => {
            // The drag takes the mouse itself.
            // SAFETY: our own capture.
            let _ = unsafe { ReleaseCapture() };
            notify(hwnd, parent, Notice::DragStarted);
        }
        Next::Rubber { outside } => {
            repaint(core);
            selection_changed(core);
            // SAFETY: our own timer.
            unsafe {
                if outside {
                    SetTimer(Some(hwnd), SCROLL_TIMER, 50, None);
                } else {
                    let _ = KillTimer(Some(hwnd), SCROLL_TIMER);
                }
            }
        }
    }
}

/// The timer of a rectangle past the edge: the rows scroll, and the rectangle
/// goes on to where the pointer is.
fn scroll_tick(core: &Core, hwnd: HWND) {
    let mut at = POINT::default();
    // SAFETY: a point that lives over the calls; our own window.
    unsafe {
        let _ = GetCursorPos(&mut at);
        let _ = ScreenToClient(hwnd, &mut at);
    }
    let step = with(core, |s| {
        if !matches!(s.gesture, Gesture::Rubber { .. }) {
            return None;
        }
        let g = s.geometry();
        // The list scrolls sideways: its edges are the left and the right.
        let (before, after, step) = if g.sideways() {
            (-at.x, at.x - (g.width - 1), g.list.unwrap_or(g.row))
        } else {
            (g.top - at.y, at.y - (g.height - 1), g.row)
        };
        let by = if before > 0 {
            -scroll_step(before, step)
        } else if after > 0 {
            scroll_step(after, step)
        } else {
            return None;
        };
        Some((by, g.sideways()))
    })
    .flatten();
    let Some((by, sideways)) = step else {
        // Back inside, or over: nothing to scroll.
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(hwnd), SCROLL_TIMER) };
        return;
    };
    if sideways {
        if let Some(wanted) = with(core, |s| s.scroll_x + by) {
            scroll_x_to(core, wanted);
        }
    } else if let Some(wanted) = with(core, |s| s.scroll + by) {
        scroll_to(core, wanted);
    }
    with(core, |s| s.update_rubber((at.x, at.y)));
    repaint(core);
    selection_changed(core);
}

/// A right click: the row under it is what the menu is about. If it is not
/// selected it becomes the selection, alone, as in Explorer: **a menu that
/// offers Delete must not act on other files than the one clicked**. On a
/// row that is selected the selection stays. (The rules of Windows' list view, to
/// check at step 4.)
fn right_press(core: &Core, hwnd: HWND, x: i32, y: i32) {
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { SetFocus(Some(hwnd)) };
    let Some(Some(row)) = with(core, |s| {
        let row = s.row_at(x, y)?;
        let selected = s.pick(|picker, order| picker.is_selected(row, order));
        if !selected {
            s.pick(|picker, order| picker.go(row, Keys::default(), order));
        }
        Some(row)
    }) else {
        return;
    };
    show_row(core, row);
    repaint(core);
    selection_changed(core);
}

/// The wait after a click on a selected name ended with no other click: the
/// view is told it is `F2`, which it answers as for the key (a deleted row
/// refuses it).
fn rename_tick(core: &Core, hwnd: HWND) {
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(hwnd), RENAME_TIMER) };
    let Some((true, parent)) = with(core, |s| {
        (
            s.edit.is_none()
                && matches!(s.gesture, Gesture::None)
                && s.picker.selection.count() == 1
                && s.picker.focus.is_some(),
            s.parent,
        )
    }) else {
        return;
    };
    notify(hwnd, parent, Notice::Key(VK_F2.0));
}

fn key_down(core: &Core, hwnd: HWND, code: u16) {
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(hwnd), RENAME_TIMER) };
    let keys = Keys {
        shift: held(VK_SHIFT.0),
        control: held(VK_CONTROL.0),
    };
    let Some((key, parent)) = with(core, |s| (s.on_key(code, keys), s.parent)) else {
        return;
    };
    match key {
        Key::Moved(row) => {
            if let Some(row) = row {
                show_row(core, row);
            }
            repaint(core);
            selection_changed(core);
        }
        Key::Open(row) => notify(hwnd, parent, Notice::Activated(row)),
        // The modifiers alone are not for anyone.
        Key::Forward if [VK_SHIFT.0, VK_CONTROL.0, VK_MENU.0].contains(&code) => {}
        Key::Forward => notify(hwnd, parent, Notice::Key(code)),
        Key::Ignore => {}
    }
}

fn typed(core: &Core, character: char) {
    if let Some(Some(row)) = with(core, |s| s.type_ahead(character)) {
        show_row(core, row);
        repaint(core);
        selection_changed(core);
    }
}

/// What to paint again for `row`: its row (or lane) across the window, or
/// in the list its cell.
fn row_area(g: &super::geometry::Geometry, row: usize) -> RECT {
    if g.sideways()
        && let Some(cell) = g.cell(row)
    {
        return cell;
    }
    let y = g.row_top(row);
    RECT {
        left: 0,
        top: y.max(g.top),
        right: g.width,
        bottom: y + g.row,
    }
}

/// The pointer is on another row, or none: only those two are painted again.
fn hover_over(core: &Core, row: Option<usize>) {
    let dirty = with(core, |s| {
        if row == s.hover {
            return None;
        }
        let before = std::mem::replace(&mut s.hover, row);
        let g = s.geometry();
        let area = |row: usize| row_area(&g, row);
        Some((s.hwnd, [before.map(area), row.map(area)]))
    })
    .flatten();
    if let Some((hwnd, areas)) = dirty {
        for area in areas.into_iter().flatten() {
            // SAFETY: our own window.
            let _ = unsafe { InvalidateRect(Some(hwnd), Some(&area), false) };
        }
        // The tip is for the row it is on now.
        tip::track(core);
    }
}

fn moved(core: &Core, hwnd: HWND, x: i32, y: i32, flags: usize) {
    hover_over(core, with(core, |s| s.row_at(x, y)).flatten());
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: a structure of the size given, for our own window.
    let _ = unsafe { TrackMouseEvent(&mut track) };
    if flags & MK_LBUTTON != 0 {
        drag_move(core, hwnd, x, y);
    } else {
        // The button went up where nobody saw it.
        cancel(core, hwnd);
    }
}

fn wheel(core: &Core, delta: i32) {
    let mut lines: u32 = 3;
    // SAFETY: the setting is one `u32`.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&raw mut lines).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let wanted = with(core, |s| {
        let g = s.geometry();
        // The list scrolls sideways: a column a notch, as Explorer's.
        if let Some(column) = g.list {
            return (s.scroll_x - delta * column / 120, true);
        }
        // The grid's lanes are tall: one a notch.
        let lines = if s.grid() { 1 } else { lines.min(20) as i32 };
        (s.scroll - delta * s.metrics().row * lines / 120, false)
    });
    match wanted {
        Some((wanted, true)) => scroll_x_to(core, wanted),
        Some((wanted, false)) => scroll_to(core, wanted),
        None => {}
    }
}

/// The sideways wheel (a touchpad, a tilting wheel): to the right when it
/// turns that way. A notch is as many characters as the system says.
fn wheel_x(core: &Core, delta: i32) {
    let mut chars: u32 = 3;
    // SAFETY: the setting is one `u32`.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLCHARS,
            0,
            Some((&raw mut chars).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if let Some(wanted) = with(core, |s| {
        // A character is about half the line's height, as a mean.
        let one = (s.font_height / 2).max(1);
        s.scroll_x + delta * one * chars.min(20) as i32 / 120
    }) {
        scroll_x_to(core, wanted);
    }
}

/// The bar under the rows.
fn scroll_bar_x(core: &Core, hwnd: HWND, code: u16) {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_TRACKPOS,
        ..Default::default()
    };
    // SAFETY: our own window's scroll bar, a structure of the size given.
    let _ = unsafe { GetScrollInfo(hwnd, SB_HORZ, &mut info) };
    let wanted = with(core, |s| {
        let g = s.geometry();
        // The list's line is a column.
        let line = g.list.unwrap_or((s.font_height * 2).max(1));
        match i32::from(code) {
            c if c == SB_LINELEFT.0 => s.scroll_x - line,
            c if c == SB_LINERIGHT.0 => s.scroll_x + line,
            c if c == SB_PAGELEFT.0 => s.scroll_x - g.width,
            c if c == SB_PAGERIGHT.0 => s.scroll_x + g.width,
            c if c == SB_THUMBTRACK.0 || c == SB_THUMBPOSITION.0 => info.nTrackPos,
            _ => s.scroll_x,
        }
    });
    if let Some(wanted) = wanted {
        scroll_x_to(core, wanted);
    }
}

fn scroll_bar(core: &Core, hwnd: HWND, code: u16) {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_TRACKPOS,
        ..Default::default()
    };
    // SAFETY: our own window's scroll bar, a structure of the size given.
    let _ = unsafe { GetScrollInfo(hwnd, SB_VERT, &mut info) };
    let wanted = with(core, |s| {
        let g = s.geometry();
        // Whole rows a page, as the list view does.
        let page = g.rows_per_page() as i32 * g.row;
        match i32::from(code) {
            c if c == SB_LINEUP.0 => s.scroll - g.row,
            c if c == SB_LINEDOWN.0 => s.scroll + g.row,
            c if c == SB_PAGEUP.0 => s.scroll - page,
            c if c == SB_PAGEDOWN.0 => s.scroll + page,
            c if c == SB_THUMBTRACK.0 || c == SB_THUMBPOSITION.0 => info.nTrackPos,
            _ => s.scroll,
        }
    });
    if let Some(wanted) = wanted {
        scroll_to(core, wanted);
    }
}

/// A middle click on a row: the window decides (a folder opens in a
/// background tab). Posted, as Windows' list view does.
fn middle(core: &Core, x: i32, y: i32) {
    let Some((Some(row), parent, hwnd)) = with(core, |s| (s.row_at(x, y), s.parent, s.hwnd)) else {
        return;
    };
    // SAFETY: a message with no pointer, to our parent.
    let _ = unsafe {
        PostMessageW(
            Some(parent),
            WM_LIST_MIDDLE,
            WPARAM(row),
            LPARAM(hwnd.0 as isize),
        )
    };
}

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let core = &self.core;
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_PAINT => {
                // SAFETY: only asks which window has the keyboard.
                let keyboard = unsafe { GetFocus() } == hwnd;
                let emphasis = with(core, |s| s.emphasis).flatten();
                paint::on_paint(hwnd, core, emphasis.unwrap_or(keyboard));
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PRINTCLIENT => paint::print(core, HDC(wparam.0 as _)),
            WM_SIZE => layout(core),
            WM_SETFOCUS => {
                repaint(core);
                access::focus_gained(core);
            }
            WM_KILLFOCUS => repaint(core),
            WM_GETOBJECT => return access::on_get_object(core, hwnd, wparam, lparam),
            WM_THEMECHANGED => {
                with(core, State::close_theme);
                repaint(core);
            }
            WM_DESTROY => {
                with(core, State::close_theme);
                access::on_destroy(core, hwnd);
            }
            WM_GETDLGCODE => {
                return Some(LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS) as isize));
            }
            WM_LBUTTONDOWN => press(core, hwnd, x, y, wparam.0),
            WM_RBUTTONDOWN => {
                right_press(core, hwnd, x, y);
                // The menu is made by the default handling of the release.
                return None;
            }
            WM_MBUTTONUP => middle(core, x, y),
            WM_LBUTTONUP => release(core, hwnd),
            WM_CAPTURECHANGED | WM_CANCELMODE => cancel(core, hwnd),
            WM_TIMER if wparam.0 == SCROLL_TIMER => scroll_tick(core, hwnd),
            WM_TIMER if wparam.0 == RENAME_TIMER => rename_tick(core, hwnd),
            // The rename box grows as it is typed in.
            WM_COMMAND if wparam.0 >> 16 == EN_CHANGE => rename::fit(core),
            WM_CTLCOLOREDIT => {
                let dark = with(core, |s| s.dark) == Some(true);
                return rename::colors(wparam, dark);
            }
            WM_MOUSEMOVE => moved(core, hwnd, x, y, wparam.0),
            WM_MOUSELEAVE => hover_over(core, None),
            WM_MOUSEWHEEL if wparam.0 & MK_CONTROL != 0 => {
                let up = (hiword(wparam.0) as i16) > 0;
                if let Some(parent) = with(core, |s| s.parent) {
                    notify(hwnd, parent, Notice::Zoom(up));
                }
            }
            WM_MOUSEWHEEL => wheel(core, i32::from(hiword(wparam.0) as i16)),
            WM_VSCROLL => scroll_bar(core, hwnd, loword(wparam.0)),
            WM_HSCROLL => scroll_bar_x(core, hwnd, loword(wparam.0)),
            WM_MOUSEHWHEEL => wheel_x(core, i32::from(hiword(wparam.0) as i16)),
            WM_KEYDOWN => key_down(core, hwnd, wparam.0 as u16),
            WM_CHAR => {
                if let Some(character) = char::from_u32(wparam.0 as u32) {
                    typed(core, character);
                }
            }
            WM_NOTIFY => {
                return tip::on_notify(core, lparam).or_else(|| header::on_notify(core, lparam));
            }
            WM_LIST_ROW_SHOWN => {
                let shown = with(core, |s| s.geometry().shown().contains(&wparam.0));
                return Some(LRESULT(isize::from(shown == Some(true))));
            }
            WM_LIST_ROW_REDRAW => {
                let area = with(core, |s| row_area(&s.geometry(), wparam.0));
                if let Some(area) = area {
                    // SAFETY: our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), Some(&area), false) };
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
