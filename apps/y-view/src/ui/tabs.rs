//! The tabs of the window: showing one, adding, closing, ordering them, and
//! giving one to another window.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, WM_CLOSE};
use y_core::frame::{StripEvent, TabLabel, carry};
use y_core::popmenu::Item;
use y_core::window;
use y_view::pages::{Closing, Page, Place};
use y_view::pasted::Held;

use super::menu;
use super::messages::WM_TAB_CHOSEN;
use super::pasting::{Close, say_taken};
use super::probe::Then;
use super::window::App;

/// What a tab's menu does, in the low byte of `WM_TAB_CHOSEN`'s `wParam`;
/// the tab is above it.
const SHOW: usize = 1;
const CLOSE: usize = 2;
const CLOSE_OTHERS: usize = 3;
const DUPLICATE: usize = 4;
const MOVE_OUT: usize = 5;
const PIN: usize = 6;

impl App {
    /// Gives the list what the tab shown has become.
    pub(super) fn stash(&mut self) {
        self.pages.keep(&self.tab);
    }

    /// Puts the active tab in the window. Its folder is listed and its
    /// picture read again.
    pub(super) fn show_page(&mut self, hwnd: HWND) {
        self.tab.show(self.pages.current());
        self.browser.gallery.rewind();
        self.warnings.clear();
        // Not the picture of the tab left.
        self.shown.ahead.picture = None;
        // Its listing may be of the same folder: it has to come again.
        self.reading.forget();
        self.list_folder(hwnd);
        self.arrive(hwnd);
        window::invalidate(hwnd, None);
    }

    /// Tells the strip what the tabs are.
    pub(super) fn sync_tabs(&mut self, hwnd: HWND) {
        self.stash();
        self.drop_unused_files();
        let labels = (0..self.pages.count())
            .filter_map(|index| self.pages.get(index))
            .map(label)
            .collect();
        self.frame.set_tabs(hwnd, labels, self.pages.active());
        self.note_session(hwnd);
    }

    pub(super) fn switch_tab(&mut self, hwnd: HWND, index: usize) {
        if index == self.pages.active() || index >= self.pages.count() {
            return;
        }
        self.stash();
        self.pages.activate(index);
        self.show_page(hwnd);
    }

    /// The tab after, or before, round from one end to the other.
    pub(super) fn next_tab(&mut self, hwnd: HWND, by: i32) {
        let count = self.pages.count() as i32;
        let to = (self.pages.active() as i32 + by).rem_euclid(count);
        self.switch_tab(hwnd, to as usize);
    }

    /// A new last tab, shown or not.
    pub(super) fn add_tab(&mut self, hwnd: HWND, page: Page, show: bool) {
        self.stash();
        let last = self.pages.insert(self.pages.count(), page);
        if show {
            self.pages.activate(last);
            self.show_page(hwnd);
        } else {
            self.sync_tabs(hwnd);
        }
    }

    /// A file or folder asked for from outside: in the empty tab if the
    /// window has only that, else in a tab of its own. With one browser a
    /// folder goes to it.
    pub(super) fn open_in_tab(&mut self, hwnd: HWND, path: &Path, folder: bool) {
        let to_browser = self.one_browser() && folder;
        if !to_browser && (self.pages.count() > 1 || !self.tab.walk.is_blank()) {
            self.add_tab(hwnd, Page::default(), true);
        }
        if folder {
            self.open_dir(hwnd, path);
        } else {
            self.open_file(hwnd, path);
        }
    }

    /// `+` or Ctrl+T: an empty tab, or the one browser.
    pub(super) fn new_tab(&mut self, hwnd: HWND) {
        if self.one_browser() {
            self.show_browser(hwnd, None);
        } else {
            self.add_tab(hwnd, Page::default(), true);
        }
    }

