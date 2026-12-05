//! The Keys screen (y-plore's keys plan, step 7): `<keys>`, every
//! window-wide shortcut of y-plore by group, each with the keys it has now
//! (the defaults with the file's entries over them, as y-plore lays them).
//!
//! Each key is a field: a click changes it (the key picker), ✕ removes it;
//! *Add a key…* adds one; ↺ puts the action's default keys back. A key
//! another action has is **taken** from it, with a warning in the picker
//! first (decided with the user, 2026-12-05), so the file never gives a key
//! twice. What an edit does to the file is the library's
//! (`Draft::set_action_keys`, `Draft::reset_action_keys`).

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_CONTROL, VIRTUAL_KEY};
use windows_reactor::*;
use y_plore::folders::Folders;
use y_plore::ipc::Screen;
use y_plore::settings::edit::Draft;
use y_plore::settings::favourites::Keys;
use y_plore::shortcuts::{DEFAULTS, KeyTable, Shortcut, favourite_keys};

use crate::edit::Edit;
use crate::favourite_key::{RULES, labels, parts};
use crate::ui::editor::modal;
use crate::ui::key_picker::{KeyPickerEvents, KeyPickerUi, key_picker_with};
use crate::ui::keys::{self, KeyCategory};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// The actions by group, with the words the screen shows for each: every
/// action that can have a key, once (a test checks).
pub const GROUPS: &[(&str, &[(Shortcut, &str)])] = &[
    (
        "Navigation",
        &[
            (Shortcut::GoBox, "Go-to box"),
            (Shortcut::Back, "Back"),
            (Shortcut::Forward, "Forward"),
            (Shortcut::Up, "Up to the parent folder"),
        ],
    ),
    (
        "Tabs",
        &[
            (Shortcut::NewTab, "New tab"),
            (Shortcut::CloseTab, "Close tab"),
            (Shortcut::ReopenTab, "Reopen closed tab"),
            (Shortcut::NextTab, "Next tab"),
            (Shortcut::PrevTab, "Previous tab"),
            (Shortcut::Tab1, "Tab 1"),
            (Shortcut::Tab2, "Tab 2"),
            (Shortcut::Tab3, "Tab 3"),
            (Shortcut::Tab4, "Tab 4"),
            (Shortcut::Tab5, "Tab 5"),
            (Shortcut::Tab6, "Tab 6"),
            (Shortcut::Tab7, "Tab 7"),
            (Shortcut::Tab8, "Tab 8"),
            (Shortcut::Tab9, "Last tab"),
        ],
    ),
    (
        "Window",
        &[
            (Shortcut::NewWindow, "New window"),
            (Shortcut::Exit, "Exit y-plore (every window)"),
            (Shortcut::Settings, "Settings"),
            (Shortcut::ViewMenu, "View menu"),
            (Shortcut::NextPane, "Next part of the window"),
            (Shortcut::PrevPane, "Previous part of the window"),
        ],
    ),
    (
        "Sidebar",
        &[
            (Shortcut::Sidebar, "Show or hide the sidebar"),
            (Shortcut::SidebarView, "The sidebar's other view"),
        ],
    ),
    (
        "Folders",
        &[
            (
                Shortcut::ToggleFavourite,
                "Add to or remove from the favourites",
            ),
            (Shortcut::ToggleShelf, "Put on or take off the shelf"),
            (Shortcut::QuickJump, "Quick jump"),
            (Shortcut::Filter, "Filter the list"),
        ],
    ),
    (
        "Git",
        &[
            (Shortcut::Git, "Show or hide git here"),
            (Shortcut::GitPanel, "The git panel"),
        ],
    ),
    (
        "Two panes",
        &[
            (Shortcut::CopyToOther, "Copy to the other pane"),
            (Shortcut::MoveToOther, "Move to the other pane"),
            (Shortcut::SecondPane, "Hide or show the second pane"),
            (Shortcut::SecondPaneHere, "Open a second pane here"),
            (
                Shortcut::PairOtherHere,
                "Pick a tab for this tab's second pane",
            ),
            (
                Shortcut::PairIntoOther,
                "Show this tab in another tab's second pane",
            ),
            (Shortcut::SplitPair, "Split into two tabs"),
            (Shortcut::CloseSecond, "Close the second pane"),
        ],
    ),
];

