use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_LAUNCH_APP2,
    VK_LAUNCH_MAIL, VK_OEM_102,
};

use super::*;

#[test]
fn parses_a_combination() {
    let hotkey = Hotkey::parse("Win+Shift+F12").expect("valid");
    assert_eq!(hotkey.key, VIRTUAL_KEY(0x7B));
    assert!(hotkey.has(MOD_WIN) && hotkey.has(MOD_SHIFT) && hotkey.has(MOD_NOREPEAT));
    assert!(!hotkey.has(MOD_ALT) && !hotkey.has(MOD_CONTROL));
}

#[test]
fn round_trips_through_display() {
    for text in [
        "Win+Shift+F12",
        "Ctrl+Alt+A",
        "Win+Space",
        "Ctrl+PageDown",
        "Win+<",
        "LaunchApp2",
    ] {
        let hotkey = Hotkey::parse(text).expect("valid");
        assert_eq!(hotkey.to_string(), text);
    }
}

#[test]
fn is_case_and_space_insensitive() {
    assert_eq!(
        Hotkey::parse("ctrl + alt + del"),
        Hotkey::parse("Ctrl+Alt+Delete")
    );
}

#[test]
fn understands_iso_and_launch_keys() {
    assert_eq!(Hotkey::parse("Win+<").map(|h| h.key), Some(VK_OEM_102));
    assert_eq!(
        Hotkey::parse("LAUNCH_APP2").map(|h| h.key),
        Some(VK_LAUNCH_APP2)
    );
    assert_eq!(
        Hotkey::parse("launch-mail").map(|h| h.key),
        Some(VK_LAUNCH_MAIL)
    );
}

#[test]
fn rejects_nonsense() {
    for text in ["", "Win+", "Ctrl", "Ctrl+A+B", "Win+F25", "Ctrl+Nope"] {
        assert!(Hotkey::parse(text).is_none(), "{text} should not parse");
    }
}
