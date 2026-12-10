use super::*;
use crate::config;
use crate::search::actions;
use crate::variables::Variable;

fn index() -> Index {
    let mut builtins: Vec<Variable> = Vec::new();
    let tree = config::load_str(
        r#"<y-pop><group name="Work">
            <app name="Outlook" exe="outlook.exe"/>
            <app name="Open Utility Tool" exe="tool.exe"/>
            <app name="Notes" exe="notes.exe"/>
            <app name="Notepad" exe="notepad.exe"/>
            <app name="Note Taker" exe="taker.exe"/>
            <app name="Notable" exe="notable.exe"/>
            <app name="Notion" exe="notion.exe"/>
            <app name="Nothing" exe="nothing.exe"/>
            <app name="Elevated" exe="elevated.exe" elevate="true"/>
            <app name="Plain Program" exe="plain.exe"/>
            <group name="Servers">
                <app name="Remote Desktop" exe="mstsc.exe"/>
                <app name="Putty" exe="putty.exe"/>
            </group>
        </group></y-pop>"#,
        &mut builtins,
    )
    .unwrap();
    Index::from_tree(&tree)
}

fn state() -> State {
    State::new(ResultsLayout::Sections, ActionsConfig::default())
}

fn type_text(state: &mut State, index: &Index, text: &str) {
    for c in text.chars() {
        state.handle(index, Event::Char(c));
    }
}

fn press(state: &mut State, index: &Index, key: Key) -> Outcome {
    state.handle(index, Event::Key(key, Mods::default()))
}

fn with(ctrl: bool, shift: bool) -> Mods {
    Mods {
        ctrl,
        shift,
        alt: false,
    }
}

fn name_of(index: &Index, hit: Hit) -> &str {
    index.entries()[hit.entry as usize].name()
}

#[test]
fn typing_searches_and_selects_the_best_result() {
    let (mut state, index) = (state(), index());
    assert!(state.rows().is_empty(), "nothing typed, nothing listed");

    assert_eq!(state.handle(&index, Event::Char('o')), Outcome::Redraw);
    type_text(&mut state, &index, "ut");
    assert_eq!(state.input().text(), "out");

    let hit = state.selected_hit().expect("a result is selected");
    assert_eq!(name_of(&index, hit), "outlook");
    assert_eq!(state.rows()[0], Row::Header(Heading::TopHit));
    assert_eq!(state.selected(), Some(1), "the row after the header");
    assert_eq!(state.row_kinds()[..2], [RowKind::Header, RowKind::Item]);
}

#[test]
fn control_characters_are_not_typed() {
    let (mut state, index) = (state(), index());
    for c in ['\u{1}', '\r', '\u{8}', '\u{1b}', '\t'] {
        let outcome = state.handle(&index, Event::Char(c));
        // Tab and CR become spaces in a paste, but a typed one is a key.
        assert!(
            matches!(outcome, Outcome::Nothing | Outcome::Redraw),
            "{c:?}"
        );
    }
    assert!(!state.input().text().chars().any(char::is_control));
}

#[test]
fn up_and_down_walk_the_results_skipping_headers_and_stopping_at_the_ends() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");
    // Top hit + Apps group: 2 headers, 7 results.
    let results = state.rows().len() - 2;
    assert!(results >= 6);

    let top = state.selected().unwrap();
    assert_eq!(
        press(&mut state, &index, Key::Up),
        Outcome::Nothing,
        "already first"
    );
    assert_eq!(state.selected(), Some(top));

    assert_eq!(press(&mut state, &index, Key::Down), Outcome::Redraw);
    let second = state.selected().unwrap();
    assert_eq!(
        state.rows()[second - 1],
        Row::Header(Heading::Apps),
        "stepped over the second header"
    );
    for _ in 0..20 {
        press(&mut state, &index, Key::Down);
    }
    assert_eq!(
        state.selected(),
        Some(state.rows().len() - 1),
        "stops at the last"
    );
    assert_eq!(press(&mut state, &index, Key::Down), Outcome::Nothing);

    press(&mut state, &index, Key::PageUp);
    let after_page = state.selected().unwrap();
    assert!(after_page < state.rows().len() - 1);
    for _ in 0..5 {
        press(&mut state, &index, Key::PageUp);
    }
    assert_eq!(state.selected(), Some(top), "back at the first result");
}

#[test]
fn page_keys_move_by_a_page_of_results() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");
    let first = state.selected().unwrap();
    press(&mut state, &index, Key::PageDown);
    let moved = state.selected().unwrap();
    let results_between = state.rows()[first..moved]
        .iter()
        .filter(|row| matches!(row, Row::Result(_)))
        .count();
    assert_eq!(results_between, PAGE);
}

#[test]
fn enter_activates_the_selected_result() {
    let (mut state, index) = (state(), index());
    assert_eq!(
        press(&mut state, &index, Key::Enter),
        Outcome::Nothing,
        "nothing selected"
    );

    type_text(&mut state, &index, "notepad");
    let Outcome::Activate(hit, ActionId::Open) = press(&mut state, &index, Key::Enter) else {
        panic!("expected an activation")
    };
    assert_eq!(name_of(&index, hit), "notepad");
    assert_eq!(state.selected_hit(), Some(hit), "and it stays selected");
}

#[test]
fn hover_selects_results_only_and_click_activates() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");

    assert!(!state.select_row(0), "a header");
    assert!(!state.select_row(999), "out of range");
    let row = state
        .rows()
        .iter()
        .rposition(|row| matches!(row, Row::Result(_)))
        .unwrap();
    assert!(state.select_row(row));
    assert!(!state.select_row(row), "already selected");
    assert_eq!(state.selected(), Some(row));

    let first = state
        .rows()
        .iter()
        .position(|r| matches!(r, Row::Result(_)))
        .unwrap();
    let Outcome::Activate(hit, ActionId::Open) = state.click_row(&index, first) else {
        panic!("a click on a result activates it")
    };
    assert_eq!(state.selected(), Some(first));
    assert_eq!(Some(hit), state.selected_hit());
    assert_eq!(state.click_row(&index, 0), Outcome::Nothing, "a header");
}

#[test]
fn editing_keys_search_again() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "outq");
    assert!(state.rows().is_empty(), "no match for outq");

    assert_eq!(press(&mut state, &index, Key::Backspace), Outcome::Redraw);
    assert_eq!(state.input().text(), "out");
    assert!(!state.rows().is_empty(), "and out matches again");

    press(&mut state, &index, Key::Home);
    press(&mut state, &index, Key::Delete);
    assert_eq!(state.input().text(), "ut");

    state.handle(&index, Event::Key(Key::Backspace, with(true, false)));
    assert_eq!(
        state.input().text(),
        "ut",
        "Ctrl+Backspace at the start does nothing"
    );
    press(&mut state, &index, Key::End);
    state.handle(&index, Event::Key(Key::Backspace, with(true, false)));
    assert_eq!(state.input().text(), "");
    assert!(only_prefixes(&state));
}

#[test]
fn escape_clears_the_text_then_closes() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.input().is_empty());
    assert!(only_prefixes(&state));
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Close);
}

#[test]
fn the_caret_keys_edit_the_selection_not_the_results() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "note");
    let selected = state.selected();

    state.handle(&index, Event::Key(Key::Left, with(false, true)));
    state.handle(&index, Event::Key(Key::Left, with(false, true)));
    assert_eq!(state.input().selection(), 2..4);
    assert_eq!(state.selected(), selected, "the results did not move");

    state.handle(&index, Event::Key(Key::Letter('A'), with(true, false)));
    assert_eq!(state.input().selection(), 0..4);
}

#[test]
fn copy_cut_and_paste_go_through_the_window() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "notepad");

    let ctrl = with(true, false);
    // Nothing selected in the box: Ctrl+C is not a result's action.
    assert_eq!(
        state.handle(&index, Event::Key(Key::Letter('C'), ctrl)),
        Outcome::Nothing
    );

    state.handle(&index, Event::Key(Key::Letter('A'), ctrl));
    assert_eq!(
        state.handle(&index, Event::Key(Key::Letter('C'), ctrl)),
        Outcome::Copy("notepad".into())
    );
    assert_eq!(state.input().text(), "notepad", "copy leaves it");

    assert_eq!(
        state.handle(&index, Event::Key(Key::Letter('X'), ctrl)),
        Outcome::Copy("notepad".into())
    );
    assert!(state.input().is_empty());
    assert!(only_prefixes(&state), "and the results follow");

    assert_eq!(
        state.handle(&index, Event::Key(Key::Letter('V'), ctrl)),
        Outcome::Paste
    );
    assert_eq!(
        state.handle(&index, Event::Paste("out\r\nlook".into())),
        Outcome::Redraw
    );
    assert_eq!(state.input().text(), "out  look");

    assert_eq!(
        state.handle(&index, Event::Key(Key::Letter('Q'), ctrl)),
        Outcome::Nothing
    );
}

