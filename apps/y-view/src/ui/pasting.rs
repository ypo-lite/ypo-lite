//! A picture pasted from the clipboard: a new tab on a temporary PNG, saved
//! where the user says, and asked about before it is lost.
//!
//! Dialogs run outside the window's messages (`window::defer`) and answer
//! with a message of their own.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ChildStdout;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{WM_CLIPBOARDUPDATE, WM_CLOSE};
use y_core::clipboard::{self, PictureRead};
use y_core::dialog::{self, SaveChoice};
use y_core::{time, window};
use y_view::encode::{self, Png};
use y_view::pages::{Closing, Page, Place};
use y_view::pasted::{self, Held};

use super::messages::{WM_CLIPBOARD_READ, WM_DISCARD, WM_MOVED, WM_SAVE_TO, WM_SAVED};
use super::window::{App, TITLE};

/// A close under way: each unsaved picture it takes is asked about, and
/// nothing is let go before the last answer.
#[derive(Clone)]
pub(super) struct Close {
    what: Closing,
    /// The ids of the tabs answered "don't save".
    discarded: Vec<u64>,
}

impl Close {
    pub(super) fn of(what: Closing) -> Close {
        Close {
            what,
            discarded: Vec::new(),
        }
    }
}

/// The clipboard has been read into a file, or why no file could be made.
struct ClipboardRead {
    read: Result<(Held, PictureRead), String>,
}

/// Whether a new window has taken the picture of `file`.
struct Moved {
    file: PathBuf,
    taken: bool,
}

/// The answer "don't save" for the tab of `id`.
struct Discard {
    id: u64,
    close: Close,
}

struct Save {
    file: PathBuf,
    target: PathBuf,
    /// The close that asked for the save; none for Ctrl+S.
    close: Option<Close>,
}

struct Saved {
    save: Save,
    result: Result<(), String>,
}

/// What is being done with a picture's file, which must not be closed or moved
/// meanwhile.
#[derive(Clone, Copy)]
pub(super) enum Busy {
    Saving,
    Moving,
}

#[derive(Default)]
pub(super) struct Pasting {
    /// The files of the tabs' unsaved pictures, held while a tab has them.
    files: Vec<Held>,
    pub(super) busy: Option<Busy>,
    /// The clipboard's next change is awaited, to give its copy back.
    listening: bool,
}

impl App {
    /// The clipboard's picture, in a new tab.
    pub(super) fn paste_picture(&mut self, hwnd: HWND) {
        self.warnings.clear();
        let folders = self.keeping.folders.clone();
        // Outside this message: the clipboard's owner may be asked for it.
        window::defer(move || {
            folders.sweep();
            let read = pasted::create(&folders.pictures())
                .map_err(|error| error.to_string())
                .map(|held| {
                    let read = read_into(held.path());
                    (held, read)
                });
            // If the window is gone, the file is left for a later sweep.
            let answer = ClipboardRead { read };
            let _ = window::post_box(hwnd, WM_CLIPBOARD_READ, WPARAM(0), answer);
        });
    }

    fn clipboard_read(&mut self, hwnd: HWND, answer: ClipboardRead) {
        let why = match answer.read {
            Ok((file, read)) => {
                if read.copy_kept && !self.pasting.listening {
                    self.pasting.listening = clipboard::watch(hwnd, true);
                }
                let why = match read.found {
                    Ok(true) => {
                        self.show_pasted(hwnd, file);
                        return;
                    }
                    Ok(false) => "No picture on the clipboard".to_string(),
                    Err(why) => format!("Not pasted: {why}"),
                };
                file.discard();
                why
            }
            Err(why) => format!("Not pasted: {why}"),
        };
        self.warn(hwnd, why);
    }

    /// In the empty tab if the window has only that, else in a new one.
    fn show_pasted(&mut self, hwnd: HWND, file: Held) {
        let place = Place::Unsaved {
            file: file.path().to_path_buf(),
            name: self.pages.free_name(&default_stem()),
        };
        let page = Page {
            place,
            ..Page::default()
        };
        self.keep_file(file);
        if self.pages.count() == 1 && self.tab.walk.is_blank() {
            self.pages.put(page);
            self.show_page(hwnd);
        } else {
            self.add_tab(hwnd, page, true);
        }
    }

    /// Removes the files no tab has any more.
    pub(super) fn drop_unused_files(&mut self) {
        let pages = &self.pages;
        let unused = self
            .pasting
            .files
            .extract_if(.., |file| pages.holding(file.path()).is_none());
        unused.for_each(Held::discard);
    }

    /// Removes the files of all the unsaved pictures: the window ends without
    /// them.
    pub(super) fn discard_files(&mut self) {
        self.pasting.files.drain(..).for_each(Held::discard);
    }

