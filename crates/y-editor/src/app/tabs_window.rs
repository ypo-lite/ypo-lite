//! What is done to a tab: its right-click menu, pinning, reopening a closed
//! one, and the commands of the menu (`apps/y-dit/docs/design/tabs-plan.md`). They act on
//! a tab given by its place: the menu's is not always the active one.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, POINT};
use y_core::frame::StripEvent;
use y_core::window;

use super::input::focus_later;
use super::settings::same_file;
use super::{App, Document};
use crate::app::contextmenu::{self, TabContext};
use crate::commands::Command;
use crate::tabs;

/// How many closed files can be opened again.
const REMEMBERED: usize = 10;

/// A file whose tab was closed.
struct Closed {
    path: PathBuf,
    /// Where the caret was, in bytes.
    caret: u64,
}

/// What the tabs keep besides their documents.
#[derive(Default)]
pub(super) struct State {
    /// The document whose tab's menu is open.
    pub(super) menu: Option<usize>,
    /// The documents still to be closed by "Close others" and the like, the
    /// next one last.
    pub(super) queue: Vec<usize>,
    /// "Close all" is running: the window stays when the last tab goes.
    pub(super) keep_window: bool,
    /// The last closed, the latest last.
    closed: Vec<Closed>,
    /// The closed files the tab list shows, in its order.
    listed: Vec<PathBuf>,
}

impl State {
    /// The file at `path` was closed with the caret at `caret`.
    pub(super) fn remember(&mut self, path: PathBuf, caret: u64) {
        self.closed.retain(|c| !same_file(&c.path, &path));
        self.closed.push(Closed { path, caret });
        if self.closed.len() > REMEMBERED {
            self.closed.remove(0);
        }
    }

    pub(super) fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }
}

impl App {
    /// The place of the tab of the document `id`.
    pub(super) fn index_of(&self, id: usize) -> Option<usize> {
        self.documents.iter().position(|d| d.id == id)
    }

    /// The menu of tab `index`, at (`x`, `y`) of the window.
    pub(super) fn open_tab_menu(&mut self, hwnd: HWND, index: usize, x: i32, y: i32) {
        let Some(document) = self.documents.get(index) else {
            return;
        };
        let unpinned = |(i, d): (usize, &Document)| (!d.pinned).then_some(i);
        let closable: Vec<usize> = self
            .documents
            .iter()
            .enumerate()
            .filter_map(unpinned)
            .collect();
        let context = TabContext {
            pinned: document.pinned,
            fixed: document.fixed,
            others: closable.iter().any(|&i| i != index),
            right: closable.iter().any(|&i| i > index),
            any: !closable.is_empty(),
            has_file: document.file().is_some(),
            can_reopen: self.tabs.can_reopen(),
            several: self.documents.len() > 1,
        };
        let id = document.id;
        self.close_cards(hwnd);
        let items = contextmenu::tab_items(context, &self.config.keys);
        let at = window::to_screen(hwnd, POINT { x, y });
        self.show_menu(hwnd, items, at);
        self.tabs.menu = Some(id);
    }

    /// The cards over the window go, before a menu of the tabs.
    fn close_cards(&mut self, hwnd: HWND) {
        self.close_palette(hwnd);
        self.close_zoom(hwnd);
        self.close_table_picker(hwnd);
        if self.find_open() {
            focus_later(hwnd);
        }
    }

    /// The menu of the title bar's arrow, at (`x`, `y`) of the window.
    pub(super) fn open_tab_list(&mut self, hwnd: HWND, x: i32, y: i32) {
        self.close_cards(hwnd);
        let tabs: Vec<tabs::Tab<'_>> = self
            .documents
            .iter()
            .enumerate()
            .map(|(index, d)| tabs::Tab {
                id: d.id,
                title: &d.title,
                path: d.file(),
                active: index == self.active,
                pinned: d.pinned,
                modified: d.is_modified(),
            })
            .collect();
        // A file a tab has again is not closed any more.
        let closed: Vec<PathBuf> = self
            .tabs
            .closed
            .iter()
            .rev()
            .filter(|c| self.tab_of(&c.path).is_none())
            .map(|c| c.path.clone())
            .collect();
        let paths: Vec<&Path> = closed.iter().map(PathBuf::as_path).collect();
        let items = tabs::items(&tabs, &paths);
        let at = window::to_screen(hwnd, POINT { x, y });
        self.show_menu(hwnd, items, at);
        self.tabs.listed = closed;
    }