/// What the screen calls `action`.
pub fn title(action: Shortcut) -> &'static str {
    GROUPS
        .iter()
        .flat_map(|(_, actions)| actions.iter())
        .find(|(a, _)| *a == action)
        .map_or("", |(_, title)| title)
}

fn defaults_of(action: Shortcut) -> Vec<Keys> {
    DEFAULTS
        .iter()
        .filter(|(_, s)| *s == action)
        .map(|(keys, _)| *keys)
        .collect()
}

/// The keys `action` has with `table`.
pub fn keys_of(table: &KeyTable, action: Shortcut) -> Vec<Keys> {
    table.keys_of(action).collect()
}

/// What choosing `keys` for `action` (in place of `replacing`) would do that
/// is worth a word, as y-plore would judge it.
pub fn key_problem(
    table: &KeyTable,
    folders: &Folders,
    action: Shortcut,
    replacing: Option<Keys>,
    keys: Keys,
) -> Option<String> {
    let label = labels(keys).join("+");
    match table.find(keys) {
        Some(own) if own == action && Some(keys) != replacing => {
            return Some(format!("{label} is one of its keys already"));
        }
        Some(other) if other != action => {
            return Some(format!(
                "⚠ {label} is the key of \"{}\": it will lose it",
                title(other)
            ));
        }
        _ => {}
    }
    let (effective, _) = favourite_keys(&folders.favourites, table);
    if let Some((favourite, _)) = folders
        .favourites
        .iter()
        .zip(&effective)
        .find(|(_, k)| **k == Some(keys))
    {
        return Some(format!(
            "⚠ {label} is the key of the favourite {}: the favourite will lose it",
            favourite.name
        ));
    }
    let function_key = (0x70..=0x87).contains(&keys.key);
    if !keys.ctrl && !keys.alt && !function_key {
        return Some(format!(
            "⚠ Without Ctrl or Alt, {label} is taken from typing everywhere in y-plore"
        ));
    }
    None
}

/// The key dialog: the action it is open on, the key it replaces (`None`:
/// one added), the combination so far, the picker's category and search.
#[derive(Clone, Default, Debug)]
pub struct KeysUi {
    pub open: Option<Shortcut>,
    pub replacing: Option<Keys>,
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: Option<VIRTUAL_KEY>,
    pub picker: KeyPickerUi,
}

#[derive(Clone, Debug)]
pub enum KeysMsg {
    /// The dialog for `action`: to change one of its keys, or add one.
    Open(Shortcut, Option<Keys>),
    Key(VIRTUAL_KEY),
    Modifier(HOT_KEY_MODIFIERS),
    Category(KeyCategory),
    Search(String),
    SearchChosen(String),
    Closed {
        accepted: bool,
    },
}

fn keys_of_parts(modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) -> Keys {
    crate::favourite_key::keys_of(modifiers, key)
}

/// Settles a message of the dialog; the edit to make when OK is pressed.
pub fn settle(ui: &mut KeysUi, message: KeysMsg) -> Option<Edit> {
    match message {
        KeysMsg::Open(action, replacing) => {
            let (modifiers, key) = match replacing {
                Some(keys) => {
                    let (modifiers, key) = parts(keys);
                    (modifiers, Some(key))
                }
                None => (MOD_CONTROL, None),
            };
            *ui = KeysUi {
                open: Some(action),
                replacing,
                modifiers,
                key,
                picker: KeyPickerUi::opening_on(key),
            };
        }
        KeysMsg::Key(key) => ui.key = Some(key),
        KeysMsg::Modifier(modifier) => {
            ui.modifiers = HOT_KEY_MODIFIERS(ui.modifiers.0 ^ modifier.0)
        }
        KeysMsg::Category(category) => ui.picker.category = category,
        KeysMsg::Search(text) => ui.picker.search = text,
        KeysMsg::SearchChosen(suggestion) => {
            if let Some(key) = keys::from_suggestion(&suggestion) {
                ui.picker = KeyPickerUi::opening_on(Some(key));
                ui.key = Some(key);
            }
        }
        KeysMsg::Closed { accepted } => {
            let done = std::mem::take(ui);
            if accepted && let (Some(action), Some(key)) = (done.open, done.key) {
                return Some(Edit::SetKey {
                    action,
                    old: done.replacing,
                    new: keys_of_parts(done.modifiers, key),
                });
            }
        }
    }
    None
}

