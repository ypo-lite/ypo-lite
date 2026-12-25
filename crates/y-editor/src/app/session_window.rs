//! The last session: written a moment after the edits (by a worker) and at
//! closing, brought back at the next start, unsaved text included. The first
//! window keeps the last session; another keeps its unsaved text in a folder
//! of its own (`session::home`), for the first to take in if it is lost.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::HWND;
use y_core::window;
use y_text::encoding::Format;
use y_textedit::{BinaryView, Language, Restored, TextView};

use super::away;
use super::content::Content;
use super::named_sessions::Purpose;
use super::timers::{SESSION_DONE_MS, SESSION_MAX_MS, SESSION_MS};
use super::{App, Document, SESSION_DONE_TIMER, SESSION_MAX_TIMER, SESSION_TIMER};
use crate::commands::Command;
use crate::preview::split::Mode;
use crate::session::home::{self, Home};
use crate::session::pack;
use crate::session::writer::{Copy, Job, Record};
use crate::session::{self, Session, Store, Tab};

/// What the app remembers of the session it keeps.
#[derive(Default)]
pub(super) struct Sessions {
    /// This window keeps the last session.
    pub(super) primary: bool,
    /// What the sessions' card is open for, and what was typed on it.
    pub(super) purpose: Option<Purpose>,
    pub(super) typed: Rc<RefCell<String>>,
    /// The session being loaded, while the tabs are closed for it.
    pub(super) loading: Option<Session>,
    /// Tabs of the last session that could not be opened, by their place.
    pub(super) away: Vec<(usize, Tab)>,
    /// What each document's backup file holds, not to write it again.
    written: Written,
    /// The folder of a window that is not the first, once it has something.
    home: Option<Home>,
    /// The writing under way, with what will be written once it is done.
    worker: Option<(JoinHandle<io::Result<()>>, Written)>,
    /// An edit is waiting to be written.
    waiting: bool,
    /// The sessions file could not be read: it is left as it is, and so are
    /// the backups.
    broken: bool,
}

impl Sessions {
    pub(super) fn new(primary: bool) -> Self {
        Self {
            primary,
            ..Self::default()
        }
    }
}

/// Of a document's backup: the text and formats written, and the name of the
/// copy of the file.
type Written = HashMap<usize, (((u64, u64), Format, Format), Option<(u64, u64)>)>;

/// The modes written down; the text alone is what a tab is without one.
const MODES: [(Mode, &str); 2] = [(Mode::Split, "split"), (Mode::Preview, "preview")];

/// A tab as it is written down, without its backup; `None` for one that is not
/// kept.
pub(super) fn tab_of_document(document: &mut Document) -> Option<Tab> {
    // The host's: what it previews is not a tab to bring back.
    if document.fixed {
        return None;
    }
    let title = document.title.clone();
    let pinned = document.pinned;
    let text = document.text_mut()?;
    let view = text.view.view_mut();
    let (caret, top) = view.place();
    let marks = super::bookmarks_window::marks_of(view);
    let encoding = view
        .path()
        .is_some()
        .then(|| Command::Reopen(view.format().encoding).name().to_string());
    let as_text = view.is_binary_as_text();
    let mode = MODES.iter().find(|(m, _)| *m == text.viewing.mode);
    let mode = mode.map(|(_, name)| name.to_string());
    Some(Tab {
        path: view.path().map(Path::to_path_buf),
        title,
        pinned,
        caret,
        top,
        language: view.chosen_language().map(|l| l.name().to_string()),
        encoding,
        as_text,
        binary_view: view
            .binary_view()
            .filter(|&v| v != BinaryView::Hex)
            .map(|v| Command::ShowAs(v).name().to_string()),
        mode,
        backup: None,
        marks,
    })
}

impl App {
    /// Something of the session changed: it is written in a moment, and at
    /// the latest a while after the first change still to write.
    pub(super) fn session_changed(&mut self, hwnd: HWND) {
        window::set_timer(hwnd, SESSION_TIMER, SESSION_MS);
        if !self.sessions.waiting {
            self.sessions.waiting = true;
            window::set_timer(hwnd, SESSION_MAX_TIMER, SESSION_MAX_MS);
        }
    }

