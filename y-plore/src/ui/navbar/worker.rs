//! The bar's worker threads: listing the subfolders to suggest and checking
//! that a typed path is a folder, off the UI thread, and the result coming
//! back as [`WM_NAV_RESULT`].

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use y_core::window::{post_box, take_box};
use y_plore::model::complete::{self, Folder};

use super::{Event, NavBar, WM_NAV_RESULT};

/// What a worker found out.
pub enum NavResult {
    Folders {
        session: u64,
        base: String,
        result: std::result::Result<Vec<Folder>, String>,
        elapsed: Duration,
    },
    Checked {
        session: u64,
        path: String,
        is_dir: bool,
    },
}

pub(super) enum Job {
    List(String),
    Check(String),
}

impl NavBar {
    pub(super) fn spawn(&self, job: Job) {
        let window = self.parent.0 as isize;
        let session = self.session;
        std::thread::spawn(move || {
            let result = match job {
                Job::List(base) => {
                    let started = Instant::now();
                    let result = complete::subfolders(&base).map_err(|e| e.message());
                    NavResult::Folders {
                        session,
                        base,
                        result,
                        elapsed: started.elapsed(),
                    }
                }
                Job::Check(path) => NavResult::Checked {
                    session,
                    is_dir: Path::new(&path).is_dir(),
                    path,
                },
            };
            let _ = post_box(HWND(window as _), WM_NAV_RESULT, WPARAM(0), result);
        });
    }

    /// What the box listed on the way to where it went; none for a
    /// [`Event::GoTo`] that is not the box's.
    pub fn take_listings(&mut self) -> Vec<(String, Vec<Folder>)> {
        std::mem::take(&mut self.listings)
    }

    /// A worker's result ([`WM_NAV_RESULT`]); an event if Enter's target
    /// turned out to be a folder.
    pub fn on_result(&mut self, lparam: LPARAM) -> Option<Event> {
        // SAFETY: posted by `spawn` for this message, taken once.
        let result = unsafe { take_box::<NavResult>(lparam) };
        match *result {
            NavResult::Folders {
                session,
                base,
                result,
                elapsed,
            } => {
                if session == self.session
                    && let Some(go) = &mut self.go
                {
                    go.folders_ready(&base, result, elapsed);
                    self.update_popup(false);
                }
                None
            }
            NavResult::Checked {
                session,
                path,
                is_dir,
            } => {
                if session != self.session || self.pending_check.as_deref() != Some(path.as_str()) {
                    return None;
                }
                self.pending_check = None;
                if is_dir {
                    if let Some(go) = &self.go {
                        self.listings = go.listings_on(&path);
                    }
                    self.close_box(true);
                    return Some(Event::GoTo(path));
                }
                if let Some(go) = &mut self.go {
                    go.not_a_folder(&path);
                    self.update_popup(false);
                }
                None
            }
        }
    }
}