    /// Makes a copy of our own of the unsaved picture of a tab another window
    /// gives. False if it cannot be read.
    pub(super) fn copy_in(&mut self, page: &mut Page) -> bool {
        let Ok(file) = pasted::copy_for(&self.keeping.folders.pictures(), page) else {
            return false;
        };
        self.pasting.files.extend(file);
        true
    }

    /// Keeps the file of an unsaved picture for as long as a tab has it.
    pub(super) fn keep_file(&mut self, file: Held) {
        self.pasting.files.push(file);
    }

    /// Waits, on a thread, for a new window to say on `said` that it has
    /// taken the picture of `file`.
    pub(super) fn await_move(&mut self, hwnd: HWND, file: PathBuf, mut said: ChildStdout) {
        let window = hwnd.0 as isize;
        self.pasting.busy = Some(Busy::Moving);
        let spawned = std::thread::Builder::new()
            .name("move".into())
            .spawn(move || {
                // Ends without a byte if the other one dies.
                let taken = said.read_exact(&mut [0]).is_ok();
                let moved = Moved { file, taken };
                let _ = window::post_box(HWND(window as _), WM_MOVED, WPARAM(0), moved);
            });
        if let Err(error) = spawned {
            self.pasting.busy = None;
            self.warn(hwnd, format!("Not moved: {error}"));
        }
    }

    fn moved(&mut self, hwnd: HWND, moved: Moved) {
        self.pasting.busy = None;
        let index = self.pages.holding(&moved.file);
        match index {
            Some(index) if moved.taken => self.give_away(hwnd, index),
            _ => self.warn(hwnd, "The new window did not take the picture".to_string()),
        }
    }

    /// Removes a tab another window has now, without asking: its picture is
    /// there.
    pub(super) fn give_away(&mut self, hwnd: HWND, index: usize) {
        self.let_go(index);
        self.remove_tab(hwnd, index);
    }

    /// Closes what `close` says, once each unsaved picture in it has been
    /// asked about. True if that is the window itself, which the caller then
    /// closes.
    pub(super) fn close_after_asking(&mut self, hwnd: HWND, close: Close) -> bool {
        self.stash();
        if let Some(index) = self.pages.next_to_ask(close.what, &close.discarded) {
            if let Some(busy) = self.pasting.busy {
                let doing = match busy {
                    Busy::Saving => "saving",
                    Busy::Moving => "moving",
                };
                let why = format!("Still {doing} a picture: close again when done");
                self.warn(hwnd, why);
                return false;
            }
            if self.config.confirm_unsaved {
                self.ask_about(hwnd, index, close);
                return false;
            }
        }
        match close.what {
            Closing::Tab(id) => {
                if let Some(index) = self.pages.index_of(id) {
                    self.let_go(index);
                    self.remove_tab(hwnd, index);
                }
                false
            }
            Closing::Others(kept) => {
                if let Some(kept) = self.pages.index_of(kept) {
                    self.remove_others(hwnd, kept);
                }
                false
            }
            Closing::Window => {
                // So that the close that follows does not ask about them again.
                for id in close.discarded {
                    if let Some(index) = self.pages.index_of(id) {
                        self.let_go(index);
                    }
                }
                true
            }
        }
    }

    /// Shows tab `index` and asks whether to save its picture, for `close` to
    /// go on with the answer. Cancelling ends it.
    fn ask_about(&mut self, hwnd: HWND, index: usize, close: Close) {
        let Some(page) = self.pages.get(index) else {
            return;
        };
        let Place::Unsaved { file, name } = &page.place else {
            return;
        };
        let (id, file, name) = (page.id, file.clone(), name.clone());
        self.switch_tab(hwnd, index);
        window::defer(move || {
            let question = format!("Save {name}?");
            match dialog::ask_save(hwnd, &question, TITLE) {
                SaveChoice::Save => choose_target(hwnd, file, &name, Some(close)),
                SaveChoice::Discard => {
                    let answer = Discard { id, close };
                    let _ = window::post_box(hwnd, WM_DISCARD, WPARAM(0), answer);
                }
                SaveChoice::Cancel => {}
            }
        });
    }

