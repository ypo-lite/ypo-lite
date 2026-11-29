//! Details' columns: **Windows' own header control**, alone, above our lines.
//! It resizes, shows the sort arrow and takes the clicks; we are its parent.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT};
use windows::Win32::Graphics::Gdi::SetTextColor;
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, HDF_LEFT, HDF_RIGHT,
    HDF_SORTDOWN, HDF_SORTUP, HDF_STRING, HDI_FORMAT, HDI_TEXT, HDI_WIDTH, HDITEMW,
    HDM_INSERTITEMW, HDM_SETITEMW, HDN_ITEMCHANGEDW, HDN_ITEMCLICKW, HDS_BUTTONS, HDS_FULLDRAG,
    HDS_HORZ, HEADER_CONTROL_FORMAT_FLAGS, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, NMHEADERW,
    WC_HEADERW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, MoveWindow, SW_HIDE, SW_SHOW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_SETFONT, WS_CHILD,
};
use windows::core::{PCWSTR, PWSTR, Result};
use y_plore::ui::wide;

use crate::order::SortKey;
use crate::settings::Layout;
use crate::state_send::send;

use super::{COLUMNS, rearrange, refresh, with};

const KEYS: [SortKey; 4] = [
    SortKey::Name,
    SortKey::Modified,
    SortKey::Type,
    SortKey::Size,
];

/// The size column is against the right.
fn header_format(column: usize) -> HEADER_CONTROL_FORMAT_FLAGS {
    let side = if column == 3 { HDF_RIGHT } else { HDF_LEFT };
    HEADER_CONTROL_FORMAT_FLAGS(HDF_STRING.0 | side.0)
}

pub fn create(parent: HWND) -> Result<HWND> {
    let style = WINDOW_STYLE(HDS_HORZ | HDS_BUTTONS | HDS_FULLDRAG) | WS_CHILD;
    // SAFETY: plain child creation.
    unsafe {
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
    }
}

/// Puts the columns in, once.
pub fn fill(header: HWND) {
    let Some((widths, font)) = with(|l| (l.widths, l.fonts.plain)) else {
        return;
    };
    send(header, WM_SETFONT, font.0 as usize, 0);
    for (at, ((title, _), width)) in COLUMNS.iter().zip(widths).enumerate() {
        let mut title = wide(title);
        let item = HDITEMW {
            mask: HDI_TEXT | HDI_WIDTH | HDI_FORMAT,
            cxy: width,
            pszText: PWSTR(title.as_mut_ptr()),
            fmt: header_format(at),
            ..Default::default()
        };
        send(header, HDM_INSERTITEMW, at, &item as *const _ as isize);
    }
}

/// Shows or hides the header, places it, and sets the sort arrow.
pub fn apply() {
    let Some((header, shown, width, height, sort, descending)) = with(|l| {
        (
            l.header,
            l.settings.layout == Layout::Details,
            l.client().0,
            l.top_edge(),
            l.settings.sort,
            l.settings.descending,
        )
    }) else {
        return;
    };
    // SAFETY: our own child.
    unsafe {
        let _ = ShowWindow(header, if shown { SW_SHOW } else { SW_HIDE });
        let _ = MoveWindow(header, 0, 0, width, height, true);
    }
    for (at, key) in KEYS.into_iter().enumerate() {
        let mut fmt = header_format(at);
        if key == sort {
            fmt.0 |= if descending {
                HDF_SORTDOWN.0
            } else {
                HDF_SORTUP.0
            };
        }
        let item = HDITEMW {
            mask: HDI_FORMAT,
            fmt,
            ..Default::default()
        };
        send(header, HDM_SETITEMW, at, &item as *const _ as isize);
    }
}

/// `WM_NOTIFY` from the header.
pub fn on_notify(lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let from = unsafe { &*(lparam.0 as *const NMHDR) };
    if with(|l| l.header) != Some(from.hwndFrom) {
        return None;
    }
    match from.code {
        HDN_ITEMCHANGEDW => {
            // SAFETY: this code carries an NMHEADERW.
            let change = unsafe { &*(lparam.0 as *const NMHEADERW) };
            if !change.pitem.is_null() {
                // SAFETY: checked not null; lives for the notification.
                let item = unsafe { &*change.pitem };
                if item.mask.0 & HDI_WIDTH.0 != 0 {
                    with(|l| {
                        if let Some(width) = l.widths.get_mut(change.iItem as usize) {
                            *width = item.cxy;
                        }
                    });
                    refresh();
                }
            }
            Some(LRESULT(0))
        }
        HDN_ITEMCLICKW => {
            // SAFETY: this code carries an NMHEADERW.
            let at = unsafe { (*(lparam.0 as *const NMHEADERW)).iItem } as usize;
            if let Some(&key) = KEYS.get(at) {
                rearrange(|s| s.sort_by(key));
            }
            Some(LRESULT(0))
        }
        // The dark header's text stays black otherwise (spike S3).
        NM_CUSTOMDRAW => {
            // SAFETY: this code carries an NMCUSTOMDRAW.
            let draw = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
            if !with(|l| l.settings.dark).unwrap_or(false) {
                return None;
            }
            if draw.dwDrawStage == CDDS_PREPAINT {
                return Some(LRESULT(CDRF_NOTIFYITEMDRAW as isize));
            }
            if draw.dwDrawStage == CDDS_ITEMPREPAINT {
                // SAFETY: the DC the header paints with.
                unsafe { SetTextColor(draw.hdc, COLORREF(0x00F0_F0F0)) };
            }
            Some(LRESULT(CDRF_DODEFAULT as isize))
        }
        _ => None,
    }
}
