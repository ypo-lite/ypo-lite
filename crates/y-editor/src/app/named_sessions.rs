//! Named sessions: a set of files saved under a name, to load in place of the
//! tabs there are. The palette's card lists them and takes a new name.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use windows::core::{PCWSTR, w};
use y_core::window;

use super::App;
use super::palette_window::Card;
use super::session_window::tab_of_document;
use crate::commands::{Command, TYPED_NAME};
use crate::palette::{List, Row};
use crate::session::{self, Session, Store};

/// What the card that is open was opened for, with the names it lists.
pub(super) enum Purpose {
    Save(Vec<String>),
    Load(Vec<String>),
    Rename(Vec<String>),
    /// The new name of this one.
    RenameTo(String),
    Delete(Vec<String>),
}

impl App {
    /// The card of one of the four commands.
    pub(super) fn open_sessions(&mut self, hwnd: HWND, command: Command) {
        self.close_palette(hwnd);
        let Some(store) = self.named_store() else {
            return;
        };
        let names: Vec<String> = store.named.iter().map(|s| s.name.clone()).collect();
        if names.is_empty() && command != Command::SessionSave {
            self.notice = Some("No session is saved yet".to_string());
            return;
        }
        let listed = names.clone();
        match command {
            Command::SessionSave => {
                let cue = w!("Name the session, or choose one to replace");
                self.ask_session(hwnd, listed, cue, Some("Save as"), Purpose::Save(names));
            }
            Command::SessionLoad => {
                self.ask_session(
                    hwnd,
                    listed,
                    w!("Load a session"),
                    None,
                    Purpose::Load(names),
                );
            }
            Command::SessionRename => {
                let cue = w!("Rename which session?");
                self.ask_session(hwnd, listed, cue, None, Purpose::Rename(names));
            }
            _ => {
                let cue = w!("Delete which session?");
                self.ask_session(hwnd, listed, cue, None, Purpose::Delete(names));
            }
        }
    }

    fn ask_session(
        &mut self,
        hwnd: HWND,
        names: Vec<String>,
        cue: PCWSTR,
        verb: Option<&'static str>,
        purpose: Purpose,
    ) {
        let rows = names
            .into_iter()
            .enumerate()
            .map(|(n, title)| Row::new(Command::SessionPick(n as u32), title))
            .collect();
        let mut list = List::new(rows, Vec::new());
        if let Some(verb) = verb {
            list.offer(verb, Command::SessionPick(TYPED_NAME));
        }
        let card = Card {
            opener: None,
            cue,
            none: "No session matches",
            typed: self.sessions.typed.clone(),
        };
        match self.open_card(hwnd, list, card) {
            Ok(()) => self.sessions.purpose = Some(purpose),
            Err(error) => self.notice = Some(format!("Cannot list the sessions: {error}")),
        }
    }

    /// The card chose the `n`th name, or the one typed.
    pub(super) fn on_session_pick(&mut self, hwnd: HWND, n: u32) {
        let Some(purpose) = self.sessions.purpose.take() else {
            return;
        };
        let typed = self.sessions.typed.take();
        let named = |names: &[String]| match n {
            TYPED_NAME => Some(typed.clone()).filter(|t| !t.is_empty()),
            _ => names.get(n as usize).cloned(),
        };
        match purpose {
            Purpose::Save(names) => {
                if let Some(name) = named(&names) {
                    self.save_session(name);
                }
            }
            Purpose::Load(names) => {
                if let Some(name) = named(&names) {
                    self.load_session(hwnd, &name);
                }
            }
            Purpose::Rename(names) => {
                if let Some(old) = named(&names) {
                    let cue = w!("The new name");
                    let rename = Purpose::RenameTo(old);
                    self.ask_session(hwnd, Vec::new(), cue, Some("Rename to"), rename);
                }
            }
            Purpose::RenameTo(old) => {
                if let Some(new) = named(&[]) {
                    self.change_sessions(|store| rename(store, &old, &new));
                }
            }
            Purpose::Delete(names) => {
                if let Some(name) = named(&names) {
                    self.change_sessions(|store| {
                        store.named.retain(|s| s.name != name);
                        Ok(format!("Session {name} deleted"))
                    });
                }
            }
        }
        window::invalidate(hwnd, None);
    }

