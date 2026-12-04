//! Today's list behind [`ListControl`]: Windows' virtual `ListView`
//! ([`FileList`]), its notifications answered from the shared rows or told to
//! the view.

use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HFONT, InvalidateRect, SelectObject, SetTextColor};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPOSTPAINT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM, CDRF_DODEFAULT,
    CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_NOTIFYSUBITEMDRAW,
    LIST_VIEW_ITEM_STATE_FLAGS, LVHITTESTINFO, LVIF_STATE, LVIR_BOUNDS, LVIR_LABEL, LVIS_CUT,
    LVIS_DROPHILITED, LVIS_FOCUSED, LVIS_OVERLAYMASK, LVIS_SELECTED, LVITEMW, LVM_CANCELEDITLABEL,
    LVM_EDITLABELW, LVM_ENSUREVISIBLE, LVM_GETCOUNTPERPAGE, LVM_GETEDITCONTROL, LVM_GETHEADER,
    LVM_GETITEMRECT, LVM_GETNEXTITEM, LVM_GETSELECTEDCOUNT, LVM_GETSELECTIONMARK,
    LVM_GETSUBITEMRECT, LVM_GETTOOLTIPS, LVM_GETTOPINDEX, LVM_HITTEST, LVM_REDRAWITEMS, LVM_SCROLL,
    LVM_SETBKCOLOR, LVM_SETCALLBACKMASK, LVM_SETITEMSTATE, LVM_SETSELECTIONMARK,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVN_BEGINDRAG, LVN_BEGINLABELEDITW, LVN_COLUMNCLICK,
    LVN_ENDLABELEDITW, LVN_GETDISPINFOW, LVN_GETINFOTIPW, LVN_ITEMACTIVATE, LVN_ITEMCHANGED,
    LVN_KEYDOWN, LVN_ODFINDITEMW, LVN_ODSTATECHANGED, LVNI_FOCUSED, LVNI_SELECTED, NM_CUSTOMDRAW,
    NMCUSTOMDRAW, NMHDR, NMITEMACTIVATE, NMLISTVIEW, NMLVCUSTOMDRAW, NMLVDISPINFOW,
    NMLVGETINFOTIPW, NMLVKEYDOWN, SetWindowTheme,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetParent, GetWindowRect, PostMessageW, SendMessageW, WM_MBUTTONUP, WM_NOTIFY,
    WM_THEMECHANGED,
};
use windows::core::{PCWSTR, Result};
use y_core::window::lparam_point;
use y_plore::dark::UxDark;
use y_plore::listing::SortKey;
use y_plore::msgs::{WM_LIST_MIDDLE, WM_LIST_ROW_REDRAW, WM_LIST_ROW_SHOWN};
use y_plore::ui::{COLUMN_GIT, COLUMN_MODIFIED, COLUMN_NAME, COLUMN_SIZE, FileList, wide};

use crate::ui::listimages;
use crate::ui::paint::Rgba;

use super::control::{Area, ListControl, Notice};
use super::rows::{SharedRows, colors};

/// The text colour the list's subclass gives the column headers (a
/// `COLORREF`), or `u32::MAX` to leave them alone. A static because a
/// subclass procedure has no other easy way to reach the list's state.
static HEADER_TEXT: AtomicU32 = AtomicU32::new(u32::MAX);

/// The git column's width in words, in device-independent pixels.
const WORDS_WIDTH: i32 = 150;

pub struct NativeList {
    list: FileList,
    rows: SharedRows,
    /// The row shown as a drop's folder: a virtual list keeps no state but
    /// the selection and the focus, so it asks for this one (`LVIS_DROPHILITED`
    /// in the callback mask).
    drop: Option<usize>,
    /// Pixels a drag at an edge asked to scroll, not yet a whole row.
    scroll_carry: i32,
}

