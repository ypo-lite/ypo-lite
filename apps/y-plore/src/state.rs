//! The app's own state (phase 4, `docs/design/sidebar-and-state.md`, D7): what
//! the session holds, kept in `y-plore-state.txt` next to the `y-plore.xml`
//! in use, so a portable copy keeps its state with it. Ours to write, not
//! meant to be edited: plain lines, `key value`, a version in the first line.
//!
//! ```text
//! y-plore state 1
//! recent C:\Dev\ypo-lite
//! recent D:\Photos
//! hide-column size
//! session
//! ended 1795625400
//! shelf C:\Dev\ypo-lite
//! shelf D:\Photos
//! window
//! place 120 80 1100 700 max
//! active 1
//! sidebar 220 shown
//! tab
//! pinned
//! sort name asc
//! at C:\Dev
//! tab
//! back C:\Users\me
//! sort modified desc
//! folders mixed
//! selected notes.md
//! top 12
//! open C:\<TAB>C:\Dev\ypo-lite
//! at C:\Users\me\Documents
//! closed
//! active 0
//! tab
//! at D:\
//! previous
//! ended 1795539000
//! window
//! …
//! ```
//!
//! `recent` are the recent folders, the latest first (see `recent`); `hide-column` a column of the file list the user hid (`git`,
//! `modified`, `size`; the header's menu), for every window, kept whatever the
//! start;
//! `session` is what is open; `closed` a window closed in it (to be
//! reopened), the latest first; each `previous` an earlier session (to be
//! brought back), the latest first; `ended` when a session last changed
//! (seconds since 1970, UTC); `shelf` a folder of the session's shelf, in
//! order (see `shelf`; a previous session keeps its own). A tab's lines are
//! those of the tabs carried between windows (`model::tabs::write_entry`);
//! the `open` ones (a folder open in the tree: its root, then it) are written
//! with `<session tree="yes">` only ([`Session::drop_trees`]).
//! Lines that are not known are skipped, so what later slices add does not
//! break an older build (and the `look` lines of earlier builds are dropped:
//! the looks are in `y-plore-folders.xml`).
//!
//! This module has no disk and no window (unit tested): `history` keeps the
//! sessions and closed windows and names them for the menu, `store` reads
//! and writes the file.

pub mod history;
pub mod recent;
pub mod shelf;
pub mod store;

use crate::model::tabs::{Entry, EntryReader, TabLine, number_read, write_entries};
use crate::settings::Restore;
use crate::tree::TabTree;

pub const FILE_NAME: &str = "y-plore-state.txt";
const HEADER: &str = "y-plore state 1";

/// Where a window was: its rectangle on the screen when neither maximized
/// nor minimized (pixels, as `GetWindowRect` gives it), and whether it was
/// maximized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximized: bool,
}

/// A window's sidebar: shown or not, and its width in device-independent
/// pixels (so it keeps its look on another DPI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pane {
    pub shown: bool,
    pub width: u16,
    /// The Folders view (the folder tree) is the one shown, not the Places.
    pub folders: bool,
    /// The git panel, at the right: whether it is open, and its width.
    pub git_shown: bool,
    pub git_width: u16,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            shown: true,
            width: 220,
            folders: false,
            git_shown: false,
            git_width: 300,
        }
    }
}

/// One window of the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowState {
    /// `None`: the system places it.
    pub place: Option<Place>,
    /// The tab shown.
    pub active: usize,
    pub tabs: Vec<Entry>,
    /// Its sidebar.
    pub pane: Pane,
}

/// The windows of a session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    /// The windows open, the most recently active last (it is opened last,
    /// so it comes out on top).
    pub windows: Vec<WindowState>,
    /// The windows closed while others stayed, the latest first.
    pub closed: Vec<WindowState>,
    /// When it last changed: seconds since 1970 (UTC).
    pub ended: Option<u64>,
    /// The shelf, in order (see [`shelf`]).
    pub shelf: Vec<String>,
}

/// Everything in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// What is open, or what was open when the last window closed.
    pub session: Session,
    /// The sessions before that were not brought back whole, the latest
    /// first (see [`at_start`] and [`history`]).
    pub previous: Vec<Session>,
    /// The recent folders, the latest first (see [`recent`]).
    pub recent: Vec<String>,
    /// The columns of the file list the user hid, by their word (`size`): one
    /// choice for every window, never per folder; kept whatever the start.
    pub hidden_columns: Vec<String>,
}

