//! Drag and drop on the window: files held over the list (into a folder row or
//! the folder shown), over the strip and its tabs, a tab dragged out to another
//! window or to a new one, drops on the shelf.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Ole::{
    DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    IsZoomed, PostMessageW, SM_CXFRAME, SM_CXPADDEDBORDER, SW_RESTORE, SWP_NOSIZE, SWP_NOZORDER,
    SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, WM_CLOSE,
};
use y_core::window::{self, post_box};
use y_plore::model::tabs::{self as tabs_model, Entry, TabSet};
use y_plore::msgs::{WM_SHELF_DROP, WM_SHELF_TAB, WM_STRIP_OPEN};
use y_plore::shell::dragdrop::{self, DragPhase, DragQuery};
use y_plore::shell::fileops::Job;

use crate::ui::frame::{Hit, carry};
use crate::ui::sidebar::{self, DropOn};
use crate::ui::toplevel::{self, Bounds};

use super::pane::Side;
use super::{App, SWITCH_MS, SWITCH_TIMER, ShelfTab};

/// Which of `items` are folders (the UI thread does not touch the disk: this
/// is for a worker); what is gone is left out.
fn classify(items: Vec<String>) -> Vec<(String, bool)> {
    items
        .into_iter()
        .filter_map(|path| {
            let is_dir = std::fs::metadata(&path).ok()?.is_dir();
            Some((path, is_dir))
        })
        .collect()
}

/// The job of a drop whose answer was `effect`: a move or a copy.
fn drop_job(effect: u32, items: Vec<String>, dest: String) -> Job {
    if effect == DROPEFFECT_MOVE.0 {
        Job::Move { items, dest }
    } else {
        Job::Copy { items, dest }
    }
}

impl App {
    /// Files dragged over the list (`WM_LIST_DRAG`): a folder row under the
    /// pointer takes them, shown highlighted while they are held there;
    /// anywhere else in the list (a file, a deleted row, the empty part) they
    /// go into the folder shown. Copy or move by the usual rules
    /// ([`dragdrop::choose_effect`]): a folder dropped onto itself or one of
    /// its own subfolders is refused, and so is a move into the folder the
    /// files are already in. `side`: the pane whose list it is.
    pub(super) fn on_list_drag(&mut self, hwnd: HWND, side: Side, query: &mut DragQuery) {
        let shown = self.tabs.active().location().to_string();
        let Some(view) = self.pane_mut(side).and_then(|pane| pane.view.as_mut()) else {
            return;
        };
        let leaving = query.phase == DragPhase::Leave || query.sources.is_empty();
        let point = POINT {
            x: query.point.0,
            y: query.point.1,
        };
        // Held near the top or the bottom, the rows scroll first: the row
        // under the pointer is then the one now there.
        view.drag_scroll((!leaving && query.phase == DragPhase::Over).then_some(point));
        let over = if leaving { None } else { view.folder_at(point) };
        let (row, dest) = match over {
            Some((row, folder)) => (Some(row), folder),
            None if side == Side::Main => (None, shown),
            None => (None, view.dir().to_string()),
        };
        query.effect = if leaving {
            DROPEFFECT_NONE.0
        } else {
            dragdrop::choose_effect(query.sources, &dest, query.keys, query.allowed)
        };
        let dropping = query.phase == DragPhase::Drop;
        let lit = row.filter(|_| !dropping && query.effect != DROPEFFECT_NONE.0);
        view.set_drop_row(lit);
        if dropping && query.effect != DROPEFFECT_NONE.0 {
            self.notice = None;
            let items = query.sources.to_vec();
            self.submit(hwnd, drop_job(query.effect, items, dest));
        }
    }

    /// The top-left corner of a window whose first tab, grabbed `grab_dx`
    /// from its left edge, sits under the screen point `at`.
    fn window_origin_for(&self, at: (i32, i32), grab_dx: i32) -> (i32, i32) {
        let dpi = self.frame.dpi();
        let scale = self.frame.scale();
        // SAFETY: plain metric queries.
        let border = unsafe {
            GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
        };
        let s = |v: f32| (v * scale) as i32;
        (
            at.0 - border - s(8.0) - grab_dx.min(s(36.0)),
            at.1 - s(20.0),
        )
    }

