//! Moving a tab to another window: a new one, or the one whose strip it was
//! dropped on. The tab is written to a folder (`session/transfer.rs`), and leaves here
//! only once the other window has taken it: text is never lost to a move.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsZoomed, SW_RESTORE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_CLOSE,
};
use y_core::frame::carry;
use y_core::window;
use y_textedit::TextView;

use super::session_window::tab_of_document;
use super::{App, MOVE_MS, MOVE_TIMER};
use crate::session::COPIED;
use crate::session::transfer;

/// How many times a new window is waited for.
const TRIES: u32 = 50;

/// A tab given to a window that is starting.
pub(super) struct Pending {
    folder: PathBuf,
    id: usize,
    /// Edited meanwhile, it stays.
    revision: u64,
    tries: u32,
}

/// Where a new window goes: its corner, and the size of this one.
type Bounds = (i32, i32, i32, i32);

fn window_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: our own window.
    // It cannot fail on a window that is there to have a tab moved from.
    let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
    rect
}

impl App {
    /// `move-to-window`: a window of its own, a little aside.
    pub(super) fn move_to_window(&mut self, hwnd: HWND, index: usize) {
        if self.documents.get(index).is_some_and(|d| d.fixed) {
            return;
        }
        if self.documents.len() < 2 {
            self.notice = Some("It is the window's only tab".to_string());
            return;
        }
        let rect = window_rect(hwnd);
        let step = (32.0 * self.frame.scale()) as i32;
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        self.start_window(
            hwnd,
            index,
            (rect.left + step, rect.top + step, width, height),
        );
    }

