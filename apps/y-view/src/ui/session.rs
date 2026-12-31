//! The window's side of the session (`y_view::session`): its tabs taken back at
//! the start, written as they change, and kept or forgotten when the window or
//! Windows ends.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION};
use y_core::window;
use y_view::pages::{Closing, Page, Pages};
use y_view::session::{Folders, Keeper, Restored};

use super::messages::WM_RESTORE;
use super::pasting::Close;
use super::window::App;

/// What the window keeps on disk.
pub(super) struct Keeping {
    pub(super) folders: Folders,
    /// None until the tabs of the session are in the window: nothing is to be
    /// written over them before that.
    keeper: Option<Keeper>,
}

impl Keeping {
    pub(super) fn new(folders: Folders) -> Keeping {
        Keeping {
            folders,
            keeper: None,
        }
    }
}

impl App {
    /// The messages of the session; `None` leaves them to the window.
    pub(super) fn session_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_RESTORE => {
                // SAFETY: posted by `run` with a `Restored`, taken once.
                let restored = unsafe { window::take_box::<Restored>(lparam) };
                self.restore(hwnd, *restored);
            }
            WM_CLOSE => {
                // Unhandled, the window closes as usual.
                if self.may_close(hwnd) {
                    return None;
                }
            }
            WM_QUERYENDSESSION => {
                return Some(LRESULT(isize::from(self.may_end_session(hwnd))));
            }
            // Called off: the reason given for refusing it goes.
            WM_ENDSESSION if wparam.0 == 0 => window::allow_shutdown(hwnd),
            // Nothing can be asked any more.
            WM_ENDSESSION => {
                self.stash();
                self.write_session(hwnd);
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// Puts the tabs of the session in the window.
    fn restore(&mut self, hwnd: HWND, restored: Restored) {
        let Restored {
            keeper,
            tabs,
            active,
            warning,
        } = restored;
        let pages: Vec<Page> = tabs
            .into_iter()
            .map(|(page, held)| {
                if let Some(held) = held {
                    self.keep_file(held);
                }
                page
            })
            .collect();
        let any = !pages.is_empty();
        if any {
            self.pages = Pages::of(pages, active);
        }
        self.keeping.keeper = Some(keeper);
        self.warnings.extend(warning);
        if any {
            self.browser.start.arrived();
            self.show_page(hwnd);
        }
    }

    /// Writes the session if its tabs have changed.
    pub(super) fn note_session(&mut self, hwnd: HWND) {
        let Some(keeper) = &mut self.keeping.keeper else {
            return;
        };
        if let Err(error) = keeper.note(&self.pages) {
            self.warn(hwnd, format!("Session not written: {error}"));
        }
    }

    /// Writes the session as it is; false, and said so, if it cannot be.
    fn write_session(&mut self, hwnd: HWND) -> bool {
        let Some(keeper) = &mut self.keeping.keeper else {
            return false;
        };
        match keeper.write(self.pages.all(), self.pages.active()) {
            Ok(()) => true,
            Err(error) => {
                self.warn(hwnd, format!("Session not written: {error}"));
                false
            }
        }
    }

    /// Whether closing the window loses nothing: the session is its own, and
    /// to be restored.
    fn keeps_all(&self) -> bool {
        let owns = self.keeping.keeper.as_ref().is_some_and(Keeper::owns);
        owns && self.config.restore_session
    }

    /// The window is to be closed: false while there is a question to ask or a
    /// save to wait for.
    fn may_close(&mut self, hwnd: HWND) -> bool {
        self.stash();
        // With the session kept, nothing is asked: it all comes back. Not
        // while a picture is written or moved.
        if self.keeps_all() && self.pasting.busy.is_none() && self.write_session(hwnd) {
            return true;
        }
        if !self.close_after_asking(hwnd, Close::of(Closing::Window)) {
            return false;
        }
        // One that could not be written keeps what it last was.
        if !self.keeps_all() {
            self.forget_session(hwnd);
        }
        true
    }

    /// Nothing is to come back from this window: its pictures are removed.
    fn forget_session(&mut self, hwnd: HWND) {
        self.discard_files();
        if let Some(keeper) = &mut self.keeping.keeper
            && let Err(error) = keeper.forget()
        {
            self.warn(hwnd, format!("Session not removed: {error}"));
        }
    }

    /// Windows is about to shut down or log off: false if unsaved pictures
    /// would be lost, the session not keeping them.
    fn may_end_session(&mut self, hwnd: HWND) -> bool {
        self.stash();
        let unsaved = self.pages.unsaved().next().is_some();
        if self.write_session(hwnd) || !unsaved {
            return true;
        }
        if let Err(error) = window::block_shutdown(hwnd, "Unsaved pictures") {
            self.warn(hwnd, format!("Windows was not told why: {error}"));
        }
        false
    }
}
