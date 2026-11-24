//! Win32 helpers the spikes share: strings, DPI, fonts, and the virtual list
//! view that shows a [`Listing`].

use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateFontIndirectW, HFONT};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::UI::Controls::{
    HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW, HDM_SETITEMW, HIMAGELIST,
    LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVFI_STRING, LVIF_IMAGE,
    LVIF_TEXT, LVM_GETHEADER, LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETIMAGELIST, LVM_SETITEMCOUNT, LVS_EDITLABELS, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_EX_HEADERDRAGDROP, LVS_EX_INFOTIP, LVS_OWNERDATA, LVS_REPORT, LVS_SHAREIMAGELISTS,
    LVS_SHOWSELALWAYS, LVSICF_NOINVALIDATEALL, LVSICF_NOSCROLL, LVSIL_SMALL, NMLVDISPINFOW,
    NMLVFINDITEMW, SetWindowTheme, WC_LISTVIEW,
};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;

use crate::model::civil_from_days;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, HMENU, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SendMessageW, WM_SETFONT,
    WS_CHILD, WS_CLIPSIBLINGS, WS_EX_CLIENTEDGE, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{PCWSTR, PWSTR, Result, w};

use crate::listing::{Entry, Listing};

pub use y_core::window::wide;

/// `value` device-independent pixels at `dpi`.
pub fn scale(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96) as i32
}

/// The system's message font (what dialogs and Explorer's list use) at `dpi`.
/// The caller owns it and deletes it with `DeleteObject`.
pub fn message_font(dpi: u32) -> HFONT {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: `metrics` is a valid buffer of the announced size.
    let _ = unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some(&mut metrics as *mut _ as *mut _),
            0,
            dpi,
        )
    };
    // SAFETY: a valid LOGFONTW.
    unsafe { CreateFontIndirectW(&metrics.lfMessageFont) }
}

/// A `FILETIME` (UTC) in local time, as minutes since 1601-01-01.
pub fn local_minutes(filetime: i64) -> Option<i64> {
    let utc = FILETIME {
        dwLowDateTime: filetime as u32,
        dwHighDateTime: (filetime >> 32) as u32,
    };
    let mut local = FILETIME::default();
    // SAFETY: both are valid FILETIMEs.
    unsafe { FileTimeToLocalFileTime(&utc, &mut local) }.ok()?;
    let ticks = ((local.dwHighDateTime as i64) << 32) | local.dwLowDateTime as i64;
    Some(ticks / 600_000_000)
}

/// Appends `2026-11-18 09:40` (local time) for a `FILETIME`.
pub fn push_time(out: &mut Vec<u16>, filetime: i64) {
    let Some(minutes) = local_minutes(filetime) else {
        return;
    };
    let (days, minute_of_day) = (minutes / 1440, minutes % 1440);
    let (year, month, day) = civil_from_days(days - 134_774); // 1601-01-01 → 1970-01-01
    let text = format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minute_of_day / 60,
        minute_of_day % 60
    );
    out.extend(text.encode_utf16());
}

/// Appends `12 KB` the way Explorer rounds (up, to the KB).
pub fn push_size(out: &mut Vec<u16>, bytes: u64) {
    let kb = bytes.div_ceil(1024);
    let digits = kb.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('\u{202F}');
        }
        grouped.push(c);
    }
    out.extend(format!("{grouped} KB").encode_utf16());
}

/// `1234567` → `1 234 567` (thin no-break spaces between the groups of three).
pub fn group_digits(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('\u{202F}');
        }
        grouped.push(c);
    }
    grouped
}

/// A size for people: `512 B`, `1.5 KB`, `12 MB`, `3.4 GB` (binary units, one
/// decimal below 10).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

pub const COLUMN_NAME: i32 = 0;
pub const COLUMN_MODIFIED: i32 = 1;
pub const COLUMN_SIZE: i32 = 2;

/// A report-mode, owner-data list view: it stores nothing per row and asks
/// for the text and icon of the rows it paints.
pub struct FileList {
    pub hwnd: HWND,
    /// Text handed to the control for the columns that are not the name;
    /// must outlive the notification, so it lives here.
    text: Vec<u16>,
}

