//! The tabs of the window: showing one, adding, closing, ordering them, and
//! giving one to another window.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsZoomed, SW_RESTORE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_CLOSE,
};
use y_core::frame::{StripEvent, TabLabel, carry};
use y_core::popmenu::Item;
use y_core::window;
use y_explorer::tab::{Tab, same_folder};
use y_view::pages::{Page, Place};
use y_view::walk::Walk;

use super::menu;
use super::messages::WM_TAB_CHOSEN;
use super::window::App;

/// What a tab's menu does, in the low byte of `WM_TAB_CHOSEN`'s `wParam`;
/// the tab is above it.
const SHOW: usize = 1;
const CLOSE: usize = 2;
const CLOSE_OTHERS: usize = 3;
const DUPLICATE: usize = 4;
const MOVE_OUT: usize = 5;
const PIN: usize = 6;

/// How far a window made from a dragged tab starts above and left of the
/// drop, at 96 DPI.
const GRAB: (f32, f32) = (44.0, 20.0);

impl App {
    /// The tab shown, as the window has it.
    fn page_now(&self) -> Page {
        let place = match (self.walk.picture(), self.walk.dir()) {
            (Some(file), _) => Place::File(file.to_path_buf()),
            (None, Some(dir)) => Place::Folder(dir.to_path_buf()),
            (None, None) => Place::Nowhere,
        };
        Page {
            place,
            view: self.view,
            turn: self.turn,
            browsing: self.gallery.browsing,
            // The list of tabs keeps these two.
            pinned: false,
            seen: 0,
            trail: self.trail.clone(),
        }
    }

    pub(super) fn stash(&mut self) {
        let page = self.page_now();
        self.pages.put(page);
    }

    /// Puts the active tab in the window. Its folder is listed and its
    /// picture read again.
    pub(super) fn show_page(&mut self, hwnd: HWND) {
        let page = self.pages.current();
        self.walk = Walk::new(self.walk.sort());
        match page.place {
            Place::File(file) => {
                self.walk.open(file);
            }
            Place::Folder(dir) => self.walk.open_dir(dir),
            Place::Nowhere => {}
        }
        self.trail = page.trail;
        // A tab made elsewhere has no history of its folder yet.
        if !same_folder(self.trail.location(), &self.location()) {
            self.trail = Tab::new(&self.location());
        }
        self.gallery.rewind();
        self.gallery.browsing = page.browsing && self.walk.dir().is_some();
        self.view = page.view;
        self.turn = page.turn;
        self.part = None;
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
        let labels = (0..self.pages.count())
            .filter_map(|index| self.pages.get(index))
            .map(label)
            .collect();
        self.frame.set_tabs(hwnd, labels, self.pages.active());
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
    pub(super) fn open_in_tab(&mut self, hwnd: HWND, path: &Path) {
        if self.one_browser() && path.is_dir() {
            self.open(hwnd, path);
            return;
        }
        if self.pages.count() > 1 || self.walk.dir().is_some() {
            self.add_tab(hwnd, Page::default(), true);
        }
        self.open(hwnd, path);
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
        if !self.pages.get(index).is_some_and(|page| page.pinned) {
            self.remove_tab(hwnd, index);
        }
    }

    /// Takes a tab out of the window, which goes with the last one.
    fn remove_tab(&mut self, hwnd: HWND, index: usize) {
        self.stash();
        let shown = index == self.pages.active();
        if !self.pages.close(index) {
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
            // There is one browser only.
            && !(self.one_browser() && page.is_browser())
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
        if !(self.one_browser() && page.is_browser()) {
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
                self.stash();
                let shown = self.pages.current();
                self.pages.close_others(index);
                if self.pages.current() == shown {
                    self.sync_tabs(hwnd);
                } else {
                    self.show_page(hwnd);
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
        if let Some(target) = target {
            let Some(page) = self.pages.get(index) else {
                return;
            };
            let text = format!("{}\t{}", at.0, page.encode());
            if carry::send(hwnd, target, &text) {
                window::set_foreground(target);
                if !copy {
                    self.remove_tab(hwnd, index);
                }
            } else {
                self.warn(hwnd, "The other window did not take the tab".to_string());
            }
            return;
        }
        let scale = self.frame.scale();
        let grab = grab_dx.min((36.0 * scale) as i32);
        let x = at.0 - grab - ((GRAB.0 - 36.0) * scale) as i32;
        let y = at.1 - (GRAB.1 * scale) as i32;
        if self.pages.count() < 2 && !copy {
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
        self.start_window(hwnd, index, (x, y), copy);
    }

    /// Another window of the application for tab `index`, at `(x, y)`.
    fn start_window(&mut self, hwnd: HWND, index: usize, (x, y): (i32, i32), copy: bool) {
        self.stash();
        let Some(page) = self.pages.get(index) else {
            return;
        };
        let area = window_area(hwnd);
        let place = [x, y, area.right - area.left, area.bottom - area.top];
        let started = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--tab")
                .arg(page.encode())
                .args(place.map(|n| n.to_string()))
                .spawn()
        });
        match started {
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
        let Some(page) = Page::decode(text) else {
            return false;
        };
        let at = self
            .frame
            .drop_index(hwnd, x.parse().unwrap_or(0), page.pinned);
        self.stash();
        // The empty tab of a window with nothing open gives way.
        let empty = self.pages.count() == 1 && self.walk.dir().is_none();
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
    pub(super) fn take_page(&mut self, hwnd: HWND, page: Page) {
        // A new window has no grid of its own yet to keep.
        self.gallery.browsing = page.browsing;
        self.pages.put(page);
        self.show_page(hwnd);
    }

    /// Files dropped on the window: the first is shown, the others get a tab
    /// each.
    pub(super) fn open_files(&mut self, hwnd: HWND, files: &[PathBuf]) {
        let Some((first, others)) = files.split_first() else {
            return;
        };
        self.open(hwnd, first);
        for file in others {
            self.add_tab(hwnd, Page::of(file.clone()), false);
        }
    }

    fn warn(&mut self, hwnd: HWND, what: String) {
        self.warnings.push(what);
        window::invalidate(hwnd, None);
    }
}

fn label(page: &Page) -> TabLabel {
    let path = page.path().map(|p| p.to_string_lossy().into_owned());
    TabLabel {
        title: page.title(),
        path: path.unwrap_or_default(),
        pinned: page.pinned,
        full: false,
        modified: false,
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