    /// Closes a tab, unless it is pinned.
    pub(super) fn close_tab(&mut self, hwnd: HWND, index: usize) {
        let open = self.pages.get(index).filter(|page| !page.pinned);
        if let Some(id) = open.map(|page| page.id) {
            self.close_after_asking(hwnd, Close::of(Closing::Tab(id)));
        }
    }

    /// Takes a tab out of the window, which goes with the last one.
    pub(super) fn remove_tab(&mut self, hwnd: HWND, index: usize) {
        self.stash();
        let shown = index == self.pages.active();
        if !self.pages.close(index) {
            // The tab is closed all the same: the session does not have it.
            self.pages.put(Page::default());
            self.tab.clear();
            window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        } else if shown {
            self.show_page(hwnd);
        } else {
            self.sync_tabs(hwnd);
        }
    }

    /// Puts a copy of tab `index` at place `at`.
    fn duplicate(&mut self, hwnd: HWND, index: usize, at: usize) {
        self.stash();
        if let Some(page) = self.pages.get(index).cloned()
            // There is one browser only, and one tab to an unsaved picture.
            && !(self.one_browser() && page.is_browser())
            && page.unsaved().is_none()
        {
            let copy = Page {
                pinned: false,
                ..page
            };
            self.pages.insert(at, copy);
        }
        self.sync_tabs(hwnd);
    }

    pub(super) fn take_strip_event(&mut self, hwnd: HWND) {
        let Some(event) = self.frame.take_event() else {
            return;
        };
        match event {
            StripEvent::Activate(index) => self.switch_tab(hwnd, index),
            StripEvent::Close(index) => self.close_tab(hwnd, index),
            StripEvent::NewTab => self.new_tab(hwnd),
            StripEvent::Menu(x, y) => {
                let at = window::to_screen(hwnd, POINT { x, y });
                self.menu_at(hwnd, at);
            }
            StripEvent::ListTabs(x, y) => self.tab_list(hwnd, POINT { x, y }),
            StripEvent::TabMenu(index, x, y) => self.tab_menu(hwnd, index, POINT { x, y }),
            // The strip has moved it already: the list follows.
            StripEvent::Moved(from, to) => {
                self.stash();
                self.pages.moved(from, to);
                self.sync_tabs(hwnd);
            }
            StripEvent::CopyLeft(index, origin) => self.duplicate(hwnd, index, origin),
            StripEvent::DropOut {
                index,
                target,
                at,
                grab_dx,
                copy,
            } => self.drop_out(hwnd, index, target, at, (grab_dx, copy)),
            // There is no quick jump.
            StripEvent::QuickJump => {}
        }
    }

    fn tab_list(&self, hwnd: HWND, at: POINT) {
        let items: Vec<Item> = (0..self.pages.count())
            .filter_map(|index| {
                let title = self.pages.get(index)?.title();
                let shown = index == self.pages.active();
                Some(menu::item(index as u32 + 1, &title, String::new(), shown))
            })
            .collect();
        let at = window::to_screen(hwnd, at);
        let dark = self.dark;
        window::defer(move || {
            if let Some(id) = menu::choose_from(hwnd, &items, at, dark) {
                choose(hwnd, id as usize - 1, SHOW);
            }
        });
    }

    fn tab_menu(&self, hwnd: HWND, index: usize, at: POINT) {
        let at = window::to_screen(hwnd, at);
        let item = |id: usize, text| menu::item(id as u32, text, String::new(), false);
        let Some(page) = self.pages.get(index) else {
            return;
        };
        let mut items = Vec::new();
        if !(self.one_browser() && page.is_browser()) && page.unsaved().is_none() {
            items.push(item(DUPLICATE, "Duplicate"));
        }
        let pin = if page.pinned { "Unpin tab" } else { "Pin tab" };
        items.push(item(PIN, pin));
        if self.pages.count() > 1 {
            items.extend([
                item(MOVE_OUT, "Move to a new window"),
                Item::Separator,
                item(CLOSE_OTHERS, "Close the others"),
            ]);
        }
        if !page.pinned {
            items.push(menu::item(
                CLOSE as u32,
                "Close",
                "Ctrl+W".to_string(),
                false,
            ));
        }
        let dark = self.dark;
        window::defer(move || {
            if let Some(action) = menu::choose_from(hwnd, &items, at, dark) {
                choose(hwnd, index, action as usize);
            }
        });
    }

