//! Favourites (phase 4, D3): `<favourites>` of `y-plore-folders.xml` (see
//! [`crate::folders`], which reads and writes that file; y-plore and
//! y-plore-config both change it, one change at a time).
//!
//! ```xml
//! <favourites>
//!   <folder path="C:\Dev" name="Dev" key="Alt+1" icon="code" color="blue"/>
//!   <folder path="D:\Photos"/>
//! </favourites>
//! ```
//!
//! `name` defaults to the folder's name; `key` is optional: the first nine
//! favourites without one get `Alt+1`…`Alt+9`, in order (see [`keys`]).
//! `icon` and `color` give the folder a look (see [`crate::look`]): names of
//! the catalog of icons and colours (`catalog.rs`).

use windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
};
use y_core::hotkey::Hotkey;
use y_core::xml::Element;

use crate::look::Look;

/// A key combination for a favourite (as the window's shortcuts see one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The virtual-key code.
    pub key: u16,
}

impl Keys {
    /// `Alt+n`, for n in 1…9.
    pub fn alt_digit(n: usize) -> Keys {
        Keys {
            ctrl: false,
            alt: true,
            shift: false,
            key: u16::from(b'0') + n as u16,
        }
    }

    /// As shown: "Ctrl+Alt+F", "Alt+1".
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
        match self.key {
            k @ (0x30..=0x39 | 0x41..=0x5A) => text.push(char::from(k as u8)),
            k @ 0x70..=0x87 => text.push_str(&format!("F{}", k - 0x6F)),
            k => text.push_str(&format!("#{k}")),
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

/// One favourite folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Favourite {
    pub path: String,
    pub name: String,
    /// Its own key, if the file gives one.
    pub key: Option<Keys>,
    /// Its look (`icon`, `color`), the folder's own if the file gives none.
    pub look: Look,
}

impl Favourite {
    /// A new favourite: the folder's name, no key, no look.
    pub fn new(path: &str) -> Favourite {
        Favourite {
            path: path.to_string(),
            name: default_name(path),
            key: None,
            look: Look::default(),
        }
    }
}

/// The same folder, as favourites compare them: ignoring ASCII case and a
/// trailing separator.
pub fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

/// A folder's name for a new favourite: its last part, or the drive (`C:`).
pub fn default_name(path: &str) -> String {
    let trimmed = path.trim_end_matches('\\');
    match trimmed.rsplit_once('\\') {
        Some((_, last)) if !last.is_empty() => last.to_string(),
        _ => trimmed.to_string(),
    }
}

/// Reads `<favourites>` of the file `file` into `list`; what is wrong goes
/// to `warnings`.
pub(crate) fn read(
    favourites: Element<'_>,
    file: &str,
    list: &mut Vec<Favourite>,
    warnings: &mut Vec<String>,
) {
    for (name, _) in favourites.attributes() {
        warnings.push(format!(
            "{file}: unknown setting \"{name}\" in <favourites> (line {})",
            favourites.line()
        ));
    }
    for folder in favourites.children() {
        let line = folder.line();
        if folder.name() != "folder" {
            warnings.push(format!(
                "{file}: <{}> is not a favourite, <folder> is (line {line})",
                folder.name()
            ));
            continue;
        }
        let mut favourite = Favourite {
            path: String::new(),
            name: String::new(),
            key: None,
            look: Look::default(),
        };
        let (mut icon, mut color) = (None, None);
        for (name, value) in folder.attributes() {
            match name {
                "icon" => icon = Some(value),
                "color" => color = Some(value),
                "path" => favourite.path = value.trim().to_string(),
                "name" => favourite.name = value.trim().to_string(),
                "key" => match parse_keys(value) {
                    Some(keys) => favourite.key = Some(keys),
                    None => warnings.push(format!(
                        "{file}: \"{value}\" is not a key for a favourite, as \"Alt+1\" or \"Ctrl+Alt+D\" (line {line})"
                    )),
                },
                _ => warnings.push(format!(
                    "{file}: unknown setting \"{name}\" in <folder> (line {line})"
                )),
            }
        }
        favourite.look = Look::parse(icon, color);
        if favourite.path.is_empty() {
            warnings.push(format!(
                "{file}: a favourite <folder> needs a path (line {line})"
            ));
            continue;
        }
        if list.iter().any(|f| same_folder(&f.path, &favourite.path)) {
            warnings.push(format!(
                "{file}: \"{}\" is a favourite twice; the first one is kept (line {line})",
                favourite.path
            ));
            continue;
        }
        if favourite.name.is_empty() {
            favourite.name = default_name(&favourite.path);
        }
        list.push(favourite);
    }
}

/// A key as written; the Windows key is not one a window can have.
fn parse_keys(text: &str) -> Option<Keys> {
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

/// Each favourite's key: its own, else `Alt+1`…`Alt+9` for the first nine
/// without one (a digit some favourite took for itself is skipped).
/// In the order of `favourites`; `None` past the ninth.
pub fn keys(favourites: &[Favourite]) -> Vec<Option<Keys>> {
    let taken: Vec<Keys> = favourites.iter().filter_map(|f| f.key).collect();
    let mut digits = (1..=9).map(Keys::alt_digit).filter(|k| !taken.contains(k));
    favourites
        .iter()
        .map(|f| f.key.or_else(|| digits.next()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    /// The favourites of a folders file holding `inside` as its content.
    fn folders(inside: &str) -> crate::settings::Loaded {
        Settings::parse_both(
            None,
            Some(&format!("<y-plore-folders>{inside}</y-plore-folders>")),
        )
    }

    #[test]
    fn a_favourites_look_is_read_and_unknown_names_are_kept() {
        let loaded = folders(
            r#"<favourites>
                 <folder path="C:\Dev" icon="code" color="blue"/>
                 <folder path="D:\" icon="rust"/>
                 <folder path="E:\" icon="star" color="mauve"/>
               </favourites>"#,
        );
        let favourites = &loaded.settings.favourites;
        assert_eq!(favourites[0].look, Look::parse(Some("code"), Some("blue")));
        assert_eq!(favourites[1].look.icon_text(), Some("rust"));
        assert_eq!(favourites[2].look, Look::parse(Some("star"), Some("mauve")));
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
        assert!(
            loaded.warnings[1].contains("mauve"),
            "{:?}",
            loaded.warnings
        );
    }

    #[test]
    fn favourites_are_read_with_their_names_and_keys() {
        let loaded = folders(
            r#"<favourites>
                 <folder path="C:\Dev\" name="Code" key="Ctrl+Alt+D"/>
                 <folder path="D:\Photos"/>
                 <folder name="no path"/>
                 <folder path="c:\dev"/>
                 <folder path="E:\" key="Win+E"/>
               </favourites>"#,
        );
        let favourites = &loaded.settings.favourites;
        assert_eq!(favourites.len(), 3);
        assert_eq!(favourites[0].name, "Code");
        assert_eq!(
            favourites[0].key,
            Some(Keys {
                ctrl: true,
                alt: true,
                shift: false,
                key: u16::from(b'D')
            })
        );
        assert_eq!(favourites[1].name, "Photos", "the folder's name by default");
        assert_eq!(favourites[2].name, "E:");
        assert_eq!(
            loaded.warnings.len(),
            3,
            "no path, twice, a Win key: {:?}",
            loaded.warnings
        );
    }

    #[test]
    fn a_key_is_written_as_it_is_read_back() {
        for written in [
            "Alt+1",
            "Ctrl+Alt+D",
            "Ctrl+Shift+F5",
            "Alt+Home",
            "Ctrl+Numpad7",
        ] {
            let keys = parse_keys(written).expect(written);
            assert_eq!(parse_keys(&keys.text()), Some(keys), "{written}");
        }
        assert_eq!(Keys::alt_digit(3).text(), "Alt+3");
    }

    #[test]
    fn the_first_nine_without_a_key_get_alt_digits() {
        let favourite = |key: Option<Keys>| Favourite {
            key,
            ..Favourite::new(r"C:\x")
        };
        let own = Keys::alt_digit(2);
        let list: Vec<Favourite> = [None, Some(own), None]
            .into_iter()
            .chain(std::iter::repeat_n(None, 9))
            .map(favourite)
            .collect();
        let keys = keys(&list);
        assert_eq!(keys[0], Some(Keys::alt_digit(1)));
        assert_eq!(keys[1], Some(own));
        assert_eq!(keys[2], Some(Keys::alt_digit(3)), "Alt+2 is taken");
        assert_eq!(keys[8], Some(Keys::alt_digit(9)));
        assert_eq!(keys[9], None, "the digits are used up");
        assert_eq!(Keys::alt_digit(4).label(), "Alt+4");
    }
}
