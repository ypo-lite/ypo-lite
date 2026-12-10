//! Key combinations as the window's shortcuts see them, and as the files
//! write them: a favourite's `key` (`y-plore-folders.xml`) and the `keys` of
//! `<keys>` (`y-plore.xml`, roadmap slice 17, `docs/design/keys-plan.md`).
//! The names are `y_core::hotkey`'s (`Ctrl+Alt+F`, `F7`, `PageUp`, `Tab`),
//! and `,` for the comma (`Ctrl+,`); the Windows key is not one a window can
//! have.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_OEM_COMMA,
};
use y_core::hotkey::{Hotkey, key_name};
use y_core::xml::Element;
use y_core::xml::kept;

use super::{FILE_NAME, Loaded};
use crate::shortcuts::{KeyEntry, KeyTable, Shortcut};

/// The attributes of a `<key>`, in the order they are written.
pub(super) const KEY_ATTRS: &[&str] = &["action", "keys"];

/// A key combination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The virtual-key code.
    pub key: u16,
}

impl Keys {
    /// A key with no modifier.
    pub const fn plain(key: u16) -> Keys {
        Keys {
            ctrl: false,
            alt: false,
            shift: false,
            key,
        }
    }

    pub const fn ctrl(key: u16) -> Keys {
        Keys {
            ctrl: true,
            ..Keys::plain(key)
        }
    }

    pub const fn alt(key: u16) -> Keys {
        Keys {
            alt: true,
            ..Keys::plain(key)
        }
    }

    pub const fn shift(key: u16) -> Keys {
        Keys {
            shift: true,
            ..Keys::plain(key)
        }
    }

    pub const fn ctrl_shift(key: u16) -> Keys {
        Keys {
            ctrl: true,
            shift: true,
            ..Keys::plain(key)
        }
    }

    pub const fn ctrl_alt(key: u16) -> Keys {
        Keys {
            ctrl: true,
            alt: true,
            ..Keys::plain(key)
        }
    }

    /// `Alt+n`, for n in 1…9.
    pub fn alt_digit(n: usize) -> Keys {
        Keys::alt(u16::from(b'0') + n as u16)
    }

    /// As shown in menus and tooltips: "Ctrl+Alt+F", "Alt+1", "Ctrl+PageUp",
    /// "Ctrl+,".
    pub fn label(&self) -> String {
        let mut text = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if on {
                text.push_str(name);
            }
        }
        if self.key == VK_OEM_COMMA.0 {
            text.push(',');
        } else {
            text.push_str(&key_name(VIRTUAL_KEY(self.key)));
        }
        text
    }

    /// As written in the file, for any key: what [`parse_keys`] reads back.
    pub fn text(&self) -> String {
        let mut modifiers = 0;
        for (on, modifier) in [
            (self.ctrl, MOD_CONTROL),
            (self.alt, MOD_ALT),
            (self.shift, MOD_SHIFT),
        ] {
            if on {
                modifiers |= modifier.0;
            }
        }
        Hotkey::new(HOT_KEY_MODIFIERS(modifiers), VIRTUAL_KEY(self.key)).to_string()
    }
}

/// One key combination as written (`Ctrl+Alt+D`, `F7`, `Ctrl+,`).
pub fn parse_keys(text: &str) -> Option<Keys> {
    let text = text.trim();
    // The comma's own name, for the shared parser.
    let named;
    let text = match text.strip_suffix(',') {
        Some(rest) if rest.is_empty() || rest.ends_with('+') => {
            named = format!("{rest}Comma");
            named.as_str()
        }
        _ => text,
    };
    let hotkey = Hotkey::parse(text)?;
    let modifiers = hotkey.modifiers.0;
    if modifiers & MOD_WIN.0 != 0 {
        return None;
    }
    Some(Keys {
        ctrl: modifiers & MOD_CONTROL.0 != 0,
        alt: modifiers & MOD_ALT.0 != 0,
        shift: modifiers & MOD_SHIFT.0 != 0,
        key: hotkey.key.0,
    })
}

