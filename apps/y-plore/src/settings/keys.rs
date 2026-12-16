//! Key combinations as the window's shortcuts see them, and as the files
//! write them: a favourite's `key` (`y-plore-folders.xml`) and the `keys` of
//! `<keys>` (`y-plore.xml`, roadmap slice 17, `docs/design/keys.md`).
//! The names are `y_core::hotkey`'s (`Ctrl+Alt+F`, `F7`, `PageUp`, `Tab`),
//! and `,` for the comma (`Ctrl+,`); the Windows key is not one a window can
//! have.

use y_core::xml::Element;
use y_core::xml::kept;

use super::{FILE_NAME, Loaded};
use crate::shortcuts::{KeyEntry, KeyTable, Shortcut};

pub use y_core::keys::{Keys, key_list_text, parse_key_list, parse_keys};

/// The attributes of a `<key>`, in the order they are written.
pub(super) const KEY_ATTRS: &[&str] = &["action", "keys"];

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
}