    /// Goes on with a close once one of its questions is answered.
    fn go_on_closing(&mut self, hwnd: HWND, close: Close) {
        if self.close_after_asking(hwnd, close) {
            window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Removes the unsaved picture of tab `index`, which is left empty.
    fn let_go(&mut self, index: usize) {
        self.stash();
        let shown = index == self.pages.active();
        let Some(page) = self.pages.get_mut(index) else {
            return;
        };
        if page.unsaved().is_none() {
            return;
        }
        let Place::Unsaved { file, .. } = std::mem::take(&mut page.place) else {
            return;
        };
        if shown {
            self.tab.clear();
        }
        self.drop_unused_files();
        debug_assert!(self.pages.holding(&file).is_none());
    }

    /// Ctrl+S on an unsaved picture.
    pub(super) fn save_picture(&mut self, hwnd: HWND) {
        let Some(file) = self.tab.walk.unsaved().map(Path::to_path_buf) else {
            return;
        };
        if self.pasting.busy.is_none() {
            let name = self.tab.walk.name();
            window::defer(move || choose_target(hwnd, file, &name, None));
        }
    }

    /// Writes the picture, as turned on screen, on a thread made for it.
    fn save_to(&mut self, hwnd: HWND, save: Save) {
        self.stash();
        let page = self.pages.holding(&save.file);
        let Some(page) = page.and_then(|at| self.pages.get(at)) else {
            return;
        };
        let turn = page.turn;
        let depth = self.config.depth;
        let window = hwnd.0 as isize;
        let spawned = std::thread::Builder::new()
            .name("save".into())
            .spawn(move || {
                let result = encode::save(&save.file, &save.target, turn, depth);
                let saved = Saved { save, result };
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(HWND(window as _), WM_SAVED, WPARAM(0), saved);
            });
        match spawned {
            Ok(_) => self.pasting.busy = Some(Busy::Saving),
            Err(error) => self.warn(hwnd, format!("Not saved: {error}")),
        }
    }

    fn saved(&mut self, hwnd: HWND, saved: Saved) {
        self.pasting.busy = None;
        let Saved { save, result } = saved;
        if let Err(why) = result {
            self.warn(hwnd, format!("Not saved: {why}"));
            return;
        }
        let Some(index) = self.pages.holding(&save.file) else {
            return;
        };
        let id = self.pages.get(index).map(|page| page.id);
        let closing_it = save
            .close
            .as_ref()
            .is_some_and(|close| Some(close.what) == id.map(Closing::Tab));
        self.let_go(index);
        let keep_zoom = self.config.keep_zoom;
        // A tab about to close is not filled again.
        if !closing_it {
            if index == self.pages.active() {
                self.open_file(hwnd, &save.target);
            } else if let Some(page) = self.pages.get_mut(index) {
                page.show_file(save.target, keep_zoom);
                self.sync_tabs(hwnd);
            }
        }
        if let Some(close) = save.close {
            self.go_on_closing(hwnd, close);
        }
    }

    pub(super) fn pasting_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CLIPBOARD_READ => {
                // SAFETY: posted by `paste_picture` with a `ClipboardRead`,
                // taken once.
                let answer = unsafe { window::take_box::<ClipboardRead>(lparam) };
                self.clipboard_read(hwnd, *answer);
            }
            WM_DISCARD => {
                // SAFETY: posted by the question with a `Discard`, taken once.
                let answer = unsafe { window::take_box::<Discard>(lparam) };
                let Discard { id, mut close } = *answer;
                close.discarded.push(id);
                self.go_on_closing(hwnd, close);
            }
            WM_SAVE_TO => {
                // SAFETY: posted by `choose_target` with a `Save`, taken once.
                let save = unsafe { window::take_box::<Save>(lparam) };
                self.save_to(hwnd, *save);
            }
            WM_SAVED => {
                // SAFETY: posted by the save's thread with a `Saved`.
                let saved = unsafe { window::take_box::<Saved>(lparam) };
                self.saved(hwnd, *saved);
            }
            WM_MOVED => {
                // SAFETY: posted by the move's thread with a `Moved`.
                let moved = unsafe { window::take_box::<Moved>(lparam) };
                self.moved(hwnd, *moved);
            }
            WM_CLIPBOARDUPDATE if self.pasting.listening => {
                if clipboard::release_copies() {
                    self.pasting.listening = !clipboard::watch(hwnd, false);
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// Writes the clipboard's picture to `file` as a PNG.
fn read_into(file: &Path) -> PictureRead {
    y_core::com::ensure_apartment();
    let mut png = Png::new(file);
    let mut read = clipboard::read_picture(&mut png);
    read.found = read.found.and_then(|found| png.finish().map(|()| found));
    read
}

/// Says to the window that started us that its picture is ours: see
/// `App::await_move`.
pub(super) fn say_taken() {
    // Nobody may be listening.
    let mut out = std::io::stdout();
    let _ = out.write_all(b"\n").and_then(|()| out.flush());
}

/// The name a pasted picture has until it is saved, without its extension.
fn default_stem() -> String {
    let now = time::local_now();
    format!(
        "Pasted {:04}-{:02}-{:02} {:02}{:02}{:02}",
        now.year, now.month, now.day, now.hour, now.minute, now.second
    )
}

/// Asks where `file` goes. Not from inside a message: a modal loop.
fn choose_target(hwnd: HWND, file: PathBuf, name: &str, close: Option<Close>) {
    let kind = ("PNG picture", "png");
    let chosen = dialog::save_file_of_type(Some(hwnd), None, name, kind);
    let Ok(Some(target)) = chosen else {
        return;
    };
    let save = Save {
        file,
        target,
        close,
    };
    let _ = window::post_box(hwnd, WM_SAVE_TO, WPARAM(0), save);
}
