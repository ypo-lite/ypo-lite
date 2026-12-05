//! What the user does to the panel (keys, clicks, the context menu, the
//! list's notifications) and its window procedure.

use super::*;

pub(super) fn act(state: &Rc<RefCell<State>>, act: Act) {
    let (line, list, main) = {
        let state = state.borrow();
        let row = match act {
            Act::Fold(row, _) | Act::Toggle(row) | Act::Open(row) | Act::Select(row) => row,
        };
        (state.lines.get(row).copied(), state.list, state.main)
    };
    match (act, line) {
        (Act::Fold(_, folded), Some(Line::Header { section, .. })) => {
            relist(state, |state| state.folds.set(section, folded));
            fit_column(list);
        }
        (
            Act::Toggle(_),
            Some(Line::Header {
                section, folded, ..
            }),
        ) => {
            relist(state, |state| state.folds.set(section, !folded));
            fit_column(list);
        }
        (Act::Open(row), Some(Line::File { .. })) => {
            let target = state.borrow().target_of(row);
            if let Some((root, relative)) = target {
                tell(main, Event::Open { root, relative });
            }
        }
        (Act::Select(row), Some(_)) => {
            select_row(list, row);
            send(list, LVM_ENSUREVISIBLE, row, 0);
        }
        _ => {}
    }
}

/// The row of a file's section header.
pub(super) fn header_above(lines: &[Line], row: usize) -> Option<usize> {
    lines
        .get(..=row)?
        .iter()
        .rposition(|line| matches!(line, Line::Header { .. }))
}

pub(super) fn on_key(state: &Rc<RefCell<State>>, key: u16) {
    let (main, list) = {
        let state = state.borrow();
        (state.main, state.list)
    };
    if key == VK_ESCAPE.0 {
        tell(main, Event::ToList);
        return;
    }
    if key == VK_F5.0 {
        tell(main, Event::Refresh);
        return;
    }
    let Some(row) = focused_row(list) else { return };
    // SAFETY: only reads the keyboard's state.
    let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
    if ctrl && key == u16::from(b'C') {
        let path = state.borrow().path_of(row);
        if let Some(path) = path {
            tell(main, Event::Copy { path });
        }
        return;
    }
    let line = state.borrow().lines.get(row).copied();
    match line {
        Some(Line::Header { .. }) if key == VK_LEFT.0 => act(state, Act::Fold(row, true)),
        Some(Line::Header { .. }) if key == VK_RIGHT.0 => act(state, Act::Fold(row, false)),
        Some(Line::File { .. }) if key == VK_LEFT.0 => {
            let header = header_above(&state.borrow().lines, row);
            if let Some(header) = header {
                act(state, Act::Select(header));
            }
        }
        _ => {}
    }
}