    fn named_store(&mut self) -> Option<Store> {
        // The worker writes the same file.
        self.settle();
        Store::load(&session::path())
            .map_err(|error| self.notice = Some(format!("Sessions: {error}")))
            .ok()
    }

    /// Reads the sessions, lets `change` at them, writes them, and says what
    /// it says.
    fn change_sessions(&mut self, change: impl FnOnce(&mut Store) -> Result<String, String>) {
        let Some(mut store) = self.named_store() else {
            return;
        };
        self.notice = Some(match change(&mut store) {
            Ok(said) => match store.save(&session::path()) {
                Ok(()) => said,
                Err(error) => format!("Sessions not written: {error}"),
            },
            Err(refused) => refused,
        });
    }

    fn save_session(&mut self, name: String) {
        let mut tabs = Vec::new();
        let (mut active, mut left_out) = (0, 0);
        for (index, document) in self.documents.iter_mut().enumerate() {
            if document.file().is_none() {
                left_out += 1;
                continue;
            }
            if index == self.active {
                active = tabs.len();
            }
            tabs.extend(tab_of_document(document));
        }
        if tabs.is_empty() {
            self.notice = Some("No file is open: there is nothing to save".to_string());
            return;
        }
        let count = tabs.len();
        self.change_sessions(move |store| {
            let saved = Session {
                name: name.clone(),
                tabs,
                active,
            };
            match store.named.iter_mut().find(|s| s.name == name) {
                Some(old) => *old = saved,
                None => store.named.push(saved),
            }
            let without = match left_out {
                0 => "",
                _ => " (documents with no file are not in it)",
            };
            Ok(format!("Session {name} saved: {count} files{without}"))
        });
    }

    /// Closes every tab, asking about unsaved changes, then opens those of
    /// the session.
    fn load_session(&mut self, hwnd: HWND, name: &str) {
        let Some(store) = self.named_store() else {
            return;
        };
        let Some(session) = store.named.into_iter().find(|s| s.name == name) else {
            return;
        };
        if !session
            .tabs
            .iter()
            .any(|t| t.path.as_deref().is_some_and(Path::is_file))
        {
            self.notice = Some(format!("None of the files of {name} is there"));
            return;
        }
        self.sessions.loading = Some(session);
        let ids = self
            .documents
            .iter()
            .filter(|d| !d.fixed)
            .map(|d| d.id)
            .collect();
        self.leave_tab(hwnd);
        self.close_many(hwnd, ids, true);
    }

    /// The tabs are closed: the session's are opened.
    pub(super) fn finish_loading(&mut self, hwnd: HWND) {
        let Some(session) = self.sessions.loading.take() else {
            return;
        };
        // Those of the session before are not part of this one.
        self.sessions.away.clear();
        // What "close all" left in their place.
        let placeholder = self.only_untouched().then(|| self.documents[0].id);
        let mut shown = None;
        for (place, tab) in session.tabs.iter().enumerate() {
            let there = tab.path.as_deref().is_some_and(Path::is_file);
            if there && self.restore_tab(tab) && place == session.active {
                shown = self.documents.last().map(|d| d.id);
            }
        }
        if let Some(id) = placeholder
            && self.documents.len() > 1
        {
            self.documents.retain(|d| d.id != id);
        }
        self.active = shown.and_then(|id| self.index_of(id)).unwrap_or(0);
        self.notice = Some(format!("Session {} loaded", session.name));
        self.after_tabs_changed(hwnd);
    }
}

fn rename(store: &mut Store, old: &str, new: &str) -> Result<String, String> {
    if old != new && store.named.iter().any(|s| s.name == new) {
        return Err(format!("A session is called {new} already"));
    }
    let session = store.named.iter_mut().find(|s| s.name == old);
    let session = session.ok_or_else(|| format!("No session is called {old}"))?;
    session.name = new.to_string();
    Ok(format!("Session {old} is now {new}"))
}
