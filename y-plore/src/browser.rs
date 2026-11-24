//! A folder shown in a virtual list view: navigation, background listing,
//! sorting, opening. What spikes S1 and S3 put in their window.
//!
//! Keys (in the list): Enter / double-click opens, Backspace goes up, F5
//! re-reads, F6 switches the name collation, F7 the reading method, F9 trims
//! the working set (to see what the process needs once start-up pages are
//! gone).

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{
    LIST_VIEW_ITEM_STATE_FLAGS, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_EDITLABELW,
    LVM_ENSUREVISIBLE, LVM_GETNEXTITEM, LVM_SETITEMSTATE, LVN_COLUMNCLICK, LVN_GETDISPINFOW,
    LVN_ITEMACTIVATE, LVN_KEYDOWN, LVN_ODFINDITEMW, LVNI_FOCUSED, LVNI_SELECTED, NMHDR,
    NMITEMACTIVATE, NMLISTVIEW, NMLVKEYDOWN,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_BACK, VK_F5, VK_F6, VK_F7, VK_F9};
use windows::Win32::UI::WindowsAndMessaging::SetWindowTextW;
use windows::core::{PCWSTR, Result};

use crate::icons::system_image_list_small;
use crate::lister::{Lister, Update, take};
use crate::listing::{Collation, Listing, Method, SortKey};
use crate::metrics::{memory, trim};
use crate::ui::{COLUMN_MODIFIED, COLUMN_SIZE, FileList, wide};

pub use crate::lister::WM_LISTED;

pub struct Browser {
    pub list: FileList,
    parent: HWND,
    lister: Lister,
    pub listing: Listing,
    generation: u64,
    /// The folder shown, no trailing separator except for a drive root.
    pub dir: String,
    method: Method,
    collation: Collation,
    sort: (SortKey, bool),
    requested: Instant,
    stats: String,
    /// A name to select (and maybe start renaming) once it shows up in a
    /// listing: set by new folder and rename (spike S4).
    pending_select: Option<(String, bool)>,
}

fn ms(duration: Duration) -> String {
    format!("{:.0} ms", duration.as_secs_f64() * 1000.0)
}

impl Browser {
    pub fn new(
        parent: HWND,
        id: i32,
        dpi: u32,
        per_file_icons: bool,
        method: Method,
    ) -> Result<Self> {
        let list = FileList::create(parent, id, dpi, system_image_list_small())?;
        Ok(Self {
            list,
            parent,
            lister: Lister::new(parent, WM_LISTED, per_file_icons),
            listing: Listing::default(),
            generation: 0,
            dir: String::new(),
            method,
            collation: Collation::Fast,
            sort: (SortKey::Name, false),
            requested: Instant::now(),
            stats: String::new(),
            pending_select: None,
        })
    }

    pub fn navigate(&mut self, dir: &str) {
        let mut dir = dir.replace('/', "\\");
        while dir.len() > 3 && dir.ends_with('\\') {
            dir.pop();
        }
        if dir.len() == 2 && dir.ends_with(':') {
            dir.push('\\');
        }
        self.dir = dir;
        self.listing = Listing::default();
        self.list.set_count(0, false);
        self.requested = Instant::now();
        self.stats = "reading…".into();
        let path: Vec<u16> = self.dir.encode_utf16().collect();
        self.generation = self.lister.list(&path, self.method);
        let title = wide(&self.dir);
        // SAFETY: a NUL-terminated title for our own window.
        let _ = unsafe { SetWindowTextW(self.parent, PCWSTR(title.as_ptr())) };
    }

    pub fn refresh(&mut self) {
        let dir = self.dir.clone();
        self.navigate(&dir);
    }

    pub fn up(&mut self) {
        let trimmed = self.dir.trim_end_matches('\\');
        if let Some(cut) = trimmed.rfind('\\') {
            let parent = trimmed[..cut].to_string();
            if !parent.is_empty() && parent != "\\" {
                self.navigate(&parent);
            }
        }
    }

    /// Handles [`WM_LISTED`].
    pub fn on_listed(&mut self, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: the lister posted this box for this message, taken once.
        let update = unsafe { take(lparam) };
        if wparam.0 as u64 != self.generation {
            return;
        }
        match *update {
            Update::Batch(batch) => {
                self.listing.append(batch);
                self.list.set_count(self.listing.len(), true);
            }
            Update::Done {
                elapsed,
                first_batch,
                error,
                icon_types,
                icon_file_lookups,
                ..
            } => {
                let started = Instant::now();
                self.listing.sort(self.sort.0, self.sort.1, self.collation);
                let sorted = started.elapsed();
                self.listing.shrink();
                self.list.set_count(self.listing.len(), false);
                // SAFETY: repaint our own child.
                let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
                let mut stats = format!(
                    "{} entries · read {} (first rows {}) · sort {} · shown {} after the request",
                    self.listing.len(),
                    ms(elapsed),
                    first_batch.map_or("-".into(), ms),
                    ms(sorted),
                    ms(self.requested.elapsed()),
                );
                stats += &format!(" · {icon_types} icon types");
                if icon_file_lookups > 0 {
                    stats += &format!(" ({icon_file_lookups} read per file so far)");
                }
                if let Some(error) = error {
                    stats = format!("error: {error} · {stats}");
                }
                self.stats = stats;
                self.apply_pending_select();
            }
        }
    }

