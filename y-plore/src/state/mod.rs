//! The app's own state (phase 4, `docs/design/phase-4-plan.md`, D7): what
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
            "place" => {
                if let Some(window) = window {
                    window.place = parse_place(value);
                }
            }
            "active" => {
                if let Some(window) = window {
                    window.active = value.parse().unwrap_or(0);
                }
            }
            "sidebar" => {
                if let Some(window) = window {
                    let (width, rest) = value.split_once(' ').unwrap_or((value, "shown"));
                    let mut words = rest.split(' ');
                    window.pane = Pane {
                        shown: words.next() != Some("hidden"),
                        width: width.parse().unwrap_or(Pane::default().width),
                        folders: words.any(|word| word == "folders"),
                        ..window.pane
                    };
                }
            }
            "gitpanel" => {
                if let Some(window) = window {
                    let (width, rest) = value.split_once(' ').unwrap_or((value, "hidden"));
                    window.pane.git_shown = rest == "shown";
                    window.pane.git_width = width.parse().unwrap_or(Pane::default().git_width);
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
    let tidy = |windows: &mut Vec<WindowState>| {
        windows.retain(|w| !w.tabs.is_empty());
        for window in windows {
            number_read(&mut window.tabs);
            if window.active >= window.tabs.len() {
                window.active = 0;
            }
        }
    };
    for session in std::iter::once(&mut state.session).chain(state.previous.iter_mut()) {
        tidy(&mut session.windows);
        tidy(&mut session.closed);
    }
    state.previous.retain(|s| !s.is_empty());
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::SortKey;
    use crate::model::Tab;
    use crate::model::tabs::ViewMemory;
    use crate::tree::Branch;

    pub(crate) fn entry(path: &str, pinned: bool) -> Entry {
        Entry {
            pinned,
            ..Entry::new(Tab::new(path))
        }
    }

    pub(crate) fn window(tabs: Vec<Entry>, active: usize) -> WindowState {
        WindowState {
            place: Some(Place {
                x: -8,
                y: 10,
                w: 900,
                h: 600,
                maximized: false,
            }),
            active,
            tabs,
            pane: Pane {
                shown: false,
                width: 300,
                folders: true,
                ..Pane::default()
            },
        }
    }

    fn sample() -> State {
        let rich = Entry {
            id: 0,
            tab: Tab::with_history(
                r"C:\Users\me\Documents",
                vec![r"C:\Users\me".into()],
                vec![r"C:\Users\me\Documents\old".into()],
                (SortKey::Modified, true),
            ),
            memory: ViewMemory {
                selected: vec!["notes.md".into(), "a b.txt".into()],
                top: Some(12),
                filter: String::new(),
            },
            tree: TabTree {
                open: vec![
                    Branch {
                        root: r"C:\".into(),
                        path: r"C:\Dev\a b".into(),
                    },
                    Branch {
                        root: r"C:\Users\me".into(),
                        path: r"C:\Users\me\x".into(),
                    },
                ],
                folded: None,
            },
            pinned: false,
            second: None,
            split: crate::model::tabs::DEFAULT_SPLIT,
            second_off: false,
        };
        let mut maximized = window(vec![entry(r"D:\", true), rich], 1);
        maximized.place = Some(Place {
            x: 0,
            y: 0,
            w: 1200,
            h: 800,
            maximized: true,
        });
        let older = |path: &str, ended: u64| Session {
            windows: vec![WindowState {
                place: None,
                active: 0,
                tabs: vec![entry(path, false)],
                pane: Pane::default(),
            }],
            closed: Vec::new(),
            ended: Some(ended),
            shelf: vec![format!(r"{path}\shelved")],
        };
        State {
            session: Session {
                windows: vec![window(vec![entry(r"C:\Dev", false)], 0), maximized],
                closed: vec![window(
                    vec![entry(r"F:\gone", false), entry(r"F:\too", false)],
                    1,
                )],
                ended: Some(1_795_625_400),
                shelf: vec![r"C:\Dev\ypo-lite".into(), r"\\server\share\a b".into()],
            },
            previous: vec![older(r"E:\", 1_795_539_000), older(r"G:\", 1_795_400_000)],
            recent: vec![r"C:\Dev\ypo-lite".into(), r"\\server\share\a b".into()],
            hidden_columns: vec!["git".into(), "size".into()],
        }
    }

    #[test]
    fn the_state_reads_back_as_it_was_written() {
        let state = sample();
        assert_eq!(decode(&encode(&state)), Ok(state));
        let empty = State::default();
        assert_eq!(decode(&encode(&empty)), Ok(empty));
    }

    #[test]
    fn the_open_folders_of_the_tree_can_be_left_out() {
        let mut state = sample();
        assert!(encode(&state).contains("\nopen C:\\\tC:\\Dev\\a b\n"));
        state.session.drop_trees();
        assert!(!encode(&state).contains("\nopen "));
    }

    #[test]
    fn what_is_not_a_state_file_is_refused() {
        assert!(decode("").is_err());
        assert!(decode("y-plore tabs 1\nx 0\n").is_err());
        let newer = decode("y-plore state 9\nsession\n").unwrap_err();
        assert!(newer.contains("another version"), "{newer}");
    }

    #[test]
    fn unknown_lines_are_skipped_and_wrong_ones_tidied() {
        let text = "y-plore state 1\nsession\nshelf C:\\x\nwindow\nplace 1 2 zero 4\nactive 5\n\
                    tab\nat C:\\a\nwindow\nactive 0\nclosed\nprevious\nwindow\n";
        let state = decode(text).unwrap();
        assert_eq!(
            state.session.windows.len(),
            1,
            "a window without a tab is left out"
        );
        assert!(state.session.closed.is_empty(), "a closed one too");
        let window = &state.session.windows[0];
        assert_eq!(window.place, None, "a place that is not numbers");
        assert_eq!(window.active, 0, "an active tab out of range");
        assert_eq!(window.tabs[0].tab.location(), r"C:\a");
        assert!(
            state.previous.is_empty(),
            "a previous session without a window"
        );
        assert_eq!(
            window.pane,
            Pane::default(),
            "no sidebar line: the default one"
        );
        let text = "y-plore state 1\nsession\nwindow\nsidebar 260 hidden\ntab\nat C:\\a\n\
                    window\nsidebar wide\ntab\nat C:\\b\n";
        let state = decode(text).unwrap();
        assert_eq!(
            state.session.windows[0].pane,
            Pane {
                shown: false,
                width: 260,
                folders: false,
                ..Pane::default()
            }
        );
        assert_eq!(
            state.session.windows[1].pane,
            Pane::default(),
            "a width that is not a number"
        );
    }

    #[test]
    fn the_sidebars_view_is_kept_with_its_width_and_whether_it_is_shown() {
        let text = "y-plore state 1\nsession\nwindow\nsidebar 240 shown folders\ntab\nat C:\\a\n\
                    window\nsidebar 240 hidden folders\ntab\nat C:\\b\n\
                    window\nsidebar 240 shown\ntab\nat C:\\c\n";
        let state = decode(text).unwrap();
        let panes: Vec<Pane> = state.session.windows.iter().map(|w| w.pane).collect();
        assert_eq!(
            panes[0],
            Pane {
                shown: true,
                width: 240,
                folders: true,
                ..Pane::default()
            },
            "the Folders view"
        );
        assert_eq!(
            panes[1],
            Pane {
                shown: false,
                width: 240,
                folders: true,
                ..Pane::default()
            },
            "hidden, still on it"
        );
        assert_eq!(
            panes[2],
            Pane {
                shown: true,
                width: 240,
                folders: false,
                ..Pane::default()
            },
            "the Places, as before"
        );
    }

    #[test]
    fn the_git_panel_is_kept_for_each_window() {
        let text = "y-plore state 1\nsession\nwindow\nsidebar 240 hidden\ngitpanel 420 shown\n\
                    tab\nat C:\\a\nwindow\ngitpanel 200 hidden\nsidebar 240 shown\ntab\nat C:\\b\n";
        let state = decode(text).unwrap();
        let panes: Vec<(bool, u16, bool)> = state
            .session
            .windows
            .iter()
            .map(|w| (w.pane.git_shown, w.pane.git_width, w.pane.shown))
            .collect();
        assert_eq!(panes, [(true, 420, false), (false, 200, true)]);
        assert_eq!(decode(&encode(&state)).unwrap(), state);
    }

    #[test]
    fn pinned_restores_the_pinned_tabs_in_their_windows() {
        let session = sample().session;
        let pinned = session.restored(Restore::Pinned);
        assert_eq!(
            pinned.windows.len(),
            1,
            "the window without a pinned tab is left out"
        );
        assert_eq!(pinned.windows[0].tabs.len(), 1);
        assert_eq!(pinned.windows[0].tabs[0].tab.location(), r"D:\");
        assert_eq!(pinned.windows[0].active, 0, "the active tab was not pinned");
        assert_eq!(session.restored(Restore::Yes).windows, session.windows);
        assert!(
            session.restored(Restore::Yes).closed.is_empty(),
            "closed windows are not opened"
        );
        assert!(session.restored(Restore::No).is_empty());
    }

    #[test]
    fn the_shelf_comes_back_with_yes_and_pinned_and_not_with_no() {
        let session = sample().session;
        assert_eq!(session.shelf.len(), 2);
        assert_eq!(session.restored(Restore::Yes).shelf, session.shelf);
        assert_eq!(
            session.restored(Restore::Pinned).shelf,
            session.shelf,
            "D2: the pinned tabs and the shelf"
        );
        assert!(session.restored(Restore::No).shelf.is_empty());
    }

    #[test]
    fn the_shelf_goes_on_with_what_is_restored_and_the_old_one_is_kept_as_previous() {
        let state = sample();
        let (open, kept) = at_start(state.clone(), Restore::Yes, false);
        assert_eq!(open.shelf, state.session.shelf);
        assert_eq!(kept.session.shelf, state.session.shelf, "the new session");
        assert_eq!(kept.previous[0].shelf, state.session.shelf);

        // Not restored: the new session has none, the old one keeps its own.
        for (restore, folder_given) in [(Restore::No, false), (Restore::Yes, true)] {
            let (open, kept) = at_start(state.clone(), restore, folder_given);
            assert!(open.shelf.is_empty());
            assert!(kept.session.shelf.is_empty(), "gone with the session");
            assert_eq!(kept.previous[0].shelf, state.session.shelf);
        }
    }

    #[test]
    fn a_shelf_line_twice_is_read_once_and_each_session_has_its_own() {
        let text = "y-plore state 1\nsession\nshelf C:\\a\nshelf c:\\A\nshelf\nshelf C:\\b\n\
                    window\ntab\nat C:\\x\nprevious\nshelf D:\\p\nwindow\ntab\nat C:\\y\n";
        let state = decode(text).unwrap();
        assert_eq!(state.session.shelf, [r"C:\a", r"C:\b"]);
        assert_eq!(state.previous[0].shelf, [r"D:\p"]);
    }

    #[test]
    fn restored_whole_the_session_goes_on_and_is_kept_as_previous_too() {
        let state = sample();
        let (open, kept) = at_start(state.clone(), Restore::Yes, false);
        assert_eq!(open.windows, state.session.windows);
        assert!(
            kept.session.is_empty(),
            "its windows come back as they report"
        );
        assert_eq!(
            kept.session.closed, state.session.closed,
            "its closed windows stay"
        );
        assert_eq!(kept.previous.len(), 3);
        assert_eq!(kept.previous[0].windows, state.session.windows);
        assert_eq!(kept.previous[1..], state.previous[..]);
        assert_eq!(
            kept.recent, state.recent,
            "the recent folders go on whatever the start"
        );
        assert_eq!(
            kept.hidden_columns, state.hidden_columns,
            "so do the hidden columns"
        );
        for (restore, folder_given) in [(Restore::No, false), (Restore::Yes, true)] {
            let (_, kept) = at_start(state.clone(), restore, folder_given);
            assert_eq!(
                kept.hidden_columns, state.hidden_columns,
                "{restore:?}, folder given: {folder_given}"
            );
        }
    }

    #[test]
    fn a_start_with_nothing_changed_does_not_repeat_the_session() {
        let state = sample();
        let (_, mut kept) = at_start(state.clone(), Restore::Yes, false);
        // The same folders are open again when the next start comes, one
        // window moved.
        kept.session.windows = state.session.windows.clone();
        kept.session.windows[0].place = None;
        kept.session.ended = Some(1_795_700_000);
        let (_, again) = at_start(kept, Restore::Yes, false);
        assert_eq!(again.previous.len(), 3, "replaced, not added");
        assert_eq!(
            again.previous[0].ended,
            Some(1_795_700_000),
            "with its new end"
        );
    }

    #[test]
    fn a_session_not_restored_whole_becomes_the_latest_previous_one() {
        let state = sample();
        let (open, kept) = at_start(state.clone(), Restore::Yes, true);
        assert!(open.is_empty(), "a folder given opens that folder only");
        assert_eq!(kept.previous.len(), 3);
        assert_eq!(kept.previous[0].windows, state.session.windows);
        assert!(
            kept.previous[0].closed.is_empty(),
            "its closed windows are not kept"
        );
        assert!(kept.session.closed.is_empty(), "a new session");

        for restore in [Restore::No, Restore::Pinned] {
            let (_, kept) = at_start(state.clone(), restore, false);
            assert_eq!(kept.previous[0].windows, state.session.windows);
        }

        let nothing = State {
            previous: state.previous.clone(),
            ..Default::default()
        };
        let (open, kept) = at_start(nothing, Restore::No, true);
        assert!(open.is_empty());
        assert_eq!(
            kept.previous, state.previous,
            "an empty session is not kept"
        );
    }

    #[test]
    fn pairs_go_through_the_state_file_and_pinned_keeps_a_pinned_owners() {
        use crate::model::tabs::{Second, TabSet};
        // a (pinned) holds b; c (pinned) shows d (not pinned); e shows f.
        let mut tabs = TabSet::new(Tab::new(r"C:\a"));
        for path in [r"C:\b", r"C:\c", r"C:\d", r"C:\e", r"C:\f"] {
            tabs.open_last(Tab::new(path));
        }
        tabs.pair(0, 1, true);
        tabs.pair(1, 2, false);
        tabs.pair(3, 4, false);
        tabs.pin(0);
        tabs.pin(1);
        let state = State {
            session: Session {
                windows: vec![window(tabs.entries().to_vec(), 0)],
                ..Default::default()
            },
            ..Default::default()
        };
        let read = decode(&encode(&state)).unwrap();
        let restored = |restore| {
            let window = read.session.restored(restore).windows.remove(0);
            TabSet::restored(window.tabs, window.active).unwrap()
        };
        let whole = restored(Restore::Yes);
        let partner = |set: &TabSet, i: usize| set.partner(i).map(|p| p.tab.location().to_string());
        assert_eq!(partner(&whole, 0).as_deref(), Some(r"C:\b"));
        assert_eq!(partner(&whole, 1).as_deref(), Some(r"C:\d"));
        assert_eq!(partner(&whole, 3).as_deref(), Some(r"C:\f"));
        assert!(matches!(whole.entries()[0].second, Some(Second::Inside(_))));
        // Pinned: a with b; c without d, which is not pinned.
        let pinned = restored(Restore::Pinned);
        assert_eq!(pinned.len(), 2);
        assert_eq!(partner(&pinned, 0).as_deref(), Some(r"C:\b"));
        assert_eq!(partner(&pinned, 1), None);
    }
}
