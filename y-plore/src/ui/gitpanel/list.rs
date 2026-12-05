//! The list control's helpers: the focused and selected rows, the list
//! filled again from the model, its place and its one column.

use super::*;

pub(super) fn focused_row(list: HWND) -> Option<usize> {
    usize::try_from(send(
        list,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_FOCUSED as isize,
    ))
    .ok()
}

pub(super) fn selected_row(list: HWND) -> Option<usize> {
    usize::try_from(send(
        list,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_SELECTED as isize,
    ))
    .ok()
}

pub(super) fn select_row(list: HWND, row: usize) {
    let item = LVITEMW {
        mask: LVIF_STATE,
        state: SELECTED_AND_FOCUSED,
        stateMask: SELECTED_AND_FOCUSED,
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, row, &item as *const _ as isize);
}

/// The key of the selected line, then the new lines shown with it selected
/// again. `change` makes the new lines. No borrow of the state is held while
/// the list is told, since it notifies back.
pub(super) fn relist(state: &Rc<RefCell<State>>, change: impl FnOnce(&mut State)) {
    let list = state.borrow().list;
    let picked = selected_row(list);
    let (count, selected) = {
        let mut state = state.borrow_mut();
        let key: Option<Key> = picked.and_then(|row| {
            let line = *state.lines.get(row)?;
            state.model.as_ref()?.key(line)
        });
        change(&mut state);
        state.lines = state
            .model
            .as_ref()
            .map_or_else(Vec::new, |model| model.lines(state.folds));
        let selected = key
            .as_ref()
            .and_then(|key| state.model.as_ref()?.find(&state.lines, key));
        (state.lines.len(), selected)
    };
    // Nothing stays selected by its row: the rows may be other files now.
    let clear = LVITEMW {
        stateMask: SELECTED_AND_FOCUSED,
        ..Default::default()
    };
    send(
        list,
        LVM_SETITEMSTATE,
        usize::MAX,
        &clear as *const _ as isize,
    );
    send(list, LVM_SETITEMCOUNT, count, LVSICF_NOSCROLL as isize);
    if let Some(row) = selected {
        select_row(list, row);
    }
    // SAFETY: our own child.
    let _ = unsafe { ShowWindow(list, if count == 0 { SW_HIDE } else { SW_SHOWNA }) };
    // SAFETY: repaint our own child.
    let _ = unsafe { InvalidateRect(Some(list), None, false) };
}

/// The list fills the panel under the header, right of the edge; its one
/// column fills it.
pub(super) fn place_list(hwnd: HWND, list: HWND, dpi: u32) {
    let (width, height) = client_size(hwnd);
    let (edge, header) = (scale(EDGE, dpi), scale(HEADER, dpi));
    // SAFETY: our own child.
    let _ = unsafe {
        MoveWindow(
            list,
            edge,
            header,
            (width - edge).max(0),
            (height - header).max(0),
            true,
        )
    };
    fit_column(list);
}

pub(super) fn fit_column(list: HWND) {
    let mut client = RECT::default();
    // SAFETY: a query of our own child.
    let _ = unsafe { GetClientRect(list, &mut client) };
    send(list, LVM_SETCOLUMNWIDTH, 0, client.right as isize);
}