fn names(state: &State, index: &Index) -> Vec<String> {
    state
        .rows()
        .iter()
        .filter_map(|row| match row {
            Row::Result(hit) => Some(name_of(index, *hit).to_owned()),
            _ => None,
        })
        .collect()
}

fn shift() -> Mods {
    with(false, true)
}

#[test]
fn enter_on_a_group_goes_inside_it_instead_of_acting() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    assert_eq!(name_of(&index, state.selected_hit().unwrap()), "servers");

    assert_eq!(press(&mut state, &index, Key::Enter), Outcome::Redraw);
    assert_eq!(state.scopes().len(), 1);
    assert!(state.input().is_empty(), "the text that found it is gone");
    assert_eq!(names(&state, &index), ["remote desktop", "putty"]);
    assert!(
        state.rows().iter().all(|row| matches!(row, Row::Result(_))),
        "a plain list, in file order"
    );
    assert_eq!(state.selected(), Some(0));

    // And now Enter acts on what is inside.
    let Outcome::Activate(hit, ActionId::Open) = press(&mut state, &index, Key::Enter) else {
        panic!("an app is activated")
    };
    assert_eq!(name_of(&index, hit), "remote desktop");
}

#[test]
fn tab_enters_a_group_but_does_nothing_on_an_app() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "notepad");
    assert_eq!(press(&mut state, &index, Key::Tab), Outcome::Nothing);
    assert!(state.scopes().is_empty());

    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    type_text(&mut state, &index, "servers");
    assert_eq!(press(&mut state, &index, Key::Tab), Outcome::Redraw);
    assert_eq!(state.scopes().len(), 1);
}

#[test]
fn inside_a_group_a_search_looks_only_there() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    press(&mut state, &index, Key::Tab);

    type_text(&mut state, &index, "put");
    assert_eq!(names(&state, &index), ["putty"]);
    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    type_text(&mut state, &index, "notepad");
    assert!(state.rows().is_empty(), "notepad is outside the group");
}

#[test]
fn backspace_on_an_empty_box_and_shift_tab_leave_the_group() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    press(&mut state, &index, Key::Tab);

    type_text(&mut state, &index, "pu");
    assert_eq!(press(&mut state, &index, Key::Backspace), Outcome::Redraw);
    assert_eq!(
        state.input().text(),
        "p",
        "Backspace edits while there is text"
    );
    assert_eq!(state.scopes().len(), 1);
    press(&mut state, &index, Key::Backspace);
    assert_eq!(press(&mut state, &index, Key::Backspace), Outcome::Redraw);
    assert!(
        state.scopes().is_empty(),
        "and leaves once the box is empty"
    );
    assert!(only_prefixes(&state));
    assert_eq!(
        press(&mut state, &index, Key::Backspace),
        Outcome::Nothing,
        "nothing left to take away"
    );

    type_text(&mut state, &index, "servers");
    press(&mut state, &index, Key::Tab);
    assert_eq!(
        state.handle(&index, Event::Key(Key::Tab, shift())),
        Outcome::Redraw
    );
    assert!(state.scopes().is_empty());
    assert_eq!(
        state.handle(&index, Event::Key(Key::Tab, shift())),
        Outcome::Nothing
    );
}

#[test]
fn escape_clears_the_text_then_leaves_the_group_then_closes() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    press(&mut state, &index, Key::Tab);
    type_text(&mut state, &index, "pu");

    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.input().is_empty());
    assert_eq!(state.scopes().len(), 1, "still inside");
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.scopes().is_empty());
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Close);
}

#[test]
fn groups_nest_and_each_level_lists_its_own_children() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "work");
    press(&mut state, &index, Key::Tab);
    let inside_work = names(&state, &index);
    assert!(inside_work.contains(&"servers".to_owned()));
    assert!(inside_work.contains(&"outlook".to_owned()));
    assert!(
        !inside_work.contains(&"putty".to_owned()),
        "that is one level down"
    );

    // Select the Servers group in the list and go in.
    let row = state
        .rows()
        .iter()
        .position(|row| matches!(row, Row::Result(hit) if name_of(&index, *hit) == "servers"))
        .unwrap();
    assert!(state.select_row(row));
    press(&mut state, &index, Key::Tab);
    assert_eq!(state.scopes().len(), 2);
    assert_eq!(names(&state, &index), ["remote desktop", "putty"]);

    press(&mut state, &index, Key::Backspace);
    assert_eq!(state.scopes().len(), 1);
    assert_eq!(names(&state, &index), inside_work, "back to the outer list");
}

#[test]
fn a_click_on_a_group_goes_inside_it() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    let row = state.selected().unwrap();
    assert_eq!(state.click_row(&index, row), Outcome::Redraw);
    assert_eq!(state.scopes().len(), 1);
}

fn alt() -> Mods {
    Mods {
        alt: true,
        ..Mods::default()
    }
}

/// A state whose `<actions>` is the one written in `actions_xml`.
fn state_with(actions_xml: &str) -> State {
    let mut builtins: Vec<Variable> = Vec::new();
    let tree = config::load_str(
        &format!("<y-pop><search>{actions_xml}</search></y-pop>"),
        &mut builtins,
    )
    .unwrap();
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    State::new(ResultsLayout::Sections, tree.search.unwrap().actions)
}

fn shortcut(text: &str) -> Event {
    let chord = Chord::parse(text).unwrap();
    Event::Key(chord.key, chord.mods)
}

/// The action an outcome asks for, if it asks for one.
fn done(outcome: Outcome) -> Option<ActionId> {
    match outcome {
        Outcome::Activate(_, action) => Some(action),
        _ => None,
    }
}

#[test]
fn by_default_only_enter_and_the_two_named_shortcuts_act() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");

    assert_eq!(
        done(state.handle(&index, shortcut("Enter"))),
        Some(ActionId::Open)
    );
    assert_eq!(
        done(state.handle(&index, shortcut("Ctrl+E"))),
        Some(ActionId::Edit)
    );
    assert_eq!(
        done(state.handle(&index, shortcut("Ctrl+R"))),
        Some(ActionId::Reveal)
    );

    // The shortcuts of the first cut are not bound unless asked for.
    for text in ["Ctrl+Enter", "Shift+Enter"] {
        assert_eq!(
            state.handle(&index, shortcut(text)),
            Outcome::Nothing,
            "{text}"
        );
    }
    // And Ctrl+C is the text's: with none selected it copies nothing.
    assert_eq!(
        state.handle(&index, Event::Key(Key::Letter('C'), with(true, false))),
        Outcome::Nothing
    );
}

#[test]
fn configured_shortcuts_reach_their_actions() {
    let mut state = state_with(
        r#"<actions>
            <action do="open" key="Enter"/>
            <action do="run-as-admin" key="Ctrl+Shift+Enter"/>
            <action do="show-in-folder" key="Shift+Enter"/>
            <action do="copy-path" key="Ctrl+Alt+C"/>
        </actions>"#,
    );
    let index = index();
    type_text(&mut state, &index, "plain program");

    for (text, action) in [
        ("Enter", ActionId::Open),
        ("Ctrl+Shift+Enter", ActionId::RunAsAdmin),
        ("Shift+Enter", ActionId::ShowInFolder),
        ("Ctrl+Alt+C", ActionId::CopyPath),
    ] {
        assert_eq!(
            done(state.handle(&index, shortcut(text))),
            Some(action),
            "{text}"
        );
    }
    // What the configuration does not list does not exist.
    assert_eq!(state.handle(&index, shortcut("Ctrl+E")), Outcome::Nothing);
}

