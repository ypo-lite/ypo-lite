//! What the control asks and tells.

use windows::Win32::Foundation::{LPARAM, LRESULT};
use windows::Win32::UI::Controls::{
    LIST_VIEW_ITEM_STATE_FLAGS, LVFI_STRING, LVIF_COLUMNS, LVIF_IMAGE, LVIF_STATE, LVIF_TEXT,
    LVIS_CUT, LVIS_OVERLAYMASK, NMLVCACHEHINT, NMLVDISPINFOW, NMLVFINDITEMW, NMLVGETINFOTIPW,
};
use windows::core::PWSTR;
use y_plore::ui::{push_size, push_time};

use crate::rows::Row;
use crate::state::{Line, Spike};

/// The information under or beside a name: type, size, date.
pub fn facts_line(row: &Row) -> String {
    let mut text: Vec<u16> = Vec::new();
    let kind = match row.extension() {
        _ if row.folder => "Folder".to_string(),
        extension if extension.is_empty() => "File".to_string(),
        extension => extension.to_uppercase(),
    };
    text.extend(kind.encode_utf16());
    if !row.folder {
        text.extend(" · ".encode_utf16());
        push_size(&mut text, row.size);
    }
    text.extend(" · ".encode_utf16());
    push_time(&mut text, row.modified);
    String::from_utf16_lossy(&text)
}

impl Spike {
    /// `LVN_GETDISPINFOW`.
    pub fn on_dispinfo(&mut self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
        let item = &mut info.item;
        let Some(&line) = self.lines.get(item.iItem as usize) else {
            return;
        };
        let row = match line {
            Line::Item(row) => Some(row),
            Line::Heading(_) => None,
        };
        self.asked[0] += u32::from(item.mask.contains(LVIF_COLUMNS));
        self.asked[1] += u32::from(item.mask.contains(LVIF_TEXT) && item.iSubItem > 0);
        self.asked[2] += u32::from(item.mask.contains(LVIF_STATE));
        if item.mask.contains(LVIF_STATE) {
            let (overlay, cut) = row.map_or((0, false), |row| self.marks(row));
            let cut = if cut { LVIS_CUT.0 } else { 0 };
            item.state = LIST_VIEW_ITEM_STATE_FLAGS((overlay << 8) | cut);
            item.stateMask = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_OVERLAYMASK.0 | LVIS_CUT.0);
        }
        if item.mask.contains(LVIF_IMAGE) {
            // `I_IMAGENONE` for a heading.
            item.iImage = match row {
                Some(row) => {
                    let icon = self.rows[row].icon;
                    self.images.as_mut().map_or(-2, |images| images.slot(icon))
                }
                None => -2,
            };
        }
        // Question 1: the lines of a tile are columns, by number.
        if item.mask.contains(LVIF_COLUMNS) {
            let wanted: u32 = if row.is_some() { 2 } else { 0 };
            if !item.puColumns.is_null() {
                let room = item.cColumns.min(wanted);
                for at in 0..room {
                    // SAFETY: the control's array has room for `cColumns`.
                    unsafe { *item.puColumns.add(at as usize) = at + 1 };
                }
                item.cColumns = room;
            }
        }
        if !item.mask.contains(LVIF_TEXT) {
            return;
        }
        match (line, item.iSubItem) {
            (Line::Item(row), 0) => {
                // Kept NUL-terminated for as long as the rows.
                item.pszText = PWSTR(self.rows[row].name.as_ptr() as *mut u16);
            }
            (line, column) => {
                self.text.clear();
                match line {
                    Line::Heading(section) if column == 0 => {
                        let section = &self.sections.list[section];
                        let mark = if self.folded.is_empty() { "▾" } else { "▪" };
                        let text = format!("{mark} {} ({})", section.title, section.count);
                        self.text.extend(text.encode_utf16());
                    }
                    Line::Heading(_) => {}
                    Line::Item(row) => {
                        let row = &self.rows[row];
                        if column == 1 {
                            push_time(&mut self.text, row.modified);
                        } else if column == 2 && !row.folder {
                            push_size(&mut self.text, row.size);
                        }
                    }
                }
                self.text.push(0);
                item.pszText = PWSTR(self.text.as_mut_ptr());
            }
        }
    }

    /// `LVN_ODFINDITEMW`: type-ahead on a virtual list; headings are passed
    /// over.
    pub fn on_find(&self, lparam: LPARAM) -> LRESULT {
        // SAFETY: the control sends a valid NMLVFINDITEMW for this code.
        let find = unsafe { &*(lparam.0 as *const NMLVFINDITEMW) };
        if !find.lvfi.flags.contains(LVFI_STRING) || find.lvfi.psz.is_null() {
            return LRESULT(-1);
        }
        // SAFETY: a NUL-terminated string that lives for the notification.
        let typed = String::from_utf16_lossy(unsafe { find.lvfi.psz.as_wide() }).to_lowercase();
        let count = self.lines.len();
        let start = find.iStart.max(0) as usize;
        let found =
            (0..count)
                .map(|step| (start + step) % count)
                .find(|&at| match self.lines[at] {
                    Line::Item(row) => self.rows[row].text().to_lowercase().starts_with(&typed),
                    Line::Heading(_) => false,
                });
        LRESULT(found.map_or(-1, |at| at as isize))
    }

    /// `LVN_ODCACHEHINT`.
    pub fn on_cache_hint(&mut self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVCACHEHINT for this code.
        let hint = unsafe { &*(lparam.0 as *const NMLVCACHEHINT) };
        self.hint = Some(hint.iFrom..hint.iTo + 1);
    }

    /// `LVN_GETINFOTIPW`.
    pub fn on_info_tip(&self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVGETINFOTIPW for this code.
        let tip = unsafe { &mut *(lparam.0 as *mut NMLVGETINFOTIPW) };
        let Some(&Line::Item(row)) = self.lines.get(tip.iItem as usize) else {
            return;
        };
        let row = &self.rows[row];
        let text: Vec<u16> = format!("{}\n{}", row.text(), facts_line(row))
            .encode_utf16()
            .collect();
        let room = (tip.cchTextMax.max(1) as usize).saturating_sub(1);
        let length = text.len().min(room);
        // SAFETY: the control's buffer has `cchTextMax` places.
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), tip.pszText.0, length);
            *tip.pszText.0.add(length) = 0;
        }
    }
}
