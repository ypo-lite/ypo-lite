//! Choosing a favourite's key: `ui-kit`'s key picker in a dialog, as
//! `y-coustic-config` does (`key_edit.rs`).
//!
//! The combination stays in [`KeyEditUi`] until OK, so half a combination
//! never reaches the file and Cancel writes nothing. A key y-plore would not
//! use (one of its own, another favourite's) is said under the combination,
//! by y-plore's own table (`y_plore::shortcuts`); it is a warning and not a
//! refusal, as y-plore only leaves such a key out.

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_CONTROL, VIRTUAL_KEY};
use windows_reactor::*;
use y_plore::folders::Folders;
use y_plore::settings::favourites::{Favourite, Keys, same_folder};
use y_plore::shortcuts::{KeyTable, favourite_keys};

use crate::folders_edit::FolderEdit;
use crate::ui::editor::modal;
use crate::ui::key_picker::{KeyPickerEvents, KeyPickerUi, key_picker_with};
use crate::ui::keys::{self, KeyCategory};
use crate::ui::keys_screen::{SHORTCUT_RULES, combined, labels, parts};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// The dialog: the favourite it is open on (by its folder), the combination
/// so far, and the picker's category and search.
#[derive(Clone, Default, Debug)]
pub struct KeyEditUi {
    pub open: Option<String>,
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: Option<VIRTUAL_KEY>,
    pub picker: KeyPickerUi,
}

#[derive(Clone, Debug)]
pub enum KeyMsg {
    Open(String),
    Key(VIRTUAL_KEY),
    Modifier(HOT_KEY_MODIFIERS),
    Category(KeyCategory),
    Search(String),
    SearchChosen(String),
    Closed { accepted: bool },
}

/// What y-plore would say of `keys` for the favourite `path`, if anything.
/// `table`: the keys y-plore uses (`<keys>` as being edited).
pub fn key_problem(
    table: &KeyTable,
    favourites: &[Favourite],
    path: &str,
    keys: Keys,
) -> Option<String> {
    let label = labels(keys).join("+");
    if table.find(keys).is_some() {
        return Some(format!(
            "⚠ {label} is one of Y-Plore's own keys: it would not be used"
        ));
    }
    let (effective, _) = favourite_keys(favourites, table);
    let other = favourites
        .iter()
        .zip(&effective)
        .find(|(f, k)| !same_folder(&f.path, path) && **k == Some(keys));
    if let Some((other, _)) = other {
        return Some(format!("⚠ {label} is the key of {}", other.name));
    }
    let function_key = (0x70..=0x87).contains(&keys.key);
    if !keys.ctrl && !keys.alt && !function_key {
        return Some(format!(
            "⚠ Without Ctrl or Alt, {label} is taken from typing everywhere in Y-Plore"
        ));
    }
    None
}

/// Settles a message of the dialog; the edit to write when OK is pressed on
/// a key.
pub fn settle(folders: &Folders, ui: &mut KeyEditUi, message: KeyMsg) -> Option<FolderEdit> {
    match message {
        KeyMsg::Open(path) => {
            let own = folders.favourite(&path)?.key;
            let (modifiers, key) = match own {
                Some(keys) => {
                    let (modifiers, key) = parts(keys);
                    (modifiers, Some(key))
                }
                None => (MOD_CONTROL, None),
            };
            *ui = KeyEditUi {
                open: Some(path),
                modifiers,
                key,
                picker: KeyPickerUi::opening_on(key),
            };
        }
        KeyMsg::Key(key) => ui.key = Some(key),
        KeyMsg::Modifier(modifier) => ui.modifiers = HOT_KEY_MODIFIERS(ui.modifiers.0 ^ modifier.0),
        KeyMsg::Category(category) => ui.picker.category = category,
        KeyMsg::Search(text) => ui.picker.search = text,
        KeyMsg::SearchChosen(suggestion) => {
            if let Some(key) = keys::from_suggestion(&suggestion) {
                ui.picker = KeyPickerUi::opening_on(Some(key));
                ui.key = Some(key);
            }
        }
        KeyMsg::Closed { accepted } => {
            let done = std::mem::take(ui);
            if accepted && let (Some(path), Some(key)) = (done.open, done.key) {
                return Some(FolderEdit::FavouriteKey(
                    path,
                    Some(combined(done.modifiers, key)),
                ));
            }
        }
    }
    None
}