#[test]
fn open_can_be_moved_off_enter() {
    let mut state = state_with(r#"<actions><action do="open" key="F2"/></actions>"#);
    let index = index();
    type_text(&mut state, &index, "plain program");
    assert_eq!(state.handle(&index, shortcut("Enter")), Outcome::Nothing);
    assert_eq!(
        done(state.handle(&index, shortcut("F2"))),
        Some(ActionId::Open)
    );
}

#[test]
fn a_shortcut_does_nothing_where_its_action_does_not_apply() {
    let mut state = state_with(
        r#"<actions>
            <action do="run-as-admin" key="Ctrl+Shift+Enter"/>
            <action do="copy-path" key="Ctrl+Alt+C"/>
        </actions>"#,
    );
    let index = index();

    type_text(&mut state, &index, "elevated"); // already elevate="true"
    assert_eq!(
        state.handle(&index, shortcut("Ctrl+Shift+Enter")),
        Outcome::Nothing
    );
    assert_eq!(
        done(state.handle(&index, shortcut("Ctrl+Alt+C"))),
        Some(ActionId::CopyPath)
    );

    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    type_text(&mut state, &index, "servers"); // a group
    assert_eq!(
        state.handle(&index, shortcut("Ctrl+Shift+Enter")),
        Outcome::Nothing
    );
    assert_eq!(
        state.handle(&index, shortcut("Ctrl+Alt+C")),
        Outcome::Nothing
    );
    assert!(
        state.scopes().is_empty(),
        "and it did not go inside the group"
    );
}

#[test]
fn the_menu_lists_what_applies_to_the_selection_with_its_shortcuts() {
    let (mut state, index) = (state(), index());
    let listed = |state: &State| -> Vec<(&'static str, Option<String>)> {
        state
            .available_actions(&index)
            .iter()
            .map(|a| (a.id.name(), a.key.map(|key| key.to_string())))
            .collect()
    };

    assert!(listed(&state).is_empty(), "nothing selected");

    type_text(&mut state, &index, "plain program");
    assert_eq!(
        listed(&state),
        [
            ("open", Some("Enter".into())),
            ("run-as-admin", None),
            ("show-in-folder", None),
            ("copy-path", None),
            ("reveal", Some("Ctrl+R".into())),
            ("edit", Some("Ctrl+E".into())),
        ]
    );

    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    type_text(&mut state, &index, "elevated");
    assert!(!listed(&state).iter().any(|(id, _)| *id == "run-as-admin"));

    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    type_text(&mut state, &index, "servers");
    assert_eq!(
        listed(&state).iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        ["open", "reveal", "edit"]
    );
}

fn menu_ids(state: &State) -> Vec<&'static str> {
    state
        .menu()
        .expect("the menu is open")
        .items
        .iter()
        .map(|a| a.id.name())
        .collect()
}

#[test]
fn the_menu_key_opens_the_menu_on_the_selected_result() {
    let (mut state, index) = (state(), index());
    assert_eq!(
        state.handle(&index, shortcut("Alt+Enter")),
        Outcome::Nothing,
        "no result, no menu"
    );

    type_text(&mut state, &index, "plain program");
    let row = state.selected().unwrap();
    assert_eq!(state.handle(&index, shortcut("Alt+Enter")), Outcome::Redraw);
    let menu = state.menu().unwrap();
    assert_eq!((menu.row, menu.selected), (row, 0));
    assert_eq!(
        menu_ids(&state),
        [
            "open",
            "run-as-admin",
            "show-in-folder",
            "copy-path",
            "reveal",
            "edit"
        ]
    );
}

#[test]
fn the_context_menu_key_and_a_right_click_open_it_too() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");

    assert_eq!(
        state.handle(&index, Event::Key(Key::ContextMenu, Mods::default())),
        Outcome::Redraw
    );
    assert!(state.menu().is_some());
    state.close_menu();

    // A right click selects the row it is on, then opens the menu there.
    let other = state
        .rows()
        .iter()
        .rposition(|row| matches!(row, Row::Result(_)))
        .unwrap();
    assert_ne!(state.selected(), Some(other));
    assert_eq!(state.open_menu_at(&index, other), Outcome::Redraw);
    assert_eq!(state.selected(), Some(other));
    assert_eq!(state.menu().unwrap().row, other);
    assert_eq!(state.open_menu_at(&index, 0), Outcome::Nothing, "a header");
}

#[test]
fn inside_the_menu_the_arrows_wrap_and_enter_chooses_the_lit_line() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");
    state.handle(&index, shortcut("Alt+Enter"));

    let lit = |state: &State| state.menu().unwrap().selected;
    state.handle(&index, Event::Key(Key::Down, Mods::default()));
    state.handle(&index, Event::Key(Key::Down, Mods::default()));
    assert_eq!(lit(&state), 2);
    state.handle(&index, Event::Key(Key::End, Mods::default()));
    assert_eq!(lit(&state), 5);
    state.handle(&index, Event::Key(Key::Down, Mods::default()));
    assert_eq!(lit(&state), 0, "wraps to the top");
    state.handle(&index, Event::Key(Key::Up, Mods::default()));
    assert_eq!(lit(&state), 5, "and to the bottom");

    state.handle(&index, Event::Key(Key::Home, Mods::default()));
    state.handle(&index, Event::Key(Key::Down, Mods::default()));
    // run-as-admin is the second line.
    assert_eq!(
        done(state.handle(&index, Event::Key(Key::Enter, Mods::default()))),
        Some(ActionId::RunAsAdmin)
    );
    assert!(state.menu().is_none(), "choosing closes it");
}

#[test]
fn a_click_on_a_line_chooses_it() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");
    state.handle(&index, shortcut("Alt+Enter"));

    assert!(state.menu_select(3));
    assert!(!state.menu_select(3), "already lit");
    assert!(!state.menu_select(99), "out of range");
    assert_eq!(done(state.menu_click(&index, 3)), Some(ActionId::CopyPath));
    assert!(state.menu().is_none());
    assert_eq!(state.menu_click(&index, 0), Outcome::Nothing, "none open");
}

#[test]
fn escape_and_the_menu_key_close_it_without_acting() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");

    state.handle(&index, shortcut("Alt+Enter"));
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.menu().is_none());
    assert_eq!(
        state.input().text(),
        "plain program",
        "the text is untouched"
    );

    state.handle(&index, shortcut("Alt+Enter"));
    assert_eq!(state.handle(&index, shortcut("Alt+Enter")), Outcome::Redraw);
    assert!(state.menu().is_none(), "the key that opened it closes it");

    state.handle(&index, shortcut("Alt+Enter"));
    state.handle(&index, Event::Key(Key::ContextMenu, Mods::default()));
    assert!(state.menu().is_none());
}

#[test]
fn an_actions_own_shortcut_works_inside_the_menu() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");
    state.handle(&index, shortcut("Alt+Enter"));

    assert_eq!(
        done(state.handle(&index, shortcut("Ctrl+E"))),
        Some(ActionId::Edit)
    );
    assert!(state.menu().is_none());

    // A shortcut of an action that is not in this menu does nothing, and
    // leaves it open.
    type_text(&mut state, &index, "");
    state.handle(&index, shortcut("Alt+Enter"));
    assert_eq!(state.handle(&index, shortcut("Ctrl+Del")), Outcome::Nothing);
    assert!(state.menu().is_some());
}

#[test]
fn typing_waits_while_the_menu_is_open() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");
    state.handle(&index, shortcut("Alt+Enter"));

    assert_eq!(state.handle(&index, Event::Char('x')), Outcome::Nothing);
    assert_eq!(
        state.handle(&index, Event::Paste("more".into())),
        Outcome::Nothing
    );
    assert_eq!(state.input().text(), "plain program");
    assert_eq!(
        state.handle(&index, Event::Key(Key::Backspace, Mods::default())),
        Outcome::Nothing
    );
}

#[test]
fn choosing_open_on_a_group_goes_inside_it() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    state.handle(&index, shortcut("Alt+Enter"));
    assert_eq!(menu_ids(&state), ["open", "reveal", "edit"]);

    assert_eq!(
        state.handle(&index, Event::Key(Key::Enter, Mods::default())),
        Outcome::Redraw
    );
    assert_eq!(state.scopes().len(), 1);
    assert!(state.menu().is_none());
}

#[test]
fn the_menu_key_is_the_configured_one() {
    assert_eq!(state().menu_key().to_string(), "Alt+Enter");
    let state = state_with(r#"<actions menu-key="Ctrl+K"/>"#);
    assert_eq!(state.menu_key().to_string(), "Ctrl+K");
}

#[test]
fn quick_pick_can_be_switched_off() {
    let mut state = state_with(r#"<actions quick-pick="false"/>"#);
    let index = index();
    type_text(&mut state, &index, "not");
    assert!(!state.quick_pick());
    assert_eq!(
        state.handle(&index, Event::Key(Key::Digit(1), alt())),
        Outcome::Nothing
    );
}

#[test]
fn alt_and_a_digit_pick_that_result_whichever_group_it_is_under() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");
    let results = names(&state, &index);
    assert!(results.len() >= 3);

    let Outcome::Activate(hit, ActionId::Open) =
        state.handle(&index, Event::Key(Key::Digit(3), alt()))
    else {
        panic!("Alt+3 opens the third result")
    };
    assert_eq!(name_of(&index, hit), results[2]);

    // Past the last one, and without Alt, nothing happens.
    assert_eq!(
        state.handle(&index, Event::Key(Key::Digit(9), alt())),
        Outcome::Nothing
    );
    assert_eq!(
        state.handle(&index, Event::Key(Key::Digit(1), Mods::default())),
        Outcome::Nothing
    );
}

#[test]
fn alt_and_a_digit_on_a_group_goes_inside_it() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "servers");
    assert_eq!(
        state.handle(&index, Event::Key(Key::Digit(1), alt())),
        Outcome::Redraw
    );
    assert_eq!(state.scopes().len(), 1);
}

#[test]
fn results_are_numbered_from_one_skipping_headers() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "not");
    assert_eq!(state.result_number(0), None, "the Top hit header");
    assert_eq!(state.result_number(1), Some(1));
    let numbers: Vec<_> = (0..state.rows().len())
        .filter_map(|row| state.result_number(row))
        .collect();
    assert_eq!(numbers, (1..=numbers.len()).collect::<Vec<_>>());
    assert_eq!(state.result_number(999), None);
}

