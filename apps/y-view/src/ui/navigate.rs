//! Going from folder to folder: back, forward and up, what the grid lists,
//! and what activating one of its entries does.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use y_core::window;
use y_explorer::tab;
use y_view::folder::{Kind, Kinds, Show};

use super::probe::Then;
use super::window::App;

impl App {
    /// Notes where the tab is now, as a step if it has moved.
    pub(super) fn record(&mut self) {
        if self.tab.record() {
            self.browser.gallery.rewind();
        }
    }

    /// One step of the history, back or forward. A folder is first asked of
    /// the disk: the history moves only once it is known to be there.
    fn step_history(&mut self, hwnd: HWND, back: bool) {
        if self.stays() || !self.move_trail(back) {
            return;
        }
        let to = self.tab.trail.location().to_string();
        if tab::is_start(&to) {
            self.go_start(hwnd);
            self.show_step(hwnd);
        } else {
            self.move_trail(!back);
            self.ask_disk(hwnd, to.into(), Then::Step { back });
        }
    }

    fn move_trail(&mut self, back: bool) -> bool {
        if back {
            self.tab.trail.go_back()
        } else {
            self.tab.trail.go_forward()
        }
    }

    /// The folder a step of the history leads to is there.
    pub(super) fn step_to(&mut self, hwnd: HWND, folder: &Path, back: bool) {
        if self.move_trail(back) {
            self.open_dir(hwnd, folder);
            self.show_step(hwnd);
        }
    }

    fn show_step(&mut self, hwnd: HWND) {
        self.browser.gallery.rewind();
        self.follow(hwnd);
        window::invalidate(hwnd, None);
    }

    /// With one browser, a picture tab goes from folder to folder no more.
    fn stays(&self) -> bool {
        self.one_browser() && !self.tab.on_browser()
    }

    pub(super) fn go_back(&mut self, hwnd: HWND) {
        self.step_history(hwnd, true);
    }

    pub(super) fn go_forward(&mut self, hwnd: HWND) {
        self.step_history(hwnd, false);
    }

    /// The folder above, the one left selected if folders are listed; above
    /// a drive is the start page.
    pub(super) fn go_up(&mut self, hwnd: HWND) {
        let Some(here) = self.tab.walk.dir().filter(|_| !self.stays()) else {
            return;
        };
        let here = here.to_path_buf();
        let Some(above) = tab::parent(&here.to_string_lossy()) else {
            self.go_start(hwnd);
            return;
        };
        self.open_dir(hwnd, Path::new(&above));
        if self.config.show.kinds != Kinds::Pictures {
            self.tab.walk.open(here);
            self.arrive(hwnd);
        }
    }

    /// Lists the folder again as `show` says.
    pub(super) fn set_show(&mut self, hwnd: HWND, show: Show) {
        self.warnings.clear();
        self.keep(hwnd, |config| config.show = show);
        self.relist(hwnd);
    }

    /// The folder is read again: what is to be listed of it has changed.
    pub(super) fn relist(&mut self, hwnd: HWND) {
        // What is selected may not be listed any more.
        if self.tab.walk.picture().is_none()
            && let Some(dir) = self.tab.walk.dir().map(Path::to_path_buf)
        {
            self.tab.walk.open_dir(dir);
        }
        self.reading.forget();
        self.list_folder(hwnd);
        self.arrive(hwnd);
        window::invalidate(hwnd, None);
    }

    /// A file of the grid that is no picture is not opened: the viewer runs
    /// nothing.
    pub(super) fn not_a_picture(&mut self, hwnd: HWND, path: &Path) {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let why = format!("{} is not a picture", name.to_string_lossy());
        // The status bar shows the first warning only.
        self.warnings.clear();
        self.warn(hwnd, why);
    }

    /// Enter or a double-click on the grid: true if the entry selected is not
    /// a picture and has been dealt with.
    pub(super) fn open_entry(&mut self, hwnd: HWND) -> bool {
        let Some(path) = self.tab.walk.current().map(PathBuf::from) else {
            return false;
        };
        match self.tab.walk.kind() {
            Some(Kind::Folder) => self.open_dir(hwnd, &path),
            Some(Kind::Other) => self.not_a_picture(hwnd, &path),
            _ => return false,
        }
        true
    }
}