    /// What was chosen in a tab's menu or in the list of tabs.
    pub(super) fn tab_chosen(&mut self, hwnd: HWND, chosen: usize) {
        let (index, action) = (chosen >> 8, chosen & 0xFF);
        if index >= self.pages.count() {
            return;
        }
        match action {
            SHOW => self.switch_tab(hwnd, index),
            CLOSE => self.close_tab(hwnd, index),
            CLOSE_OTHERS => {
                if let Some(id) = self.pages.get(index).map(|page| page.id) {
                    self.close_after_asking(hwnd, Close::of(Closing::Others(id)));
                }
            }
            DUPLICATE => self.duplicate(hwnd, index, index + 1),
            PIN => self.toggle_pin(hwnd, index),
            MOVE_OUT => {
                let area = window_area(hwnd);
                let step = self.frame.strip_height();
                let place = (area.left + step, area.top + step);
                self.start_window(hwnd, index, place, false);
            }
            _ => {}
        }
    }

    /// Takes out the tabs that are not pinned, but `kept`, without asking.
    pub(super) fn remove_others(&mut self, hwnd: HWND, kept: usize) {
        self.stash();
        let shown = self.pages.current();
        self.pages.close_others(kept);
        if self.pages.current() == shown {
            self.sync_tabs(hwnd);
        } else {
            self.show_page(hwnd);
        }
    }

    pub(super) fn toggle_pin(&mut self, hwnd: HWND, index: usize) {
        self.stash();
        self.pages.toggle_pin(index);
        self.sync_tabs(hwnd);
    }

    /// A tab dragged out of the strip was dropped at screen `at`: on the
    /// strip of `target`, or elsewhere, where it gets a window (this one
    /// moves there if it is its only tab).
    fn drop_out(
        &mut self,
        hwnd: HWND,
        index: usize,
        target: Option<HWND>,
        at: (i32, i32),
        (grab_dx, copy): (i32, bool),
    ) {
        self.stash();
        let unsaved = self.pages.get(index).and_then(Page::unsaved).is_some();
        // It is moved, never copied, and not while it is written.
        if unsaved && (copy || self.pasting.busy.is_some()) {
            return;
        }
        if let Some(target) = target {
            let Some(page) = self.pages.get(index) else {
                return;
            };
            let text = format!("{}\t{}", at.0, page.encode());
            if carry::send(hwnd, target, &text) {
                window::set_foreground(target);
                if unsaved {
                    self.give_away(hwnd, index);
                } else if !copy {
                    self.remove_tab(hwnd, index);
                }
            } else {
                self.warn(hwnd, "The other window did not take the tab".to_string());
            }
            return;
        }
        let (x, y) = carry::dropped_at(at, grab_dx, self.frame.scale());
        if self.pages.count() < 2 && !copy {
            carry::move_window(hwnd, (x, y));
            return;
        }
        self.start_window(hwnd, index, (x, y), copy);
    }