#[test]
fn a_flat_layout_has_no_headers() {
    let (mut state, index) = (
        State::new(ResultsLayout::Flat, ActionsConfig::default()),
        index(),
    );
    type_text(&mut state, &index, "not");
    assert!(state.rows().iter().all(|row| matches!(row, Row::Result(_))));
    assert_eq!(state.selected(), Some(0));
}

#[test]
fn the_selected_row_shows_the_buttons_of_the_actions_that_ask_and_apply() {
    let (mut state, index) = (state(), index());
    assert!(!state.has_row_buttons(&index), "no result, no buttons");
    assert!(state.row_buttons(&index).is_empty());

    type_text(&mut state, &index, "plain program");
    assert!(state.has_row_buttons(&index));
    // By default reveal and edit ask for a button; forget never applies
    // outside the history, and a program has no "add to a menu".
    let names: Vec<_> = state
        .row_buttons(&index)
        .iter()
        .map(|id| id.name())
        .collect();
    assert_eq!(names, ["reveal", "edit"]);

    let mut state = state_with(r#"<actions><action do="copy-path" button="true"/></actions>"#);
    type_text(&mut state, &index, "plain program");
    let names: Vec<_> = state
        .row_buttons(&index)
        .iter()
        .map(|id| id.name())
        .collect();
    assert_eq!(names, ["copy-path"], "only what is configured as a button");
}

fn position(index: &Index, name: &str) -> u32 {
    index
        .entries()
        .iter()
        .position(|entry| entry.name() == name)
        .unwrap() as u32
}

/// A state that opened with these launches in its history, newest first.
fn with_recent(names: &[&str]) -> (State, Index) {
    let (mut state, index) = (state(), index());
    let recent = names
        .iter()
        .enumerate()
        .map(|(n, name)| Recent {
            item: n as u32,
            entry: position(&index, name),
            last: 1000 - n as u64,
        })
        .collect();
    state.start(&index, recent, Vec::new(), Vec::new());
    (state, index)
}

/// The box shows nothing but the line of prefixes: the empty box with no
/// history and no sections.
fn only_prefixes(state: &State) -> bool {
    state.rows().iter().all(|row| matches!(row, Row::Prefixes))
}

fn row_names(state: &State, index: &Index) -> Vec<String> {
    state
        .rows()
        .iter()
        .filter_map(|row| match row {
            Row::Header(heading) => Some(format!("[{heading:?}]")),
            Row::Letter(letter) => Some(format!("[{letter}]")),
            Row::Result(hit) => Some(index.entries()[hit.entry as usize].name().to_owned()),
            Row::Section(section) => Some(format!("<{:?}>", section.place)),
            Row::Line(line) => Some(format!("{line:?}")),
            // Always last on the empty box: left out so the tests read.
            Row::Prefixes => None,
        })
        .collect()
}

#[test]
fn the_empty_box_lists_the_recent_launches_with_the_last_one_selected_first() {
    let (state, index) = with_recent(&["notepad", "outlook"]);
    assert_eq!(
        row_names(&state, &index),
        ["[Recent]", "notepad", "outlook"]
    );
    assert_eq!(state.selected(), Some(1), "the newest, not the header");
}

#[test]
fn without_history_the_empty_box_has_no_rows() {
    let (state, index) = with_recent(&[]);
    assert!(row_names(&state, &index).is_empty());
    assert_eq!(state.selected(), None);
}

#[test]
fn typing_replaces_recent_and_erasing_brings_it_back() {
    let (mut state, index) = with_recent(&["notepad"]);
    type_text(&mut state, &index, "out");
    assert!(!row_names(&state, &index).contains(&"[Recent]".to_owned()));
    let hit = state.selected_hit().unwrap();
    assert_eq!(
        state.recent_row(hit),
        None,
        "a search result is not a recent row"
    );

    for _ in 0..3 {
        press(&mut state, &index, Key::Backspace);
    }
    assert_eq!(row_names(&state, &index), ["[Recent]", "notepad"]);
}

#[test]
fn a_recent_row_knows_when_it_was_launched() {
    let (state, _) = with_recent(&["notepad", "outlook"]);
    let hits: Vec<_> = state
        .rows()
        .iter()
        .filter_map(|row| match row {
            Row::Result(hit) => state.recent_row(*hit).map(|row| row.last),
            _ => None,
        })
        .collect();
    assert_eq!(hits, [1000, 999]);
}

#[test]
fn enter_on_the_first_recent_row_opens_it() {
    let (mut state, index) = with_recent(&["notepad"]);
    let hit = state.selected_hit().unwrap();
    assert_eq!(
        state.handle(&index, shortcut("Enter")),
        Outcome::Activate(hit, ActionId::Open)
    );
}

#[test]
fn forget_applies_to_a_recent_row_and_to_nothing_else() {
    let (mut state, index) = with_recent(&["notepad"]);
    let hit = state.selected_hit().unwrap();
    assert_eq!(
        state.handle(&index, shortcut("Ctrl+Del")),
        Outcome::Activate(hit, ActionId::Forget)
    );
    // It is in the menu of that row…
    state.handle(&index, shortcut("Alt+Enter"));
    assert!(menu_ids(&state).contains(&"forget"));
    state.handle(&index, shortcut("Alt+Enter"));
    // …and of no search result.
    type_text(&mut state, &index, "notepad");
    assert_eq!(state.handle(&index, shortcut("Ctrl+Del")), Outcome::Nothing);
    state.handle(&index, shortcut("Alt+Enter"));
    assert!(!menu_ids(&state).contains(&"forget"));
}

/// `with_recent`, the empty box showing the first `shown`.
fn with_recent_shown(names: &[&str], shown: usize) -> (State, Index) {
    let index = index();
    let mut state = state().with_recent_shown(shown);
    let recent = names
        .iter()
        .enumerate()
        .map(|(n, name)| Recent {
            item: n as u32,
            entry: position(&index, name),
            last: 1000 - n as u64,
        })
        .collect();
    state.start(&index, recent, Vec::new(), Vec::new());
    (state, index)
}

#[test]
fn a_history_longer_than_count_ends_in_a_row_that_opens_it_all() {
    let (state, index) = with_recent_shown(&["notepad", "outlook", "notes"], 2);
    assert_eq!(
        row_names(&state, &index),
        ["[Recent]", "notepad", "outlook", "<Recent>"]
    );
    let (state, index) = with_recent_shown(&["notepad", "outlook"], 2);
    assert_eq!(
        row_names(&state, &index),
        ["[Recent]", "notepad", "outlook"],
        "nothing more to see"
    );
}

#[test]
fn the_whole_history_opens_as_a_chip_and_comes_back() {
    let (mut state, index) = with_recent_shown(&["notepad", "outlook", "notes"], 1);
    press(&mut state, &index, Key::Down);
    assert_eq!(state.selected(), Some(2), "the row after the first");
    press(&mut state, &index, Key::Enter);
    assert_eq!(state.scopes(), [Place::Recent]);
    assert_eq!(
        row_names(&state, &index),
        ["notepad", "outlook", "notes"],
        "everything, newest first"
    );
    assert_eq!(state.selected(), Some(0));

    press(&mut state, &index, Key::Backspace);
    assert_eq!(state.scopes(), []);
    assert_eq!(state.selected(), Some(2), "back on the row it opened from");
}

#[test]
fn typing_inside_the_history_searches_only_it_and_forget_still_applies() {
    let (mut state, index) = with_recent_shown(&["notepad", "outlook"], 1);
    press(&mut state, &index, Key::Down);
    press(&mut state, &index, Key::Enter);

    type_text(&mut state, &index, "no");
    assert_eq!(
        row_names(&state, &index),
        ["notepad"],
        "not the `notes` that is no launch, and no headings"
    );
    let hit = state.selected_hit().unwrap();
    assert_eq!(state.recent_row(hit).map(|row| row.item), Some(0));
    assert_eq!(
        state.handle(&index, shortcut("Ctrl+Del")),
        Outcome::Activate(hit, ActionId::Forget)
    );
}

#[test]
fn forgetting_shortens_the_count_and_the_more_row_goes_when_all_fits() {
    let (mut state, index) = with_recent_shown(&["notepad", "outlook", "notes"], 2);
    let count = |state: &State| {
        state.rows().iter().find_map(|row| match row {
            Row::Section(section) => Some(section.apps),
            _ => None,
        })
    };
    assert_eq!(count(&state), Some(3));
    state.remove_recent(&index, position(&index, "notes"));
    assert_eq!(count(&state), None);
}

#[test]
fn forgetting_a_launch_keeps_the_selection_in_place() {
    let (mut state, index) = with_recent(&["notepad", "outlook", "notes"]);
    press(&mut state, &index, Key::Down);
    assert_eq!(state.selected(), Some(2), "outlook");

    state.remove_recent(&index, position(&index, "outlook"));
    assert_eq!(row_names(&state, &index), ["[Recent]", "notepad", "notes"]);
    assert_eq!(
        state.selected(),
        Some(2),
        "now notes, the one that took its place"
    );

    state.remove_recent(&index, position(&index, "notes"));
    assert_eq!(state.selected(), Some(1), "the last one: the one before");

    state.remove_recent(&index, position(&index, "notepad"));
    assert!(only_prefixes(&state));
    assert_eq!(state.selected(), None);
}

fn collapsed(names: &[&str]) -> (State, Index) {
    let (state, index) = with_recent(names);
    let mut state = state.with_collapsed(true);
    let recent = names
        .iter()
        .enumerate()
        .map(|(n, name)| Recent {
            item: n as u32,
            entry: position(&index, name),
            last: 1000 - n as u64,
        })
        .collect();
    state.start(&index, recent, Vec::new(), Vec::new());
    (state, index)
}

#[test]
fn a_collapsed_box_opens_folded_and_does_nothing_on_enter() {
    let (mut state, index) = collapsed(&["notepad"]);
    assert!(state.folded() && state.collapsible());
    assert!(state.rows().is_empty());
    assert_eq!(state.selected(), None);
    assert_eq!(state.handle(&index, shortcut("Enter")), Outcome::Nothing);
    assert_eq!(
        state.handle(&index, shortcut("Alt+Enter")),
        Outcome::Nothing
    );
}

#[test]
fn down_unfolds_to_recent_with_the_first_row_selected() {
    let (mut state, index) = collapsed(&["notepad", "outlook"]);
    assert_eq!(press(&mut state, &index, Key::Down), Outcome::Redraw);
    assert!(!state.folded());
    assert_eq!(
        row_names(&state, &index),
        ["[Recent]", "notepad", "outlook"]
    );
    assert_eq!(state.selected(), Some(1));
}

#[test]
fn up_on_the_first_row_folds_but_elsewhere_it_just_moves() {
    let (mut state, index) = collapsed(&["notepad", "outlook"]);
    press(&mut state, &index, Key::Down);
    press(&mut state, &index, Key::Down);
    assert_eq!(state.selected(), Some(2));
    press(&mut state, &index, Key::Up);
    assert!(!state.folded());
    assert_eq!(state.selected(), Some(1));
    assert_eq!(press(&mut state, &index, Key::Up), Outcome::Redraw);
    assert!(state.folded());
    assert!(state.rows().is_empty());
}

#[test]
fn an_uncollapsed_box_never_folds() {
    let (mut state, index) = with_recent(&["notepad"]);
    assert!(!state.folded() && !state.collapsible());
    assert_eq!(press(&mut state, &index, Key::Up), Outcome::Nothing);
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Close);
    assert_eq!(state.unfold(&index), Outcome::Nothing);
}

