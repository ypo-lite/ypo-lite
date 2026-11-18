//! Spike S9: the column view (Miller columns, as in the macOS Finder). Each
//! column lists one folder; selecting a folder opens its column to the
//! right, selecting a file shows its details there instead. See
//! `docs/spikes.md`.
//!
//! ```text
//! s9-columns [folder]
//! ```
//!
//! The first column lists the drives; the start folder (default: the user's
//! profile) is revealed column by column, each level selected in its parent.
//!
//! Built from what S1 and S3 settled on: one owner-data list view per column
//! (the themed common control, so keyboard, type-ahead and label tips come
//! for free), the compact [`Listing`] behind it, the system image list. The
//! columns sit side by side in a child window that scrolls horizontally and
//! keeps the newest column in view. Only the newest column is ever being
//! read, by the one background [`Lister`] of the window; a newer selection
//! cancels the reading of the previous one.
//!
//! Selection changes are not followed inside the list's notification: the
//! notification posts `WM_FOLLOW`, and the posted message reads the
//! selection then. Moving the selection sends a "deselected" then a
//! "selected" notification, which this turns into one step, and the list
//! views are created and destroyed outside their siblings' notifications.
//!
//! Keys: ↑/↓ (and type-ahead) in a column; → or Enter goes into the selected
//! folder's column (selecting its first entry); ← or Backspace back to the
//! parent column; Enter or double-click on a file opens it; F5 re-reads the
//! focused column; F9 trims the working set.
//!
//! Spike limits: fixed column width, light theme only, hidden and system
//! files shown, no watcher.

#![windows_subsystem = "windows"]

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_3DLIGHT, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, DT_END_ELLIPSIS,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetSysColor, GetSysColorBrush, HFONT, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_SYSTEM, GetDriveTypeW, GetLogicalDrives,
};
use windows::Win32::UI::Controls::{
    LIST_VIEW_ITEM_STATE_FLAGS, LVCF_FMT, LVCF_WIDTH, LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW,
    LVFI_STRING, LVIF_IMAGE, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE,
    LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETIMAGELIST, LVM_SETITEMCOUNT, LVM_SETITEMSTATE, LVN_GETDISPINFOW, LVN_ITEMACTIVATE,
    LVN_ITEMCHANGED, LVN_KEYDOWN, LVN_ODFINDITEMW, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_EX_LABELTIP, LVS_NOCOLUMNHEADER, LVS_OWNERDATA, LVS_REPORT,
    LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVS_SINGLESEL, LVSICF_NOINVALIDATEALL, LVSICF_NOSCROLL,
    LVSIL_SMALL, NM_SETFOCUS, NMHDR, NMITEMACTIVATE, NMLISTVIEW, NMLVDISPINFOW, NMLVFINDITEMW,
    NMLVKEYDOWN, SB_SETTEXTW, SBARS_SIZEGRIP, STATUSCLASSNAMEW, SetScrollInfo, SetWindowTheme,
    WC_LISTVIEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_BACK, VK_F5, VK_F9, VK_LEFT, VK_RIGHT,
};
use windows::Win32::UI::Shell::{
    SHGSI_SMALLICON, SHGSI_SYSICONINDEX, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO,
    SIID_DRIVECD, SIID_DRIVEFIXED, SIID_DRIVENET, SIID_DRIVEREMOVE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DestroyWindow, GetClientRect, GetScrollInfo, GetWindowRect,
    KillTimer, MoveWindow, PostMessageW, SB_HORZ, SB_LINELEFT, SB_LINERIGHT, SB_PAGELEFT,
    SB_PAGERIGHT, SB_THUMBPOSITION, SB_THUMBTRACK, SCROLLINFO, SIF_ALL, SIF_PAGE, SIF_POS,
    SIF_RANGE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetTimer, SetWindowPos,
    ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CREATE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_HSCROLL, WM_NOTIFY, WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_TIMER,
    WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_HSCROLL, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
    WS_VISIBLE,
};
use windows::core::{PCWSTR, PWSTR, Result, w};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::icons::system_image_list_small;
use y_plore::lister::{Lister, Update, take};
use y_plore::listing::{Collation, Listing, Method, SortKey};
use y_plore::metrics::{memory, trim};
use y_plore::ui::{message_font, push_size, push_time, scale, wide};

/// What the lister posts to the strip.
const WM_LISTED: u32 = WM_APP + 1;
/// Posted by a list's selection change: `wParam` is the list's `HWND`.
const WM_FOLLOW: u32 = WM_APP + 2;
/// Sent by the main window when its DPI changes: `wParam` is the new DPI.
const WM_STRIP_DPI: u32 = WM_APP + 3;
/// Sent by the main window's timer: refresh the status bar (memory).
const WM_STRIP_STATUS: u32 = WM_APP + 4;

