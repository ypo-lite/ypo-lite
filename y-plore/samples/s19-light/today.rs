//! Today's list: the app's own [`FileList`] (the common control, owner data),
//! fed by the same listing and the same shared system icons as the light one.
//! What the app paints on top of it (looks, git, files' own icons) is not
//! here, and is not in the light list either.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT};
use windows::Win32::UI::Controls::{
    LIST_VIEW_ITEM_STATE_FLAGS, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_GETCOUNTPERPAGE,
    LVM_GETSELECTEDCOUNT, LVM_SETITEMSTATE, LVN_GETDISPINFOW, LVN_ITEMCHANGED, LVN_KEYDOWN,
    LVN_ODFINDITEMW, LVN_ODSTATECHANGED, NMHDR, NMLVKEYDOWN,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F9;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SendMessageW};
use windows::core::Result;
use y_plore::icons::system_image_list_small;
use y_plore::listing::Listing;
use y_plore::ui::{FileList, message_font};

struct Today {
    list: FileList,
    listing: Rc<Listing>,
}

thread_local! {
    static TODAY: RefCell<Option<Today>> = const { RefCell::new(None) };
}

pub fn create(parent: HWND, listing: Rc<Listing>) -> Result<HWND> {
    // SAFETY: our own window.
    let dpi = unsafe { GetDpiForWindow(parent) };
    let list = FileList::create(parent, 1, dpi, system_image_list_small())?;
    // As the app has it.
    list.remove_edge();
    list.set_font(message_font(dpi));
    list.set_sort_arrow(0, false);
    let hwnd = list.hwnd;
    let rows = listing.rows();
    // The control may ask for rows as soon as it has a count.
    TODAY.set(Some(Today { list, listing }));
    set_count(hwnd, rows);
    state(hwnd, 0, LVIS_FOCUSED.0, LVIS_FOCUSED.0);
    Ok(hwnd)
}

fn send(list: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: our own control; pointers given live over the call.
    unsafe {
        SendMessageW(
            list,
            message,
            Some(windows::Win32::Foundation::WPARAM(wparam)),
            Some(LPARAM(lparam)),
        )
    }
    .0
}

fn set_count(list: HWND, rows: usize) {
    use windows::Win32::UI::Controls::LVM_SETITEMCOUNT;
    send(list, LVM_SETITEMCOUNT, rows, 0);
}

/// Sets `state` under `mask` on a row, or on all of them (`usize::MAX`).
fn state(list: HWND, row: usize, state: u32, mask: u32) {
    let item = LVITEMW {
        state: LIST_VIEW_ITEM_STATE_FLAGS(state),
        stateMask: LIST_VIEW_ITEM_STATE_FLAGS(mask),
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, row, &item as *const _ as isize);
}

/// For the checks.
#[cfg(test)]
pub fn select_row(list: HWND, row: usize) {
    let both = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
    state(list, row, both, both);
}

pub fn select_all(list: HWND) {
    state(list, usize::MAX, LVIS_SELECTED.0, LVIS_SELECTED.0);
}

pub fn selected(list: HWND) -> usize {
    send(list, LVM_GETSELECTEDCOUNT, 0, 0) as usize
}

pub fn rows_per_page(list: HWND) -> usize {
    send(list, LVM_GETCOUNTPERPAGE, 0, 0) as usize
}

/// `WM_NOTIFY`. The control may send one while we send it a message, so this
/// borrows only what it reads, and does nothing if it is already borrowed.
pub fn on_notify(parent: HWND, lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let header = unsafe { &*(lparam.0 as *const NMHDR) };
    let post = |message: u32| {
        // SAFETY: a message with no pointer.
        let _ = unsafe { PostMessageW(Some(parent), message, Default::default(), LPARAM(0)) };
    };
    match header.code {
        LVN_GETDISPINFOW => TODAY.with(|cell| {
            let mut today = cell.try_borrow_mut().ok()?;
            let Today { list, listing } = today.as_mut()?;
            if header.hwndFrom != list.hwnd {
                return None;
            }
            list.on_dispinfo(lparam, listing, |_, _, entry| entry.icon);
            Some(LRESULT(0))
        }),
        LVN_ODFINDITEMW => TODAY.with(|cell| {
            let today = cell.try_borrow().ok()?;
            let listing = &today.as_ref()?.listing;
            Some(LRESULT(FileList::on_find_item(lparam, listing)))
        }),
        LVN_ITEMCHANGED | LVN_ODSTATECHANGED => {
            post(crate::WM_CHANGED);
            Some(LRESULT(0))
        }
        LVN_KEYDOWN => {
            // SAFETY: this code carries an NMLVKEYDOWN.
            let key = unsafe { (*(lparam.0 as *const NMLVKEYDOWN)).wVKey };
            if key == VK_F9.0 {
                post(crate::light::WM_TRIM);
            }
            Some(LRESULT(0))
        }
        _ => None,
    }
}