impl Session {
    /// Forgets what every tab had open in the folder tree: what is written
    /// without `<session tree="yes">`.
    pub fn drop_trees(&mut self) {
        for window in self.windows.iter_mut().chain(&mut self.closed) {
            for tab in &mut window.tabs {
                tab.tree = TabTree::default();
            }
        }
    }

    /// No window: nothing to bring back.
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// What `restore` brings back of it: everything, the pinned tabs only
    /// (a window without one is left out), or nothing. Its closed windows
    /// are not windows to open. The shelf comes back with `Yes` and
    /// `Pinned` (D2: "and the shelf"), not with `No`.
    pub fn restored(&self, restore: Restore) -> Session {
        let windows = match restore {
            Restore::Yes => self.windows.clone(),
            Restore::No => Vec::new(),
            Restore::Pinned => self
                .windows
                .iter()
                .filter_map(|window| {
                    let tabs: Vec<Entry> =
                        window.tabs.iter().filter(|e| e.pinned).cloned().collect();
                    let active = if window.active < tabs.len() {
                        window.active
                    } else {
                        0
                    };
                    (!tabs.is_empty()).then_some(WindowState {
                        place: window.place,
                        active,
                        tabs,
                        pane: window.pane,
                    })
                })
                .collect(),
        };
        let shelf = match restore {
            Restore::No => Vec::new(),
            Restore::Yes | Restore::Pinned => self.shelf.clone(),
        };
        Session {
            windows,
            shelf,
            ..Default::default()
        }
    }
}

/// What a start opens, from the state read and how it was started: the
/// windows to open (none: a fresh window), and the state the new session
/// starts from (its windows are added as they report).
///
/// The last session is always kept as the latest previous one, to be
/// brought back from the menu, even when restored whole (user, 2026-11-25:
/// with one process, few starts would add one otherwise; the latest then
/// repeats what is open). Restored whole, it also goes on: its closed
/// windows stay. Otherwise (a folder given, `restore` `"pinned"` or
/// `"no"`) a new session starts.
pub fn at_start(state: State, restore: Restore, folder_given: bool) -> (Session, State) {
    let State {
        session,
        mut previous,
        recent,
        hidden_columns,
    } = state;
    let open = if folder_given {
        Session::default()
    } else {
        session.restored(restore)
    };
    let whole = !folder_given && restore == Restore::Yes;
    // The shelf goes on with what is restored (nothing when a folder is
    // given or `restore="no"`); the old session keeps its own as a previous
    // one.
    let mut next = Session {
        shelf: open.shelf.clone(),
        ..Default::default()
    };
    if whole {
        next.closed = session.closed.clone();
    }
    history::push_previous(&mut previous, session);
    (
        open,
        State {
            session: next,
            previous,
            recent,
            hidden_columns,
        },
    )
}

/// The text of the file.
pub fn encode(state: &State) -> String {
    let mut out = format!("{HEADER}\n");
    for folder in &state.recent {
        out.push_str(&format!("recent {folder}\n"));
    }
    for column in &state.hidden_columns {
        out.push_str(&format!("hide-column {column}\n"));
    }
    write_session(&mut out, "session", &state.session);
    for previous in &state.previous {
        write_session(&mut out, "previous", previous);
    }
    out
}

fn write_session(out: &mut String, name: &str, session: &Session) {
    out.push_str(name);
    out.push('\n');
    if let Some(ended) = session.ended {
        out.push_str(&format!("ended {ended}\n"));
    }
    for folder in &session.shelf {
        out.push_str(&format!("shelf {folder}\n"));
    }
    for window in &session.windows {
        write_window(out, "window", window);
    }
    for window in &session.closed {
        write_window(out, "closed", window);
    }
}

fn write_window(out: &mut String, name: &str, window: &WindowState) {
    out.push_str(name);
    out.push('\n');
    if let Some(p) = window.place {
        out.push_str(&format!(
            "place {} {} {} {}{}\n",
            p.x,
            p.y,
            p.w,
            p.h,
            if p.maximized { " max" } else { "" }
        ));
    }
    out.push_str(&format!("active {}\n", window.active));
    let pane = window.pane;
    out.push_str(&format!(
        "sidebar {} {}{}\n",
        pane.width,
        if pane.shown { "shown" } else { "hidden" },
        if pane.folders { " folders" } else { "" }
    ));
    // Only once it is not as it starts.
    let unused = Pane::default();
    if (pane.git_shown, pane.git_width) != (unused.git_shown, unused.git_width) {
        out.push_str(&format!(
            "gitpanel {} {}\n",
            pane.git_width,
            if pane.git_shown { "shown" } else { "hidden" }
        ));
    }
    write_entries(out, &window.tabs);
}

