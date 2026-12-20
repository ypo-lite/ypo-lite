//! Where pictures open from the grid, and the one browser tab when the
//! settings ask for one: the grid has a tab to itself, and the other tabs each
//! show a picture.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use y_core::{shell, window};
use y_view::config::{StripSide, TabMode};
use y_view::formats;
use y_view::pages::{Page, Place};
use y_view::view::View;

use super::window::App;

impl App {
    pub(super) fn one_browser(&self) -> bool {
        self.config.tabs == TabMode::OneBrowser
    }

    /// The tab shown is a browser: on the grid, or on no folder.
    pub(super) fn on_browser(&self) -> bool {
        self.gallery.browsing || self.walk.dir().is_none()
    }

    /// Shows the browser tab, made first of the unpinned ones if there is
    /// none. `select` is chosen on it, if the browser is on its folder.
    pub(super) fn show_browser(&mut self, hwnd: HWND, select: Option<PathBuf>) {
        if self.on_browser() {
            return;
        }
        self.stash();
        let at = match self.pages.browser() {
            Some(at) => {
                if let Some(file) = select
                    && let Some(page) = self.pages.get_mut(at)
                    && page.path().is_some_and(|path| {
                        // A folder with nothing chosen, or one of its files.
                        Some(path) == file.parent() || path.parent() == file.parent()
                    })
                {
                    page.place = Place::File(file);
                }
                at
            }
            None => {
                let page = select.map_or_else(Page::default, |file| Page {
                    browsing: true,
                    ..Page::of(file)
                });
                self.pages.insert(self.pages.pinned_count(), page)
            }
        };
        self.pages.activate(at);
        self.show_page(hwnd);
    }

    /// The picture of `file` in the picture tab shown last, or in one made
    /// for it.
    pub(super) fn show_picture(&mut self, hwnd: HWND, file: PathBuf) {
        self.stash();
        let Some(at) = self.pages.last_picture() else {
            self.add_tab(hwnd, Page::of(file), true);
            return;
        };
        let keep = self.config.keep_zoom;
        if let Some(page) = self.pages.get_mut(at) {
            page.view = if keep {
                View::with(page.view.mode)
            } else {
                View::default()
            };
            page.turn = Default::default();
            page.place = Place::File(file);
        }
        // Not `switch_tab`: that tab may be the one shown.
        self.pages.activate(at);
        self.show_page(hwnd);
    }

    /// Goes to the picture tab shown last; false if there is none.
    pub(super) fn back_to_picture(&mut self, hwnd: HWND) -> bool {
        let Some(at) = self.pages.last_picture() else {
            return false;
        };
        self.switch_tab(hwnd, at);
        true
    }

    /// Between the browser and the pictures, with one browser.
    pub(super) fn swap_browser(&mut self, hwnd: HWND) {
        if !self.on_browser() {
            let file = self.walk.picture().map(PathBuf::from);
            self.show_browser(hwnd, file);
        } else if !self.back_to_picture(hwnd) {
            self.open_selected(hwnd, false);
        }
    }

    /// What is selected on the grid is opened.
    pub(super) fn open_selected(&mut self, hwnd: HWND, new_tab: bool) {
        if !self.gallery.browsing {
            return;
        }
        if let Some(path) = self.walk.current().map(PathBuf::from) {
            self.open_path(hwnd, path, new_tab);
        }
    }

    /// An entry of the grid: a folder is browsed, a picture shown, another
    /// file left to Windows.
    pub(super) fn open_path(&mut self, hwnd: HWND, path: PathBuf, new_tab: bool) {
        if path.is_dir() {
            if new_tab && !self.one_browser() {
                self.open_folder_tab(hwnd, path.to_string_lossy().into_owned());
            } else {
                self.open(hwnd, &path);
            }
        } else if !formats::is_picture(path.as_os_str()) {
            shell::open(&path);
        } else if new_tab {
            self.add_tab(hwnd, Page::of(path), false);
        } else if self.one_browser() {
            self.show_picture(hwnd, path);
        } else {
            self.walk.open(path);
            self.gallery.browsing = false;
            self.look_afresh();
            self.follow(hwnd);
            self.request(hwnd);
        }
    }

    pub(super) fn set_strip_side(&mut self, hwnd: HWND, side: StripSide) {
        self.config.strip_side = side;
        self.remember(hwnd, "window", "strip-side", side.name());
        self.follow(hwnd);
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
    }
}