    /// Writes the tabs and the unsaved changes on a worker.
    pub(super) fn write_session_later(&mut self, hwnd: HWND) {
        window::kill_timer(hwnd, SESSION_TIMER);
        window::kill_timer(hwnd, SESSION_MAX_TIMER);
        self.sessions.waiting = false;
        // One at a time: what changed meanwhile is written after.
        if let Some((worker, _)) = &self.sessions.worker
            && !worker.is_finished()
        {
            self.session_changed(hwnd);
            return;
        }
        self.settle();
        let started = self.session_job().and_then(|job| {
            let Some((job, written)) = job else {
                return Ok(());
            };
            let worker = std::thread::Builder::new()
                .name("session".into())
                .spawn(move || job.run())?;
            self.sessions.worker = Some((worker, written));
            window::set_timer(hwnd, SESSION_DONE_TIMER, SESSION_DONE_MS);
            Ok(())
        });
        if let Err(error) = started {
            self.say(format!("The session is not kept: {error}"));
        }
    }

    pub(super) fn check_written(&mut self, hwnd: HWND) {
        let running = self.sessions.worker.as_ref();
        if running.is_some_and(|(worker, _)| !worker.is_finished()) {
            return;
        }
        window::kill_timer(hwnd, SESSION_DONE_TIMER);
        if !self.settle() {
            window::invalidate(hwnd, None);
        }
    }

    /// Waits for the writing under way; `false` if it failed. To be done
    /// before the sessions' file is read or written here.
    pub(super) fn settle(&mut self) -> bool {
        let Some((worker, written)) = self.sessions.worker.take() else {
            return true;
        };
        let done = worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the writing stopped")));
        match done {
            Ok(()) => {
                self.sessions.written = written;
                true
            }
            Err(error) => {
                self.say(format!("The session is not kept: {error}"));
                false
            }
        }
    }

    /// Writes the tabs and the unsaved changes now. `false` if they are not
    /// safe on disk.
    pub(super) fn write_session(&mut self) -> bool {
        self.settle();
        if self.sessions.broken {
            return false;
        }
        let done = self.session_job().and_then(|job| match job {
            Some((job, written)) => job.run().map(|()| self.sessions.written = written),
            None => Ok(()),
        });
        match done {
            Ok(()) => true,
            Err(error) => {
                self.say(format!("The session is not kept: {error}"));
                false
            }
        }
    }

    /// Where this window writes: its sessions' file and backup folder.
    fn places(&mut self) -> io::Result<(PathBuf, PathBuf)> {
        if self.sessions.primary {
            return Ok((session::path(), session::backup_folder()));
        }
        if self.sessions.home.is_none() {
            self.sessions.home = Some(Home::new(&home::root())?);
        }
        let home = self.sessions.home.as_ref();
        home.map(|home| (home::sessions_file(home), home::backup_folder(home)))
            .ok_or_else(|| io::Error::other("no folder"))
    }

    /// What is to be written, taken from the tabs: copies in memory, no disk
    /// work but the look at the files. `None`: nothing to write.
    fn session_job(&mut self) -> io::Result<Option<(Job, Written)>> {
        if self.sessions.broken {
            return Ok(None);
        }
        let unsaved = self
            .documents
            .iter()
            .any(|d| d.view().is_some_and(TextView::is_modified));
        // A window that is not the first makes no folder for nothing.
        if !self.sessions.primary && !unsaved && self.sessions.home.is_none() {
            return Ok(None);
        }
        let (sessions_file, folder) = self.places()?;
        let (mut records, mut used, mut written) = (Vec::new(), HashSet::new(), Written::new());
        let mut tabs = Vec::with_capacity(self.documents.len());
        let mut active = 0;
        for (index, document) in self.documents.iter_mut().enumerate() {
            let id = document.id;
            let (Some(mut tab), Some(view)) = (tab_of_document(document), document.view()) else {
                continue;
            };
            // The one shown, or the last kept before it.
            if index <= self.active {
                active = tabs.len();
            }
            if view.is_modified() {
                let key = id as u64;
                let version = (view.version(), view.format(), view.target());
                let file = session::changes_file(&folder, key);
                let before = self.sessions.written.get(&id);
                let of = match before.filter(|(v, _)| *v == version && file.is_file()) {
                    Some(&(_, of)) => of,
                    None => {
                        let bytes = view.backup();
                        let of = TextView::original_of(&bytes);
                        // The file's bytes, for the day it is changed or
                        // removed.
                        let copy = view.original().map(|(from, len, time)| Copy {
                            to: session::copy_file(&folder, key, (len, time)),
                            unchanged: (view.path() == Some(&from)).then_some((len, time)),
                            from,
                        });
                        records.push(Record {
                            file: file.clone(),
                            bytes,
                            copy,
                        });
                        of
                    }
                };
                if let Some(of) = of {
                    used.insert(session::copy_file(&folder, key, of));
                }
                used.insert(file);
                written.insert(id, (version, of));
                tab.backup = Some(key);
            }
            tabs.push(tab);
        }
        away::put_back(&mut tabs, &mut active, &self.sessions.away);
        let job = Job {
            sessions_file,
            folder,
            records,
            used,
            last: Session {
                name: String::new(),
                tabs,
                active,
            },
            compress: self.config.compress_backups,
        };
        Ok(Some((job, written)))
    }