    /// A row of that menu was chosen.
    pub(super) fn on_tab_picked(&mut self, hwnd: HWND, picked: tabs::Picked) {
        match picked {
            tabs::Picked::Tab(id) => {
                if let Some(index) = self.index_of(id) {
                    self.on_strip_event(hwnd, StripEvent::Activate(index));
                }
            }
            tabs::Picked::Closed(place) => {
                if let Some(path) = self.tabs.listed.get(place).cloned() {
                    self.open_closed(hwnd, &path);
                }
            }
        }
    }

    /// Does `command` to tab `index`. `false` if it is not one of a tab's.
    pub(super) fn run_tab_command(&mut self, hwnd: HWND, command: Command, index: usize) -> bool {
        match command {
            Command::CloseTab => self.on_strip_event(hwnd, StripEvent::Close(index)),
            Command::CloseOthers => self.close_those(hwnd, |i| i != index, false),
            Command::CloseRight => self.close_those(hwnd, |i| i > index, false),
            Command::CloseAll => self.close_those(hwnd, |_| true, true),
            Command::PinTab => self.toggle_pin(hwnd, index),
            Command::MoveToWindow => self.move_to_window(hwnd, index),
            Command::ReopenTab => self.reopen_tab(hwnd),
            Command::Save => self.save_tab(hwnd, index),
            Command::SaveAs => self.save_as(hwnd, index),
            Command::Reload => self.read_again(hwnd, index, None),
            Command::CopyPath => self.copy_of_tab(hwnd, index, true),
            Command::CopyName => self.copy_of_tab(hwnd, index, false),
            Command::ShowInExplorer => {
                let document = self.documents.get(index);
                if let Some(path) = document.and_then(Document::file) {
                    y_core::shell::reveal(path);
                }
            }
            _ => return false,
        }
        true
    }

    /// Closes the unpinned tabs whose place `wanted` takes, from the left.
    fn close_those(&mut self, hwnd: HWND, wanted: impl Fn(usize) -> bool, keep_window: bool) {
        // One untouched "Untitled" is what closing all would leave.
        if keep_window && self.only_untouched() {
            return;
        }
        let ids = self
            .documents
            .iter()
            .enumerate()
            .filter(|&(i, d)| !d.pinned && wanted(i))
            .map(|(_, d)| d.id)
            .collect();
        self.leave_tab(hwnd);
        self.close_many(hwnd, ids, keep_window);
    }

    /// Pins tab `index`, or unpins it. The pinned tabs stay first.
    fn toggle_pin(&mut self, hwnd: HWND, index: usize) {
        if self.documents.get(index).is_none_or(|d| d.fixed) {
            return;
        }
        let active = self.documents[self.active].id;
        let mut document = self.documents.remove(index);
        document.pinned = !document.pinned;
        // After the pinned ones: the last of them, or the first of the rest.
        let at = self.documents.iter().take_while(|d| d.pinned).count();
        self.documents.insert(at, document);
        self.active = self.index_of(active).unwrap_or(at);
        self.after_tabs_changed(hwnd);
    }

    /// Opens the file closed last, among those no tab has now.
    fn reopen_tab(&mut self, hwnd: HWND) {
        while let Some(closed) = self.tabs.closed.last() {
            let path = closed.path.clone();
            if self.tab_of(&path).is_some() {
                self.tabs.closed.pop();
                continue;
            }
            self.open_closed(hwnd, &path);
            return;
        }
    }

    /// Opens a file that was closed, the caret where it was.
    fn open_closed(&mut self, hwnd: HWND, path: &Path) {
        let Some(at) = self
            .tabs
            .closed
            .iter()
            .position(|c| same_file(&c.path, path))
        else {
            return;
        };
        let closed = self.tabs.closed.remove(at);
        self.show_file(hwnd, &closed.path);
        if self.tab_of(&closed.path) == Some(self.active)
            && let Some(editor) = self.editor()
        {
            editor.view_mut().show_match(closed.caret, closed.caret, 0);
            self.changed(hwnd);
        }
    }

    fn copy_of_tab(&mut self, hwnd: HWND, index: usize, whole: bool) {
        let Some(document) = self.documents.get(index) else {
            return;
        };
        let text = match document.file() {
            Some(path) if whole => path.display().to_string(),
            None if whole => return,
            _ => document.title.clone(),
        };
        self.notice = Some(if y_core::clipboard::set_text(hwnd, &text) {
            format!("Copied {text}")
        } else {
            "The clipboard is busy".to_string()
        });
    }
}