/// Several combinations, separated by commas (`Ctrl+L, Alt+D, F4`); a comma
/// right after `+`, or alone, is the comma key (`Ctrl+,`). Empty: none.
/// `Err` names the first part that is not a key.
pub fn parse_key_list(text: &str) -> Result<Vec<Keys>, String> {
    let mut keys = Vec::new();
    let mut part = String::new();
    let take = |part: &mut String, keys: &mut Vec<Keys>| -> Result<(), String> {
        let written = part.trim();
        if !written.is_empty() {
            keys.push(parse_keys(written).ok_or_else(|| written.to_string())?);
        }
        part.clear();
        Ok(())
    };
    for c in text.chars() {
        let key_here = {
            let before = part.trim_end();
            before.is_empty() || before.ends_with('+')
        };
        if c == ',' && !key_here {
            take(&mut part, &mut keys)?;
        } else {
            part.push(c);
        }
    }
    take(&mut part, &mut keys)?;
    Ok(keys)
}

/// A list as written in the file: what [`parse_key_list`] reads back.
pub fn key_list_text(keys: &[Keys]) -> String {
    keys.iter()
        .map(|k| {
            if k.key == VK_OEM_COMMA.0 {
                k.label()
            } else {
                k.text()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reads `<keys>`: each `<key action keys>` an entry of
/// `loaded.settings.keys`. What is wrong warns and leaves the entry out (its
/// action keeps its default keys); the rest loads.
pub(super) fn read(list: Element<'_>, loaded: &mut Loaded) {
    let warn = |loaded: &mut Loaded, what: String, line: u32| {
        loaded
            .warnings
            .push(format!("{FILE_NAME}: {what} (line {line})"));
    };
    for (name, _) in list.attributes() {
        warn(
            loaded,
            format!("unknown setting \"{name}\" in <keys>"),
            list.line(),
        );
    }
    let mut entries: Vec<KeyEntry> = Vec::new();
    let (items, tail) = kept::walk(list, |element| {
        let line = element.line();
        if element.name() != "key" {
            let what = format!("<{}> is not expected in <keys>, <key> is", element.name());
            warn(loaded, what, line);
            return None;
        }
        let (mut action, mut written) = (None, None);
        for (name, value) in element.attributes() {
            match name {
                "action" => action = Some(value),
                "keys" => written = Some(value),
                _ => warn(loaded, format!("unknown setting \"{name}\" in <key>"), line),
            }
        }
        let Some(action) = action else {
            warn(loaded, "a <key> needs an action".to_string(), line);
            return None;
        };
        let Some(shortcut) = Shortcut::from_name(action) else {
            warn(
                loaded,
                format!("\"{action}\" is not an action of <keys>"),
                line,
            );
            return None;
        };
        let Some(written) = written else {
            let what = format!("the <key> of {action} needs keys (keys=\"\" for none)");
            warn(loaded, what, line);
            return None;
        };
        let keys = match parse_key_list(written) {
            Ok(keys) => keys,
            Err(part) => {
                let what = format!(
                    "\"{part}\" is not a key, as \"Ctrl+Alt+N\" or \"F7\": {action} keeps its own"
                );
                warn(loaded, what, line);
                return None;
            }
        };
        if entries.iter().any(|entry| entry.action == shortcut) {
            let what = format!("{action} has a <key> already: the first one is used");
            warn(loaded, what, line);
            return None;
        }
        entries.push(KeyEntry {
            action: shortcut,
            keys,
        });
        Some(((), KEY_ATTRS))
    });
    let (_, clashes) = KeyTable::new(&entries);
    for clash in clashes {
        let name = |s: Shortcut| s.name().unwrap_or_default();
        loaded.warnings.push(format!(
            "{FILE_NAME}: {} is the key of {} in <keys>: {} goes without it",
            clash.keys.label(),
            name(clash.kept),
            name(clash.lost)
        ));
    }
    loaded.kept.keys = items.into_iter().map(|(_, part)| part).collect();
    loaded.kept.section_mut("keys").tail = tail;
    loaded.settings.keys = entries;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn keys_read_from_the_file_with_what_is_wrong_said() {
        let loaded = Settings::parse(
            r#"<y-plore><keys>
                <key action="copy-to-other" keys="F5"/>
                <key action="Settings" keys=""/>
                <key action="go-box" keys="Ctrl+L, Alt+G"/>
                <key action="fly" keys="F9"/>
                <key action="move-to-other" keys="F5, Ctrl+Nope"/>
                <key action="copy-to-other" keys="F6"/>
                <key action="filter" keys="F5" x="1"/>
                <key keys="F9"/>
                <shortcut/>
            </keys></y-plore>"#,
        );
        let actions: Vec<Shortcut> = loaded.settings.keys.iter().map(|e| e.action).collect();
        assert_eq!(
            actions,
            [
                Shortcut::CopyToOther,
                Shortcut::Settings,
                Shortcut::GoBox,
                Shortcut::Filter
            ]
        );
        assert_eq!(loaded.settings.keys[1].keys, []);
        assert_eq!(loaded.settings.keys[2].keys.len(), 2);
        // fly, Ctrl+Nope, copy-to-other twice, x, no action, <shortcut>, and
        // F5 given to filter too.
        assert_eq!(loaded.warnings.len(), 7, "{:#?}", loaded.warnings);
        assert!(
            loaded.warnings[6].contains("F5 is the key of copy-to-other"),
            "{}",
            loaded.warnings[6]
        );
        assert_eq!(loaded.kept.keys.len(), 4);
    }

    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F4, VK_F7, VK_PRIOR, VK_TAB};

    #[test]
    fn a_key_reads_with_its_modifiers() {
        assert_eq!(
            parse_keys("Ctrl+Alt+D"),
            Some(Keys::ctrl_alt(u16::from(b'D')))
        );
        assert_eq!(parse_keys(" F7 "), Some(Keys::plain(VK_F7.0)));
        assert_eq!(parse_keys("ctrl+pgup"), Some(Keys::ctrl(VK_PRIOR.0)));
        assert_eq!(
            parse_keys("Ctrl+Shift+Tab"),
            Some(Keys::ctrl_shift(VK_TAB.0))
        );
        assert_eq!(parse_keys("Ctrl+,"), Some(Keys::ctrl(VK_OEM_COMMA.0)));
        assert_eq!(parse_keys("Ctrl+Comma"), Some(Keys::ctrl(VK_OEM_COMMA.0)));
        assert_eq!(parse_keys("Win+E"), None, "not a window's key");
        assert_eq!(parse_keys("Ctrl+"), None);
        assert_eq!(parse_keys("Ctrl+Nope"), None);
    }

    #[test]
    fn a_key_is_shown_and_written_back() {
        for keys in [
            Keys::alt_digit(4),
            Keys::ctrl_shift(VK_TAB.0),
            Keys::ctrl(VK_PRIOR.0),
            Keys::ctrl(VK_OEM_COMMA.0),
            Keys::plain(VK_F4.0),
        ] {
            assert_eq!(parse_keys(&keys.text()), Some(keys), "{}", keys.text());
            assert_eq!(parse_keys(&keys.label()), Some(keys), "{}", keys.label());
        }
        assert_eq!(Keys::alt_digit(4).label(), "Alt+4");
        assert_eq!(Keys::ctrl(VK_PRIOR.0).label(), "Ctrl+PageUp");
        assert_eq!(Keys::ctrl(VK_OEM_COMMA.0).label(), "Ctrl+,");
    }

    #[test]
    fn a_list_reads_with_commas_and_the_comma_key_in_it() {
        assert_eq!(
            parse_key_list("Ctrl+L, Alt+D,F4"),
            Ok(vec![
                Keys::ctrl(u16::from(b'L')),
                Keys::alt(u16::from(b'D')),
                Keys::plain(VK_F4.0)
            ])
        );
        assert_eq!(
            parse_key_list("Ctrl+, , F7"),
            Ok(vec![Keys::ctrl(VK_OEM_COMMA.0), Keys::plain(VK_F7.0)])
        );
        assert_eq!(
            parse_key_list("F7, Ctrl+,"),
            Ok(vec![Keys::plain(VK_F7.0), Keys::ctrl(VK_OEM_COMMA.0)])
        );
        assert_eq!(parse_key_list("  "), Ok(Vec::new()), "none");
        assert_eq!(
            parse_key_list("F7, Ctrl+Nope"),
            Err("Ctrl+Nope".to_string())
        );
    }

    #[test]
    fn a_list_is_written_back() {
        let keys = vec![
            Keys::ctrl(VK_OEM_COMMA.0),
            Keys::alt(u16::from(b'D')),
            Keys::plain(VK_F4.0),
        ];
        let text = key_list_text(&keys);
        assert_eq!(parse_key_list(&text), Ok(keys), "{text}");
    }
}
