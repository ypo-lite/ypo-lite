//! Whether a path asked for is a folder, asked of the disk on a thread: a
//! share that does not answer must not hold the window. What the listing
//! already says is not asked again.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, WPARAM};
use y_core::window;

use super::messages::WM_PATH_KIND;
use super::window::App;

/// What is done once the disk has answered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Then {
    /// Shown in the tab shown.
    Open,
    /// Given from outside, or what the window is started with: in the empty
    /// tab or in one of its own. Each is opened, whatever was done meanwhile.
    InTab,
    /// A folder of the places or of the sidebar: refused if it is not there.
    Browse,
    /// A step of the history, taken only if the folder is there.
    Step { back: bool },
}

#[derive(Default)]
pub(super) struct Probe {
    /// Counts what would make an answer late: a newer question, or something
    /// else opened.
    asked: u64,
}

impl Probe {
    pub fn overtake(&mut self) {
        self.asked += 1;
    }
}

/// Where the window was when it asked.
#[derive(PartialEq, Eq)]
struct Asked {
    number: u64,
    tab: u64,
    dir: Option<PathBuf>,
}

pub(super) struct Answer {
    path: PathBuf,
    /// False too for what is not there.
    folder: bool,
    then: Then,
    asked: Asked,
}

impl App {
    fn asked_now(&self) -> Asked {
        Asked {
            number: self.probe.asked,
            tab: self
                .pages
                .get(self.pages.active())
                .map_or(0, |page| page.id),
            dir: self.tab.walk.dir().map(Path::to_path_buf),
        }
    }

    /// Asks what `path` is, and goes on with `then` when that is known.
    pub(super) fn ask_disk(&mut self, hwnd: HWND, path: PathBuf, then: Then) {
        if then != Then::InTab {
            self.probe.overtake();
        }
        let asked = self.asked_now();
        let window = hwnd.0 as isize;
        let spawned = std::thread::Builder::new()
            .name("probe".into())
            .spawn(move || {
                let folder = std::fs::metadata(&path).is_ok_and(|found| found.is_dir());
                let answer = Answer {
                    path,
                    folder,
                    then,
                    asked,
                };
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(HWND(window as _), WM_PATH_KIND, WPARAM(0), answer);
            });
        if let Err(error) = spawned {
            self.browser.start.arrived();
            self.warn(hwnd, format!("Not opened: {error}"));
        }
    }

    pub(super) fn disk_answered(&mut self, hwnd: HWND, answer: Answer) {
        let Answer {
            path,
            folder,
            then,
            asked,
        } = answer;
        if then != Then::InTab && asked != self.asked_now() {
            return;
        }
        match then {
            Then::InTab => {
                self.browser.start.arrived();
                self.open_in_tab(hwnd, &path, folder);
            }
            Then::Open if folder => self.open_dir(hwnd, &path),
            Then::Open => self.open_file(hwnd, &path),
            Then::Browse if folder => self.open_dir(hwnd, &path),
            Then::Step { back } if folder => self.step_to(hwnd, &path, back),
            Then::Browse | Then::Step { .. } => {
                let why = format!("Cannot browse {}", path.display());
                self.warn(hwnd, why);
            }
        }
    }
}
