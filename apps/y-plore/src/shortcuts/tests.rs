#[test]
fn a_favourite_key_that_is_ours_or_taken_is_left_out() {
    let favourite = |name: &str, key: Option<Keys>| Favourite {
        path: String::new(),
        name: name.into(),
        key,
        look: Default::default(),
    };
    let ctrl_l = Keys {
        ctrl: true,
        alt: false,
        shift: false,
        key: u16::from(b'L'),
    };
    let list = [
        favourite("a", None),
        favourite("b", Some(ctrl_l)),
        favourite("c", Some(Keys::alt_digit(1))),
        favourite("d", Some(Keys::alt_digit(1))),
    ];
    let (keys, warnings) = favourite_keys(&list, &KeyTable::default());
    assert_eq!(
        keys,
        [
            Some(Keys::alt_digit(2)),
            None,
            Some(Keys::alt_digit(1)),
            None
        ]
    );
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert_eq!(
        decide(true, false, false, false, u16::from(b'D')),
        Some(Shortcut::ToggleFavourite)
    );
}

use super::*;

#[test]
fn the_tab_keys_are_the_browsers() {
    let key = |c: u8| u16::from(c);
    assert_eq!(
        decide(true, false, false, false, key(b'T')),
        Some(Shortcut::NewTab)
    );
    assert_eq!(
        decide(true, false, true, false, key(b'T')),
        Some(Shortcut::ReopenTab)
    );
    assert_eq!(
        decide(true, false, false, false, key(b'W')),
        Some(Shortcut::CloseTab)
    );
    assert_eq!(
        decide(true, false, false, false, key(b'N')),
        Some(Shortcut::NewWindow)
    );
    assert_eq!(
        decide(true, false, true, false, key(b'Q')),
        Some(Shortcut::Exit)
    );
    assert_eq!(
        decide(true, false, false, false, key(b'Q')),
        None,
        "Ctrl+Q alone is nothing"
    );
    assert_eq!(
        decide(true, false, false, false, VK_OEM_COMMA.0),
        Some(Shortcut::Settings)
    );
    assert_eq!(
        decide(true, false, false, false, key(b'B')),
        Some(Shortcut::Sidebar)
    );
    assert_eq!(
        decide(false, false, false, false, VK_F6.0),
        Some(Shortcut::NextPane)
    );
    assert_eq!(
        decide(false, false, true, false, VK_F6.0),
        Some(Shortcut::PrevPane)
    );
    assert_eq!(
        decide(false, false, false, false, VK_F7.0),
        Some(Shortcut::CopyToOther)
    );
    assert_eq!(
        decide(false, false, false, false, VK_F8.0),
        Some(Shortcut::MoveToOther)
    );
    assert_eq!(decide(true, false, false, false, VK_F7.0), None);
    assert_eq!(
        decide(true, false, false, false, VK_TAB.0),
        Some(Shortcut::NextTab)
    );
    assert_eq!(
        decide(true, false, true, false, VK_TAB.0),
        Some(Shortcut::PrevTab)
    );
    assert_eq!(
        decide(true, false, false, false, VK_NEXT.0),
        Some(Shortcut::NextTab)
    );
    assert_eq!(
        decide(true, false, false, false, VK_PRIOR.0),
        Some(Shortcut::PrevTab)
    );
    assert_eq!(
        decide(false, false, false, false, key(b'T')),
        None,
        "typing a T"
    );
}

#[test]
fn ctrl_and_a_digit_pick_a_tab() {
    let digit = |c: u8| u16::from(c);
    let pick = |c| decide(true, false, false, false, digit(c)).and_then(Shortcut::tab_number);
    assert_eq!(pick(b'1'), Some(1));
    assert_eq!(pick(b'8'), Some(8));
    assert_eq!(pick(b'9'), Some(9));
    assert_eq!(pick(b'0'), None);
    assert_eq!(decide(false, false, false, false, digit(b'1')), None);
}

#[test]
fn the_navigation_keys_are_still_there() {
    assert_eq!(
        decide(true, false, false, false, u16::from(b'L')),
        Some(Shortcut::GoBox)
    );
    assert_eq!(
        decide(false, true, false, false, VK_LEFT.0),
        Some(Shortcut::Back)
    );
    assert_eq!(
        decide(false, false, false, false, VK_F4.0),
        Some(Shortcut::GoBox)
    );
}

