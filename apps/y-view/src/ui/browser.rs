//! Where pictures open from the grid, and the one browser tab when the
//! settings ask for one: the grid has a tab to itself, and the other tabs each
//! show a picture. [`Browser`] is what the window keeps for the grid.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use y_core::window;
use y_explorer::list::control::Typed;
use y_explorer::sidebar::Sidebar;
use y_view::config::{StripSide, TabMode};
use y_view::folder::Kind;
use y_view::formats;
use y_view::pages::{Page, Place};

use super::gallery::Gallery;
use super::start::Start;
use super::viewing::ViewButton;
use super::window::App;

/// The grid, what stands beside it or in its place, and what is used on it.
#[derive(Default)]
pub(super) struct Browser {
    /// The thumbnails, of the grid and of the strip.
    pub(super) gallery: Gallery,
    /// Beside the grid, from the first time it shows one.
    pub(super) side: Option<Sidebar>,
    /// The page of places of a tab on no folder.
    pub(super) start: Start,
    /// The letters typed to jump to a name of the grid.
    pub(super) typed: Typed,
    /// In the status bar, while browsing.
    pub(super) view_button: ViewButton,
}

impl Browser {
    /// `waiting` as [`Start::waiting`] takes it.
    pub(super) fn waiting(waiting: bool) -> Browser {
        Browser {
            start: Start::waiting(waiting),
            ..Browser::default()
        }
    }

    /// Whether the sidebar has the keys.
    pub(super) fn side_has_keys(&self) -> bool {
        self.side.as_ref().is_some_and(Sidebar::is_active)
    }
}

impl App {
    pub(super) fn one_browser(&self) -> bool {
        self.config.tabs == TabMode::OneBrowser
    }

    /// Shows the browser tab, made first of the unpinned ones if there is
    /// none. `select` is chosen on it, if the browser is on its folder.
    pub(super) fn show_browser(&mut self, hwnd: HWND, select: Option<PathBuf>) {
        if self.tab.on_browser() {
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
            page.show_file(file, keep);
        }
        // Not `switch_tab`: that tab may be the one shown.
        self.pages.activate(at);
        self.show_page(hwnd);
    }

    /// Goes to the picture tab shown last; false if there is none.
    pub(super) fn back_to_picture(&mut self, hwnd: HWND) -> bool {
        let Some(at) = self.pages.last_shown() else {
            return false;
        };
        self.switch_tab(hwnd, at);
        true
    }

    /// Between the browser and the pictures, with one browser.
    pub(super) fn swap_browser(&mut self, hwnd: HWND) {
        if !self.tab.on_browser() {
            let file = self.tab.walk.picture().map(PathBuf::from);
            self.show_browser(hwnd, file);
        } else if !self.back_to_picture(hwnd) {
            self.open_selected(hwnd, false);
        }
    }

    /// What is selected on the grid is opened.
    pub(super) fn open_selected(&mut self, hwnd: HWND, new_tab: bool) {
        if !self.tab.browsing {
            return;
        }
        if let Some(path) = self.tab.walk.current().map(PathBuf::from) {
            self.open_path(hwnd, path, new_tab);
        }
    }

    /// An entry of the grid: a folder is browsed, a picture shown, another
    /// file only named as no picture.
    pub(super) fn open_path(&mut self, hwnd: HWND, path: PathBuf, new_tab: bool) {
        // An entry of the grid: the listing says what it is.
        if self.tab.walk.kind_of(&path) == Some(Kind::Folder) {
            if new_tab && !self.one_browser() {
                self.open_folder_tab(hwnd, path.to_string_lossy().into_owned());
            } else {
                self.open_dir(hwnd, &path);
            }
        } else if !formats::is_picture(path.as_os_str()) {
            self.not_a_picture(hwnd, &path);
        } else if new_tab {
            self.add_tab(hwnd, Page::of(path), false);
        } else if self.one_browser() {
            self.show_picture(hwnd, path);
        } else {
            self.tab.walk.open(path);
            self.tab.browsing = false;
            self.look_afresh();
            self.arrive(hwnd);
        }
    }

    pub(super) fn set_strip_side(&mut self, hwnd: HWND, side: StripSide) {
        self.remember(hwnd, |config| config.strip_side = side);
        self.follow(hwnd);
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
    }
}