    /// Another window of the application for tab `index`, at `(x, y)`.
    fn start_window(&mut self, hwnd: HWND, index: usize, (x, y): (i32, i32), copy: bool) {
        self.stash();
        let Some(page) = self.pages.get(index) else {
            return;
        };
        let unsaved = page.unsaved().map(Path::to_path_buf);
        if unsaved.is_some() && self.pasting.busy.is_some() {
            return;
        }
        let area = window_area(hwnd);
        let place = [x, y, area.right - area.left, area.bottom - area.top];
        let started = std::env::current_exe().and_then(|exe| {
            let mut command = std::process::Command::new(exe);
            command
                .arg("--tab")
                .arg(page.encode())
                .args(place.map(|n| n.to_string()));
            // It says when the unsaved picture is its own: ours must stay
            // until then.
            if unsaved.is_some() {
                command.stdout(Stdio::piped());
            }
            command.spawn()
        });
        match started {
            Ok(mut child) if unsaved.is_some() => {
                if let (Some(file), Some(said)) = (unsaved, child.stdout.take()) {
                    self.await_move(hwnd, file, said);
                }
            }
            Ok(_) if !copy => self.remove_tab(hwnd, index),
            Ok(_) => {}
            Err(error) => self.warn(hwnd, format!("No window could be started: {error}")),
        }
    }

    /// A tab sent by another window, as `x` and the tab: whether it was
    /// taken.
    pub(super) fn receive_tab(&mut self, hwnd: HWND, sent: &str) -> bool {
        self.frame.set_incoming(hwnd, 0, 0);
        let Some((x, text)) = sent.split_once('\t') else {
            return false;
        };
        let Some(mut page) = Page::decode(text) else {
            return false;
        };
        if !self.copy_in(&mut page) {
            return false;
        }
        let at = self
            .frame
            .drop_index(hwnd, x.parse().unwrap_or(0), page.pinned);
        self.stash();
        self.pages.keep_name_free(&mut page);
        // The empty tab of a window with nothing open gives way.
        let empty = self.pages.count() == 1 && self.tab.walk.is_blank();
        let at = self.pages.insert(at, page);
        self.pages.activate(at);
        if empty {
            let other = 1 - self.pages.active();
            self.pages.close(other);
        }
        self.show_page(hwnd);
        true
    }

    /// The window starts with a tab another one gave.
    pub(super) fn take_page(&mut self, hwnd: HWND, page: Page, held: Option<Held>) {
        if let Some(held) = held {
            self.keep_file(held);
            say_taken();
        }
        self.pages.put(page);
        self.show_page(hwnd);
    }

    /// Files dropped on the window: the first is shown, the others get a tab
    /// each.
    pub(super) fn open_files(&mut self, hwnd: HWND, files: &[PathBuf]) {
        let Some((first, others)) = files.split_first() else {
            return;
        };
        // The first is shown once the disk has said what it is: an unsaved
        // picture's tab makes way now, so that it stays before the others.
        if !others.is_empty() && self.tab.walk.unsaved().is_some() && !self.one_browser() {
            self.add_tab(hwnd, Page::default(), true);
        }
        self.ask_disk(hwnd, first.clone(), Then::Open);
        for file in others {
            self.add_tab(hwnd, Page::of(file.clone()), false);
        }
    }

    pub(super) fn warn(&mut self, hwnd: HWND, what: String) {
        self.warnings.push(what);
        window::invalidate(hwnd, None);
    }
}

fn label(page: &Page) -> TabLabel {
    // The path is also the tooltip's text: an unsaved picture's file says
    // nothing to the reader.
    let path = match &page.place {
        Place::Unsaved { name, .. } => Some(name.clone()),
        _ => page.path().map(|p| p.to_string_lossy().into_owned()),
    };
    TabLabel {
        title: page.title(),
        path: path.unwrap_or_default(),
        pinned: page.pinned,
        full: false,
        modified: page.unsaved().is_some(),
        // The icon says whether it is the folder that is shown.
        icon_key: u64::from(page.browsing),
        second: None,
        second_front: false,
        paired: false,
    }
}

fn choose(hwnd: HWND, index: usize, action: usize) {
    let chosen = WPARAM(index << 8 | action);
    window::post(hwnd, WM_TAB_CHOSEN, chosen, LPARAM(0));
}

fn window_area(hwnd: HWND) -> RECT {
    let mut area = RECT::default();
    // A failure leaves an empty one: the new window takes its default place.
    // SAFETY: our own window.
    let _ = unsafe { GetWindowRect(hwnd, &mut area) };
    area
}