fn parse_place(value: &str) -> Option<Place> {
    let mut parts = value.split(' ');
    let mut number = || parts.next()?.parse::<i32>().ok();
    let (x, y, w, h) = (number()?, number()?, number()?, number()?);
    let maximized = value.ends_with(" max");
    (w > 0 && h > 0).then_some(Place {
        x,
        y,
        w,
        h,
        maximized,
    })
}

/// What [`encode`] wrote. An error if it is not a state file of this
/// version; lines not known are skipped, a window without a tab is left
/// out (and a previous session without a window), an active tab out of
/// range is the first.
pub fn decode(text: &str) -> Result<State, String> {
    let mut lines = text.lines();
    match lines.next() {
        Some(HEADER) => {}
        Some(other) if other.starts_with("y-plore state ") => {
            return Err(format!("written by another version ({other})"));
        }
        _ => return Err("not a y-plore state file".into()),
    }
    let mut state = State::default();
    // Which session is being read: false the current one, true the latest
    // previous one; and whether its last window is a closed one.
    let mut in_previous = false;
    let mut in_closed = false;
    let mut reader = EntryReader::default();
    for line in lines {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "recent" if !value.is_empty() => {
                state.recent.push(value.to_string());
                continue;
            }
            "hide-column" if !value.is_empty() => {
                state.hidden_columns.push(value.to_string());
                continue;
            }
            "session" => {
                in_previous = false;
                continue;
            }
            "previous" => {
                in_previous = true;
                state.previous.push(Session::default());
                continue;
            }
            _ => {}
        }
        let session = match (in_previous, state.previous.last_mut()) {
            (true, Some(previous)) => previous,
            _ => &mut state.session,
        };
        let window = if in_closed {
            session.closed.last_mut()
        } else {
            session.windows.last_mut()
        };
        match key {
            "ended" => session.ended = value.parse().ok(),
            "shelf" => {
                shelf::put(&mut session.shelf, value);
            }
            "window" | "closed" => {
                in_closed = key == "closed";
                let window = WindowState {
                    place: None,
                    active: 0,
                    tabs: Vec::new(),
                    pane: Pane::default(),
                };
                if in_closed {
                    session.closed.push(window);
                } else {
                    session.windows.push(window);
                }
            }
            "place" | "active" | "sidebar" | "gitpanel" => {
                if let Some(window) = window {
                    window_line(window, key, value);
                }
            }
            _ => {
                if let TabLine::Done(entry) = reader.line(key, value)
                    && let Some(window) = window
                {
                    window.tabs.push(*entry);
                }
            }
        }
    }
    for session in std::iter::once(&mut state.session).chain(state.previous.iter_mut()) {
        tidy(&mut session.windows);
        tidy(&mut session.closed);
    }
    state.previous.retain(|s| !s.is_empty());
    Ok(state)
}

/// A line about the window being read (`key` `value`): its place, its active
/// tab, its sidebar, its git panel.
fn window_line(window: &mut WindowState, key: &str, value: &str) {
    match key {
        "place" => window.place = parse_place(value),
        "active" => window.active = value.parse().unwrap_or(0),
        "sidebar" => {
            let (width, rest) = value.split_once(' ').unwrap_or((value, "shown"));
            let mut words = rest.split(' ');
            window.pane = Pane {
                shown: words.next() != Some("hidden"),
                width: width.parse().unwrap_or(Pane::default().width),
                folders: words.any(|word| word == "folders"),
                ..window.pane
            };
        }
        _ => {
            let (width, rest) = value.split_once(' ').unwrap_or((value, "hidden"));
            window.pane.git_shown = rest == "shown";
            window.pane.git_width = width.parse().unwrap_or(Pane::default().git_width);
        }
    }
}

/// The windows read, tidied: none without tabs, the tabs numbered, an active
/// tab that is one of them.
fn tidy(windows: &mut Vec<WindowState>) {
    windows.retain(|w| !w.tabs.is_empty());
    for window in windows {
        number_read(&mut window.tabs);
        if window.active >= window.tabs.len() {
            window.active = 0;
        }
    }
}

#[cfg(test)]
mod tests;