    /// The window closes and was asked about every change: nothing is to come
    /// back.
    pub(super) fn forget_session(&mut self) {
        self.settle();
        if !self.sessions.primary || self.sessions.broken {
            return;
        }
        let file = session::path();
        let cleared = Store::load(&file).and_then(|mut store| {
            store.last = Session::default();
            store.save(&file)
        });
        match cleared {
            Ok(()) => session::clean(&session::backup_folder(), &HashSet::new()),
            Err(error) => self.say(format!("The session is not cleared: {error}")),
        }
    }

    /// A window that is not the first closes, its changes saved or given up:
    /// its folder goes.
    pub(super) fn leave_home(&mut self) {
        self.settle();
        if let Some(home) = self.sessions.home.take() {
            home.remove();
        }
    }

    /// Brings the last session back: all of it, or, when the settings do not
    /// ask for it, only what has unsaved text (the program did not end as
    /// it should).
    pub(super) fn restore_session(&mut self) {
        if !self.sessions.primary {
            return;
        }
        let last = match Store::load(&session::path()) {
            Ok(store) => store.last,
            Err(error) => {
                self.sessions.broken = true;
                self.notice = Some(format!("Sessions: {error}"));
                return;
            }
        };
        let all = self.config.restore_session;
        // The documents keep their keys: the new ones are numbered after.
        let keys = last.tabs.iter().filter_map(|t| t.backup);
        self.next_id = keys.clone().map(|k| k as usize).max().unwrap_or(0);
        let mut shown = 0;
        for (place, tab) in last.tabs.iter().enumerate() {
            if !all && tab.backup.is_none() {
                continue;
            }
            if self.restore_tab(tab) {
                if place == last.active {
                    shown = self.documents.len() - 1;
                }
                let number = tab
                    .title
                    .strip_prefix("Untitled ")
                    .and_then(|n| n.parse::<usize>().ok());
                if let Some(number) = number {
                    self.next_number = self.next_number.max(number + 1);
                }
            } else if away::keeps(tab) {
                self.sessions.away.push((place, tab.clone()));
            }
        }
        self.active = shown.min(self.documents.len().saturating_sub(1));
        self.adopt_abandoned();
    }

    /// Opens a tab as it was written down; `false` if there is nothing to
    /// open.
    pub(super) fn restore_tab(&mut self, tab: &Tab) -> bool {
        self.restore_tab_from(tab, &session::backup_folder())
            .is_some()
    }