    /// Asks for `name` to be selected, and renamed in place if `edit`, as soon
    /// as a listing contains it.
    pub fn select_when_listed(&mut self, name: &str, edit: bool) {
        self.pending_select = Some((name.to_string(), edit));
    }

    fn apply_pending_select(&mut self) {
        let Some((name, edit)) = &self.pending_select else {
            return;
        };
        let wanted = name.to_lowercase();
        let found = (0..self.listing.len()).find(|&row| {
            self.listing.row(row).is_some_and(|(index, _)| {
                String::from_utf16_lossy(self.listing.name(index)).to_lowercase() == wanted
            })
        });
        let Some(row) = found else { return };
        let edit = *edit;
        self.pending_select = None;
        // Clear the selection, then select and show the row.
        let clear = LVITEMW {
            stateMask: LVIS_SELECTED,
            ..Default::default()
        };
        self.list
            .send(LVM_SETITEMSTATE, usize::MAX, &clear as *const _ as isize);
        let select = LVITEMW {
            stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            state: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            ..Default::default()
        };
        self.list
            .send(LVM_SETITEMSTATE, row, &select as *const _ as isize);
        self.list.send(LVM_ENSUREVISIBLE, row, 0);
        if edit {
            // SAFETY: focus our own list so the label editor can open.
            let _ = unsafe { SetFocus(Some(self.list.hwnd)) };
            self.list.send(LVM_EDITLABELW, row, 0);
        }
    }

    /// The full path of a row and whether it is a folder.
    pub fn path_of_row(&self, row: usize) -> Option<(String, bool)> {
        let (index, entry) = self.listing.row(row)?;
        let name = String::from_utf16_lossy(self.listing.name(index));
        let mut path = self.dir.clone();
        if !path.ends_with('\\') {
            path.push('\\');
        }
        path.push_str(&name);
        Some((path, entry.is_dir()))
    }

    /// Full paths of the selected rows, in list order.
    pub fn selected_paths(&self) -> Vec<String> {
        let mut paths = Vec::new();
        let mut row = -1isize;
        loop {
            row = self
                .list
                .send(LVM_GETNEXTITEM, row as usize, LVNI_SELECTED as isize);
            if row < 0 {
                break;
            }
            paths.extend(self.path_of_row(row as usize).map(|(path, _)| path));
        }
        paths
    }

    /// The row with the focus rectangle, if any.
    pub fn focused_row(&self) -> Option<usize> {
        let row = self
            .list
            .send(LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
        usize::try_from(row).ok()
    }

    /// The status line: last listing's numbers, settings, memory now.
    pub fn status(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.stats,
            self.method.name(),
            match self.collation {
                Collation::Fast => "Rust natural sort",
                Collation::Shell => "StrCmpLogicalW",
            },
            memory().summary()
        )
    }

    /// Handles the list's `WM_NOTIFY`s; `None` for anything else.
    pub fn on_notify(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.list.hwnd {
            return None;
        }
        if header.code == LVN_ODFINDITEMW {
            return Some(LRESULT(FileList::on_find_item(lparam, &self.listing)));
        }
        match header.code {
            LVN_GETDISPINFOW => self
                .list
                .on_dispinfo(lparam, &self.listing, |_, _, entry| entry.icon.max(0)),
            LVN_COLUMNCLICK => {
                // SAFETY: the structure that goes with this code.
                let column = unsafe { &*(lparam.0 as *const NMLISTVIEW) }.iSubItem;
                let key = match column {
                    COLUMN_MODIFIED => SortKey::Modified,
                    COLUMN_SIZE => SortKey::Size,
                    _ => SortKey::Name,
                };
                let descending = if self.sort.0 == key {
                    !self.sort.1
                } else {
                    key != SortKey::Name
                };
                self.sort = (key, descending);
                let started = Instant::now();
                self.listing.sort(key, descending, self.collation);
                self.stats = format!(
                    "{} entries · sort {}",
                    self.listing.len(),
                    ms(started.elapsed())
                );
                self.list.set_sort_arrow(column, descending);
                // SAFETY: repaint our own child.
                let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
            }
            LVN_ITEMACTIVATE => {
                // SAFETY: the structure that goes with this code.
                let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
                self.open(row);
            }
            LVN_KEYDOWN => {
                // SAFETY: the structure that goes with this code.
                let key = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) }.wVKey;
                match key {
                    k if k == VK_BACK.0 => self.up(),
                    k if k == VK_F5.0 => self.refresh(),
                    k if k == VK_F6.0 => {
                        self.collation = match self.collation {
                            Collation::Fast => Collation::Shell,
                            Collation::Shell => Collation::Fast,
                        };
                        self.refresh();
                    }
                    k if k == VK_F7.0 => {
                        self.method = match self.method {
                            Method::HandleInfo => Method::FindFirstFile,
                            Method::FindFirstFile => Method::HandleInfo,
                        };
                        self.refresh();
                    }
                    k if k == VK_F9.0 => trim(),
                    _ => {}
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn open(&mut self, row: i32) {
        let Some((path, is_dir)) = self.path_of_row(row.max(0) as usize) else {
            return;
        };
        if is_dir {
            self.navigate(&path);
        } else {
            y_core::shell::open(std::path::Path::new(&path));
        }
    }
}