#[test]
fn typing_unfolds_to_the_results_and_erasing_folds_again() {
    let (mut state, index) = collapsed(&["notepad"]);
    type_text(&mut state, &index, "out");
    assert!(!state.folded());
    assert!(!state.rows().is_empty(), "the results of out");

    for _ in 0..3 {
        press(&mut state, &index, Key::Backspace);
    }
    assert!(state.folded(), "no text, folded");
    assert!(state.rows().is_empty());
}

#[test]
fn escape_clears_then_folds_then_closes() {
    let (mut state, index) = collapsed(&["notepad"]);
    press(&mut state, &index, Key::Down);
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.folded(), "first the list folds");
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Close);

    // With text: the text goes (and the list with it), then the window.
    type_text(&mut state, &index, "out");
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.folded() && state.input().is_empty());
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Close);
}

#[test]
fn leaving_a_group_does_not_fold_the_list() {
    let (mut state, index) = collapsed(&[]);
    type_text(&mut state, &index, "servers");
    press(&mut state, &index, Key::Tab);
    assert_eq!(state.scopes().len(), 1);
    assert!(!state.folded());
    press(&mut state, &index, Key::Backspace);
    assert!(state.scopes().is_empty());
    assert!(!state.folded(), "you asked to see it");
    // Escape from there folds it, then closes.
    press(&mut state, &index, Key::Escape);
    assert!(state.folded());
}

#[test]
fn a_click_on_the_chevron_unfolds() {
    let (mut state, index) = collapsed(&["notepad"]);
    assert_eq!(state.unfold(&index), Outcome::Redraw);
    assert_eq!(row_names(&state, &index), ["[Recent]", "notepad"]);
    assert_eq!(state.unfold(&index), Outcome::Nothing, "already open");
}

const SECTIONS: &str = r#"<y-pop>
    <search>
        <recent count="3"/>
        <group name="Admin"><app name="Regedit" exe="r.exe"/><app name="Services" exe="s.exe"/></group>
    </search>
    <group name="Work">
        <app name="Outlook" exe="o.exe"/>
        <group name="Servers"><app name="Putty" exe="p.exe"/></group>
    </group>
    <app name="Alone" exe="a.exe"/>
</y-pop>"#;

/// A state on the sections of `SECTIONS`, with `recent` launched before.
fn with_sections(recent: &[&str]) -> (State, Index) {
    let mut builtins: Vec<Variable> = Vec::new();
    let tree = config::load_str(SECTIONS, &mut builtins).unwrap();
    let index = Index::from_tree(&tree);
    let recent = recent
        .iter()
        .enumerate()
        .map(|(n, name)| Recent {
            item: n as u32,
            entry: position(&index, name),
            last: 1000 - n as u64,
        })
        .collect();
    let mut state = state();
    state.start(
        &index,
        recent,
        super::super::sections::rows(&tree, &index),
        Vec::new(),
    );
    (state, index)
}

#[test]
fn the_empty_box_lists_recent_then_the_sections() {
    let (state, index) = with_sections(&["outlook"]);
    assert_eq!(
        row_names(&state, &index),
        [
            "[Recent]",
            "outlook",
            "[Browse]",
            "<Menus>",
            &format!(
                "<{:?}>",
                Place::Group(
                    index.entries()[position(&index, "admin") as usize]
                        .node()
                        .unwrap()
                )
            ),
        ]
    );
    assert_eq!(state.selected(), Some(1), "the last launch, not a section");
}

#[test]
fn with_no_history_the_first_section_is_selected() {
    let (state, _) = with_sections(&[]);
    assert_eq!(state.selected(), Some(1));
    assert!(matches!(state.rows()[1], Row::Section(_)));
}

#[test]
fn the_arrows_walk_the_sections_too() {
    let (mut state, index) = with_sections(&["outlook"]);
    press(&mut state, &index, Key::Down);
    assert_eq!(state.selected(), Some(3), "the header is skipped");
    press(&mut state, &index, Key::Down);
    assert_eq!(state.selected(), Some(4));
    press(&mut state, &index, Key::Down);
    assert_eq!(state.selected(), Some(4), "the end");
    assert!(state.selected_hit().is_none(), "a section is not a result");
}

#[test]
fn enter_right_and_tab_open_a_section_as_a_chip() {
    for key in [Key::Enter, Key::Right, Key::Tab] {
        let (mut state, index) = with_sections(&[]);
        assert_eq!(press(&mut state, &index, key), Outcome::Redraw, "{key:?}");
        assert_eq!(state.scopes(), [Place::Menus], "{key:?}");
        assert!(state.input().is_empty());
    }
}

#[test]
fn the_tray_menus_section_lists_the_tray_icons_and_searches_only_the_menus() {
    let (mut state, index) = with_sections(&[]);
    press(&mut state, &index, Key::Enter);
    assert_eq!(row_names(&state, &index), ["work", "alone"]);

    // Searching inside finds the menus' items, not the search-only ones.
    type_text(&mut state, &index, "e");
    let found = row_names(&state, &index);
    assert!(found.contains(&"outlook".to_owned()), "{found:?}");
    assert!(!found.contains(&"regedit".to_owned()), "{found:?}");
}

#[test]
fn a_search_only_group_section_lists_what_is_in_it() {
    let (mut state, index) = with_sections(&[]);
    press(&mut state, &index, Key::Down);
    press(&mut state, &index, Key::Enter);
    assert_eq!(row_names(&state, &index), ["regedit", "services"]);
}

#[test]
fn left_and_backspace_come_back_to_the_section_they_left() {
    for key in [Key::Left, Key::Backspace] {
        let (mut state, index) = with_sections(&[]);
        press(&mut state, &index, Key::Down);
        press(&mut state, &index, Key::Enter);
        assert_eq!(state.scopes().len(), 1);

        press(&mut state, &index, key);
        assert!(state.scopes().is_empty(), "{key:?}");
        assert_eq!(state.selected(), Some(2), "{key:?}: the Admin row, again");
    }
}