/// Device-independent widths.
const COLUMN_W: i32 = 220;
const INFO_W: i32 = 280;
const CHEVRON_W: i32 = 22;
const SEPARATOR: i32 = 1;

const TIMER: usize = 1;

/// What a column lists.
#[derive(Clone)]
enum Source {
    Drives,
    /// A folder, no trailing separator except for a drive root.
    Folder(String),
}

struct Column {
    list: HWND,
    source: Source,
    listing: Listing,
    /// The entry (an index into `listing`, not a row) whose column or
    /// details are shown to the right; `None` when nothing is selected.
    followed: Option<u32>,
}

/// The details shown right of the last column when a file is selected.
struct FileInfo {
    name: String,
    size: u64,
    modified: i64,
    attributes: u32,
}

/// The last listing's numbers, for the status bar.
struct Stats {
    path: String,
    entries: usize,
    read: Duration,
    first: Option<Duration>,
    shown: Duration,
    error: Option<String>,
}

/// The horizontally scrolling child that holds the columns.
struct Strip {
    hwnd: HWND,
    status: HWND,
    dpi: u32,
    font: HFONT,
    columns: Vec<Column>,
    lister: Option<Lister>,
    /// The generation and list of the column being read, if any.
    loading: Option<(u64, HWND)>,
    requested: Instant,
    /// The names still to select while revealing the start folder.
    pending: Vec<String>,
    /// A selection is being set by us: the reveal goes on.
    programmatic: bool,
    /// The column that has the keyboard focus.
    focused: usize,
    /// A remembered selection to put back, in a column being read, without
    /// moving the focus (unlike `pending`, the reveal of the start folder).
    restore: Option<(HWND, String)>,
    /// The name selected in each column, from the first one: what the user
    /// chose, remembered while the columns right of the focus are closed.
    /// Choosing another entry in a column forgets what came after it.
    chain: Vec<String>,
    scroll: i32,
    file: Option<FileInfo>,
    /// Text handed to the list views; must outlive each notification.
    text: Vec<u16>,
    stats: Option<Stats>,
    /// Time to follow the last selection (list views created or destroyed,
    /// listing requested).
    follow_time: Duration,
    /// The folder revealed at start.
    start: String,
}

fn ms(duration: Duration) -> String {
    format!("{:.1} ms", duration.as_secs_f64() * 1000.0)
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own windows and controls.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// `name` inside `dir`; `dir` `None` is the drive list (`C:` → `C:\`).
fn join(dir: Option<&str>, name: &str) -> String {
    match dir {
        None => format!("{name}\\"),
        Some(dir) if dir.ends_with('\\') => format!("{dir}{name}"),
        Some(dir) => format!("{dir}\\{name}"),
    }
}

/// Stock icon index in the system image list.
fn stock_icon(id: SHSTOCKICONID) -> i32 {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure for the shell to fill.
    match unsafe { SHGetStockIconInfo(id, SHGSI_SYSICONINDEX | SHGSI_SMALLICON, &mut info) } {
        Ok(()) => info.iSysImageIndex,
        Err(_) => 0,
    }
}

/// The drives, as a listing of folders named `C:`, `D:`... Their type comes
/// from `GetDriveTypeW`, which does not touch the drive.
fn drives() -> Listing {
    let mut listing = Listing::default();
    // SAFETY: a plain query.
    let mask = unsafe { GetLogicalDrives() };
    for letter in 0..26u32 {
        if mask & (1 << letter) == 0 {
            continue;
        }
        let name = format!("{}:", char::from(b'A' + letter as u8));
        let root = wide(&format!("{name}\\"));
        // SAFETY: a NUL-terminated root path.
        let icon = match unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } {
            2 => stock_icon(SIID_DRIVEREMOVE),
            4 => stock_icon(SIID_DRIVENET),
            5 => stock_icon(SIID_DRIVECD),
            _ => stock_icon(SIID_DRIVEFIXED),
        };
        let name: Vec<u16> = name.encode_utf16().collect();
        listing.push(&name, FILE_ATTRIBUTE_DIRECTORY.0, 0, 0);
        let last = listing.len() - 1;
        listing.entry_mut(last).icon = icon;
    }
    listing
}

/// The columns to reveal `path` with: the first column's source and the
/// names to select, one per column. `C:\Users\me` → drives, `[C:, Users,
/// me]`; `\\server\share\x` → that share, `[x]`.
fn reveal_plan(path: &str) -> (Source, Vec<String>) {
    let path = path.replace('/', "\\");
    if let Some(rest) = path.strip_prefix("\\\\") {
        let parts: Vec<&str> = rest.split('\\').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            let share = format!("\\\\{}\\{}", parts[0], parts[1]);
            let names = parts[2..].iter().map(|p| p.to_string()).collect();
            return (Source::Folder(share), names);
        }
    }
    let names = path
        .split('\\')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    (Source::Drives, names)
}

