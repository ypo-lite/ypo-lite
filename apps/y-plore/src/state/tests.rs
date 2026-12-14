use super::*;
use crate::listing::SortKey;
use crate::model::Tab;
use crate::model::history::ViewMemory;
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
        split: crate::model::history::DEFAULT_SPLIT,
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
    use crate::model::history::{Second, TabSet};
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
