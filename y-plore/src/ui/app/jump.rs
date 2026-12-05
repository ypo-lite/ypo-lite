//! Quick jump (`Ctrl+P`): the items it offers, and going to the one chosen, a
//! tab of another window included.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use y_plore::msgs::WM_SWITCH_TAB;
use y_plore::quickjump::{Item as JumpItem, Source as JumpSource, Target as JumpTarget};
use y_plore::settings::favourites;
use y_plore::state::history;

use crate::ui::navbar::NavBar;
use crate::ui::tabmenu::Picked;
use crate::ui::{sidebar, toplevel};

use super::pane::Side;
use super::{App, local_minutes_now, session_when};

impl App {
    /// `Ctrl+P`: quick jump opens over everything one can go to.
    pub(super) fn open_quick_jump(&mut self, hwnd: HWND) {
        let items = self.quick_jump_items(hwnd);
        let settings = self.settings.quick_jump;
        self.pair_picker = None;
        if let Some(navbar) = &mut self.navbar {
            navbar.open_jump(items, settings, None);
        }
    }

    /// What quick jump searches, from the sources the settings keep: this
    /// window's tabs first, then the others', the favourites, the shelf, the
    /// recent folders, the drives, what can be brought back.
    fn quick_jump_items(&self, hwnd: HWND) -> Vec<JumpItem> {
        let sources = self.settings.quick_jump.sources;
        let folder = |source: JumpSource, path: &str| JumpItem {
            source,
            name: jump_name(path),
            folder: path.to_string(),
            target: JumpTarget::Folder(path.to_string()),
        };
        let mut items = Vec::new();
        if sources.tabs {
            self.tab_items(hwnd, &mut items);
        }
        if sources.favourites {
            for favourite in &self.settings.favourites {
                items.push(JumpItem {
                    source: JumpSource::Favourite,
                    name: favourite.name.clone(),
                    folder: favourite.path.clone(),
                    target: JumpTarget::Folder(favourite.path.clone()),
                });
            }
        }
        if sources.shelf {
            items.extend(
                toplevel::shelf()
                    .iter()
                    .map(|path| folder(JumpSource::Shelf, path)),
            );
        }
        if sources.recent {
            items.extend(
                toplevel::recent()
                    .iter()
                    .map(|path| folder(JumpSource::Recent, path)),
            );
        }
        if sources.drives {
            for (name, root) in sidebar::drive_places() {
                items.push(JumpItem {
                    source: JumpSource::Drive,
                    name,
                    folder: root.clone(),
                    target: JumpTarget::Folder(root),
                });
            }
        }
        if sources.history {
            self.history_items(&mut items);
        }
        items
    }

