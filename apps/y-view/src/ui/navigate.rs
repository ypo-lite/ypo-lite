//! Going from folder to folder: back, forward and up, what the grid lists,
//! and what activating one of its entries does.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use y_core::{shell, window};
use y_explorer::tab;
use y_view::folder::{Kind, Kinds, Show};

use super::window::App;

impl App {
    /// The folder shown, or the start page's location.
    pub(super) fn location(&self) -> String {
        let dir = self
            .walk
            .dir()
            .map(|dir| dir.to_string_lossy().into_owned());
        dir.unwrap_or_else(|| tab::START.to_string())
    }

    /// Notes where the tab is now, as a step if it has moved.
    pub(super) fn record(&mut self) {
        let here = self.location();
        if self.trail.go_to(&here) {
            self.gallery.rewind();
        }
    }

    /// Shows where the history has just stepped to; false if it cannot be.
    fn visit(&mut self, hwnd: HWND) -> bool {
        let to = self.trail.location().to_string();
        if tab::is_start(&to) {
            self.go_start(hwnd);
        } else if Path::new(&to).is_dir() {
            self.open(hwnd, Path::new(&to));
        } else {
            self.warnings.push(format!("Cannot browse {to}"));
            window::invalidate(hwnd, None);
            return false;
        }
        self.gallery.rewind();
        self.follow(hwnd);
        window::invalidate(hwnd, None);
        true
    }

    /// With one browser, a picture tab goes from folder to folder no more.
    fn stays(&self) -> bool {
        self.one_browser() && !self.on_browser()
    }

    pub(super) fn go_back(&mut self, hwnd: HWND) {
        if !self.stays() && self.trail.go_back() && !self.visit(hwnd) {
            self.trail.go_forward();
        }
    }

    pub(super) fn go_forward(&mut self, hwnd: HWND) {
        if !self.stays() && self.trail.go_forward() && !self.visit(hwnd) {
            self.trail.go_back();
        }
    }

    /// The folder above, the one left selected if folders are listed; above
    /// a drive is the start page.
    pub(super) fn go_up(&mut self, hwnd: HWND) {
        let Some(here) = self.walk.dir().filter(|_| !self.stays()) else {
            return;
        };
        let here = here.to_path_buf();
        let Some(above) = tab::parent(&here.to_string_lossy()) else {
            self.go_start(hwnd);
            return;
        };
        self.open(hwnd, Path::new(&above));
        if self.config.show.kinds != Kinds::Pictures {
            self.walk.open(here);
            self.arrive(hwnd);
        }
    }

    /// Lists the folder again as `show` says.
    pub(super) fn set_show(&mut self, hwnd: HWND, show: Show) {
        self.config.show = show;
        self.warnings.clear();
        self.save(hwnd, "folder", "show", show.kinds.name());
        let hidden = if show.hidden { "yes" } else { "no" };
        self.save(hwnd, "folder", "hidden", hidden);
        self.relist(hwnd);
    }

    /// The folder is read again: what is to be listed of it has changed.
    pub(super) fn relist(&mut self, hwnd: HWND) {
        // What is selected may not be listed any more.
        if self.walk.picture().is_none()
            && let Some(dir) = self.walk.dir().map(Path::to_path_buf)
        {
            self.walk.open_dir(dir);
        }
        self.reading.forget();
        self.list_folder(hwnd);
        self.arrive(hwnd);
        window::invalidate(hwnd, None);
    }

    /// Enter or a double-click on the grid: true if the entry selected is not
    /// a picture and has been opened.
    pub(super) fn open_entry(&mut self, hwnd: HWND) -> bool {
        let Some(path) = self.walk.current().map(PathBuf::from) else {
            return false;
        };
        match self.walk.kind() {
            Some(Kind::Folder) => self.open(hwnd, &path),
            Some(Kind::Other) => shell::open(&path),
            _ => return false,
        }
        true
    }
}