/// The dialog, while one is open: over the whole window, bar included.
pub fn keys_modal(
    draft: &Draft,
    folders: &Folders,
    ui: &KeysUi,
    window: Viewport,
    context: &ViewContext<ConfigApp>,
) -> Option<View> {
    let action = ui.open?;
    let table = draft.key_table();
    let problem = ui.key.and_then(|key| {
        key_problem(
            &table,
            folders,
            action,
            ui.replacing,
            keys_of_parts(ui.modifiers, key),
        )
    });
    let events = KeyPickerEvents {
        on_key: context.callback(|key| Msg::Keys(KeysMsg::Key(key))),
        on_modifier: context.callback(|modifier| Msg::Keys(KeysMsg::Modifier(modifier))),
        on_category: context.callback(|category| Msg::Keys(KeysMsg::Category(category))),
        on_search_changed: context.callback(|text| Msg::Keys(KeysMsg::Search(text))),
        on_search_chosen: context.callback(|text| Msg::Keys(KeysMsg::SearchChosen(text))),
    };
    let heading = match ui.replacing {
        Some(keys) => format!("{}: in place of {}", title(action), labels(keys).join("+")),
        None => format!("{}: another key", title(action)),
    };
    Some(modal(
        window,
        heading,
        |viewport| {
            key_picker_with(
                ui.key,
                Some(ui.modifiers),
                &RULES,
                problem.as_deref(),
                &ui.picker,
                viewport,
                &events,
            )
        },
        ui.key.is_some(),
        context.callback(|()| Msg::Keys(KeysMsg::Closed { accepted: false })),
        context.callback(|()| Msg::Keys(KeysMsg::Closed { accepted: true })),
    ))
}

const COLUMNS: [Column; 3] = [
    Column::flex("Action", 200.0),
    Column::flex("Keys", 180.0),
    Column::actions(size::ICON_BUTTON),
];