    /// This window's tabs and the other windows', each with its second pane
    /// when hidden from the strip (moved in), right after its owner.
    fn tab_items(&self, hwnd: HWND, items: &mut Vec<JumpItem>) {
        let tab = |window: HWND, index: usize, path: &str| JumpItem {
            source: JumpSource::Tab,
            name: jump_name(path),
            folder: path.to_string(),
            target: JumpTarget::Tab {
                window: window.0 as isize,
                index,
            },
        };
        // A second pane hidden from the strip (moved in): right after its
        // owner, said whose it is.
        let second = |window: HWND, index: usize, owner: &str, path: &str| JumpItem {
            source: JumpSource::Tab,
            name: format!(
                "{} (in second pane of {})",
                jump_name(path),
                jump_name(owner)
            ),
            folder: path.to_string(),
            target: JumpTarget::SecondPane {
                window: window.0 as isize,
                index,
            },
        };
        for (index, entry) in self.tabs.entries().iter().enumerate() {
            if !entry.tab.location().is_empty() {
                items.push(tab(hwnd, index, entry.tab.location()));
            }
            if self.tabs.partner_index(index).is_none()
                && let Some(partner) = self.tabs.partner(index)
            {
                items.push(second(
                    hwnd,
                    index,
                    entry.tab.location(),
                    partner.tab.location(),
                ));
            }
        }
        let hidden = toplevel::other_hidden_seconds(hwnd);
        for (window, folders) in toplevel::other_tabs(hwnd) {
            for (index, path) in folders.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
                items.push(tab(window, index, path));
                for (_, _, owner, partner) in
                    hidden.iter().filter(|h| h.0 == window && h.1 == index)
                {
                    items.push(second(window, index, owner, partner));
                }
            }
        }
    }

    /// What can be brought back: closed tabs, closed windows, sessions.
    fn history_items(&self, items: &mut Vec<JumpItem>) {
        for (nth, entry) in self.tabs.closed_tabs().enumerate() {
            items.push(JumpItem {
                source: JumpSource::ClosedTab,
                name: entry.tab.title(),
                folder: entry.tab.location().to_string(),
                target: JumpTarget::ClosedTab(nth),
            });
        }
        let (closed_windows, sessions) = toplevel::history();
        for (nth, window) in closed_windows.iter().enumerate() {
            let title = window
                .tabs
                .get(window.active)
                .map_or_else(String::new, |e| e.tab.title());
            items.push(JumpItem {
                source: JumpSource::ClosedWindow,
                name: format!("Window: {title}"),
                folder: history::window_summary(window),
                target: JumpTarget::ClosedWindow(nth),
            });
        }
        let now = local_minutes_now();
        for (nth, session) in sessions.iter().enumerate() {
            items.push(JumpItem {
                source: JumpSource::Session,
                name: session_when(session.ended, now),
                folder: history::summary(session),
                target: JumpTarget::Session(nth),
            });
        }
    }

    /// Quick jump chose a row (`WM_NAV_JUMP`): go there; with Alt a folder
    /// opens in a new tab.
    pub(super) fn on_jump_chosen(&mut self, hwnd: HWND) {
        let Some((item, alt)) = self.navbar.as_mut().and_then(NavBar::take_choice) else {
            return;
        };
        // The pair picker's choice: a tab to pair with.
        if let Some(into_other) = self.pair_picker.take() {
            if let JumpTarget::Tab { index, .. } = item.target {
                self.on_pair_picked(hwnd, index, into_other, alt);
            }
            self.focus_list();
            return;
        }
        match item.target {
            JumpTarget::Tab { window, index } if !alt => self.go_to_tab(hwnd, window, index, false),
            JumpTarget::SecondPane { window, index } if !alt => {
                self.go_to_tab(hwnd, window, index, true);
            }
            JumpTarget::Tab { .. } | JumpTarget::SecondPane { .. } => {
                self.open_in_tab(hwnd, &item.folder, true);
            }
            JumpTarget::Folder(path) if alt => self.open_in_tab(hwnd, &path, true),
            JumpTarget::Folder(path) => self.navigate(hwnd, &path),
            JumpTarget::ClosedTab(nth) => self.on_list_pick(hwnd, Picked::ClosedTab(nth)),
            JumpTarget::ClosedWindow(nth) => self.on_list_pick(hwnd, Picked::ClosedWindow(nth)),
            JumpTarget::Session(nth) => self.on_list_pick(hwnd, Picked::Session(nth)),
        }
        self.focus_list();
    }

    /// Tab `index` of window `window` (a handle as a number) is shown: here,
    /// or in that window, which is told (it may be gone, or the tab).
    /// `second`: with the focus on its second pane.
    fn go_to_tab(&mut self, hwnd: HWND, window: isize, index: usize, second: bool) {
        if window == hwnd.0 as isize {
            self.show_tab_pane(hwnd, index, second);
            return;
        }
        let other = HWND(window as _);
        if toplevel::windows().contains(&other) {
            let lparam = LPARAM(isize::from(second));
            // SAFETY: posting to one of our own windows.
            let _ = unsafe { PostMessageW(Some(other), WM_SWITCH_TAB, WPARAM(index), lparam) };
        }
    }

    /// Tab `index` is shown; `second`: the focus on its second pane, if it
    /// has one (its hidden second pane was chosen in a list).
    pub(super) fn show_tab_pane(&mut self, hwnd: HWND, index: usize, second: bool) {
        self.switch_to_tab(hwnd, index);
        if second && self.paired() {
            self.focus_pane_keyboard(hwnd, Side::Second);
        }
    }

    /// Another window asked for its tab `index` (`WM_SWITCH_TAB`, `second`:
    /// its second pane): it is shown, and the window comes to the front.
    pub(super) fn on_switch_tab(&mut self, hwnd: HWND, index: usize, second: bool) {
        if index < self.tabs.len() {
            self.show_tab_pane(hwnd, index, second);
        }
        // SAFETY: plain window calls on our own window.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
        self.focus_list();
    }
}

/// A folder's name in quick jump: the start page's tab has its title, not a
/// folder's name.
fn jump_name(path: &str) -> String {
    if y_plore::model::is_start(path) {
        toplevel::start_title()
    } else {
        favourites::default_name(path)
    }
}
