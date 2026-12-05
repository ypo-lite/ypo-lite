//! Key names as written in a settings file (`F12`, `PageUp`, `Semicolon`)
//! and back: what [`Hotkey::parse`](super::Hotkey::parse) reads and what
//! [`Hotkey`](super::Hotkey)'s `Display` writes.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Virtual-key code for a key name, as written in a settings file.
///
/// Letters, digits, `F1`-`F24`, `Numpad0`-`Numpad9`, the named keys below,
/// and `0x…` for a raw virtual-key code — the escape hatch for a key with no
/// name here, and the form [`key_name`] falls back to, so the two round trip.
///
/// The punctuation names (`Semicolon`, `Slash`, `Quote`, …) are aliases for
/// the `OEM…` codes at the position those characters occupy on a US layout.
/// The code is what gets registered, so on another layout the key is where
/// that layout puts it, not where the name says. `OEM7` says the same thing
/// without the implication.
pub fn key_from_name(name: &str) -> Option<VIRTUAL_KEY> {
    // `LAUNCH_APP2`, `Launch-App2` and `LaunchApp2` are the same key.
    let upper: String = name
        .to_ascii_uppercase()
        .chars()
        .filter(|c| !matches!(c, '_' | '-'))
        .collect();
    let bytes = upper.as_bytes();

    // Single letter or digit: the virtual-key code is the ASCII code itself.
    if bytes.len() == 1 && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit()) {
        return Some(VIRTUAL_KEY(bytes[0] as u16));
    }

    if let Some(digits) = upper.strip_prefix("0X")
        && let Ok(code) = u16::from_str_radix(digits, 16)
        && code != 0
    {
        return Some(VIRTUAL_KEY(code));
    }

    if let Some(number) = upper.strip_prefix('F')
        && let Ok(index) = number.parse::<u16>()
        && (1..=24).contains(&index)
    {
        return Some(VIRTUAL_KEY(0x6F + index)); // VK_F1 == 0x70
    }

    if let Some(digit) = upper.strip_prefix("NUMPAD")
        && let Ok(index) = digit.parse::<u16>()
        && index <= 9
    {
        return Some(VIRTUAL_KEY(VK_NUMPAD0.0 + index));
    }

    Some(match upper.as_str() {
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "SPACE" => VK_SPACE,
        "TAB" => VK_TAB,
        "ENTER" | "RETURN" => VK_RETURN,
        "BACKSPACE" | "BACK" => VK_BACK,
        "INSERT" | "INS" => VK_INSERT,
        "DELETE" | "DEL" => VK_DELETE,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PAGEUP" | "PGUP" => VK_PRIOR,
        "PAGEDOWN" | "PGDN" => VK_NEXT,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "PRINTSCREEN" | "PRTSC" | "SNAPSHOT" => VK_SNAPSHOT,
        "PAUSE" => VK_PAUSE,
        "CLEAR" => VK_CLEAR,
        "MENU" | "APPS" | "CONTEXTMENU" => VK_APPS,
        "CAPSLOCK" | "CAPITAL" => VK_CAPITAL,
        "SCROLLLOCK" | "SCROLL" => VK_SCROLL,

        // Numeric keypad. Distinct codes from the number row, which is the
        // point: a hotkey on the keypad does not fire on the row above it.
        "NUMLOCK" => VK_NUMLOCK,
        "NUMADD" | "NUMPLUS" => VK_ADD,
        "NUMSUB" | "NUMMINUS" => VK_SUBTRACT,
        "NUMMUL" | "NUMSTAR" => VK_MULTIPLY,
        "NUMDIV" | "NUMSLASH" => VK_DIVIDE,
        "NUMDECIMAL" | "NUMDOT" => VK_DECIMAL,

        // Punctuation, by code and by US-layout position — see above.
        "OEM1" | "SEMICOLON" => VK_OEM_1,
        "OEM2" | "SLASH" => VK_OEM_2,
        "OEM3" | "TILDE" | "BACKQUOTE" => VK_OEM_3,
        "OEM4" | "LBRACKET" => VK_OEM_4,
        "OEM5" | "BACKSLASH" => VK_OEM_5,
        "OEM6" | "RBRACKET" => VK_OEM_6,
        "OEM7" | "QUOTE" => VK_OEM_7,
        "OEM8" => VK_OEM_8,
        // The extra key of an ISO keyboard, next to the left Shift: `<` and
        // `>` on most European layouts.
        "OEM102" | "<" | "LESS" => VK_OEM_102,
        "PLUS" | "EQUALS" => VK_OEM_PLUS,
        "COMMA" => VK_OEM_COMMA,
        "MINUS" => VK_OEM_MINUS,
        "PERIOD" | "DOT" => VK_OEM_PERIOD,

        // Media and browser keys. Bound on most keyboards already, which is
        // exactly why a tool may want to take one over.
        "VOLUMEMUTE" => VK_VOLUME_MUTE,
        "VOLUMEDOWN" => VK_VOLUME_DOWN,
        "VOLUMEUP" => VK_VOLUME_UP,
        "MEDIANEXT" => VK_MEDIA_NEXT_TRACK,
        "MEDIAPREV" => VK_MEDIA_PREV_TRACK,
        "MEDIASTOP" => VK_MEDIA_STOP,
        "MEDIAPLAYPAUSE" | "MEDIAPLAY" => VK_MEDIA_PLAY_PAUSE,
        "BROWSERBACK" => VK_BROWSER_BACK,
        "BROWSERFORWARD" => VK_BROWSER_FORWARD,
        "BROWSERREFRESH" => VK_BROWSER_REFRESH,
        "BROWSERSTOP" => VK_BROWSER_STOP,
        "BROWSERSEARCH" => VK_BROWSER_SEARCH,
        "BROWSERFAVORITES" => VK_BROWSER_FAVORITES,
        "BROWSERHOME" => VK_BROWSER_HOME,
        "LAUNCHMAIL" => VK_LAUNCH_MAIL,
        "LAUNCHMEDIA" | "LAUNCHMEDIASELECT" => VK_LAUNCH_MEDIA_SELECT,
        "LAUNCHAPP1" => VK_LAUNCH_APP1,
        "LAUNCHAPP2" => VK_LAUNCH_APP2,

        _ => return None,
    })
}