impl Strip {
    fn s(&self, value: i32) -> i32 {
        scale(value, self.dpi)
    }

    fn column_w(&self) -> i32 {
        self.s(COLUMN_W)
    }

    fn pitch(&self) -> i32 {
        self.column_w() + SEPARATOR
    }

    /// The folder column `index` lists (`None` for the drives).
    fn dir(&self, index: usize) -> Option<&str> {
        match &self.columns[index].source {
            Source::Drives => None,
            Source::Folder(path) => Some(path),
        }
    }

    fn index_of(&self, list: HWND) -> Option<usize> {
        self.columns.iter().position(|c| c.list == list)
    }

    fn create_list(&self) -> Result<HWND> {
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS;
        let list_style = LVS_REPORT
            | LVS_NOCOLUMNHEADER
            | LVS_OWNERDATA
            | LVS_SINGLESEL
            | LVS_SHOWSELALWAYS
            | LVS_SHAREIMAGELISTS;
        // SAFETY: plain child creation; the strip outlives its lists.
        let list = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_LISTVIEW,
                PCWSTR::null(),
                style | WINDOW_STYLE(list_style),
                0,
                0,
                0,
                0,
                Some(self.hwnd),
                None,
                None,
                None,
            )
        }?;
        let extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        send(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            extended as usize,
            extended as isize,
        );
        // SAFETY: a valid window and literal.
        let _ = unsafe { SetWindowTheme(list, w!("Explorer"), PCWSTR::null()) };
        send(
            list,
            LVM_SETIMAGELIST,
            LVSIL_SMALL as usize,
            system_image_list_small().0,
        );
        for (index, right) in [(0, false), (1, true)] {
            let column = LVCOLUMNW {
                mask: LVCF_WIDTH | LVCF_FMT,
                fmt: if right { LVCFMT_RIGHT } else { LVCFMT_LEFT },
                cx: 0,
                ..Default::default()
            };
            send(list, LVM_INSERTCOLUMNW, index, &column as *const _ as isize);
        }
        send(list, WM_SETFONT, self.font.0 as usize, 0);
        Ok(list)
    }

    /// The name takes the width the vertical scroll bar leaves, the chevron
    /// the rest.
    fn fit(&self, list: HWND) {
        let mut client = RECT::default();
        // SAFETY: our own child.
        let _ = unsafe { GetClientRect(list, &mut client) };
        let chevron = self.s(CHEVRON_W);
        send(
            list,
            LVM_SETCOLUMNWIDTH,
            0,
            (client.right - chevron).max(0) as isize,
        );
        send(list, LVM_SETCOLUMNWIDTH, 1, chevron as isize);
    }

    fn set_count(&self, list: HWND, count: usize, growing: bool) {
        let flags = if growing {
            LVSICF_NOSCROLL | LVSICF_NOINVALIDATEALL
        } else {
            0
        };
        send(list, LVM_SETITEMCOUNT, count, flags as isize);
        self.fit(list);
    }

    fn selected_row(list: HWND) -> Option<usize> {
        let row = send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
        (row >= 0).then_some(row as usize)
    }

    /// Selects `row` (focus rectangle too) and scrolls it into view.
    fn select_row(&mut self, list: HWND, row: usize, programmatic: bool) {
        let item = LVITEMW {
            stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            state: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            ..Default::default()
        };
        self.programmatic = programmatic;
        send(list, LVM_SETITEMSTATE, row, &item as *const _ as isize);
        self.programmatic = false;
        send(list, LVM_ENSUREVISIBLE, row, 0);
    }

    // --- Columns ------------------------------------------------------------

    /// Adds a column for `source` at the right; a folder is read in the
    /// background, the drives at once.
    fn push_column(&mut self, source: Source) {
        let Ok(list) = self.create_list() else { return };
        let listing = match source {
            Source::Drives => drives(),
            Source::Folder(_) => Listing::default(),
        };
        let count = listing.len();
        self.columns.push(Column {
            list,
            source: source.clone(),
            listing,
            followed: None,
        });
        self.set_count(list, count, false);
        match source {
            Source::Drives => {
                self.loading = None;
                self.reveal_next();
            }
            Source::Folder(path) => {
                self.requested = Instant::now();
                let dir: Vec<u16> = path.encode_utf16().collect();
                if let Some(lister) = &self.lister {
                    let generation = lister.list(&dir, Method::HandleInfo);
                    self.loading = Some((generation, list));
                }
            }
        }
    }

    /// Removes the columns after `keep` (and the file details).
    fn truncate(&mut self, keep: usize) {
        for column in self.columns.drain(keep..) {
            if self.loading.is_some_and(|(_, list)| list == column.list) {
                self.loading = None;
            }
            if self
                .restore
                .as_ref()
                .is_some_and(|(list, _)| *list == column.list)
            {
                self.restore = None;
            }
            // SAFETY: our own child.
            let _ = unsafe { DestroyWindow(column.list) };
        }
        self.file = None;
    }

    /// Shows, right of column `index`, what its selection is: the next
    /// column for a folder, the details for a file, nothing without one.
    fn follow(&mut self, list: HWND) {
        let started = Instant::now();
        let Some(index) = self.index_of(list) else {
            return;
        };
        // A column still being read is followed once it is complete (its
        // rows move when it is sorted, and one lister reads one folder at
        // a time: a new request would cancel this one).
        if self.loading.is_some_and(|(_, loading)| loading == list) {
            return;
        }
        // Only the focused column and the ones left of it open their
        // selection: the column right of the focus just shows what it holds
        // (its remembered selection included); it opens its own when the
        // focus gets there.
        if index > self.focused {
            return;
        }
        let column = &self.columns[index];
        let selected = Self::selected_row(list)
            .and_then(|row| column.listing.row(row))
            .map(|(entry, _)| entry as u32);
        let unchanged = column.followed == selected
            && (selected.is_none() || self.columns.len() > index + 1 || self.file.is_some());
        if unchanged {
            return;
        }
        self.columns[index].followed = selected;
        self.truncate(index + 1);
        if let Some(entry) = selected {
            let column = &self.columns[index];
            let entry_info = *column.listing.entry(entry as usize);
            let name = String::from_utf16_lossy(column.listing.name(entry as usize));
            // The same entry as remembered keeps the choices made deeper; a
            // different one (the user moved up or down) forgets them.
            let restoring = self.chain.get(index) == Some(&name);
            if !restoring {
                self.chain.truncate(index);
                self.chain.push(name.clone());
            }
            if entry_info.is_dir() {
                let path = join(self.dir(index), &name);
                self.push_column(Source::Folder(path));
                // The column that opens gets its remembered selection back,
                // when its folder is read and without taking the focus: one
                // level at a time (a longer reveal going on is left alone).
                if restoring
                    && self.pending.is_empty()
                    && let (Some(next), Some(opened)) =
                        (self.chain.get(index + 1), self.columns.last())
                {
                    self.restore = Some((opened.list, next.clone()));
                }
            } else {
                self.file = Some(FileInfo {
                    name,
                    size: entry_info.size,
                    modified: entry_info.modified,
                    attributes: entry_info.attributes,
                });
            }
        } else {
            // Nothing selected here any more: nothing remembered from here on.
            self.chain.truncate(index);
        }
        self.follow_time = started.elapsed();
        self.update_scroll(true);
        self.update_status();
    }

    /// Selects the next name of the reveal in the last column, if it is
    /// there; the selection's `WM_FOLLOW` opens the next column, and so on.
    fn reveal_next(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let name = self.pending.remove(0);
        let Some(column) = self.columns.last() else {
            return;
        };
        let list = column.list;
        match Self::row_named(column, &name) {
            Some(row) => {
                self.select_row(list, row, true);
                // SAFETY: our own child.
                let _ = unsafe { SetFocus(Some(list)) };
            }
            None => self.pending.clear(),
        }
    }

    /// The display row of the entry called `name` (case ignored).
    fn row_named(column: &Column, name: &str) -> Option<usize> {
        let wanted: Vec<u16> = name.to_lowercase().encode_utf16().collect();
        (0..column.listing.len()).find(|&row| {
            column.listing.row(row).is_some_and(|(index, _)| {
                let name = String::from_utf16_lossy(column.listing.name(index));
                name.to_lowercase()
                    .encode_utf16()
                    .eq(wanted.iter().copied())
            })
        })
    }

    /// Puts the remembered selection back in the column that was just read,
    /// if that is the one waiting for it. The focus stays where it is.
    fn restore_selection(&mut self, list: HWND) {
        let Some((target, name)) = self.restore.take() else {
            return;
        };
        if target != list {
            self.restore = Some((target, name));
            return;
        }
        let Some(index) = self.index_of(list) else {
            return;
        };
        if let Some(row) = Self::row_named(&self.columns[index], &name) {
            self.select_row(list, row, true);
        }
    }

    fn on_listed(&mut self, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: the lister posted this box for this message, taken once.
        let update = unsafe { take(lparam) };
        let Some((generation, list)) = self.loading else {
            return;
        };
        if wparam.0 as u64 != generation {
            return;
        }
        let Some(index) = self.index_of(list) else {
            return;
        };
        match *update {
            Update::Batch(batch) => {
                let column = &mut self.columns[index];
                column.listing.append(batch);
                let count = column.listing.len();
                self.set_count(list, count, true);
            }
            Update::Done {
                elapsed,
                first_batch,
                error,
                ..
            } => {
                self.loading = None;
                let column = &mut self.columns[index];
                // Sorting moves rows: keep the selection on its entry.
                let selected = Self::selected_row(list)
                    .and_then(|row| column.listing.row(row))
                    .map(|(entry, _)| entry as u32);
                column.listing.sort(SortKey::Name, false, Collation::Fast);
                column.listing.shrink();
                let count = column.listing.len();
                let row = selected
                    .and_then(|entry| column.listing.order.iter().position(|&i| i == entry));
                let path = self.dir(index).unwrap_or("").to_string();
                self.set_count(list, count, false);
                if let Some(row) = row {
                    self.select_row(list, row, true);
                }
                // SAFETY: repaint our own child.
                let _ = unsafe { InvalidateRect(Some(list), None, false) };
                self.stats = Some(Stats {
                    path,
                    entries: count,
                    read: elapsed,
                    first: first_batch,
                    shown: self.requested.elapsed(),
                    error,
                });
                if self.pending.is_empty() {
                    // A selection made while it was read.
                    self.follow(list);
                }
                self.reveal_next();
                self.restore_selection(list);
                self.update_status();
            }
        }
    }

    /// Re-reads column `index` (its columns to the right go).
    fn refresh(&mut self, index: usize) {
        let source = self.columns[index].source.clone();
        self.truncate(index);
        self.push_column(source);
        self.update_scroll(true);
        if let Some(column) = self.columns.last() {
            // SAFETY: our own child.
            let _ = unsafe { SetFocus(Some(column.list)) };
        }
    }

    // --- Keys -----------------------------------------------------------------

    /// Into the column right of `index`, selecting its first entry if none.
    fn enter(&mut self, index: usize) {
        let Some(next) = self.columns.get(index + 1) else {
            return;
        };
        let (list, empty) = (next.list, next.listing.is_empty());
        if Self::selected_row(list).is_none() && !empty {
            self.pending.clear();
            self.select_row(list, 0, false);
        }
        // SAFETY: our own child.
        let _ = unsafe { SetFocus(Some(list)) };
        self.show_column(index + 1);
        // The focus is here now: its (remembered) selection opens its column.
        self.follow(list);
    }

    /// To the column left of `index`. The view is the focused column and one
    /// column right of it (what its selection holds), nothing deeper: the
    /// columns beyond are closed. The choices made in them are remembered
    /// (`chain`) and the selection of the column we leave stays, in the
    /// quieter colour of an unfocused list; → comes back to them.
    fn back(&mut self, index: usize) {
        if index == 0 {
            return;
        }
        self.truncate(index + 1);
        // SAFETY: our own child.
        let _ = unsafe { SetFocus(Some(self.columns[index - 1].list)) };
        self.show_column(index - 1);
        self.update_scroll(false);
        self.update_status();
    }

    fn on_notify(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        let list = header.hwndFrom;
        let index = self.index_of(list)?;
        if header.code == LVN_ODFINDITEMW {
            // Type-ahead: an owner-data list cannot search by itself.
            // SAFETY: the structure that goes with this code.
            let find = unsafe { &*(lparam.0 as *const NMLVFINDITEMW) };
            if !find.lvfi.flags.contains(LVFI_STRING) || find.lvfi.psz.is_null() {
                return Some(LRESULT(-1));
            }
            // SAFETY: a NUL-terminated string that lives for the notification.
            let typed = unsafe { find.lvfi.psz.as_wide() };
            let row = self.columns[index]
                .listing
                .find_prefix(find.iStart.max(0) as usize, typed);
            return Some(LRESULT(row.map_or(-1, |row| row as isize)));
        }
        match header.code {
            LVN_GETDISPINFOW => self.on_dispinfo(index, lparam),
            LVN_ITEMCHANGED => {
                // SAFETY: the structure that goes with this code.
                let change = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
                let selection = (change.uOldState ^ change.uNewState) & LVIS_SELECTED.0;
                if selection != 0 {
                    if !self.programmatic {
                        self.pending.clear();
                    }
                    // SAFETY: our own window.
                    let _ = unsafe {
                        PostMessageW(
                            Some(self.hwnd),
                            WM_FOLLOW,
                            WPARAM(list.0 as usize),
                            LPARAM(0),
                        )
                    };
                }
            }
            LVN_ITEMACTIVATE => {
                // SAFETY: the structure that goes with this code.
                let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
                let column = &self.columns[index];
                let Some((entry, info)) = column.listing.row(row.max(0) as usize) else {
                    return Some(LRESULT(0));
                };
                if info.is_dir() {
                    // The selection's column may not be there yet: follow now.
                    self.follow(list);
                    self.enter(index);
                } else {
                    let name = String::from_utf16_lossy(column.listing.name(entry));
                    let path = join(self.dir(index), &name);
                    y_core::shell::open(std::path::Path::new(&path));
                }
            }
            LVN_KEYDOWN => {
                // SAFETY: the structure that goes with this code.
                let key = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) }.wVKey;
                match key {
                    k if k == VK_RIGHT.0 => {
                        self.follow(list);
                        self.enter(index);
                    }
                    k if k == VK_LEFT.0 || k == VK_BACK.0 => self.back(index),
                    k if k == VK_F5.0 => self.refresh(index),
                    k if k == VK_F9.0 => trim(),
                    _ => {}
                }
            }
            NM_SETFOCUS => self.show_column(index),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn on_dispinfo(&mut self, index: usize, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
        let item = &mut info.item;
        let listing = &self.columns[index].listing;
        let Some((entry, data)) = listing.row(item.iItem as usize) else {
            return;
        };
        if item.mask.contains(LVIF_IMAGE) && item.iSubItem == 0 {
            item.iImage = if data.icon >= 0 { data.icon } else { 0 };
        }
        if !item.mask.contains(LVIF_TEXT) {
            return;
        }
        match item.iSubItem {
            0 => item.pszText = PWSTR(listing.name_ptr(entry).0 as *mut u16),
            1 => {
                self.text.clear();
                if data.is_dir() {
                    self.text.push(0x203A); // ›
                }
                self.text.push(0);
                item.pszText = PWSTR(self.text.as_mut_ptr());
            }
            _ => {}
        }
    }

    // --- Layout and scrolling -------------------------------------------------

    fn client(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(self.hwnd, &mut rect) };
        (rect.right, rect.bottom)
    }

    /// The width of everything: the columns, and the details if shown.
    fn content_w(&self) -> i32 {
        let info = if self.file.is_some() {
            self.s(INFO_W)
        } else {
            0
        };
        self.columns.len() as i32 * self.pitch() + info
    }

    /// Sets the scroll bar and places the columns; `to_end` brings the
    /// rightmost column (or the details) into view.
    fn update_scroll(&mut self, to_end: bool) {
        let (width, _) = self.client();
        let content = self.content_w();
        let max_scroll = (content - width).max(0);
        if to_end {
            self.scroll = max_scroll;
        }
        self.scroll = self.scroll.clamp(0, max_scroll);
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: content.max(1) - 1,
            nPage: width.max(0) as u32,
            nPos: self.scroll,
            nTrackPos: 0,
        };
        // SAFETY: our own window's scroll bar.
        unsafe { SetScrollInfo(self.hwnd, SB_HORZ, &info, true) };
        self.place();
    }

    fn place(&self) {
        let (_, height) = self.client();
        for (index, column) in self.columns.iter().enumerate() {
            let x = index as i32 * self.pitch() - self.scroll;
            // SAFETY: our own child.
            let _ = unsafe { MoveWindow(column.list, x, 0, self.column_w(), height, true) };
            self.fit(column.list);
        }
        // SAFETY: our own window (separators and details).
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, true) };
    }

    /// Scrolls just enough for column `index` to be fully visible.
    fn show_column(&mut self, index: usize) {
        self.focused = index;
        let (width, _) = self.client();
        let left = index as i32 * self.pitch();
        let right = left + self.column_w();
        if left < self.scroll {
            self.scroll = left;
        } else if right > self.scroll + width {
            self.scroll = right - width;
        } else {
            return;
        }
        self.update_scroll(false);
    }

    fn on_hscroll(&mut self, wparam: WPARAM) {
        let (width, _) = self.client();
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        // SAFETY: our own window's scroll bar.
        let _ = unsafe { GetScrollInfo(self.hwnd, SB_HORZ, &mut info) };
        let line = self.pitch() / 4;
        self.scroll = match windows::Win32::UI::WindowsAndMessaging::SCROLLBAR_COMMAND(
            (wparam.0 & 0xFFFF) as i32,
        ) {
            SB_LINELEFT => self.scroll - line,
            SB_LINERIGHT => self.scroll + line,
            SB_PAGELEFT => self.scroll - width,
            SB_PAGERIGHT => self.scroll + width,
            SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
            _ => return,
        };
        self.update_scroll(false);
    }

    // --- Painting -------------------------------------------------------------

    fn paint(&self) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint below; GDI on our own DC.
        unsafe {
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let (width, height) = self.client();
            FillRect(
                hdc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                GetSysColorBrush(COLOR_WINDOW),
            );
            let separator = GetSysColorBrush(COLOR_3DLIGHT);
            for index in 0..self.columns.len() as i32 {
                let x = index * self.pitch() + self.column_w() - self.scroll;
                FillRect(
                    hdc,
                    &RECT {
                        left: x,
                        top: 0,
                        right: x + SEPARATOR,
                        bottom: height,
                    },
                    separator,
                );
            }
            if let Some(file) = &self.file {
                let old = SelectObject(hdc, self.font.into());
                SetBkMode(hdc, TRANSPARENT);
                let left = self.columns.len() as i32 * self.pitch() - self.scroll + self.s(16);
                let right = left + self.s(INFO_W) - self.s(32);
                let line = self.s(22);
                let mut y = self.s(16);
                let mut text = Vec::new();
                let mut size = Vec::new();
                push_size(&mut size, file.size);
                let mut modified = Vec::new();
                push_time(&mut modified, file.modified);
                let extension = file
                    .name
                    .rsplit_once('.')
                    .map_or("File".to_string(), |(_, e)| {
                        format!("{} file", e.to_uppercase())
                    });
                let mut flags = Vec::new();
                for (bit, name) in [
                    (FILE_ATTRIBUTE_READONLY.0, "read-only"),
                    (FILE_ATTRIBUTE_HIDDEN.0, "hidden"),
                    (FILE_ATTRIBUTE_SYSTEM.0, "system"),
                ] {
                    if file.attributes & bit != 0 {
                        flags.push(name);
                    }
                }
                let lines: [(String, bool); 6] = [
                    (file.name.clone(), false),
                    (extension, true),
                    (String::new(), false),
                    (
                        format!(
                            "Size: {} ({} bytes)",
                            String::from_utf16_lossy(&size),
                            file.size
                        ),
                        false,
                    ),
                    (
                        format!("Modified: {}", String::from_utf16_lossy(&modified)),
                        false,
                    ),
                    (
                        if flags.is_empty() {
                            String::new()
                        } else {
                            format!("Attributes: {}", flags.join(", "))
                        },
                        false,
                    ),
                ];
                for (line_text, dim) in lines {
                    SetTextColor(
                        hdc,
                        COLORREF(GetSysColor(if dim {
                            COLOR_GRAYTEXT
                        } else {
                            COLOR_WINDOWTEXT
                        })),
                    );
                    text.clear();
                    text.extend(line_text.encode_utf16());
                    let mut rect = RECT {
                        left,
                        top: y,
                        right,
                        bottom: y + line,
                    };
                    DrawTextW(
                        hdc,
                        &mut text,
                        &mut rect,
                        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                    y += line;
                }
                SelectObject(hdc, old);
            }
            let _ = EndPaint(self.hwnd, &ps);
        }
    }

    fn update_status(&self) {
        let last = match &self.stats {
            None => "reading…".to_string(),
            Some(stats) => {
                let mut text = format!(
                    "{}: {} entries · read {} (first rows {}) · shown {}",
                    stats.path,
                    stats.entries,
                    ms(stats.read),
                    stats.first.map_or("-".into(), ms),
                    ms(stats.shown),
                );
                if let Some(error) = &stats.error {
                    text = format!("error: {error} · {text}");
                }
                text
            }
        };
        let reading = if self.loading.is_some() {
            " · reading…"
        } else {
            ""
        };
        let text = wide(&format!(
            "{} columns · last follow {} · {last}{reading} · {}   ·   → enter · ← back · F5 re-read · F9 trim",
            self.columns.len(),
            ms(self.follow_time),
            memory().summary()
        ));
        send(self.status, SB_SETTEXTW, 0, text.as_ptr() as isize);
    }

    fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        let old = self.font;
        self.font = message_font(dpi);
        for column in &self.columns {
            send(column.list, WM_SETFONT, self.font.0 as usize, 1);
        }
        if !old.is_invalid() {
            // SAFETY: no longer selected anywhere.
            let _ = unsafe { DeleteObject(old.into()) };
        }
        self.update_scroll(false);
    }
}