    /// [`App::restore_tab`], the backup being in `folder`: whether it is what
    /// was opened.
    pub(super) fn restore_tab_from(&mut self, tab: &Tab, folder: &Path) -> Option<bool> {
        let (view, backed) = match tab.backup {
            Some(key) => match self.restore_changes(tab, key, folder) {
                Some(view) => (view, true),
                None => match self.open_saved(tab) {
                    Some(view) => (view, false),
                    None => return None,
                },
            },
            None => match self.open_saved(tab) {
                Some(view) => (view, false),
                None => return None,
            },
        };
        let mut editor = self.new_editor(view);
        if !backed && let Some(path) = &tab.path {
            self.protect_if_large(&mut editor, path);
        }
        let path = tab
            .path
            .as_ref()
            .map_or_else(|| tab.title.clone(), |p| p.display().to_string());
        self.push_document(tab.title.clone(), path, editor);
        let index = self.documents.len() - 1;
        if !backed {
            self.restore_bookmarks(index);
        }
        if let Some(path) = &tab.path {
            self.note_leftover(path);
        }
        let next = self.next_id;
        if let Some(document) = self.documents.get_mut(index) {
            document.pinned = tab.pinned;
            let Content::Text(text) = &mut document.content else {
                return None;
            };
            let mode = MODES
                .iter()
                .find(|(_, name)| tab.mode.as_deref() == Some(*name));
            if let Some(&(mode, _)) = mode {
                text.viewing.show(mode);
            }
            if let Some(key) = tab.backup.filter(|_| backed) {
                document.id = key as usize;
                self.next_id = next - 1;
            }
            let view = text.view.view_mut();
            if let Some(language) = tab.language.as_deref().and_then(Language::find) {
                view.set_language(language);
            }
            if backed {
                super::bookmarks_window::set_marks(view, &tab.marks);
            }
            // Before the place: the top is a row of the view shown.
            if let Some(Command::ShowAs(shown)) =
                tab.binary_view.as_deref().and_then(Command::from_name)
            {
                view.set_binary_view(shown);
            }
            view.go_back(tab.caret, tab.top);
        }
        Some(backed)
    }

    /// The document of a tab with no unsaved text.
    fn open_saved(&mut self, tab: &Tab) -> Option<TextView> {
        let Some(path) = &tab.path else {
            return Some(TextView::empty_as(self.config.new_format));
        };
        match TextView::open(path) {
            Ok(mut view) => {
                // It was read in another encoding than the one found, or as
                // text though it is binary.
                if let Some(Command::Reopen(encoding)) =
                    tab.encoding.as_deref().and_then(Command::from_name)
                    && (tab.as_text || !view.is_binary() && view.format().encoding != encoding)
                {
                    // If it fails the tab shows the file as it was found.
                    let _ = view.reopen(encoding);
                }
                Some(view)
            }
            Err(error) => {
                self.notice = Some(format!("Cannot open {}: {error}", path.display()));
                None
            }
        }
    }

    /// The document of a tab with unsaved text; `None` if it cannot be put
    /// together, what there is being kept aside.
    fn restore_changes(&mut self, tab: &Tab, key: u64, folder: &Path) -> Option<TextView> {
        let file = session::changes_file(folder, key);
        let record = std::fs::read(&file)
            .ok()
            .and_then(pack::unpack)
            .unwrap_or_default();
        let copy = TextView::original_of(&record).map(|of| session::copy_file(folder, key, of));
        let unpacked = || copy.as_deref().and_then(pack::unpacked_file);
        match TextView::restore(tab.path.as_deref(), &record, unpacked) {
            Restored::Text {
                mut view,
                file_changed,
            } => {
                if file_changed {
                    self.notice = Some(format!(
                        "{} changed on disk: your unsaved version is shown (Reload takes the disk's)",
                        tab.title
                    ));
                    view.check_disk();
                }
                Some(*view)
            }
            Restored::Lost { typed } => {
                let kept = put_aside(&session::backup_folder(), key, "typed.txt", &typed);
                put_aside(&session::backup_folder(), key, "lost", &record);
                self.notice = Some(format!(
                    "{}: the unsaved changes no longer fit the file; what was typed is in {}",
                    tab.title,
                    kept.display()
                ));
                None
            }
            Restored::Bad => {
                put_aside(&session::backup_folder(), key, "lost", &record);
                self.notice = Some(format!("{}: its backup cannot be read", tab.title));
                None
            }
        }
    }
}

/// Writes `bytes` where no cleaning takes them.
fn put_aside(folder: &Path, key: u64, kind: &str, bytes: &[u8]) -> PathBuf {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    let file = folder.join(format!("{key}-{now}.{kind}"));
    // Nothing more to do if it fails: the record stays until the next write.
    let _ = session::put(&file, bytes);
    file
}