    /// A tab dragged out of the strip was dropped: on another y-plore
    /// window's strip (`target`) it moves there, at the marker; anywhere else
    /// it gets a window of its own there, or, if it is this window's only
    /// tab, this window moves there. With `copy` (Ctrl) it stays here too.
    pub(super) fn drop_out(
        &mut self,
        hwnd: HWND,
        index: usize,
        target: Option<HWND>,
        at: (i32, i32),
        grab_dx: i32,
        copy: bool,
    ) {
        if index >= self.tabs.len() {
            return;
        }
        // What the list shows goes with the tab.
        if index == self.tabs.active_index() {
            self.remember_active_view();
        }
        let entry = self.tabs.entries()[index].clone();
        let lone = self.tabs.len() == 1;
        // Dropped on the shelf's zone, of this window or another: the tab's
        // folder goes on the shelf, and the tab stays where it is.
        if target.is_none() && self.shelve_tab_drop(hwnd, at, entry.tab.location()) {
            return;
        }
        if let Some(target) = target {
            let text = tabs_model::encode(at.0, std::slice::from_ref(&entry));
            if !carry::send(hwnd, target, &text) {
                self.notice = Some("The other window did not take the tab".to_string());
                self.update_status(hwnd);
                return;
            }
            if !copy && !self.remove_tab(hwnd, index) && lone {
                // Its only tab left: the window goes (not a window closed:
                // its tab lives on in the other one).
                self.carried_away = true;
                // SAFETY: posting to our own window.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            // SAFETY: a plain window call; we are the foreground window.
            let _ = unsafe { SetForegroundWindow(target) };
            return;
        }
        let (x, y) = self.window_origin_for(at, grab_dx);
        if lone && !copy {
            // SAFETY: our own window.
            unsafe {
                if IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            return;
        }
        if !copy {
            self.remove_tab(hwnd, index);
        }
        let (w, h) = toplevel::restored_size(hwnd);
        self.open_window(hwnd, TabSet::from_entry(entry), Some(Bounds { x, y, w, h }));
    }

    /// Tabs from another window were dropped on our strip at screen `x`:
    /// they go where the marker was, the first one shown.
    pub(super) fn receive(&mut self, hwnd: HWND, x: i32, entries: Vec<Entry>) {
        self.frame.set_incoming(hwnd, 0, 0);
        self.remember_active_view();
        let mut next: Option<usize> = None;
        let mut first = None;
        for entry in entries {
            let at = next.unwrap_or_else(|| self.frame.drop_index(hwnd, x, entry.pinned));
            let placed = self.tabs.adopt(entry, at);
            first.get_or_insert(self.tabs.active_id());
            next = Some(placed + 1);
        }
        // A pair from a window of before the switch: tabs here.
        if !self.settings.second_pane_enabled {
            self.tabs.split_all();
        }
        if let Some(index) =
            first.and_then(|id| self.tabs.entries().iter().position(|e| e.id == id))
        {
            self.tabs.activate(index);
        }
        self.show_active_tab(hwnd);
    }

    /// Files dragged over the window outside the list (`WM_STRIP_DRAG`):
    /// over a tab they would go into its folder (copied or moved by the
    /// list's rules) and, held there a moment, switch to it; over the empty
    /// strip or `+` they would open in tabs, at the marker. Anywhere else
    /// (the bar, the status line, the caption buttons) nothing.
    pub(super) fn on_strip_drag(&mut self, hwnd: HWND, query: &mut DragQuery) {
        let at = window::to_client(
            hwnd,
            POINT {
                x: query.point.0,
                y: query.point.1,
            },
        );
        // Over the sidebar: a place takes the files as a folder of the list
        // would (copy or move by the same rules); nothing opens on hover.
        let leaving = query.phase == DragPhase::Leave || query.sources.is_empty();
        let over_side = !leaving && self.sidebar.as_ref().is_some_and(|s| s.is_over(at.x, at.y));
        if over_side {
            self.drag_over_sidebar(hwnd, query, at);
            return;
        }
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.drop_done();
        }
        let hit = if leaving {
            Hit::None
        } else {
            self.frame.hit_at(hwnd, at.x, at.y)
        };
        let (over_tab, opens) = match hit {
            Hit::Tab(index) | Hit::TabClose(index) => (Some(index), false),
            Hit::Caption | Hit::NewTab => (None, true),
            _ => (None, false),
        };
        let dest = over_tab
            .and_then(|index| self.tabs.entries().get(index))
            .map(|entry| entry.tab.location().to_string());
        query.effect = if let Some(dest) = &dest {
            dragdrop::choose_effect(query.sources, dest, query.keys, query.allowed)
        } else if opens {
            // Opening is not a copy: the link cursor, and nothing for the
            // source to delete after.
            link_effect(query.allowed)
        } else {
            DROPEFFECT_NONE.0
        };
        let dropping = query.phase == DragPhase::Drop;
        let shown = !dropping && query.effect != DROPEFFECT_NONE.0;
        self.frame.file_drag_over(hwnd, over_tab.filter(|_| shown));
        self.frame
            .set_incoming(hwnd, usize::from(opens && shown), query.point.0);

        // Held over another tab: it is shown after a moment.
        let hold = over_tab
            .filter(|&index| !dropping && index != self.tabs.active_index())
            .and_then(|index| self.tabs.entries().get(index))
            .map(|entry| entry.id);
        if hold != self.switch_to {
            self.switch_to = hold;
            if hold.is_some() {
                window::set_timer(hwnd, SWITCH_TIMER, SWITCH_MS);
            } else {
                window::kill_timer(hwnd, SWITCH_TIMER);
            }
        }

        if !dropping || query.effect == DROPEFFECT_NONE.0 {
            return;
        }
        let items = query.sources.to_vec();
        if let Some(dest) = dest {
            self.notice = None;
            self.submit(hwnd, drop_job(query.effect, items, dest));
        } else if opens {
            self.sort_dropped(hwnd, query.point.0, items);
        }
    }

    /// Files held over the sidebar at client `at`: a place takes them as a
    /// folder of the list would (copy or move by the same rules), the shelf
    /// keeps them; nothing opens on hover.
    fn drag_over_sidebar(&mut self, hwnd: HWND, query: &mut DragQuery, at: POINT) {
        let Some(sidebar) = &mut self.sidebar else {
            return;
        };
        let target = sidebar.drop_over(at.x, at.y);
        if query.phase == DragPhase::Drop {
            sidebar.drop_done();
        }
        query.effect = match &target {
            DropOn::Place(dest) => {
                dragdrop::choose_effect(query.sources, dest, query.keys, query.allowed)
            }
            // Putting on the shelf copies nothing: the link cursor,
            // and nothing for the source to delete after.
            DropOn::Shelf => link_effect(query.allowed),
            DropOn::Nothing => DROPEFFECT_NONE.0,
        };
        self.frame.file_drag_over(hwnd, None);
        self.frame.set_incoming(hwnd, 0, query.point.0);
        if self.switch_to.take().is_some() {
            window::kill_timer(hwnd, SWITCH_TIMER);
        }
        if query.phase == DragPhase::Drop && query.effect != DROPEFFECT_NONE.0 {
            let items = query.sources.to_vec();
            match target {
                DropOn::Place(dest) => {
                    self.notice = None;
                    self.submit(hwnd, drop_job(query.effect, items, dest));
                }
                DropOn::Shelf => self.shelve_dropped(hwnd, items),
                DropOn::Nothing => {}
            }
        }
    }

    /// Items dropped on the empty strip: a worker tells the folders from the
    /// files (the UI thread does not touch the disk) and posts them back
    /// (`WM_STRIP_OPEN`); what is gone is left out.
    fn sort_dropped(&self, hwnd: HWND, x: i32, items: Vec<String>) {
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let sorted = classify(items);
            let _ = post_box(
                HWND(window as _),
                WM_STRIP_OPEN,
                WPARAM(x as isize as usize),
                sorted,
            );
        });
    }

    /// Items dropped on the shelf's zone: a worker tells the folders from the
    /// files, and `WM_SHELF_DROP` brings them back to be put on the shelf.
    fn shelve_dropped(&self, hwnd: HWND, items: Vec<String>) {
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let _ = post_box(HWND(window as _), WM_SHELF_DROP, WPARAM(0), classify(items));
        });
    }

    /// The folders of a drop on the shelf come back: each goes on the shelf
    /// (one already there stays where it is).
    pub(super) fn on_shelf_drop(&mut self, hwnd: HWND, items: Vec<(String, bool)>) {
        let folders: Vec<&str> = items
            .iter()
            .filter(|(_, dir)| *dir)
            .map(|(p, _)| p.as_str())
            .collect();
        let added: Vec<&str> = folders
            .iter()
            .copied()
            .filter(|folder| toplevel::shelve(folder))
            .collect();
        self.notice = Some(match (added.as_slice(), folders.len()) {
            ([], 0) => "Nothing was put on the shelf: only folders go there".to_string(),
            ([], _) => "Already on the shelf".to_string(),
            ([one], _) => format!("{one} put on the shelf"),
            (several, _) => format!("{} folders put on the shelf", several.len()),
        });
        if !added.is_empty() {
            sidebar::shelf_changed(hwnd);
        }
        self.update_status(hwnd);
    }

    /// A tab dropped at screen `at` (not on a strip): if that is on the
    /// shelf's zone of this window or another of this process, its folder
    /// goes on the shelf and the tab stays where it is. False: it was not
    /// there, the drop is the strip's business.
    fn shelve_tab_drop(&mut self, hwnd: HWND, at: (i32, i32), folder: &str) -> bool {
        let Some(over) = carry::ours_under(POINT { x: at.0, y: at.1 }) else {
            return false;
        };
        if over == hwnd {
            return self.take_shelf_tab(hwnd, at, folder);
        }
        if !toplevel::windows().contains(&over) {
            return false; // another process: its shelf is not ours
        }
        let tab = ShelfTab {
            at,
            folder: folder.to_string(),
        };
        // SAFETY: a window of this process (same thread): a direct call, and
        // `tab` outlives it.
        let taken = unsafe {
            SendMessageW(
                over,
                WM_SHELF_TAB,
                Some(WPARAM(0)),
                Some(LPARAM(&tab as *const ShelfTab as isize)),
            )
        };
        taken.0 != 0
    }

    /// `folder`, a tab's, was dropped at screen `at`: put on the shelf if the
    /// point is on this window's shelf zone.
    pub(super) fn take_shelf_tab(&mut self, hwnd: HWND, at: (i32, i32), folder: &str) -> bool {
        let client = window::to_client(hwnd, POINT { x: at.0, y: at.1 });
        if !self
            .sidebar
            .as_ref()
            .is_some_and(|s| s.shelf_zone(client.x, client.y))
        {
            return false;
        }
        if toplevel::shelve(folder) {
            sidebar::shelf_changed(hwnd);
            self.notice = Some(format!("{folder} put on the shelf"));
        } else {
            self.notice = Some("Already on the shelf".to_string());
        }
        self.update_status(hwnd);
        true
    }

    /// `WM_DRAGDONE`: a drag from the list ended (`wparam`: the effect).
    pub(super) fn on_drag_done(&mut self, hwnd: HWND, wparam: WPARAM) {
        // A move was done by whoever took the drop; the watcher
        // reads the folder again.
        self.notice = match wparam.0 {
            usize::MAX => Some("Could not start the drag".to_string()),
            1 => Some("Dropped: copied".to_string()),
            2 => Some("Dropped: moved".to_string()),
            4 => Some("Dropped: linked".to_string()),
            _ => None,
        };
        self.update_status(hwnd);
    }

    /// `WM_TIMER` [`SWITCH_TIMER`]: files held over a tab long enough switch
    /// to it.
    pub(super) fn on_switch_timer(&mut self, hwnd: HWND) {
        window::kill_timer(hwnd, SWITCH_TIMER);
        let index = self
            .switch_to
            .take()
            .and_then(|id| self.tabs.entries().iter().position(|e| e.id == id));
        if let Some(index) = index {
            self.switch_to_tab(hwnd, index);
        }
    }
}

/// The effect of a drop that copies nothing (opening, the shelf): the link
/// cursor, and nothing for the source to delete after.
fn link_effect(allowed: u32) -> u32 {
    [DROPEFFECT_LINK.0, DROPEFFECT_COPY.0]
        .into_iter()
        .find(|e| allowed & e != 0)
        .unwrap_or(DROPEFFECT_NONE.0)
}
