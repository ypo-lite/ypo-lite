//! The window's layout and scrolling: the scroll bars, the header's
//! place, a row brought into view.

use super::*;

/// The room between the grid's picture and its name, and at the name's sides,
/// at 100 %.
pub(super) const GRID_GAP: i32 = 3;

pub(super) fn inside(area: RECT, x: i32, y: i32) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

/// Repaints the window.
pub(super) fn repaint(core: &Core) {
    if let Some(hwnd) = with(core, |s| s.hwnd) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// Keeps the scroll position inside the rows, and shows it on the bar.
pub(super) fn update_scroll(core: &Core) {
    let Some((hwnd, down, across)) = with(core, |s| {
        let g = s.geometry();
        s.scroll = g.clamp(s.scroll);
        s.scroll_x = g.clamp_x(s.scroll_x);
        let down = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (g.content_height() - 1).max(0),
            nPage: g.view_height() as u32,
            nPos: s.scroll,
            ..Default::default()
        };
        // The bar is there only when the columns do not fit.
        let across = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (g.content - 1).max(0),
            nPage: g.width.max(1) as u32,
            nPos: s.scroll_x,
            ..Default::default()
        };
        (s.hwnd, down, across)
    }) else {
        return;
    };
    // SAFETY: our own window's scroll bars; nothing is borrowed.
    unsafe {
        SetScrollInfo(hwnd, SB_VERT, &down, true);
        SetScrollInfo(hwnd, SB_HORZ, &across, true);
    }
}

/// The header follows the window's width, and the scroll bar its height.
/// Which columns are shown, or their order or widths, changed from outside the
/// header: its items are made again, and the rows follow.
pub(super) fn columns_changed(core: &Core) {
    let Some((header, columns, sort)) = with(core, |s| {
        s.items = s.columns.shown().collect();
        // The sideways scroll may now be past the end.
        s.scroll_x = 0;
        (s.header, s.columns, s.sort)
    }) else {
        return;
    };
    header::rebuild(header, &columns, sort);
    layout(core);
}

pub(super) fn layout(core: &Core) {
    update_scroll(core);
    place_header(core);
    repaint(core);
    rename::fit(core);
}

/// The header goes with the columns: scrolled to the left as they are, and as
/// wide as they are if that is more than the window. The grid has none.
pub(super) fn place_header(core: &Core) {
    let Some((header, left, width, top, grid)) = with(core, |s| {
        let g = s.geometry();
        (
            s.header,
            -g.scroll_x,
            g.width.max(g.content),
            g.top,
            !s.has_columns(),
        )
    }) else {
        return;
    };
    // SAFETY: our own child; nothing is borrowed.
    unsafe {
        y_core::window::show(header, if grid { SW_HIDE } else { SW_SHOW });
        if !grid {
            let _ = MoveWindow(header, left, 0, width, top, true);
        }
    }
}

/// Scrolls the columns to `wanted` pixels from the left.
pub(super) fn scroll_x_to(core: &Core, wanted: i32) {
    let Some((hwnd, before)) = with(core, |s| (s.hwnd, s.scroll_x)) else {
        return;
    };
    // What waits to be painted is painted where it is, before anything moves.
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { UpdateWindow(hwnd) };
    let Some(after) = with(core, |s| {
        s.scroll_x = s.geometry().clamp_x(wanted);
        s.hover = None;
        s.scroll_x
    }) else {
        return;
    };
    if after == before {
        return;
    }
    update_scroll(core);
    place_header(core);
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    // A name being edited goes with its row.
    rename::fit(core);
}

/// Scrolls to `wanted` pixels. What stays on the screen is moved by Windows,
/// and only the rows that come in are painted.
pub(super) fn scroll_to(core: &Core, wanted: i32) {
    let Some((hwnd, before)) = with(core, |s| (s.hwnd, s.scroll)) else {
        return;
    };
    // What waits to be painted is painted where it is, before anything moves.
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { UpdateWindow(hwnd) };
    let Some((after, area)) = with(core, |s| {
        let g = s.geometry();
        s.scroll = g.clamp(wanted);
        s.hover = None;
        let area = RECT {
            left: 0,
            top: g.top,
            right: g.width,
            bottom: g.height,
        };
        (s.scroll, area)
    }) else {
        return;
    };
    if after == before {
        return;
    }
    update_scroll(core);
    // SAFETY: our own window, a rectangle that lives over the calls.
    unsafe {
        if (after - before).abs() < area.bottom - area.top {
            ScrollWindowEx(
                hwnd,
                0,
                before - after,
                Some(&raw const area),
                Some(&raw const area),
                None,
                None,
                SW_INVALIDATE,
            );
        } else {
            let _ = InvalidateRect(Some(hwnd), Some(&area), false);
        }
    }
    // A name being edited goes with its row.
    rename::fit(core);
}

/// Scrolls as little as needed for `row` to show (the list: sideways).
pub(super) fn show_row(core: &Core, row: usize) {
    if let Some((wanted, sideways)) = with(core, |s| {
        let g = s.geometry();
        (g.scroll_to_show(row), g.sideways())
    }) {
        if sideways {
            scroll_x_to(core, wanted);
        } else {
            scroll_to(core, wanted);
        }
    }
}