/// The dialog, while one is open: over the whole window, bar included.
pub fn key_modal(
    table: &KeyTable,
    folders: &Folders,
    ui: &KeyEditUi,
    window: Viewport,
    context: &ViewContext<ConfigApp>,
) -> Option<View> {
    let path = ui.open.as_deref()?;
    let favourite = folders.favourite(path)?;
    let problem = ui.key.and_then(|key| {
        key_problem(
            table,
            &folders.favourites,
            path,
            combined(ui.modifiers, key),
        )
    });
    let events = KeyPickerEvents {
        on_key: context.callback(|key| Msg::Key(KeyMsg::Key(key))),
        on_modifier: context.callback(|modifier| Msg::Key(KeyMsg::Modifier(modifier))),
        on_category: context.callback(|category| Msg::Key(KeyMsg::Category(category))),
        on_search_changed: context.callback(|text| Msg::Key(KeyMsg::Search(text))),
        on_search_chosen: context.callback(|text| Msg::Key(KeyMsg::SearchChosen(text))),
    };
    Some(modal(
        window,
        format!("Key of the favourite {}", favourite.name),
        |viewport| {
            key_picker_with(
                ui.key,
                Some(ui.modifiers),
                &SHORTCUT_RULES,
                problem.as_deref(),
                &ui.picker,
                viewport,
                &events,
            )
        },
        ui.key.is_some(),
        context.callback(|()| Msg::Key(KeyMsg::Closed { accepted: false })),
        context.callback(|()| Msg::Key(KeyMsg::Closed { accepted: true })),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders_edit::apply;
    use windows::Win32::UI::Input::KeyboardAndMouse::MOD_ALT;

    fn letter(ctrl: bool, alt: bool, c: u8) -> Keys {
        Keys {
            ctrl,
            alt,
            shift: false,
            key: u16::from(c),
        }
    }

    #[test]
    fn a_key_is_judged_as_y_plore_judges_it_and_written_on_ok_only() {
        let mut folders = Folders::default();
        for path in [r"C:\A", r"C:\B"] {
            apply(&mut folders, &FolderEdit::AddFavourite(path.into())).unwrap();
        }
        let favourites = &folders.favourites;
        let table = KeyTable::default();
        let problem = |keys| key_problem(&table, favourites, r"C:\B", keys);
        assert!(problem(letter(true, false, b'D')).is_some_and(|p| p.contains("own keys")));
        assert!(
            problem(Keys::alt_digit(1)).is_some_and(|p| p.contains("key of A")),
            "A has Alt+1 by its place"
        );
        assert_eq!(problem(Keys::alt_digit(2)), None, "its own place's key");
        assert!(problem(letter(false, false, b'X')).is_some_and(|p| p.contains("typing")));
        assert_eq!(problem(letter(true, true, b'X')), None);

        let mut ui = KeyEditUi::default();
        assert_eq!(
            settle(&folders, &mut ui, KeyMsg::Open(r"C:\B".into())),
            None
        );
        assert_eq!(ui.key, None, "no key of its own yet");
        settle(&folders, &mut ui, KeyMsg::Key(VIRTUAL_KEY(u16::from(b'X'))));
        settle(&folders, &mut ui, KeyMsg::Modifier(MOD_ALT));
        assert_eq!(
            settle(&folders, &mut ui, KeyMsg::Closed { accepted: true }),
            Some(FolderEdit::FavouriteKey(
                r"C:\B".into(),
                Some(letter(true, true, b'X'))
            ))
        );
        assert!(ui.open.is_none());
        settle(&folders, &mut ui, KeyMsg::Open(r"C:\B".into()));
        settle(&folders, &mut ui, KeyMsg::Key(VIRTUAL_KEY(u16::from(b'Y'))));
        assert_eq!(
            settle(&folders, &mut ui, KeyMsg::Closed { accepted: false }),
            None
        );
    }
}