#[test]
fn esc_is_only_taken_while_a_tab_is_dragged() {
    assert_eq!(
        decide(false, false, false, true, VK_ESCAPE.0),
        Some(Shortcut::CancelDrag)
    );
    assert_eq!(decide(false, false, false, false, VK_ESCAPE.0), None);
    assert_eq!(decide(true, false, false, true, VK_ESCAPE.0), None);
}

#[test]
fn every_action_but_the_drag_has_a_name_of_its_own() {
    let names: Vec<&str> = ALL.iter().filter_map(|s| s.name()).collect();
    assert_eq!(names.len(), ALL.len() - 1);
    for (index, name) in names.iter().enumerate() {
        assert!(!names[..index].contains(name), "{name} twice");
        assert_eq!(
            Shortcut::from_name(name).and_then(Shortcut::name),
            Some(*name)
        );
    }
    assert_eq!(
        Shortcut::from_name(" Copy-To-Other "),
        Some(Shortcut::CopyToOther)
    );
    assert_eq!(Shortcut::from_name("cancel-drag"), None);
}

fn entry(action: Shortcut, keys: Vec<Keys>) -> KeyEntry {
    KeyEntry { action, keys }
}

#[test]
fn no_default_key_has_two_actions() {
    for (index, (keys, _)) in DEFAULTS.iter().enumerate() {
        assert!(
            !DEFAULTS[..index].iter().any(|(k, _)| k == keys),
            "{}",
            keys.label()
        );
    }
    assert_eq!(KeyTable::default(), KeyTable::new(&[]).0);
}

#[test]
fn the_file_s_keys_replace_an_action_s_own() {
    let f5 = Keys::plain(windows::Win32::UI::Input::KeyboardAndMouse::VK_F5.0);
    let (table, clashes) = KeyTable::new(&[
        entry(Shortcut::CopyToOther, vec![f5]),
        entry(Shortcut::Settings, Vec::new()),
        // F6 was next-part's: an entry takes it.
        entry(Shortcut::MoveToOther, vec![Keys::plain(VK_F6.0)]),
    ]);
    assert!(clashes.is_empty());
    assert_eq!(table.find(f5), Some(Shortcut::CopyToOther));
    assert_eq!(table.find(Keys::plain(VK_F7.0)), None, "its own is gone");
    assert_eq!(
        table.find(Keys::ctrl(VK_OEM_COMMA.0)),
        None,
        "none for settings"
    );
    assert_eq!(
        table.find(Keys::plain(VK_F6.0)),
        Some(Shortcut::MoveToOther)
    );
    assert_eq!(table.keys_of(Shortcut::NextPane).count(), 0);
    assert_eq!(
        table.keys_of(Shortcut::GoBox).count(),
        3,
        "the others keep theirs"
    );
    assert_eq!(
        table.decide(true, false, false, false, u16::from(b'T')),
        Some(Shortcut::NewTab)
    );
}

#[test]
fn a_key_given_twice_stays_with_the_first() {
    let f5 = Keys::plain(windows::Win32::UI::Input::KeyboardAndMouse::VK_F5.0);
    let (table, clashes) = KeyTable::new(&[
        entry(Shortcut::CopyToOther, vec![f5]),
        entry(Shortcut::MoveToOther, vec![f5, Keys::plain(VK_F8.0)]),
    ]);
    assert_eq!(
        clashes,
        [Clash {
            keys: f5,
            kept: Shortcut::CopyToOther,
            lost: Shortcut::MoveToOther
        }]
    );
    assert_eq!(table.find(f5), Some(Shortcut::CopyToOther));
    assert_eq!(
        table.find(Keys::plain(VK_F8.0)),
        Some(Shortcut::MoveToOther)
    );
}

#[test]
fn alt_enter_is_properties_and_can_be_changed_in_the_file() {
    let alt_enter = Keys::alt(VK_RETURN.0);
    assert_eq!(
        KeyTable::default().find(alt_enter),
        Some(Shortcut::Properties)
    );
    // As `<keys>` writes it, and reads it back.
    assert_eq!(y_core::keys::parse_keys(&alt_enter.text()), Some(alt_enter));
    let f9 = y_core::keys::parse_keys("F9").unwrap();
    let (table, _) = KeyTable::new(&[KeyEntry {
        action: Shortcut::Properties,
        keys: vec![f9],
    }]);
    assert_eq!(table.find(f9), Some(Shortcut::Properties));
    assert_eq!(table.find(alt_enter), None);
}

#[test]
fn every_shortcut_survives_the_trip_through_a_message() {
    for shortcut in ALL {
        assert_eq!(Shortcut::from(shortcut as usize), Some(shortcut));
    }
    assert_eq!(Shortcut::from(0), None);
}