#[test]
fn a_section_has_no_actions_and_no_buttons() {
    let (mut state, index) = with_sections(&[]);
    assert!(!state.has_row_buttons(&index));
    assert!(state.available_actions(&index).is_empty());
    assert_eq!(
        state.handle(&index, shortcut("Alt+Enter")),
        Outcome::Nothing
    );
    assert_eq!(state.handle(&index, shortcut("Ctrl+E")), Outcome::Nothing);
}

#[test]
fn a_click_on_a_section_goes_inside_it() {
    let (mut state, index) = with_sections(&[]);
    assert!(state.select_row(2), "hover lights a section");
    assert_eq!(state.click_row(&index, 1), Outcome::Redraw);
    assert_eq!(state.scopes(), [Place::Menus]);
}

#[test]
fn typing_replaces_the_sections_and_erasing_brings_them_back() {
    let (mut state, index) = with_sections(&[]);
    type_text(&mut state, &index, "out");
    assert!(
        state
            .rows()
            .iter()
            .all(|row| !matches!(row, Row::Section(_)))
    );
    for _ in 0..3 {
        press(&mut state, &index, Key::Backspace);
    }
    assert!(matches!(state.rows()[1], Row::Section(_)));
}

const WALKED: &str = r#"<y-pop>
    <search hotkey="Alt+Space"/>
    <group name="Work">
        <app name="Mail" exe="m.exe"/>
        <group name="Servers">
            <app name="Putty" exe="p.exe"/>
            <group name="Deep"><app name="Bottom" exe="b.exe"/></group>
        </group>
        <group name="Hollow"/>
        <app name="Scripts" exe="C:\Scripts" browse="true"/>
        <app name="Zed" exe="z.exe"/>
    </group>
    <app name="Alone" exe="a.exe"/>
    <group name="Play"><app name="Chess" exe="c.exe"/><app name="1942" exe="n.exe"/></group>
</y-pop>"#;

/// A state inside the tray menus section, on `WALKED`.
fn walking(browse: MenusBrowse) -> (State, Index) {
    let tree = config::load_str(WALKED, &mut Vec::<Variable>::new()).unwrap();
    let index = Index::from_tree(&tree);
    let mut state = state().with_menus_browse(browse);
    let sections = super::super::sections::rows(&tree, &index);
    state.start(&index, Vec::new(), sections, Vec::new());
    press(&mut state, &index, Key::Enter);
    assert_eq!(state.scopes(), [Place::Menus]);
    (state, index)
}

fn selected_name(state: &State, index: &Index) -> Option<String> {
    let hit = state.selected_hit()?;
    Some(name_of(index, hit).to_owned())
}

fn panes_of(state: &State, index: &Index) -> Vec<Vec<String>> {
    state
        .column_panes(index)
        .unwrap()
        .iter()
        .map(|pane| {
            pane.items
                .iter()
                .map(|&item| index.entries()[item as usize].name().to_owned())
                .collect()
        })
        .collect()
}

#[test]
fn the_columns_open_on_the_tray_menus_with_the_first_one_previewed() {
    let (state, index) = walking(MenusBrowse::Columns);
    assert_eq!(state.column_depth(), Some(0));
    assert_eq!(selected_name(&state, &index).unwrap(), "work");
    assert_eq!(
        panes_of(&state, &index),
        [
            vec!["work", "alone", "play"],
            vec!["mail", "servers", "hollow", "scripts", "zed"],
        ]
    );
}

#[test]
fn moving_the_selection_changes_the_preview() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Down);
    let panes = state.column_panes(&index).unwrap();
    assert_eq!(selected_name(&state, &index).unwrap(), "alone");
    assert_eq!(
        panes.last().unwrap().details,
        state.selected_hit().map(|hit| hit.entry),
        "an app previews its details"
    );
}

#[test]
fn right_tab_and_enter_go_in_and_left_comes_back_to_the_same_row() {
    for key in [Key::Right, Key::Tab, Key::Enter] {
        let (mut state, index) = walking(MenusBrowse::Columns);
        press(&mut state, &index, key);
        assert_eq!(state.column_depth(), Some(1), "{key:?}");
        assert_eq!(selected_name(&state, &index).unwrap(), "mail");

        press(&mut state, &index, Key::Down);
        press(&mut state, &index, Key::Right);
        assert_eq!(state.column_depth(), Some(2));
        assert_eq!(selected_name(&state, &index).unwrap(), "putty");

        press(&mut state, &index, Key::Left);
        assert_eq!(selected_name(&state, &index).unwrap(), "servers");
        press(&mut state, &index, Key::Backspace);
        assert_eq!(selected_name(&state, &index).unwrap(), "work");
        assert_eq!(state.scopes(), [Place::Menus], "{key:?}: still inside");
    }
}

#[test]
fn left_from_the_first_column_leaves_the_section() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Left);
    assert!(state.scopes().is_empty());
    assert_eq!(state.column_depth(), None);
    assert!(matches!(
        state.rows()[state.selected().unwrap()],
        Row::Section(_)
    ));
}

#[test]
fn esc_leaves_the_section_from_any_column_and_coming_back_starts_afresh() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::Escape);
    assert!(state.scopes().is_empty());

    press(&mut state, &index, Key::Enter);
    assert_eq!(state.column_depth(), Some(0));
    assert_eq!(selected_name(&state, &index).unwrap(), "work");
}

#[test]
fn nothing_opens_from_an_app_or_an_empty_group_and_right_stays_put() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Down);
    assert_eq!(press(&mut state, &index, Key::Right), Outcome::Nothing);
    assert_eq!(state.column_depth(), Some(0));

    press(&mut state, &index, Key::Up);
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::Down);
    press(&mut state, &index, Key::Down);
    assert_eq!(selected_name(&state, &index).unwrap(), "hollow");
    assert_eq!(press(&mut state, &index, Key::Enter), Outcome::Nothing);
    assert_eq!(state.column_depth(), Some(1));
}

#[test]
fn enter_on_an_app_opens_it_and_its_shortcuts_work() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    assert!(matches!(
        press(&mut state, &index, Key::Enter),
        Outcome::Activate(hit, ActionId::Open) if name_of(&index, hit) == "mail"
    ));
    assert!(matches!(
        state.handle(&index, shortcut("Ctrl+R")),
        Outcome::Activate(hit, ActionId::Reveal) if name_of(&index, hit) == "mail"
    ));
}

#[test]
fn home_and_end_go_to_the_ends_of_the_column() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::End);
    assert_eq!(selected_name(&state, &index).unwrap(), "play");
    press(&mut state, &index, Key::Home);
    assert_eq!(selected_name(&state, &index).unwrap(), "work");
}

#[test]
fn typing_searches_and_erasing_finds_the_columns_as_they_were() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::Down);
    type_text(&mut state, &index, "put");
    assert_eq!(state.column_depth(), None, "the results replace them");
    assert_eq!(selected_name(&state, &index).unwrap(), "putty");

    press(&mut state, &index, Key::Down);
    for _ in 0..3 {
        press(&mut state, &index, Key::Backspace);
    }
    assert_eq!(state.column_depth(), Some(1));
    assert_eq!(selected_name(&state, &index).unwrap(), "servers");
}

#[test]
fn a_group_entered_from_a_search_keeps_the_columns_underneath() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Down);
    type_text(&mut state, &index, "serv");
    press(&mut state, &index, Key::Tab);
    assert_eq!(state.scopes().len(), 2);
    assert_eq!(state.column_depth(), None);

    press(&mut state, &index, Key::Backspace);
    assert_eq!(state.scopes(), [Place::Menus]);
    assert_eq!(state.column_depth(), Some(0));
    assert_eq!(
        selected_name(&state, &index).unwrap(),
        "alone",
        "the group's rows did not touch the column's selection"
    );
}

#[test]
fn a_browsed_folder_is_not_read_until_its_column_opens_and_then_waits() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::End);
    press(&mut state, &index, Key::Up);
    assert_eq!(selected_name(&state, &index).unwrap(), "scripts");
    let folder = state.selected_hit().unwrap().entry;
    assert_eq!(
        state.column_panes(&index).unwrap().last().unwrap().details,
        Some(folder),
        "selected, it shows its details"
    );

    assert_eq!(
        press(&mut state, &index, Key::Enter),
        Outcome::ListFolder(folder)
    );
    assert_eq!(state.column_depth(), Some(2));
    assert!(state.column_panes(&index).unwrap()[2].waiting);
    assert!(state.selected_hit().is_none());

    // Two of the index's entries stand in for the files.
    let files: Vec<u32> = vec![0, 1];
    state.column_listed(&index, folder, files.clone());
    assert_eq!(state.selected_hit().unwrap().entry, files[0]);
    assert!(!state.column_panes(&index).unwrap()[2].waiting);
}

