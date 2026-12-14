//! The last session: written a moment after the edits and at closing, brought
//! back at the next start, unsaved text included. Only the first window
//! keeps it: two would write over each other.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use y_core::window;
use y_textedit::{BinaryView, Language, Restored, TextView};

use super::content::Content;
use super::named_sessions::Purpose;
use super::{App, Document, SESSION_MS, SESSION_TIMER};
use crate::commands::Command;
use crate::preview::split::Mode;
use crate::session::{self, COPIED, Session, Store, Tab};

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
    /// What each document's backup file holds, not to write it again.
    written: HashMap<usize, u64>,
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
    /// Something of the session changed: it is written in a moment.
    pub(super) fn session_changed(&self, hwnd: HWND) {
        if self.sessions.primary {
            window::set_timer(hwnd, SESSION_TIMER, SESSION_MS);
        }
    }

    /// Writes the tabs and the unsaved changes. `false` if they are not safe
    /// on disk: this window does not keep them, or a write failed.
    pub(super) fn write_session(&mut self) -> bool {
        if !self.sessions.primary || self.sessions.broken {
            return false;
        }
        match self.try_write_session() {
            Ok(()) => true,
            Err(error) => {
                self.notice = Some(format!("The session is not kept: {error}"));
                false
            }
        }
    }

    fn try_write_session(&mut self) -> io::Result<()> {
        let folder = session::backup_folder();
        let mut used = HashSet::new();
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
                let record = view.backup();
                let mut hasher = DefaultHasher::new();
                record.hash(&mut hasher);
                let hash = hasher.finish();
                let file = session::changes_file(&folder, key);
                if self.sessions.written.get(&id) != Some(&hash) || !file.is_file() {
                    session::put(&file, &record)?;
                    self.sessions.written.insert(id, hash);
                }
                // The file's bytes, for the day it is changed or removed.
                if let Some((content, len, time)) = view.original()
                    && std::fs::metadata(&content).is_ok_and(|m| m.len() <= COPIED)
                {
                    let copy = session::copy_file(&folder, key, (len, time));
                    if !copy.is_file() {
                        session::put(&copy, &std::fs::read(&content)?)?;
                    }
                }
                if let Some(of) = TextView::original_of(&record) {
                    used.insert(session::copy_file(&folder, key, of));
                }
                used.insert(file);
                tab.backup = Some(key);
            }
            tabs.push(tab);
        }
        let last = Session {
            name: String::new(),
            tabs,
            active,
        };
        self.put_last(last)?;
        session::clean(&folder, &used);
        Ok(())
    }

    /// Replaces the last session in the file, the named ones kept.
    fn put_last(&mut self, last: Session) -> io::Result<()> {
        let file = session::path();
        let mut store = Store::load(&file)?;
        store.last = last;
        store.save(&file)
    }

    /// The window closes and was asked about every change: nothing is to come
    /// back.
    pub(super) fn forget_session(&mut self) {
        if !self.sessions.primary || self.sessions.broken {
            return;
        }
        match self.put_last(Session::default()) {
            Ok(()) => session::clean(&session::backup_folder(), &HashSet::new()),
            Err(error) => self.notice = Some(format!("The session is not cleared: {error}")),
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
            }
        }
        self.active = shown.min(self.documents.len().saturating_sub(1));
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
        let record = std::fs::read(&file).unwrap_or_default();
        let copy = TextView::original_of(&record)
            .map(|of| session::copy_file(folder, key, of))
            .filter(|copy| copy.is_file());
        match TextView::restore(tab.path.as_deref(), &record, copy.as_deref()) {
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