pub fn keys_view(
    draft: &Draft,
    problems: &crate::problems::Problems,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let table = draft.key_table();
    let card_viewport = viewport.inset(CARD_INSET);
    let mut body = Stack::vertical(space::XL).child(
        "about",
        text::caption(
            "A click on a key changes it, ✕ removes it, Add a key… gives the action another. A key \
             another action has is taken from it. ↺ puts the action's own keys back. The keys of the \
             list itself (Tab, Enter, F2, Del…) are not here.",
        ),
    );
    let found = problems.on_screen(Screen::Keys);
    if !found.is_empty() {
        body = body.child(
            "problems",
            Stack::vertical(space::XS).children(
                found
                    .into_iter()
                    .enumerate()
                    .map(|(at, problem)| (at.to_string(), text::caption(format!("⚠ {problem}")))),
            ),
        );
    }
    for (group, actions) in GROUPS {
        let rows: Vec<Row> = actions
            .iter()
            .map(|&(action, words)| {
                let name = action.name().unwrap_or_default();
                let what: View = Stack::vertical(space::XXS)
                    .child("title", text::body(words.to_owned()))
                    .child(
                        "name",
                        text::caption(name.to_owned()).opacity(emphasis::SUBTLE),
                    )
                    .into();
                let keys = keys_of(&table, action);
                let mut cell = Stack::vertical(space::XS);
                if keys.is_empty() {
                    cell = cell.child("none", text::caption("No key").opacity(emphasis::SUBTLE));
                }
                for keys in &keys {
                    let keys = *keys;
                    cell = cell.child(
                        keys.text(),
                        key_field(
                            keycaps(&labels(keys), false),
                            "Change this key",
                            context
                                .callback(move |()| Msg::Keys(KeysMsg::Open(action, Some(keys)))),
                            Some((
                                "Remove this key",
                                true,
                                context
                                    .callback(move |()| Msg::Edit(Edit::RemoveKey(action, keys))),
                            )),
                        ),
                    );
                }
                cell = cell.child(
                    "add",
                    button(
                        "Add a key…",
                        false,
                        true,
                        context.callback(move |()| Msg::Keys(KeysMsg::Open(action, None))),
                    ),
                );
                let changed = keys != defaults_of(action);
                let reset = icon_button_enabled(
                    Symbol::Refresh,
                    "Back to its own keys",
                    changed,
                    context.callback(move |()| Msg::Edit(Edit::ResetKeys(action))),
                );
                Row::new(name.to_string(), vec![what, cell.into(), reset])
            })
            .collect();
        let mut group_body = Stack::vertical(space::M);
        if *group == "Two panes" && !draft.settings.second_pane_enabled {
            group_body = group_body.child(
                "off",
                text::caption(
                    "Two panes are off (File list): these keys do nothing until they are on.",
                ),
            );
        }
        let group_body = group_body.child(
            "table",
            Table::new(&COLUMNS).rows(rows).build(card_viewport),
        );
        body = body.child(*group, section(*group, card().content(group_body)));
    }
    page(
        crate::screens::title(Screen::Keys),
        crate::screens::lede(Screen::Keys),
        body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, VK_F6};
    use y_plore::settings::Settings;
    use y_plore::shortcuts::ALL;

    #[test]
    fn every_action_with_a_name_is_listed_once() {
        let listed: Vec<Shortcut> = GROUPS
            .iter()
            .flat_map(|(_, actions)| actions.iter().map(|(a, _)| *a))
            .collect();
        for action in ALL {
            let times = listed.iter().filter(|a| **a == action).count();
            assert_eq!(times, usize::from(action.name().is_some()), "{action:?}");
        }
    }

    #[test]
    fn a_key_taken_from_another_action_is_said_and_ok_makes_the_edit() {
        let draft = Draft::from(Settings::parse("<y-plore/>"));
        let table = draft.key_table();
        let folders = Folders::default();
        let f6 = Keys::plain(VK_F6.0);
        let said = key_problem(&table, &folders, Shortcut::MoveToOther, None, f6);
        assert!(
            said.as_deref()
                .is_some_and(|s| s.contains("Next part of the window")),
            "{said:?}"
        );
        let own = key_problem(&table, &folders, Shortcut::NextPane, None, f6);
        assert!(own.is_some_and(|s| s.contains("already")));
        assert_eq!(
            key_problem(&table, &folders, Shortcut::NextPane, Some(f6), f6),
            None,
            "the key it replaces"
        );

        let mut ui = KeysUi::default();
        assert!(settle(&mut ui, KeysMsg::Open(Shortcut::MoveToOther, None)).is_none());
        settle(&mut ui, KeysMsg::Key(VIRTUAL_KEY(u16::from(b'M'))));
        settle(&mut ui, KeysMsg::Modifier(MOD_ALT));
        assert_eq!(
            settle(&mut ui, KeysMsg::Closed { accepted: true }),
            Some(Edit::SetKey {
                action: Shortcut::MoveToOther,
                old: None,
                new: Keys::ctrl_alt(u16::from(b'M')),
            })
        );
        assert!(ui.open.is_none());
        settle(&mut ui, KeysMsg::Open(Shortcut::MoveToOther, None));
        settle(&mut ui, KeysMsg::Key(VIRTUAL_KEY(u16::from(b'M'))));
        assert!(settle(&mut ui, KeysMsg::Closed { accepted: false }).is_none());
    }
}