fn column_of(key: SortKey) -> i32 {
    match key {
        SortKey::Name => COLUMN_NAME,
        SortKey::Modified => COLUMN_MODIFIED,
        SortKey::Size => COLUMN_SIZE,
        SortKey::Git => COLUMN_GIT,
    }
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own list; what is pointed to lives over the call.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// Whether `row` of the list is on the screen.
fn is_shown(hwnd: HWND, row: usize) -> bool {
    let top = send(hwnd, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
    let page = send(hwnd, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize;
    // One more than a page: the row cut at the bottom.
    (top..=top + page).contains(&row)
}

/// The list's subclass: the messages every list answers (see
/// [`control`](super::control)), and the header's text in our colour. The
/// header notifies its parent, the list, not our window; its dark theme keeps
/// the text black otherwise (spike S3).
unsafe extern "system" fn list_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_LIST_ROW_SHOWN {
        return LRESULT(isize::from(is_shown(hwnd, wparam.0)));
    }
    if msg == WM_LIST_ROW_REDRAW {
        send(hwnd, LVM_REDRAWITEMS, wparam.0, wparam.0 as isize);
        return LRESULT(0);
    }
    if msg == WM_MBUTTONUP {
        // A middle click on a row: the window decides (a folder opens in a
        // background tab). The list tells it, it has no notification for this.
        let mut hit = LVHITTESTINFO {
            pt: POINT {
                x: lparam_point(lparam).0,
                y: lparam_point(lparam).1,
            },
            ..Default::default()
        };
        let row = send(hwnd, LVM_HITTEST, 0, &mut hit as *mut _ as isize);
        if row >= 0 {
            // SAFETY: a post to the list's parent.
            let _ = unsafe {
                PostMessageW(
                    GetParent(hwnd).ok(),
                    WM_LIST_MIDDLE,
                    WPARAM(row as usize),
                    LPARAM(0),
                )
            };
        }
        return LRESULT(0);
    }
    if msg == WM_NOTIFY {
        // SAFETY: WM_NOTIFY carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        let color = HEADER_TEXT.load(Ordering::Relaxed);
        if header.code == NM_CUSTOMDRAW && color != u32::MAX {
            // SAFETY: NM_CUSTOMDRAW carries an NMCUSTOMDRAW.
            let draw = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
            if draw.dwDrawStage == CDDS_PREPAINT {
                return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
            }
            if draw.dwDrawStage == CDDS_ITEMPREPAINT {
                // SAFETY: the DC the header paints with.
                unsafe { SetTextColor(draw.hdc, COLORREF(color)) };
                return LRESULT(CDRF_DODEFAULT as isize);
            }
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn theme(hwnd: HWND, name: &str) {
    let name = wide(name);
    // SAFETY: our own control; a NUL-terminated name.
    unsafe {
        let _ = SetWindowTheme(hwnd, PCWSTR(name.as_ptr()), PCWSTR::null());
        SendMessageW(hwnd, WM_THEMECHANGED, None, None);
    }
}

/// The state of an item message: `state` for the bits of `mask`.
fn item_state(state: LIST_VIEW_ITEM_STATE_FLAGS, mask: LIST_VIEW_ITEM_STATE_FLAGS) -> LVITEMW {
    LVITEMW {
        mask: LVIF_STATE,
        state,
        stateMask: mask,
        ..Default::default()
    }
}

fn selected_and_focused() -> LIST_VIEW_ITEM_STATE_FLAGS {
    LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0)
}

impl NativeList {
    pub fn create(parent: HWND, id: i32, dpi: u32, font: HFONT, rows: SharedRows) -> Result<Self> {
        let list = FileList::create(parent, id, dpi, listimages::handle(listimages::base()))?;
        list.remove_edge();
        list.enable_label_edit();
        list.ask_for_overlays();
        // And for the drop's highlight, besides the overlay and the fade.
        let mask = LVIS_OVERLAYMASK.0 | LVIS_CUT.0 | LVIS_DROPHILITED.0;
        list.send(LVM_SETCALLBACKMASK, mask as usize, 0);
        // SAFETY: our own child window and a procedure that outlives it.
        let _ = unsafe { SetWindowSubclass(list.hwnd, Some(list_subclass), 1, 0) };
        list.set_font(font);
        Ok(Self {
            list,
            rows,
            drop: None,
            scroll_carry: 0,
        })
    }

    /// Sets the state of `row`, or of every row with `None`.
    fn set_state(
        &self,
        row: Option<usize>,
        state: LIST_VIEW_ITEM_STATE_FLAGS,
        mask: LIST_VIEW_ITEM_STATE_FLAGS,
    ) {
        let item = item_state(state, mask);
        // To the control, -1 is every row.
        let row = row.unwrap_or(usize::MAX);
        self.list
            .send(LVM_SETITEMSTATE, row, &item as *const _ as isize);
    }

    /// `LVN_GETDISPINFOW`: a row's texts, image, overlay and fade.
    fn on_dispinfo(&mut self, lparam: LPARAM) {
        let Ok(rows) = self.rows.try_borrow() else {
            return;
        };
        let listing = &rows.listing;
        // Always answered, "none" included: a row may have just lost its
        // badge.
        FileList::on_dispinfo_overlay(lparam, listing, |index, entry| rows.badge(index, entry));
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let item = unsafe { &mut (*(lparam.0 as *mut NMLVDISPINFOW)).item };
        if item.mask.contains(LVIF_STATE) {
            item.stateMask.0 |= LVIS_DROPHILITED.0;
            if usize::try_from(item.iItem).ok() == self.drop {
                item.state.0 |= LVIS_DROPHILITED.0;
            }
        }
        let window = self.list.hwnd;
        self.list.on_dispinfo(lparam, listing, |row, index, entry| {
            rows.image(window, row, index, entry)
        });
    }

    /// The list's custom drawing: only the git column's cells get ours, over
    /// what the control draws (background, selection).
    fn on_custom_draw(&self, lparam: LPARAM) -> LRESULT {
        // SAFETY: a list view sends an NMLVCUSTOMDRAW with this code.
        let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
        let stage = draw.nmcd.dwDrawStage;
        let git_cell = draw.iSubItem == COLUMN_GIT;
        let Ok(rows) = self.rows.try_borrow() else {
            return LRESULT(CDRF_DODEFAULT as isize);
        };
        let answer = if rows.git.is_none() {
            CDRF_DODEFAULT
        } else if stage == CDDS_PREPAINT {
            CDRF_NOTIFYITEMDRAW
        } else if stage == CDDS_ITEMPREPAINT {
            CDRF_NOTIFYSUBITEMDRAW
        } else if stage.0 == CDDS_ITEMPREPAINT.0 | CDDS_SUBITEM.0 {
            let mut answer = if git_cell {
                CDRF_NOTIFYPOSTPAINT
            } else {
                CDRF_DODEFAULT
            };
            let name_cell = draw.iSubItem == COLUMN_NAME;
            if let Some(look) = rows.text_look(draw.nmcd.dwItemSpec, name_cell) {
                let font = if look.struck { rows.struck } else { rows.font };
                // SAFETY: the DC the control draws with, our own fonts.
                unsafe { SelectObject(draw.nmcd.hdc, font.into()) };
                let Rgba(red, green, blue, _) = look.color;
                draw.clrText = COLORREF(u32::from_le_bytes([red, green, blue, 0]));
                answer |= CDRF_NEWFONT;
            }
            answer
        } else if stage.0 == CDDS_ITEMPOSTPAINT.0 | CDDS_SUBITEM.0 && git_cell {
            let row = draw.nmcd.dwItemSpec;
            let mut cell = RECT {
                left: LVIR_BOUNDS as i32,
                top: COLUMN_GIT,
                ..Default::default()
            };
            let found = self
                .list
                .send(LVM_GETSUBITEMRECT, row, &mut cell as *mut _ as isize);
            if found != 0 {
                rows.draw_git(draw.nmcd.hdc, cell, row);
            }
            CDRF_DODEFAULT
        } else {
            CDRF_DODEFAULT
        };
        LRESULT(answer as isize)
    }

    /// The tip of a renamed row says what it was; a long name's own text, if
    /// the control put it there, stays.
    fn on_info_tip(&self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVGETINFOTIPW for this code.
        let tip = unsafe { &mut *(lparam.0 as *mut NMLVGETINFOTIPW) };
        let room = usize::try_from(tip.cchTextMax).unwrap_or(0);
        if room == 0 || tip.pszText.is_null() {
            return;
        }
        let Ok(rows) = self.rows.try_borrow() else {
            return;
        };
        let Some(note) = usize::try_from(tip.iItem)
            .ok()
            .and_then(|row| rows.tip_note(row))
        else {
            return;
        };
        // SAFETY: the control's text, NUL-terminated.
        let mut text = unsafe { tip.pszText.to_string() }.unwrap_or_default();
        if !text.is_empty() {
            text.push('\n');
        }
        text += &note;
        let mut units: Vec<u16> = text.encode_utf16().take(room - 1).collect();
        units.push(0);
        // SAFETY: the buffer holds `cchTextMax` units, and no more are copied.
        unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), tip.pszText.0, units.len()) };
    }

    /// `LVN_BEGINLABELEDITW`: the answer, and the edit that starts.
    fn on_begin_edit(&self, lparam: LPARAM) -> (LRESULT, Option<Notice>) {
        // SAFETY: the structure that goes with this code.
        let row = unsafe { &*(lparam.0 as *const NMLVDISPINFOW) }.item.iItem;
        let Ok(row) = usize::try_from(row) else {
            return (LRESULT(0), None);
        };
        // A deleted row has no name to change, however it was asked.
        if self
            .rows
            .try_borrow()
            .is_ok_and(|rows| rows.is_deleted_row(row))
        {
            return (LRESULT(1), None);
        }
        let edit = HWND(self.list.send(LVM_GETEDITCONTROL, 0, 0) as _);
        let started = (!edit.is_invalid()).then_some(Notice::EditStarted { row, edit });
        (LRESULT(0), started) // allowed
    }
}

impl ListControl for NativeList {
    fn hwnd(&self) -> HWND {
        self.list.hwnd
    }

    fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Notice>)> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.list.hwnd {
            return None;
        }
        let none = LRESULT(0);
        match header.code {
            NM_CUSTOMDRAW => Some((self.on_custom_draw(lparam), None)),
            LVN_GETDISPINFOW => {
                self.on_dispinfo(lparam);
                Some((none, None))
            }
            LVN_GETINFOTIPW => {
                self.on_info_tip(lparam);
                Some((none, None))
            }
            LVN_ODFINDITEMW => {
                let row = self
                    .rows
                    .try_borrow()
                    .map_or(-1, |rows| FileList::on_find_item(lparam, &rows.listing));
                Some((LRESULT(row), None))
            }
            LVN_COLUMNCLICK => {
                // SAFETY: the structure that goes with this code.
                let column = unsafe { &*(lparam.0 as *const NMLISTVIEW) }.iSubItem;
                let key = match column {
                    COLUMN_MODIFIED => SortKey::Modified,
                    COLUMN_SIZE => SortKey::Size,
                    COLUMN_GIT => SortKey::Git,
                    _ => SortKey::Name,
                };
                Some((none, Some(Notice::HeaderClicked(key))))
            }
            LVN_ITEMACTIVATE => {
                // SAFETY: the structure that goes with this code.
                let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
                Some((none, usize::try_from(row).ok().map(Notice::Activated)))
            }
            LVN_KEYDOWN => {
                // SAFETY: the structure that goes with this code.
                let key = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) }.wVKey;
                Some((none, Some(Notice::Key(key))))
            }
            LVN_BEGINDRAG => Some((none, Some(Notice::DragStarted))),
            LVN_BEGINLABELEDITW => Some(self.on_begin_edit(lparam)),
            LVN_ENDLABELEDITW => {
                // SAFETY: the structure that goes with this code.
                let info = unsafe { &*(lparam.0 as *const NMLVDISPINFOW) };
                // Null text: the user cancelled.
                let typed = (!info.item.pszText.is_null()).then(|| {
                    // SAFETY: the NUL-terminated text of the edit box.
                    unsafe { info.item.pszText.to_string() }.unwrap_or_default()
                });
                // Answer 0: the list shows our names, not the edited text.
                Some((none, Some(Notice::EditEnded(typed))))
            }
            LVN_ITEMCHANGED | LVN_ODSTATECHANGED => Some((none, Some(Notice::SelectionChanged))),
            _ => None,
        }
    }

    fn set_dpi(&mut self, dpi: u32, font: HFONT, git: Option<bool>) {
        self.list.set_font(font);
        self.list.set_dpi(dpi);
        if git == Some(true) {
            self.list.set_git_width(WORDS_WIDTH, dpi);
        }
    }

    /// The recipe spike S3 settled on: the list, its header and its tooltips.
    fn apply_theme(&mut self, ux: &UxDark, dark: bool) {
        let (window, text) = colors(dark);
        let list = self.list.hwnd;
        ux.allow_for_window(list, dark);
        let explorer = if dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        };
        theme(list, explorer);
        let header = HWND(self.list.send(LVM_GETHEADER, 0, 0) as _);
        ux.allow_for_window(header, dark);
        theme(
            header,
            if dark {
                "DarkMode_ItemsView"
            } else {
                "ItemsView"
            },
        );
        let tooltips = HWND(self.list.send(LVM_GETTOOLTIPS, 0, 0) as _);
        if !tooltips.is_invalid() {
            ux.allow_for_window(tooltips, dark);
            theme(tooltips, explorer);
        }
        self.list.send(LVM_SETBKCOLOR, 0, window.0 as isize);
        self.list.send(LVM_SETTEXTBKCOLOR, 0, window.0 as isize);
        self.list.send(LVM_SETTEXTCOLOR, 0, text.0 as isize);
        // The header's text stays black in its dark theme: our colour.
        HEADER_TEXT.store(text.0, Ordering::Relaxed);
        // SAFETY: repaint our own child.
        let _ = unsafe { InvalidateRect(Some(list), None, true) };
    }

    fn set_git_column(&mut self, git: Option<bool>, dpi: u32) {
        // Taken away first: a column that stays would keep its width.
        self.list.set_git_column(false, dpi);
        if let Some(words) = git {
            self.list.set_git_column(true, dpi);
            if words {
                self.list.set_git_width(WORDS_WIDTH, dpi);
            }
        }
    }

    #[cfg(test)]
    fn has_git_column(&self) -> bool {
        self.list.has_git_column()
    }

    fn set_sort_arrow(&mut self, key: SortKey, descending: bool) {
        self.list.set_sort_arrow(column_of(key), descending);
    }

    fn set_count(&mut self, rows: usize, growing: bool) {
        self.list.set_count(rows, growing);
    }

    fn reset(
        &mut self,
        rows: usize,
        selected: &[usize],
        focused: Option<usize>,
        anchor: Option<usize>,
    ) {
        self.set_state(None, Default::default(), selected_and_focused());
        self.list.set_count(rows, true);
        // All of them at once when it is all: a message for each of 100 000
        // rows would be long.
        if !selected.is_empty() && selected.len() == rows {
            self.set_state(None, LVIS_SELECTED, LVIS_SELECTED);
        } else {
            for &row in selected {
                self.set_state(Some(row), LVIS_SELECTED, LVIS_SELECTED);
            }
        }
        if let Some(row) = focused {
            self.set_state(Some(row), LVIS_FOCUSED, LVIS_FOCUSED);
        }
        // -1: no start, rather than the row of another item.
        let anchor = anchor.map_or(-1, |row| row as isize);
        self.list.send(LVM_SETSELECTIONMARK, 0, anchor);
        self.repaint();
    }

    fn next_selected(&self, after: Option<usize>) -> Option<usize> {
        let after = after.unwrap_or(usize::MAX);
        usize::try_from(
            self.list
                .send(LVM_GETNEXTITEM, after, LVNI_SELECTED as isize),
        )
        .ok()
    }

    fn selected_count(&self) -> usize {
        self.list.send(LVM_GETSELECTEDCOUNT, 0, 0).max(0) as usize
    }

    fn focused(&self) -> Option<usize> {
        usize::try_from(
            self.list
                .send(LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize),
        )
        .ok()
    }

    fn anchor(&self) -> Option<usize> {
        usize::try_from(self.list.send(LVM_GETSELECTIONMARK, 0, 0)).ok()
    }

    fn select(&mut self, row: usize) {
        self.set_state(Some(row), LVIS_SELECTED, LVIS_SELECTED);
    }

    fn clear_selection(&mut self) {
        self.set_state(None, Default::default(), LVIS_SELECTED);
    }

    fn focus_row(&mut self, row: usize) {
        self.set_state(Some(row), selected_and_focused(), selected_and_focused());
    }

    #[cfg(test)]
    fn set_anchor(&mut self, row: usize) {
        self.list.send(LVM_SETSELECTIONMARK, 0, row as isize);
    }

    fn top_row(&self) -> usize {
        self.list.send(LVM_GETTOPINDEX, 0, 0).max(0) as usize
    }

    fn ensure_visible(&self, row: usize) {
        self.list.send(LVM_ENSUREVISIBLE, row, 0);
    }

    fn scroll_to_top(&self, row: usize, rows: usize) {
        let page = self.list.send(LVM_GETCOUNTPERPAGE, 0, 0).max(1) as usize;
        let last = rows.saturating_sub(1);
        self.ensure_visible((row + page - 1).min(last));
        self.ensure_visible(row.min(last));
    }

    fn row_at(&self, client: POINT) -> Option<usize> {
        let mut hit = LVHITTESTINFO {
            pt: client,
            ..Default::default()
        };
        usize::try_from(self.list.send(LVM_HITTEST, 0, &mut hit as *mut _ as isize)).ok()
    }

    fn name_rect(&self, row: usize) -> Option<RECT> {
        let mut rect = RECT {
            left: LVIR_LABEL as i32,
            ..Default::default()
        };
        let found = self
            .list
            .send(LVM_GETITEMRECT, row, &mut rect as *mut _ as isize);
        (found != 0).then_some(rect)
    }

    fn rows_area(&self) -> Area {
        let (mut client, mut header) = (RECT::default(), RECT::default());
        let head = HWND(self.list.send(LVM_GETHEADER, 0, 0) as _);
        // SAFETY: rects of our own windows.
        unsafe {
            let _ = GetClientRect(self.list.hwnd, &mut client);
            let _ = GetWindowRect(head, &mut header);
        }
        let top = self.top_row();
        let row = self
            .name_rect(top)
            .map_or(20, |rect| (rect.bottom - rect.top).max(1));
        Area {
            top: header.bottom - header.top,
            bottom: client.bottom,
            row,
            sideways: false,
        }
    }

    fn scroll_pixels(&mut self, by: i32) {
        // In details the control scrolls by whole rows, rounding to the
        // nearest: small steps are kept until they make one.
        let row = self.rows_area().row;
        self.scroll_carry += by;
        let rows = self.scroll_carry / row;
        if rows != 0 {
            self.scroll_carry -= rows * row;
            self.list.send(LVM_SCROLL, 0, (rows * row) as isize);
        }
    }

    fn edit_name(&mut self, row: usize) -> Option<HWND> {
        // The control tells the view (`Notice::EditStarted`) from inside this call.
        self.list.send(LVM_EDITLABELW, row, 0);
        None
    }

    fn cancel_edit(&mut self) {
        self.list.send(LVM_CANCELEDITLABEL, 0, 0);
    }

    fn set_drop_row(&mut self, row: Option<usize>) {
        let before = std::mem::replace(&mut self.drop, row);
        if before == row {
            return;
        }
        for row in [before, row].into_iter().flatten() {
            self.list.send(LVM_REDRAWITEMS, row, row as isize);
        }
    }

    #[cfg(test)]
    fn drop_row(&self) -> Option<usize> {
        self.drop
    }
}
