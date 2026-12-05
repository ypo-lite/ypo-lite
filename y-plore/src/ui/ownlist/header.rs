//! The header: Windows' own header control, alone, above our rows (as S18
//! and S19). A click on a title sorts; a divider dragged resizes a column.
//! Its items are the columns shown ([`Columns`]), in their order: the git
//! column's item comes and goes with it.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{HFONT, ScreenToClient, SetTextColor};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, HDF_CENTER, HDF_LEFT,
    HDF_RIGHT, HDF_SORTDOWN, HDF_SORTUP, HDF_STRING, HDHITTESTINFO, HDI_FORMAT, HDI_ORDER,
    HDI_TEXT, HDI_WIDTH, HDITEMW, HDM_DELETEITEM, HDM_GETITEMCOUNT, HDM_GETITEMW, HDM_HITTEST,
    HDM_INSERTITEMW, HDM_SETITEMW, HDN_BEGINDRAG, HDN_DIVIDERDBLCLICKW, HDN_ENDDRAG,
    HDN_ITEMCHANGEDW, HDN_ITEMCLICKW, HDS_BUTTONS, HDS_DRAGDROP, HDS_FULLDRAG, HDS_HORZ,
    HEADER_CONTROL_FORMAT_FLAGS, NM_CUSTOMDRAW, NM_RCLICK, NMCUSTOMDRAW, NMHDR, NMHEADERW,
    SetWindowTheme, WC_HEADERW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WM_THEMECHANGED,
    WS_CHILD, WS_VISIBLE,
};
use windows::core::{PCWSTR, PWSTR, Result, w};
use y_plore::controls::dark::UxDark;
use y_plore::controls::text::wide;
use y_plore::listing::SortKey;

use super::columns::{Column, Columns};
use super::{Core, notify, with};
use crate::ui::view::control::Notice;

