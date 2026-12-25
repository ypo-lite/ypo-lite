//! Reading the folder shown and following its changes, on y-explorer's reader
//! and watcher, so that the window never waits for the disk.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use y_core::window;
use y_explorer::list::read::Listing;
use y_explorer::list::read::lister::{Lister, Update, take};
use y_explorer::list::watch::Watcher;
use y_view::folder;

use super::messages::{WM_FOLDER_CHANGED, WM_LISTED};
use super::window::App;

/// Changes that follow one another are read once.
pub(super) const FOLDER_TIMER: usize = 2;
const PAUSE_MS: u32 = 300;

/// One reader and one watcher for the window's life: the reader tells its
/// answers apart by a number it counts itself.
#[derive(Default)]
pub(super) struct Reading {
    lister: Option<Lister>,
    watcher: Option<Watcher>,
    /// The folder followed.
    dir: Option<PathBuf>,
    /// Of the read whose answers are wanted.
    generation: u64,
    /// What has come of it.
    read: Listing,
    running: bool,
}

impl Reading {
    /// Follows nothing: the next folder asked for is read, even the same one.
    pub fn forget(&mut self) {
        if let Some(watcher) = &mut self.watcher {
            watcher.stop();
        }
        self.dir = None;
        self.read = Listing::default();
        self.running = false;
    }
}

impl App {
    /// Follows the folder of the current file, unless it is followed already.
    pub(super) fn list_folder(&mut self, hwnd: HWND) {
        let Some(dir) = self.tab.walk.dir().map(Path::to_path_buf) else {
            self.reading.forget();
            return;
        };
        if self.reading.dir.as_deref() == Some(&dir) {
            return;
        }
        // Watched before it is read, so that no change falls between.
        self.reading
            .watcher
            .get_or_insert_with(|| Watcher::new(hwnd, WM_FOLDER_CHANGED))
            .watch(&dir.to_string_lossy());
        self.reading.dir = Some(dir);
        self.read_folder(hwnd);
    }

    fn read_folder(&mut self, hwnd: HWND) {
        let Some(dir) = &self.reading.dir else {
            return;
        };
        let wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
        let lister = self
            .reading
            .lister
            .get_or_insert_with(|| Lister::without_icons(hwnd, WM_LISTED));
        self.reading.generation = lister.list(&wide);
        self.reading.read = Listing::default();
        self.reading.running = true;
    }

    /// A part of what the reader found, or its end.
    pub(super) fn listed(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: posted by the lister, taken once.
        let update = unsafe { take(lparam) };
        // Of a folder that has been left meanwhile.
        if wparam.0 as u64 != self.reading.generation
            || self.reading.dir.as_deref() != self.tab.walk.dir()
        {
            return;
        }
        let error = match *update {
            Update::Batch(batch) => {
                self.reading.read.append(batch);
                return;
            }
            Update::Done { error, .. } => error,
        };
        self.reading.running = false;
        let read = std::mem::take(&mut self.reading.read);
        if let Some(error) = &error {
            self.warnings
                .push(format!("Cannot read the folder: {error}"));
            window::invalidate(hwnd, None);
        }
        let entries = folder::entries(&read, self.config.show);
        let before = self.tab.walk.current().map(Path::to_path_buf);
        let name = self.tab.walk.current().and_then(Path::file_name);
        let mut asked = name.and_then(|name| folder::named(&read, name));
        // A folder that will not be listed may still let its file be read: on
        // the first read, what was asked for stays.
        if error.is_some() && self.tab.walk.index().is_none() {
            asked = asked.or_else(|| name.map(folder::unlisted));
        }
        for file in self.tab.walk.list(entries, asked) {
            self.shown.ahead.forget(&file);
            self.forget_thumb(&file);
        }
        if self.tab.walk.current() != before.as_deref() {
            self.look_afresh();
        }
        self.arrive(hwnd);
    }

    pub(super) fn folder_changed(&self, hwnd: HWND) {
        window::set_timer(hwnd, FOLDER_TIMER, PAUSE_MS);
    }

    /// The pause after a change is over.
    pub(super) fn reread(&mut self, hwnd: HWND) {
        // A read under way is let finish: a folder written all the time would
        // never be shown.
        if self.reading.running {
            return;
        }
        window::kill_timer(hwnd, FOLDER_TIMER);
        let Some(watcher) = &mut self.reading.watcher else {
            return;
        };
        // A write to a file that is not listed changes nothing shown.
        if watcher.take().matter(|name| self.tab.walk.lists(name)) {
            self.read_folder(hwnd);
        }
    }
}