/// The name [`key_from_name`] accepts for `key`, or its hexadecimal code —
/// which [`key_from_name`] also accepts, so every key survives the round trip.
pub fn key_name(key: VIRTUAL_KEY) -> String {
    let code = key.0;

    if (b'A' as u16..=b'Z' as u16).contains(&code) || (b'0' as u16..=b'9' as u16).contains(&code) {
        return (code as u8 as char).to_string();
    }
    if (0x70..=0x87).contains(&code) {
        return format!("F{}", code - 0x6F);
    }
    if (VK_NUMPAD0.0..=VK_NUMPAD0.0 + 9).contains(&code) {
        return format!("Numpad{}", code - VK_NUMPAD0.0);
    }

    // Canonical names only: the aliases above all resolve to one of these.
    for name in [
        "Esc",
        "Space",
        "Tab",
        "Enter",
        "Backspace",
        "Insert",
        "Delete",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Left",
        "Right",
        "Up",
        "Down",
        "PrintScreen",
        "Pause",
        "Clear",
        "Menu",
        "CapsLock",
        "ScrollLock",
        "NumLock",
        "NumAdd",
        "NumSub",
        "NumMul",
        "NumDiv",
        "NumDecimal",
        "OEM1",
        "OEM2",
        "OEM3",
        "OEM4",
        "OEM5",
        "OEM6",
        "OEM7",
        "OEM8",
        "<",
        "Plus",
        "Comma",
        "Minus",
        "Period",
        "VolumeMute",
        "VolumeDown",
        "VolumeUp",
        "MediaNext",
        "MediaPrev",
        "MediaStop",
        "MediaPlayPause",
        "BrowserBack",
        "BrowserForward",
        "BrowserRefresh",
        "BrowserStop",
        "BrowserSearch",
        "BrowserFavorites",
        "BrowserHome",
        "LaunchMail",
        "LaunchMedia",
        "LaunchApp1",
        "LaunchApp2",
    ] {
        if key_from_name(name) == Some(key) {
            return name.to_owned();
        }
    }

    format!("0x{code:02X}")
}