fn send(header: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own header; what is pointed to lives over the call.
    unsafe { SendMessageW(header, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// How an item is written: the cells under it are on the right (Size) or
/// centred (Git), and `arrow` is the sort arrow (`Some(descending)`).
fn format(column: Column, arrow: Option<bool>) -> HEADER_CONTROL_FORMAT_FLAGS {
    let side = match column {
        Column::Size => HDF_RIGHT,
        Column::Git => HDF_CENTER,
        _ => HDF_LEFT,
    };
    let sort = match arrow {
        Some(true) => HDF_SORTDOWN.0,
        Some(false) => HDF_SORTUP.0,
        None => 0,
    };
    HEADER_CONTROL_FORMAT_FLAGS(HDF_STRING.0 | side.0 | sort)
}

pub fn make(parent: HWND, font: HFONT, columns: &Columns, sort: (SortKey, bool)) -> Result<HWND> {
    let style =
        WINDOW_STYLE(HDS_HORZ | HDS_BUTTONS | HDS_FULLDRAG | HDS_DRAGDROP) | WS_CHILD | WS_VISIBLE;
    // SAFETY: plain child creation.
    let header = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WC_HEADERW,
            PCWSTR::null(),
            style,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            None,
            None,
        )
    }?;
    send(header, WM_SETFONT, font.0 as usize, 0);
    rebuild(header, columns, sort);
    // SAFETY: our own child; literals.
    let _ = unsafe { SetWindowTheme(header, w!("ItemsView"), PCWSTR::null()) };
    Ok(header)
}

/// The items are the columns shown, with their widths and the sort arrow:
/// at the start, when the git column comes or goes, and at a new DPI.
pub fn rebuild(header: HWND, columns: &Columns, sort: (SortKey, bool)) {
    while send(header, HDM_GETITEMCOUNT, 0, 0) > 0 {
        send(header, HDM_DELETEITEM, 0, 0);
    }
    let sorted = Column::of_key(sort.0);
    for (at, column) in columns.shown().enumerate() {
        let mut title = wide(column.title());
        let item = HDITEMW {
            mask: HDI_TEXT | HDI_WIDTH | HDI_FORMAT,
            cxy: columns.width(column),
            pszText: PWSTR(title.as_mut_ptr()),
            fmt: format(column, (column == sorted).then_some(sort.1)),
            ..Default::default()
        };
        send(header, HDM_INSERTITEMW, at, &item as *const _ as isize);
    }
}

/// The sort arrow on the column `sort` is by, and on no other (none if that
/// column is not shown: a sort by git where there is no git column).
pub fn set_arrow(header: HWND, items: &[Column], sort: (SortKey, bool)) {
    let sorted = Column::of_key(sort.0);
    for (at, &column) in items.iter().enumerate() {
        let mut item = HDITEMW {
            mask: HDI_FORMAT,
            ..Default::default()
        };
        send(header, HDM_GETITEMW, at, &mut item as *mut _ as isize);
        item.fmt.0 &= !(HDF_SORTUP.0 | HDF_SORTDOWN.0);
        if column == sorted {
            item.fmt.0 |= if sort.1 { HDF_SORTDOWN.0 } else { HDF_SORTUP.0 };
        }
        send(header, HDM_SETITEMW, at, &item as *const _ as isize);
    }
}

/// The dark or light theme of the header.
pub fn apply_theme(header: HWND, ux: &UxDark, dark: bool) {
    ux.allow_for_window(header, dark);
    let name = wide(if dark {
        "DarkMode_ItemsView"
    } else {
        "ItemsView"
    });
    // SAFETY: our own child; a NUL-terminated name.
    unsafe {
        let _ = SetWindowTheme(header, PCWSTR(name.as_ptr()), PCWSTR::null());
        SendMessageW(header, WM_THEMECHANGED, None, None);
    }
}

/// `WM_NOTIFY` of the window: the header's. `None` if it is not from it.
pub fn on_notify(core: &Core, lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let from = unsafe { &*(lparam.0 as *const NMHDR) };
    let (header, parent, hwnd, text) = with(core, |s| (s.header, s.parent, s.hwnd, s.header_text))?;
    if from.hwndFrom != header {
        return None;
    }
    match from.code {
        NM_CUSTOMDRAW => {
            // Its dark theme keeps the text black otherwise (spike S3).
            let Some(color) = text else {
                return Some(LRESULT(CDRF_DODEFAULT as isize));
            };
            // SAFETY: NM_CUSTOMDRAW carries an NMCUSTOMDRAW.
            let draw = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
            let answer = if draw.dwDrawStage == CDDS_PREPAINT {
                CDRF_NOTIFYITEMDRAW
            } else {
                if draw.dwDrawStage == CDDS_ITEMPREPAINT {
                    // SAFETY: the DC the header paints with.
                    unsafe { SetTextColor(draw.hdc, COLORREF(color)) };
                }
                CDRF_DODEFAULT
            };
            Some(LRESULT(answer as isize))
        }
        HDN_ITEMCLICKW => {
            // SAFETY: this code carries an NMHEADERW.
            let click = unsafe { &*(lparam.0 as *const NMHEADERW) };
            let column = usize::try_from(click.iItem)
                .ok()
                .and_then(|item| with(core, |s| s.items.get(item).copied()).flatten());
            if click.iButton.0 == 0
                && let Some(column) = column
            {
                notify(hwnd, parent, Notice::HeaderClicked(column.sort_key()));
            }
            Some(LRESULT(0))
        }
        HDN_ITEMCHANGEDW => {
            // SAFETY: this code carries an NMHEADERW.
            let change = unsafe { &*(lparam.0 as *const NMHEADERW) };
            // SAFETY: when not null it lives for the notification.
            if let Some(item) = unsafe { change.pitem.as_ref() }
                && item.mask.0 & HDI_WIDTH.0 != 0
            {
                with(core, |s| {
                    let column = usize::try_from(change.iItem)
                        .ok()
                        .and_then(|item| s.items.get(item).copied());
                    if let Some(column) = column {
                        s.columns.set_width(column, item.cxy);
                    }
                });
                super::repaint(core);
            }
            Some(LRESULT(0))
        }
        // The name does not move; the others may, to a place after it.
        HDN_BEGINDRAG => {
            // SAFETY: this code carries an NMHEADERW.
            let drag = unsafe { &*(lparam.0 as *const NMHEADERW) };
            let name = usize::try_from(drag.iItem)
                .ok()
                .and_then(|item| with(core, |s| s.items.get(item).copied()).flatten())
                == Some(Column::Name);
            // A non-zero answer stops the drag.
            Some(LRESULT(isize::from(name)))
        }
        HDN_ENDDRAG => {
            // SAFETY: this code carries an NMHEADERW; its item, when not null,
            // lives for the notification.
            let drag = unsafe { &*(lparam.0 as *const NMHEADERW) };
            let to = unsafe { drag.pitem.as_ref() }
                .filter(|item| item.mask.0 & HDI_ORDER.0 != 0)
                .and_then(|item| usize::try_from(item.iOrder).ok());
            let moved = usize::try_from(drag.iItem)
                .ok()
                .zip(to)
                .is_some_and(|(item, to)| {
                    with(core, |s| {
                        let column = s.items.get(item).copied()?;
                        let from = s.columns.shown().position(|shown| shown == column)?;
                        s.columns.move_shown(from, to).then_some(())
                    })
                    .flatten()
                    .is_some()
                });
            if moved {
                super::repaint(core);
            }
            // Stopped if it is a move that is not allowed.
            Some(LRESULT(isize::from(!moved)))
        }
        // Our own menu (the app's): which columns, git, fit, reset. Answered
        // so that no WM_CONTEXTMENU follows.
        NM_RCLICK => {
            let at = y_core::monitor::cursor_position().unwrap_or_default();
            let mut hit = HDHITTESTINFO {
                pt: at,
                ..Default::default()
            };
            // SAFETY: converts for our own header.
            let _ = unsafe { ScreenToClient(header, &mut hit.pt) };
            let item = send(header, HDM_HITTEST, 0, &mut hit as *mut _ as isize);
            let column = usize::try_from(item)
                .ok()
                .and_then(|item| with(core, |s| s.items.get(item).copied()).flatten());
            notify(
                hwnd,
                parent,
                Notice::HeaderMenu {
                    column,
                    at: (at.x, at.y),
                },
            );
            Some(LRESULT(1))
        }
        HDN_DIVIDERDBLCLICKW => {
            // SAFETY: this code carries an NMHEADERW.
            let divider = unsafe { &*(lparam.0 as *const NMHEADERW) };
            if let Ok(item) = usize::try_from(divider.iItem) {
                super::fit::to_content(core, item);
            }
            Some(LRESULT(0))
        }
        _ => Some(LRESULT(0)),
    }
}