/// The list's notifications.
pub(super) fn on_notify(state: &Rc<RefCell<State>>, lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let header = unsafe { &*(lparam.0 as *const NMHDR) };
    if state.try_borrow().ok()?.list != header.hwndFrom {
        return None;
    }
    match header.code {
        LVN_GETDISPINFOW => {
            state.try_borrow_mut().ok()?.on_dispinfo(lparam);
            Some(LRESULT(0))
        }
        NM_CUSTOMDRAW => Some(state.try_borrow().ok()?.on_custom_draw(lparam)),
        // The list is virtual: nothing is found by typing.
        LVN_ODFINDITEMW => Some(LRESULT(-1)),
        // One click folds or unfolds a header.
        NM_CLICK => {
            // SAFETY: the structure that goes with this code.
            let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
            if let Ok(row) = usize::try_from(row) {
                act(state, Act::Toggle(row));
            }
            Some(LRESULT(0))
        }
        // Enter or a double click. On a header, Enter only: the double
        // click's first click already folded it.
        LVN_ITEMACTIVATE => {
            // SAFETY: the structure that goes with this code.
            let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
            if let Ok(row) = usize::try_from(row) {
                act(state, Act::Open(row));
                // SAFETY: only reads the keyboard's state.
                if unsafe { GetKeyState(i32::from(VK_RETURN.0)) } < 0 {
                    act(state, Act::Toggle(row));
                }
            }
            Some(LRESULT(0))
        }
        LVN_KEYDOWN => {
            // SAFETY: this code carries an NMLVKEYDOWN.
            let key = unsafe { (*(lparam.0 as *const NMLVKEYDOWN)).wVKey };
            on_key(state, key);
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// The right button, or the menu key.
pub(super) fn on_context_menu(state: &Rc<RefCell<State>>, lparam: LPARAM) {
    let list = state.borrow().list;
    // The selected line: a click on no line leaves none, though the focus
    // mark stays where it was.
    let Some(row) = selected_row(list) else {
        return;
    };
    let (path, main) = {
        let state = state.borrow();
        (state.path_of(row), state.main)
    };
    let Some(path) = path else { return };
    let at = if lparam.0 == -1 {
        let mut area = RECT::default();
        send(list, LVM_GETITEMRECT, row, &mut area as *mut _ as isize);
        let mut at = POINT {
            x: area.left,
            y: area.bottom,
        };
        // SAFETY: converts for our own child.
        let _ = unsafe { ClientToScreen(list, &mut at) };
        at
    } else {
        let (x, y) = lparam_point(lparam);
        POINT { x, y }
    };
    tell(main, Event::Menu { path, at });
}

/// The resize cursor over the panel's left edge (`WM_SETCURSOR`; `wparam`
/// the window under the pointer).
fn on_set_cursor(shared: &Rc<RefCell<State>>, hwnd: HWND, wparam: WPARAM) -> Option<LRESULT> {
    let state = shared.try_borrow().ok()?;
    let mut at = y_core::monitor::cursor_position().unwrap_or_default();
    // SAFETY: converts for our own window.
    let _ = unsafe { ScreenToClient(hwnd, &mut at) };
    let on_edge = HWND(wparam.0 as _) == hwnd && at.x < scale(EDGE, state.dpi);
    if !on_edge {
        return None;
    }
    // SAFETY: a system cursor.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, IDC_SIZEWE) {
            SetCursor(Some(cursor));
        }
    }
    Some(LRESULT(1))
}

/// The pointer moved: the width while the edge is dragged, else the
/// header button under it.
fn on_mouse_move(shared: &Rc<RefCell<State>>, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
    let at = lparam_point(lparam);
    let (width, _) = client_size(hwnd);
    let mut state = shared.try_borrow_mut().ok()?;
    if state.dragging {
        // The right edge stays: the width is what is left of it,
        // from the pointer.
        tell(state.main, Event::Resize(width - at.0));
        return Some(LRESULT(0));
    }
    let hover = state.button_at(at, width);
    if hover != state.hover {
        state.hover = hover;
        // SAFETY: repaint our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
    if !state.tracking {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: a valid structure for our own window.
        let _ = unsafe { TrackMouseEvent(&mut event) };
        state.tracking = true;
    }
    Some(LRESULT(0))
}

/// The left button came up: the end of a resize, or a header button's
/// click.
fn on_button_up(shared: &Rc<RefCell<State>>, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
    let (width, _) = client_size(hwnd);
    let (dragged, button, main) = {
        let mut state = shared.try_borrow_mut().ok()?;
        let dragged = std::mem::take(&mut state.dragging);
        let button = state.button_at(lparam_point(lparam), width);
        (dragged, button, state.main)
    };
    if dragged {
        // SAFETY: a query, then our own capture given up.
        if unsafe { GetCapture() } == hwnd {
            let _ = unsafe { ReleaseCapture() };
        }
        tell(main, Event::Resized);
    } else if let Some(button) = button {
        tell(
            main,
            match button {
                Button::Refresh => Event::Refresh,
                Button::Close => Event::Close,
            },
        );
    }
    Some(LRESULT(0))
}

/// The window's handler. All is in the shared state, borrowed only while no
/// message that could come back is sent.
pub(super) struct Handler(pub(super) Rc<RefCell<Option<Rc<RefCell<State>>>>>);

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let shared = self.0.try_borrow().ok()?.clone()?;
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                shared.try_borrow_mut().ok()?.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_NOTIFY => on_notify(&shared, lparam),
            WM_SETFOCUS => {
                let list = shared.try_borrow().ok()?.list;
                // SAFETY: our own child.
                let _ = unsafe { SetFocus(Some(list)) };
                Some(LRESULT(0))
            }
            WM_CONTEXTMENU => {
                on_context_menu(&shared, lparam);
                Some(LRESULT(0))
            }
            WM_SETCURSOR => on_set_cursor(&shared, hwnd, wparam),
            WM_LBUTTONDOWN => {
                let (x, _) = lparam_point(lparam);
                let edge = {
                    let mut state = shared.try_borrow_mut().ok()?;
                    state.dragging = x < scale(EDGE, state.dpi);
                    state.dragging
                };
                if edge {
                    // SAFETY: our own window.
                    unsafe { SetCapture(hwnd) };
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => on_mouse_move(&shared, hwnd, lparam),
            WM_MOUSELEAVE => {
                let mut state = shared.try_borrow_mut().ok()?;
                state.tracking = false;
                if state.hover.take().is_some() {
                    // SAFETY: repaint our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => on_button_up(&shared, hwnd, lparam),
            WM_CAPTURECHANGED => {
                let mut state = shared.try_borrow_mut().ok()?;
                if std::mem::take(&mut state.dragging) {
                    tell(state.main, Event::Resized);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}