#[test]
fn a_listing_nobody_waits_for_any_more_changes_nothing() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::End);
    press(&mut state, &index, Key::Up);
    let folder = state.selected_hit().unwrap().entry;
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::Left);

    state.column_listed(&index, folder, vec![0]);
    assert_eq!(state.column_depth(), Some(1));
    assert_eq!(selected_name(&state, &index).unwrap(), "scripts");
}

#[test]
fn a_click_goes_into_a_group_and_only_selects_an_app() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    // A row of the preview: the group it shows opens first.
    assert_eq!(state.column_click(&index, 1, 1), Outcome::Redraw);
    assert_eq!(state.column_depth(), Some(2), "work, then servers");
    assert_eq!(selected_name(&state, &index).unwrap(), "putty");

    // A row of a column to the left closes what is right of it.
    assert_eq!(state.column_click(&index, 1, 0), Outcome::Redraw);
    assert_eq!(state.column_depth(), Some(1));
    assert_eq!(selected_name(&state, &index).unwrap(), "mail");

    // The focused column's row, as the window reports it.
    assert_eq!(state.click_row(&index, 4), Outcome::Redraw);
    assert_eq!(selected_name(&state, &index).unwrap(), "zed");
    assert_eq!(state.column_depth(), Some(1), "an app stays where it is");
}

#[test]
fn hovering_a_column_does_not_move_the_selection() {
    let (mut state, _) = walking(MenusBrowse::Columns);
    assert!(!state.select_row(1));
    assert_eq!(state.selected(), Some(0));
}

#[test]
fn the_details_buttons_are_open_reveal_and_edit_when_they_apply() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    assert_eq!(
        state.details_buttons(&index),
        [ActionId::Open, ActionId::Reveal, ActionId::Edit]
    );
    assert!(matches!(
        state.details_click(&index, 1),
        Outcome::Activate(_, ActionId::Reveal)
    ));
    assert_eq!(state.details_click(&index, 9), Outcome::Nothing);
}

#[test]
fn the_crumbs_name_the_way_in() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    press(&mut state, &index, Key::Down);
    press(&mut state, &index, Key::Right);
    let names: Vec<&str> = state
        .column_crumbs()
        .iter()
        .map(|&entry| index.entries()[entry as usize].name())
        .collect();
    assert_eq!(names, ["work", "servers"]);
}

#[test]
fn the_action_menu_works_on_the_focused_column() {
    let (mut state, index) = walking(MenusBrowse::Columns);
    press(&mut state, &index, Key::Right);
    assert_eq!(state.open_menu(&index), Outcome::Redraw);
    assert_eq!(state.menu().unwrap().row, 0);
    let up = press(&mut state, &index, Key::Enter);
    assert!(matches!(up, Outcome::Activate(_, ActionId::Open)));
}

#[test]
fn a_z_lists_every_app_of_every_menu_under_its_letter() {
    let (state, index) = walking(MenusBrowse::AZ);
    assert_eq!(state.column_depth(), None);
    assert_eq!(
        row_names(&state, &index),
        [
            "[#]", "1942", "[A]", "alone", "[B]", "bottom", "[C]", "chess", "[M]", "mail", "[P]",
            "putty", "[Z]", "zed",
        ],
        "apps only: no group, no browsed folder"
    );
    assert_eq!(state.letters(), ['#', 'A', 'B', 'C', 'M', 'P', 'Z']);
    assert_eq!(state.selected(), Some(1), "the headers are skipped");
}

#[test]
fn a_click_on_a_letter_selects_its_first_row_and_gives_its_header() {
    let (mut state, index) = walking(MenusBrowse::AZ);
    assert_eq!(state.letter_click(4), Some(8));
    assert_eq!(selected_name(&state, &index).unwrap(), "mail");
    assert_eq!(state.letter_click(99), None);
}

#[test]
fn typing_in_a_z_searches_and_the_letters_go_away_until_it_is_erased() {
    let (mut state, index) = walking(MenusBrowse::AZ);
    type_text(&mut state, &index, "m");
    assert!(state.letters().is_empty());
    press(&mut state, &index, Key::Backspace);
    assert!(!state.letters().is_empty());
}

#[test]
fn include_limits_the_section_and_the_plain_search_but_not_the_hotkeys() {
    let tree = config::load_str(
        r#"<y-pop>
            <search><menus browse="a-z" include="Work"/></search>
            <group name="Work"><app name="Mail" exe="m.exe"/></group>
            <group name="Play"><app name="Mailer" exe="g.exe"><hotkey key="Win+G"/></app></group>
        </y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .unwrap();
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let index = Index::from_tree(&tree);
    let mut state = state().with_menus_browse(tree.search.as_ref().unwrap().menus_browse());
    let sections = super::super::sections::rows(&tree, &index);
    assert_eq!(sections[0].apps, 1);
    state.start(&index, Vec::new(), sections, Vec::new());

    type_text(&mut state, &index, "mail");
    assert_eq!(row_names(&state, &index), ["[TopHit]", "mail"]);

    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    type_text(&mut state, &index, "#");
    assert!(row_names(&state, &index).contains(&"mailer".to_owned()));

    state.handle(&index, Event::Key(Key::Escape, Mods::default()));
    press(&mut state, &index, Key::Enter);
    assert_eq!(row_names(&state, &index), ["[M]", "mail"]);
}

#[test]
fn the_list_shows_the_tray_icons_and_tab_goes_into_a_group_as_a_chip() {
    let (mut state, index) = walking(MenusBrowse::List);
    assert_eq!(state.column_depth(), None);
    assert!(state.letters().is_empty());
    assert_eq!(row_names(&state, &index), ["work", "alone", "play"]);

    press(&mut state, &index, Key::Tab);
    assert_eq!(state.scopes().len(), 2, "a chip for the group");
    assert_eq!(
        row_names(&state, &index),
        ["mail", "servers", "hollow", "scripts", "zed"]
    );
    press(&mut state, &index, Key::Backspace);
    assert_eq!(state.scopes(), [Place::Menus]);
    assert_eq!(row_names(&state, &index), ["work", "alone", "play"]);
}

#[test]
fn the_list_searches_like_the_other_views() {
    let (mut state, index) = walking(MenusBrowse::List);
    type_text(&mut state, &index, "putty");
    assert_eq!(selected_name(&state, &index).unwrap(), "putty");
}

const KEYED: &str = r#"<y-pop>
    <search hotkey="Alt+Space"/>
    <group name="Work">
        <app name="Task Manager" exe="t.exe"><hotkey key="Ctrl+Shift+Esc"/></app>
        <app name="Notes" exe="n.exe"><hotkey key="Win+N"/></app>
        <app name="Plain" exe="p.exe"/>
    </group>
</y-pop>"#;

/// A state on `KEYED`, which knows the search hotkey.
fn keyed() -> (State, Index) {
    let mut builtins: Vec<Variable> = Vec::new();
    let tree = config::load_str(KEYED, &mut builtins).unwrap();
    let index = Index::from_tree(&tree);
    let mut state = state();
    state.set_search_hotkey(KeyCombo::parse("alt+space"));
    state.start(&index, Vec::new(), Vec::new(), Vec::new());
    (state, index)
}

fn lines(state: &State) -> Vec<Line> {
    state
        .rows()
        .iter()
        .filter_map(|row| match row {
            Row::Line(line) => Some(*line),
            _ => None,
        })
        .collect()
}

#[test]
fn the_empty_box_ends_with_the_line_of_prefixes_which_cannot_be_selected() {
    let (mut state, index) = with_sections(&["outlook"]);
    assert_eq!(state.rows().last(), Some(&Row::Prefixes));
    assert_eq!(
        state.row_kinds().last(),
        Some(&super::super::layout::RowKind::Prefixes)
    );
    for _ in 0..6 {
        press(&mut state, &index, Key::Down);
    }
    assert_ne!(state.selected(), Some(state.rows().len() - 1));
    assert!(!state.select_row(state.rows().len() - 1));
}

#[test]
fn a_click_on_a_prefix_types_it() {
    let (mut state, index) = with_sections(&[]);
    assert_eq!(state.prefix_click(&index, 1), Outcome::Redraw);
    assert_eq!(state.input().text(), "#");
    assert_eq!(state.prefix_click(&index, 9), Outcome::Nothing);
}

#[test]
fn greater_than_lists_the_commands_and_enter_runs_one() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, ">");
    assert_eq!(
        lines(&state),
        Command::ALL.map(Line::Command),
        "all of them, in order"
    );
    assert_eq!(state.rows()[0], Row::Header(Heading::Commands));
    assert_eq!(
        press(&mut state, &index, Key::Enter),
        Outcome::Command(Command::Reload)
    );
}

#[test]
fn a_command_is_found_by_its_name_or_by_other_words() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, ">quit");
    assert_eq!(lines(&state)[0], Line::Command(Command::Quit));
    press(&mut state, &index, Key::Escape);

    type_text(&mut state, &index, ">restart");
    assert_eq!(lines(&state), [Line::Command(Command::Reload)]);
    press(&mut state, &index, Key::Escape);

    type_text(&mut state, &index, ">zzzz");
    assert!(state.rows().is_empty());
    assert_eq!(press(&mut state, &index, Key::Enter), Outcome::Nothing);
}

