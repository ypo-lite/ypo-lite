//! What is done to the current file or folder: deleting, renaming, copying.
//! The shell does the work of the first two on a thread of its own
//! (y-explorer's, as in y-plore), so the window never waits.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use y_core::{clipboard, shell, window};
use y_explorer::list::clipfiles;
use y_explorer::list::fileops::{self, FileOps, Job};
use y_view::decode::{self, Depth};
use y_view::folder::Kind;

use super::messages::{WM_FILE_DONE, WM_WHOLE};
use super::window::App;

/// A picture at its full size, or why it cannot be had.
type Whole = Result<decode::Whole, String>;

/// Where Y-Plore is: beside us, or on the `PATH`.
pub(super) fn plore() -> Option<String> {
    let found = shell::find_program("y-plore.exe")?;
    Some(found.to_string_lossy().into_owned())
}

#[derive(Default)]
pub(super) struct Files {
    /// Started by the first operation.
    ops: Option<FileOps>,
    /// The paths of a rename under way: the old and the new.
    renamed: Option<(PathBuf, PathBuf)>,
}

impl Files {
    /// An operation is running: the window must stay.
    fn busy(&self) -> bool {
        self.ops.as_ref().is_some_and(FileOps::busy)
    }
}

impl App {
    /// The file or folder the grid or the picture is on.
    pub(super) fn target(&self) -> Option<PathBuf> {
        if self.start_wanted() {
            return None;
        }
        self.tab.walk.file(self.tab.walk.index()?)
    }

    fn submit(&mut self, hwnd: HWND, job: Job) {
        self.warnings.clear();
        self.files
            .ops
            .get_or_insert_with(|| FileOps::new(hwnd, WM_FILE_DONE))
            .submit(job);
    }

    /// To the recycle bin, or for good.
    pub(super) fn delete(&mut self, hwnd: HWND, permanently: bool) {
        let Some(path) = self.target() else {
            return;
        };
        let items = vec![path.to_string_lossy().into_owned()];
        // A loss that cannot be undone is always asked about.
        let ask = permanently || self.config.confirm_delete;
        let job = if permanently {
            Job::Delete(items)
        } else {
            Job::Recycle(items)
        };
        let job = Box::new(job);
        self.submit(hwnd, Job::Prompt { job, ask });
    }

    pub(super) fn rename(&mut self, hwnd: HWND, from: &Path, name: String) {
        let to = from.with_file_name(&name);
        self.files.renamed = Some((from.to_path_buf(), to));
        let item = from.to_string_lossy().into_owned();
        self.submit(hwnd, Job::Rename { item, name });
    }

    fn file_done(&mut self, hwnd: HWND, outcome: &fileops::Outcome) {
        if let Some(ops) = &mut self.files.ops {
            ops.finished();
        }
        let renamed = self.files.renamed.take();
        match &outcome.result {
            Err(error) => {
                let label = outcome.label;
                self.warnings.push(format!("Cannot {label}: {error}"));
            }
            // The folder's watcher tells of the rest; a new name is followed.
            Ok(false) => {
                if let Some((_, to)) = renamed
                    && self.tab.walk.dir() == to.parent()
                {
                    self.tab.walk.open(to);
                    self.arrive(hwnd);
                }
            }
            Ok(true) => {}
        }
        window::invalidate(hwnd, None);
    }

    /// The file or folder, as Explorer copies it.
    pub(super) fn copy_file(&mut self, hwnd: HWND) {
        if let Some(path) = self.target()
            && !clipfiles::put(hwnd, &[path.to_string_lossy().into_owned()], false)
        {
            self.cannot_copy(hwnd, "the clipboard is in use");
        }
    }

    pub(super) fn copy_path(&mut self, hwnd: HWND) {
        if let Some(path) = self.target()
            && !clipboard::set_text(hwnd, &path.to_string_lossy())
        {
            self.cannot_copy(hwnd, "the clipboard is in use");
        }
    }