    /// A tab dragged out of the strip was dropped at screen `at`: on the strip
    /// of `target`, or elsewhere, where it gets a window (this one moves
    /// there if it is its only tab).
    pub(super) fn drop_out(
        &mut self,
        hwnd: HWND,
        index: usize,
        target: Option<HWND>,
        at: (i32, i32),
        grab_dx: i32,
    ) {
        if self.documents.get(index).is_some_and(|d| d.fixed) {
            return;
        }
        if let Some(target) = target {
            self.send_tab(hwnd, index, target, at.0);
            return;
        }
        let scale = self.frame.scale();
        let grab = grab_dx.min((36.0 * scale) as i32);
        let x = at.0 - grab - (8.0 * scale) as i32;
        let y = at.1 - (20.0 * scale) as i32;
        if self.documents.len() < 2 {
            // SAFETY: our own window.
            unsafe {
                if IsZoomed(hwnd).as_bool() {
                    window::show(hwnd, SW_RESTORE);
                }
                // Only where the window goes is at stake.
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            return;
        }
        let rect = window_rect(hwnd);
        self.start_window(
            hwnd,
            index,
            (x, y, rect.right - rect.left, rect.bottom - rect.top),
        );
    }

    /// Writes tab `index` to a folder of its own.
    fn pack(&mut self, index: usize) -> Result<PathBuf, String> {
        let document = self
            .documents
            .get_mut(index)
            .ok_or("There is no such tab")?;
        if document.is_saving() {
            return Err("Not moved: the file is being saved".to_string());
        }
        const NOT_MOVABLE: &str = "Not moved: this tab cannot be";
        let mut tab = tab_of_document(document).ok_or(NOT_MOVABLE)?;
        let view = document.view().ok_or(NOT_MOVABLE)?;
        let failed = |e: std::io::Error| format!("Not moved: {e}");
        let folder = transfer::new_folder(&transfer::root()).map_err(failed)?;
        let write = || {
            if view.is_modified() {
                let record = view.backup();
                let original = view.original().filter(|(content, ..)| {
                    std::fs::metadata(content).is_ok_and(|m| m.len() <= COPIED)
                });
                let original = original
                    .as_ref()
                    .map(|(c, len, time)| (AsRef::<Path>::as_ref(c), (*len, *time)));
                transfer::write_backup(&folder, &record, original)?;
                tab.backup = Some(transfer::KEY);
            }
            transfer::write_tab(&folder, tab)
        };
        match write() {
            Ok(()) => Ok(folder),
            Err(error) => {
                transfer::remove(&folder);
                Err(failed(error))
            }
        }
    }

    fn start_window(&mut self, hwnd: HWND, index: usize, (x, y, width, height): Bounds) {
        if self.moving.is_some() {
            self.notice = Some("A tab is still on its way".to_string());
            return;
        }
        let folder = match self.pack(index) {
            Ok(folder) => folder,
            Err(refused) => {
                self.notice = Some(refused);
                return;
            }
        };
        let numbers = [x, y, width, height].map(|n| n.to_string());
        let started = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--take")
                .arg(&folder)
                .args(numbers)
                .spawn()
        });
        if let Err(error) = started {
            transfer::remove(&folder);
            self.notice = Some(format!("Not moved: no window could be started: {error}"));
            return;
        }
        let Some(document) = self.documents.get(index) else {
            return;
        };
        self.moving = Some(Pending {
            folder,
            id: document.id,
            revision: document.view().map_or(0, TextView::revision),
            tries: 0,
        });
        window::set_timer(hwnd, MOVE_TIMER, MOVE_MS);
    }

    /// Has the new window taken the tab?
    pub(super) fn check_moving(&mut self, hwnd: HWND) {
        let Some(pending) = &mut self.moving else {
            window::kill_timer(hwnd, MOVE_TIMER);
            return;
        };
        pending.tries += 1;
        let taken = !pending.folder.exists();
        if !taken && pending.tries < TRIES {
            return;
        }
        window::kill_timer(hwnd, MOVE_TIMER);
        let Some(pending) = self.moving.take() else {
            return;
        };
        if !taken {
            transfer::remove(&pending.folder);
            self.notice = Some("The new window did not take the tab: it stays here".to_string());
        } else if let Some(index) = self.index_of(pending.id) {
            if self.documents[index].view().map(TextView::revision) == Some(pending.revision) {
                self.give_away(hwnd, index);
            } else {
                self.notice = Some("Edited meanwhile: the tab stays here too".to_string());
            }
        }
        window::invalidate(hwnd, None);
    }

    /// Hands tab `index` to the window `target`, at screen `x` of its strip.
    fn send_tab(&mut self, hwnd: HWND, index: usize, target: HWND, x: i32) {
        let folder = match self.pack(index) {
            Ok(folder) => folder,
            Err(refused) => {
                self.notice = Some(refused);
                return;
            }
        };
        let text = format!("{x}\t{}", folder.display());
        if carry::send(hwnd, target, &text) {
            self.give_away(hwnd, index);
            window::set_foreground(target);
        } else {
            transfer::remove(&folder);
            self.notice = Some("The other window did not take the tab".to_string());
        }
    }

    /// The tab is elsewhere now; the window goes with its last one.
    fn give_away(&mut self, hwnd: HWND, index: usize) {
        if index == self.active {
            self.leave_tab(hwnd);
        }
        self.documents.remove(index);
        if self.documents.is_empty() {
            window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            return;
        }
        if index < self.active || self.active >= self.documents.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.after_tabs_changed(hwnd);
    }

    /// Takes the tab a folder holds. `false` leaves it to the window that
    /// wrote it; else the caller removes the folder, which tells that window.
    pub(crate) fn take_tab(&mut self, folder: &Path) -> bool {
        let Some(tab) = transfer::read_tab(&transfer::root(), folder) else {
            self.notice = Some("The tab to take is not there".to_string());
            return false;
        };
        let untouched = self.only_untouched();
        let Some(backed) = self.restore_tab_from(&tab, folder) else {
            return false;
        };
        let last = self.documents.len() - 1;
        // Its unsaved text did not come: what the disk holds is not the tab.
        if tab.backup.is_some() && !backed {
            self.documents.remove(last);
            self.active = self.active.min(last.saturating_sub(1));
            return false;
        }
        self.next_id += 1;
        let id = self.next_id;
        if tab.path.is_none() && self.documents[..last].iter().any(|d| d.title == tab.title) {
            let title = format!("Untitled {}", self.next_number);
            self.next_number += 1;
            (self.documents[last].title, self.documents[last].path) = (title.clone(), title);
        }
        self.documents[last].id = id;
        // The empty one a new window starts with gives way.
        if untouched && last == 1 {
            self.documents.remove(0);
            self.active = 0;
        }
        true
    }

    /// A tab sent by another window (`WM_COPYDATA`): whether it was taken.
    pub(super) fn receive_tab(&mut self, hwnd: HWND, sent: &str) -> bool {
        self.frame.set_incoming(hwnd, 0, 0);
        let Some((x, folder)) = sent.split_once('\t') else {
            return false;
        };
        if self.quit.going || self.quit.asking {
            return false;
        }
        let x = x.parse().unwrap_or(0);
        // Never two tabs on one file.
        let tab = transfer::read_tab(&transfer::root(), Path::new(folder));
        let open = tab.as_ref().and_then(|t| self.tab_of(t.path.as_deref()?));
        if let Some(index) = open {
            // With unsaved text it stays where it is: one version would be lost.
            if tab.is_some_and(|t| t.backup.is_some()) {
                return false;
            }
            transfer::remove(Path::new(folder));
            self.leave_tab(hwnd);
            self.active = index;
            self.after_tabs_changed(hwnd);
            return true;
        }
        if !self.take_tab(Path::new(folder)) {
            self.after_tabs_changed(hwnd);
            return false;
        }
        transfer::remove(Path::new(folder));
        // Where the marker was.
        let last = self.documents.len() - 1;
        let fixed = self.documents.iter().take_while(|d| d.fixed).count();
        let at = self
            .frame
            .drop_index(hwnd, x, self.documents[last].pinned)
            .clamp(fixed, last);
        let document = self.documents.remove(last);
        self.documents.insert(at, document);
        self.active = at;
        self.after_tabs_changed(hwnd);
        true
    }
}