#[test]
fn hash_lists_every_binding_with_the_search_hotkey_first() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, "#");
    assert_eq!(row_names(&state, &index)[0], "[Hotkeys]");
    assert_eq!(lines(&state), [Line::SearchHotkey]);
    let names = row_names(&state, &index);
    assert!(names.contains(&"task manager".to_owned()), "{names:?}");
    assert!(names.contains(&"notes".to_owned()));
    assert!(
        !names.contains(&"plain".to_owned()),
        "no hotkey, not listed"
    );

    // Enter on a binding launches what it opens.
    press(&mut state, &index, Key::Down);
    let hit = state.selected_hit().unwrap();
    assert_eq!(
        press(&mut state, &index, Key::Enter),
        Outcome::Activate(hit, ActionId::Open)
    );
}

#[test]
fn hash_and_part_of_a_combination_filters_the_bindings() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, "#shift+ctrl");
    let names = row_names(&state, &index);
    assert!(names.contains(&"task manager".to_owned()), "{names:?}");
    assert!(!names.contains(&"notes".to_owned()));
    assert_eq!(state.check(), None, "not a whole combination");
}

#[test]
fn a_whole_combination_nothing_uses_asks_whether_it_is_free() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, "#ctrl+alt+x");
    assert_eq!(lines(&state), [Line::Check]);
    assert_eq!(state.check(), Some("ctrl+alt+x"));
    assert_eq!(press(&mut state, &index, Key::Enter), Outcome::CheckKey);
}

#[test]
fn a_combination_the_file_uses_is_found_not_checked() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, "#win+n");
    assert_eq!(state.check(), None);
    assert!(lines(&state).is_empty());
    assert!(row_names(&state, &index).contains(&"notes".to_owned()));

    press(&mut state, &index, Key::Escape);
    type_text(&mut state, &index, "#alt+space");
    assert_eq!(
        lines(&state),
        [Line::SearchHotkey],
        "it is the search's own"
    );
    assert_eq!(state.check(), None);
}

#[test]
fn question_mark_lists_the_prefixes_and_enter_types_one() {
    let (mut state, index) = keyed();
    type_text(&mut state, &index, "?");
    assert_eq!(
        lines(&state),
        PREFIXES.map(|info| Line::Prefix(info.prefix))
    );
    press(&mut state, &index, Key::Down);
    assert_eq!(press(&mut state, &index, Key::Enter), Outcome::Redraw);
    assert_eq!(state.input().text(), "#", "the second one");
    assert_eq!(lines(&state), [Line::SearchHotkey]);
}

/// `index` with `names` appended as files of `/`.
fn with_files(index: &mut Index, names: &[&str]) {
    let first = index
        .entries()
        .iter()
        .filter(|entry| entry.source == Source::BrowsedFile)
        .count() as u32;
    for (n, name) in names.iter().enumerate() {
        index.push(super::super::index::Entry::from_file(
            first + n as u32,
            Kind::File,
            name,
        ));
    }
}

fn listing() -> Progress {
    Progress {
        started: true,
        listing: true,
        folders: 1,
        ..Progress::default()
    }
}

#[test]
fn slash_asks_for_the_files_lists_them_and_says_how_it_is_going() {
    let (mut state, mut index) = (state(), index());
    assert!(!state.wants_files());
    type_text(&mut state, &index, "/");
    assert!(state.wants_files());
    assert!(state.rows().is_empty(), "nothing yet");

    state.files_changed(&index, listing());
    assert_eq!(lines(&state), [Line::Scan]);
    assert_eq!(state.selected(), None, "a note is not a selection");
    assert!(!state.select_row(0));
    assert_eq!(state.click_row(&index, 0), Outcome::Nothing);
    assert_eq!(press(&mut state, &index, Key::Enter), Outcome::Nothing);

    with_files(&mut index, &["deploy.ps1", "notes.txt"]);
    state.files_changed(&index, listing());
    assert_eq!(state.rows()[0], Row::Header(Heading::Files));
    assert_eq!(names(&state, &index), ["deploy.ps1", "notes.txt"]);
    assert_eq!(state.rows().last(), Some(&Row::Line(Line::Scan)));
    assert_eq!(state.selected(), Some(1));

    let done = Progress {
        listing: false,
        ..listing()
    };
    state.files_changed(&index, done);
    assert!(lines(&state).is_empty(), "nothing left to say");
}

#[test]
fn slash_searches_files_and_only_files() {
    let (mut state, mut index) = (state(), index());
    with_files(&mut index, &["notes.txt", "deploy.ps1"]);
    type_text(&mut state, &index, "/note");
    assert_eq!(names(&state, &index), ["notes.txt"], "not the app Notes");

    press(&mut state, &index, Key::Escape);
    type_text(&mut state, &index, "note");
    assert!(
        !names(&state, &index).contains(&"notes.txt".to_owned()),
        "and a plain search does not see the files"
    );
}

#[test]
fn files_join_without_moving_the_selection() {
    let (mut state, mut index) = (state(), index());
    with_files(&mut index, &["report a.txt", "report b.txt"]);
    type_text(&mut state, &index, "/report");
    press(&mut state, &index, Key::Down);
    let kept = state.selected_hit().unwrap();
    assert_eq!(name_of(&index, kept), "report b.txt");
    state.handle(&index, shortcut("Alt+Enter"));
    assert!(state.menu().is_some());

    // A better match arrives, above it.
    with_files(&mut index, &["report"]);
    state.files_changed(&index, listing());
    assert_eq!(names(&state, &index)[0], "report");
    let hit = state.selected_hit().unwrap();
    assert_eq!(hit.entry, kept.entry, "still on the same file");
    let menu = state.menu().expect("the menu stays open");
    assert_eq!(Some(menu.row), state.selected(), "and on its row");
}

#[test]
fn files_arriving_leave_any_other_list_alone() {
    let (mut state, mut index) = (state(), index());
    type_text(&mut state, &index, "notepad");
    let rows = state.rows().to_vec();
    with_files(&mut index, &["notepad.txt"]);
    state.files_changed(&index, listing());
    assert_eq!(state.rows(), rows);
}

#[test]
fn a_file_has_the_actions_of_a_file() {
    let (mut state, mut index) = (state(), index());
    with_files(&mut index, &["deploy.ps1"]);
    type_text(&mut state, &index, "/dep");
    let ids: Vec<ActionId> = state
        .available_actions(&index)
        .iter()
        .map(|action| action.id)
        .collect();
    assert_eq!(ids, [ActionId::Open], "no file behind this bare entry");

    let entry = &index.entries()[state.selected_hit().unwrap().entry as usize];
    assert!(!actions::applies(ActionId::Reveal, entry), "in no menu");
    assert!(!actions::applies(ActionId::Edit, entry), "in no file");
    let hit = state.selected_hit().unwrap();
    assert_eq!(
        press(&mut state, &index, Key::Enter),
        Outcome::Activate(hit, ActionId::Open)
    );
}

#[test]
fn a_prefix_is_only_a_prefix_on_the_outermost_box() {
    let (mut state, index) = with_sections(&[]);
    press(&mut state, &index, Key::Enter);
    assert_eq!(state.scopes().len(), 1);
    type_text(&mut state, &index, ">");
    assert!(lines(&state).is_empty(), "a > inside a section is text");
}

#[test]
fn erasing_the_prefix_brings_the_empty_box_back() {
    let (mut state, index) = with_sections(&["outlook"]);
    type_text(&mut state, &index, ">");
    assert!(!lines(&state).is_empty());
    press(&mut state, &index, Key::Backspace);
    assert_eq!(state.rows()[0], Row::Header(Heading::Recent));
    // Escape clears it too.
    type_text(&mut state, &index, "?");
    assert_eq!(press(&mut state, &index, Key::Escape), Outcome::Redraw);
    assert!(state.input().is_empty());
}
#[test]
fn row_actions_false_takes_every_button_away() {
    let (mut state, index) = (state().with_row_actions(false), index());
    type_text(&mut state, &index, "plain program");
    assert!(state.row_buttons(&index).is_empty());
    assert!(!state.has_row_buttons(&index), "the ⋯ goes too");
    // The menu is still there for the keyboard and a right click.
    assert_eq!(state.handle(&index, shortcut("Alt+Enter")), Outcome::Redraw);
}

#[test]
fn clicking_a_button_does_its_action_to_the_selected_result() {
    let (mut state, index) = (state(), index());
    type_text(&mut state, &index, "plain program");
    let hit = state.selected_hit().unwrap();
    assert_eq!(
        state.button_click(&index, 1),
        Outcome::Activate(hit, ActionId::Edit)
    );
    assert_eq!(
        state.button_click(&index, 2),
        Outcome::Nothing,
        "no such button"
    );
}