impl FileList {
    pub fn create(parent: HWND, id: i32, dpi: u32, images: HIMAGELIST) -> Result<Self> {
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS;
        let list_style = LVS_REPORT | LVS_OWNERDATA | LVS_SHAREIMAGELISTS | LVS_SHOWSELALWAYS;
        // SAFETY: plain window creation; the parent outlives the child.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                WC_LISTVIEW,
                PCWSTR::null(),
                style | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(list_style),
                0,
                0,
                0,
                0,
                Some(parent),
                Some(HMENU(id as _)),
                None,
                None,
            )
        }?;
        let list = Self {
            hwnd,
            text: Vec::with_capacity(64),
        };
        let extended =
            LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_HEADERDRAGDROP | LVS_EX_INFOTIP;
        list.send(
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            extended as usize,
            extended as isize,
        );
        // The modern (Explorer) selection and hover look.
        // SAFETY: a valid window and literal.
        let _ = unsafe { SetWindowTheme(hwnd, w!("Explorer"), PCWSTR::null()) };
        list.send(LVM_SETIMAGELIST, LVSIL_SMALL as usize, images.0);
        for (column, (title, width, right)) in [
            ("Name", 320, false),
            ("Modified", 140, false),
            ("Size", 90, true),
        ]
        .into_iter()
        .enumerate()
        {
            let mut title = wide(title);
            let info = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                fmt: if right { LVCFMT_RIGHT } else { LVCFMT_LEFT },
                cx: scale(width, dpi),
                pszText: PWSTR(title.as_mut_ptr()),
                ..Default::default()
            };
            list.send(LVM_INSERTCOLUMNW, column, &info as *const _ as isize);
        }
        Ok(list)
    }

    /// Takes away the sunken border of the list: the app draws its own look
    /// around it.
    pub fn remove_edge(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_EX_CLIENTEDGE,
        };
        // SAFETY: our own child window.
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                self.hwnd,
                GWL_EXSTYLE,
                style & !(WS_EX_CLIENTEDGE.0 as isize),
            );
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// Lets the list start an in-place rename (F2). The caller answers
    /// `LVN_ENDLABELEDITW`.
    pub fn enable_label_edit(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, SetWindowLongPtrW,
        };
        // SAFETY: our own child window.
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
            SetWindowLongPtrW(self.hwnd, GWL_STYLE, style | LVS_EDITLABELS as isize);
        }
    }

    pub fn send(&self, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: messages to our own child control.
        unsafe {
            SendMessageW(
                self.hwnd,
                message,
                Some(WPARAM(wparam)),
                Some(LPARAM(lparam)),
            )
        }
        .0
    }

    pub fn set_font(&self, font: HFONT) {
        self.send(WM_SETFONT, font.0 as usize, 1);
    }

    pub fn set_dpi(&self, dpi: u32) {
        for (column, width) in [(0, 320), (1, 140), (2, 90)] {
            self.send(LVM_SETCOLUMNWIDTH, column, scale(width, dpi) as isize);
        }
    }

    /// Tells the control how many rows there are. `growing`: rows were only
    /// added at the end, so keep the scroll position and repaint little.
    pub fn set_count(&self, count: usize, growing: bool) {
        let flags = if growing {
            LVSICF_NOSCROLL | LVSICF_NOINVALIDATEALL
        } else {
            0
        };
        self.send(LVM_SETITEMCOUNT, count, flags as isize);
    }

    /// Answers `LVN_GETDISPINFOW`. The name is handed over without a copy:
    /// the arena keeps it NUL-terminated and alive until the listing changes,
    /// and the control does not keep the pointer past the paint. `image` says
    /// where the image of a row's entry (its row, its index) is in the list
    /// given to [`FileList::create`].
    pub fn on_dispinfo(
        &mut self,
        lparam: LPARAM,
        listing: &Listing,
        image: impl FnOnce(usize, usize, &Entry) -> i32,
    ) {
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
        let item = &mut info.item;
        let row = item.iItem as usize;
        let Some((index, entry)) = listing.row(row) else {
            return;
        };

        if item.mask.contains(LVIF_IMAGE) {
            item.iImage = image(row, index, entry);
        }
        if !item.mask.contains(LVIF_TEXT) {
            return;
        }
        match item.iSubItem {
            COLUMN_NAME => item.pszText = PWSTR(listing.name_ptr(index).0 as *mut u16),
            COLUMN_MODIFIED | COLUMN_SIZE => {
                self.text.clear();
                if item.iSubItem == COLUMN_MODIFIED {
                    push_time(&mut self.text, entry.modified);
                } else if !entry.is_dir() {
                    push_size(&mut self.text, entry.size);
                }
                self.text.push(0);
                item.pszText = PWSTR(self.text.as_mut_ptr());
            }
            _ => {}
        }
    }

    /// Answers `LVN_ODFINDITEMW`, what an owner-data list asks when the user
    /// types a name (type-ahead): the row to select, or -1. Without this the
    /// keyboard cannot jump by letters in a virtual list.
    pub fn on_find_item(lparam: LPARAM, listing: &Listing) -> isize {
        // SAFETY: the control sends a valid NMLVFINDITEMW for this code.
        let find = unsafe { &*(lparam.0 as *const NMLVFINDITEMW) };
        if !find.lvfi.flags.contains(LVFI_STRING) || find.lvfi.psz.is_null() {
            return -1;
        }
        // SAFETY: a NUL-terminated string that lives for the notification.
        let typed = unsafe { find.lvfi.psz.as_wide() };
        listing
            .find_prefix(find.iStart.max(0) as usize, typed)
            .map_or(-1, |row| row as isize)
    }

    /// Shows the sort arrow on `column` and clears it on the others.
    pub fn set_sort_arrow(&self, column: i32, descending: bool) {
        let header = HWND(self.send(LVM_GETHEADER, 0, 0) as _);
        for index in 0..3 {
            let mut item = HDITEMW {
                mask: HDI_FORMAT,
                ..Default::default()
            };
            // SAFETY: messages to the list's own header.
            unsafe {
                SendMessageW(
                    header,
                    HDM_GETITEMW,
                    Some(WPARAM(index)),
                    Some(LPARAM(&mut item as *mut _ as isize)),
                );
                item.fmt.0 &= !(HDF_SORTUP.0 | HDF_SORTDOWN.0);
                if index as i32 == column {
                    item.fmt.0 |= if descending {
                        HDF_SORTDOWN.0
                    } else {
                        HDF_SORTUP.0
                    };
                }
                SendMessageW(
                    header,
                    HDM_SETITEMW,
                    Some(WPARAM(index)),
                    Some(LPARAM(&item as *const _ as isize)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_by_three() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_000), "1\u{202F}000");
        assert_eq!(group_digits(1_234_567), "1\u{202F}234\u{202F}567");
    }

    #[test]
    fn sizes_use_binary_units_with_one_decimal_below_ten() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(12 * 1024 * 1024), "12 MB");
        assert_eq!(
            format_size(3 * 1024 * 1024 * 1024 + 400 * 1024 * 1024),
            "3.4 GB"
        );
    }
}
