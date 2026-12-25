//! Key combinations as a window's shortcuts see them and as settings files
//! write them, and the table of an app's keys (its defaults with the file's
//! entries over them). The names are [`crate::hotkey`]'s (`Ctrl+Alt+F`,
//! `F7`, `PageUp`, `Tab`), and `,` for the comma (`Ctrl+,`); the Windows key
//! is not one a window can have.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MAPVK_VK_TO_CHAR, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, MapVirtualKeyW,
    VIRTUAL_KEY, VK_OEM_2, VK_OEM_COMMA,
};

use crate::hotkey::{Hotkey, key_name};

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
        } else if let Some(typed) = typed_by(self.key) {
            text.push(typed);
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

/// What the key types on the keyboard in use, for the one whose place has no
/// name of its own (`/` on a US keyboard, `:` on a French one).
fn typed_by(key: u16) -> Option<char> {
    if key != VK_OEM_2.0 {
        return None;
    }
    // SAFETY: no pointer is passed.
    let typed = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_CHAR) };
    // The high bit marks a dead key.
    char::from_u32(typed & 0x7FFF_FFFF).filter(|c| c.is_ascii_punctuation())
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

mod list;
pub use list::{KeyEdit, KeyList};

/// An action and the keys it takes instead of its own (none: no key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEntry<A> {
    pub action: A,
    pub keys: Vec<Keys>,
}

/// A key given to two actions: the later one goes without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clash<A> {
    pub keys: Keys,
    pub kept: A,
    pub lost: A,
}

/// The keys in use: an app's defaults, with the entries of its file over
/// them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyTable<A> {
    entries: Vec<(Keys, A)>,
}

impl<A: Copy + PartialEq> KeyTable<A> {
    /// `defaults`, with each action of `given` taking the keys given instead
    /// of its own (none: no key). A key given takes it from another action's
    /// default too, without a word: that is what was asked. A key given to
    /// two actions stays with the first, and is a [`Clash`].
    pub fn new(defaults: &[(Keys, A)], given: &[KeyEntry<A>]) -> (Self, Vec<Clash<A>>) {
        let mut entries: Vec<(Keys, A)> = Vec::new();
        let mut clashes = Vec::new();
        for KeyEntry { action, keys } in given {
            for &keys in keys {
                match entries.iter().find(|(k, _)| *k == keys) {
                    Some(&(_, kept)) if kept != *action => clashes.push(Clash {
                        keys,
                        kept,
                        lost: *action,
                    }),
                    Some(_) => {}
                    None => entries.push((keys, *action)),
                }
            }
        }
        let named = |action: A| given.iter().any(|entry| entry.action == action);
        for &(keys, action) in defaults {
            if !named(action) && !entries.iter().any(|(k, _)| *k == keys) {
                entries.push((keys, action));
            }
        }
        (Self { entries }, clashes)
    }

    /// The action of a key, if any.
    pub fn find(&self, keys: Keys) -> Option<A> {
        self.entries
            .iter()
            .find(|(k, _)| *k == keys)
            .map(|&(_, action)| action)
    }

    /// The keys of an action, the first being the one menus show.
    pub fn keys_of(&self, action: A) -> impl Iterator<Item = Keys> + '_ {
        self.entries
            .iter()
            .filter(move |(_, a)| *a == action)
            .map(|&(keys, _)| keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn entries_go_over_the_defaults_and_a_key_has_one_action() {
        let defaults = [
            (Keys::ctrl(1), 'a'),
            (Keys::ctrl(2), 'b'),
            (Keys::ctrl(3), 'c'),
        ];
        let given = [
            KeyEntry {
                action: 'a',
                keys: vec![Keys::ctrl(2)],
            },
            KeyEntry {
                action: 'c',
                keys: vec![],
            },
            KeyEntry {
                action: 'd',
                keys: vec![Keys::ctrl(2)],
            },
        ];
        let (table, clashes) = KeyTable::new(&defaults, &given);
        assert_eq!(
            table.find(Keys::ctrl(2)),
            Some('a'),
            "taken from b's default"
        );
        assert_eq!(table.find(Keys::ctrl(1)), None);
        assert_eq!(table.keys_of('c').count(), 0);
        assert_eq!(
            clashes,
            [Clash {
                keys: Keys::ctrl(2),
                kept: 'a',
                lost: 'd'
            }]
        );
    }
}