    fn cannot_copy(&mut self, hwnd: HWND, why: &str) {
        self.warnings.push(format!("Not copied: {why}"));
        window::invalidate(hwnd, None);
    }

    /// The picture's pixels, all of them, as turned on screen. Read again, on
    /// a thread made for it: what is held is only what is shown.
    pub(super) fn copy_picture(&mut self, hwnd: HWND) {
        let Some(path) = self.tab.walk.picture().map(Path::to_path_buf) else {
            return;
        };
        if self.start_wanted() {
            return;
        }
        let (turn, depth) = (self.tab.turn, self.config.depth);
        let window = hwnd.0 as isize;
        let spawned = std::thread::Builder::new()
            .name("copy".into())
            .spawn(move || {
                let whole: Whole = decode::whole(&path, turn, depth);
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(HWND(window as _), WM_WHOLE, WPARAM(0), whole);
            });
        if let Err(error) = spawned {
            self.cannot_copy(hwnd, &error.to_string());
        }
    }

    fn put_picture(&mut self, hwnd: HWND, whole: Whole) {
        match whole {
            Ok(picture) => {
                let (w, h) = picture.size;
                let put = match picture.depth {
                    Depth::Bits24 => clipboard::set_image_opaque(hwnd, w, h, &picture.pixels),
                    Depth::Bits32 => clipboard::set_image(hwnd, w, h, &picture.pixels, None),
                };
                if !put {
                    self.cannot_copy(hwnd, "the clipboard is in use");
                }
            }
            Err(why) => self.cannot_copy(hwnd, &why),
        }
    }

    pub(super) fn show_in_explorer(&self) {
        if let Some(path) = self.target() {
            shell::reveal(&path);
        }
    }

    /// Y-Plore, on the folder with the file selected.
    pub(super) fn show_in_plore(&mut self, hwnd: HWND) {
        let Some(path) = self.target() else {
            return;
        };
        let Some(program) = plore() else {
            self.warnings.push("Y-Plore is not found".into());
            window::invalidate(hwnd, None);
            return;
        };
        // A file name has no quote in it.
        let arguments = format!("--select \"{}\"", path.display());
        if let Err(error) = shell::spawn(&program, Some(&arguments), None) {
            self.warnings.push(format!("Y-Plore: {}", error.message()));
            window::invalidate(hwnd, None);
        }
    }

    /// Windows' dialog about the file or folder.
    pub(super) fn properties(&self, hwnd: HWND) {
        if let Some(path) = self.target() {
            shell::properties(hwnd, &path);
        }
    }

    pub(super) fn open_with(&self, hwnd: HWND) {
        let Some(path) = self
            .target()
            .filter(|_| self.tab.walk.kind() != Some(Kind::Folder))
        else {
            return;
        };
        // The dialog is modal: outside this message. Closed with nothing
        // chosen, it says so as an error, which is none of ours.
        window::defer(move || {
            let _ = shell::open_with(hwnd, &path);
        });
    }

    /// Before a menu at a point of the screen: what is under it is chosen, so
    /// that the menu is about it.
    pub(super) fn choose_under(&mut self, hwnd: HWND, at: POINT) {
        let at = window::to_client(hwnd, at);
        let at = (at.x - self.side_width(hwnd), at.y - self.top());
        if at.0 >= 0 && at.1 >= 0 {
            self.click_tiles(hwnd, at, false);
        }
    }

    /// The answers of the threads, and a close asked for while one works.
    pub(super) fn files_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_FILE_DONE => {
                // SAFETY: posted by `FileOps` for this message, taken once.
                let outcome = unsafe { fileops::take(lparam) };
                self.file_done(hwnd, &outcome);
            }
            WM_WHOLE => {
                // SAFETY: posted by the copy's thread with a `Whole`.
                let whole = unsafe { window::take_box::<Whole>(lparam) };
                self.put_picture(hwnd, *whole);
            }
            // The thread and the shell's dialogs depend on the window.
            WM_CLOSE if self.files.busy() => {
                self.warnings
                    .push("Still working on a file: close again when done".into());
                window::invalidate(hwnd, None);
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