impl WindowHandler for Strip {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CREATE => {
                self.hwnd = hwnd;
                // SAFETY: our own window.
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                self.dpi = dpi;
                self.font = message_font(dpi);
                self.lister = Some(Lister::new(hwnd, WM_LISTED, false));
                let (first, names) = reveal_plan(&self.start);
                self.pending = names;
                self.push_column(first);
                self.update_scroll(true);
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.update_scroll(false);
                Some(LRESULT(0))
            }
            WM_HSCROLL => {
                self.on_hscroll(wparam);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                let list = self
                    .columns
                    .iter()
                    .rev()
                    .find(|c| c.followed.is_some())
                    .or(self.columns.first())
                    .map(|c| c.list);
                // SAFETY: our own child.
                let _ = unsafe { SetFocus(list) };
                Some(LRESULT(0))
            }
            WM_NOTIFY => self.on_notify(lparam),
            WM_FOLLOW => {
                self.follow(HWND(wparam.0 as _));
                Some(LRESULT(0))
            }
            WM_LISTED => {
                self.on_listed(wparam, lparam);
                Some(LRESULT(0))
            }
            WM_STRIP_DPI => {
                self.set_dpi(wparam.0 as u32);
                Some(LRESULT(0))
            }
            WM_STRIP_STATUS => {
                self.update_status();
                Some(LRESULT(0))
            }
            WM_PAINT => {
                self.paint();
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_DESTROY => {
                if !self.font.is_invalid() {
                    // SAFETY: the lists are destroyed with us.
                    let _ = unsafe { DeleteObject(self.font.into()) };
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The top-level window: the strip and a status bar.
struct App {
    start: String,
    strip: HWND,
    status: HWND,
    font: HFONT,
}

impl App {
    fn layout(&self, hwnd: HWND) {
        let mut client = RECT::default();
        let mut bar = RECT::default();
        // SAFETY: our own windows.
        unsafe {
            let _ = GetClientRect(hwnd, &mut client);
            SendMessageW(self.status, WM_SIZE, None, None);
            let _ = GetWindowRect(self.status, &mut bar);
            let _ = MoveWindow(
                self.strip,
                0,
                0,
                client.right,
                client.bottom - (bar.bottom - bar.top),
                true,
            );
        }
    }

    fn set_font(&mut self, dpi: u32) {
        let old = self.font;
        self.font = message_font(dpi);
        send(self.status, WM_SETFONT, self.font.0 as usize, 1);
        if !old.is_invalid() {
            // SAFETY: no longer selected anywhere.
            let _ = unsafe { DeleteObject(old.into()) };
        }
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CREATE => {
                // SAFETY: plain child creation.
                self.status = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        STATUSCLASSNAMEW,
                        PCWSTR::null(),
                        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SBARS_SIZEGRIP),
                        0,
                        0,
                        0,
                        0,
                        Some(hwnd),
                        None,
                        None,
                        None,
                    )
                }
                .unwrap_or_default();
                // SAFETY: our own window.
                self.set_font(unsafe { GetDpiForWindow(hwnd) });
                let strip = Strip {
                    hwnd: HWND::default(),
                    status: self.status,
                    dpi: 96,
                    font: HFONT::default(),
                    columns: Vec::new(),
                    lister: None,
                    loading: None,
                    requested: Instant::now(),
                    pending: Vec::new(),
                    programmatic: false,
                    focused: 0,
                    restore: None,
                    chain: Vec::new(),
                    scroll: 0,
                    file: None,
                    text: Vec::with_capacity(4),
                    stats: None,
                    follow_time: Duration::ZERO,
                    start: self.start.clone(),
                };
                let spec = WindowSpec::new("YpoLite.YPlore.S9.Strip", "")
                    .with_style(
                        WS_CHILD | WS_VISIBLE | WS_HSCROLL | WS_CLIPCHILDREN,
                        WINDOW_EX_STYLE(0),
                    )
                    .with_owner(hwnd);
                self.strip = match window::create(&spec, Box::new(strip)) {
                    Ok(strip) => strip,
                    Err(_) => return Some(LRESULT(-1)),
                };
                self.layout(hwnd);
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER, 1000, None) };
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.layout(hwnd);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                // SAFETY: our own child.
                let _ = unsafe { SetFocus(Some(self.strip)) };
                Some(LRESULT(0))
            }
            WM_TIMER => {
                // The strip owns the status text; a nudge refreshes memory.
                send(self.strip, WM_STRIP_STATUS, 0, 0);
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                let dpi = (wparam.0 & 0xFFFF) as u32;
                self.set_font(dpi);
                send(self.strip, WM_STRIP_DPI, dpi as usize, 0);
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), TIMER) };
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn main() -> Result<()> {
    let start = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("USERPROFILE").ok())
        .unwrap_or_else(|| "C:\\".into());
    let start = std::path::absolute(&start)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(start);
    let app = App {
        start,
        strip: HWND::default(),
        status: HWND::default(),
        font: HFONT::default(),
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S9", "s9-columns")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 650));
    let hwnd = window::create(&spec, Box::new(app))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    window::run_message_loop()
}
