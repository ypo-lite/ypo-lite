//! The Keys screen: the commands of one group, or those a search finds, each
//! with its keys; a click on one opens the key picker over the window.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VIRTUAL_KEY,
};
use windows_reactor::*;
use y_core::keys::Keys;
use y_editor::commands::{self, Command};
use y_editor::config::Settings;
use ypo_ui::editor::modal;
use ypo_ui::key_picker::{KeyPickerEvents, KeyPickerUi, KeyRules, combo_labels, key_picker_with};
use ypo_ui::keys::{self as picker_keys, KeyCategory};
use ypo_ui::prelude::*;

use crate::edit::Edit;
use crate::keys::{clash, groups, holder, is_shortcut, keys_of, title};
use crate::{ConfigApp, Msg};

/// A window's shortcut holds Ctrl, Alt and Shift: it gets no Win key.
const RULES: KeyRules = KeyRules {
    modifiers: &[
        ("Ctrl", MOD_CONTROL),
        ("Alt", MOD_ALT),
        ("Shift", MOD_SHIFT),
    ],
    allows: |_| true,
};

const COLUMNS: [Column; 3] = [
    Column::flex("Command", 200.0),
    Column::flex("Keys", 180.0),
    Column::actions(size::ICON_BUTTON),
];

/// The first choice of what is listed: before the groups.
const WITH_A_KEY: &str = "With a key";

/// What is listed, and the dialog while open: the command, the key it replaces
/// (`None`: one added), the combination so far and the picker's state.
#[derive(Clone, Default, Debug)]
pub struct KeysUi {
    pub search: String,
    /// 0: the commands with a key; then the groups.
    pub group: usize,
    pub open: Option<Command>,
    pub replacing: Option<Keys>,
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: Option<VIRTUAL_KEY>,
    pub picker: KeyPickerUi,
}

#[derive(Clone, Debug)]
pub enum KeysMsg {
    Filter(String),
    Group(usize),
    /// The dialog for a command: to change one of its keys, or add one.
    Open(Command, Option<Keys>),
    Key(VIRTUAL_KEY),
    Modifier(HOT_KEY_MODIFIERS),
    Category(KeyCategory),
    Search(String),
    SearchChosen(String),
    Closed {
        accepted: bool,
    },
}

fn parts(keys: Keys) -> (HOT_KEY_MODIFIERS, VIRTUAL_KEY) {
    let modifiers = [
        (keys.ctrl, MOD_CONTROL),
        (keys.alt, MOD_ALT),
        (keys.shift, MOD_SHIFT),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .fold(0, |all, (_, modifier)| all | modifier.0);
    (HOT_KEY_MODIFIERS(modifiers), VIRTUAL_KEY(keys.key))
}

fn combined(modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) -> Keys {
    Keys {
        ctrl: modifiers.0 & MOD_CONTROL.0 != 0,
        alt: modifiers.0 & MOD_ALT.0 != 0,
        shift: modifiers.0 & MOD_SHIFT.0 != 0,
        key: key.0,
    }
}

/// As keycaps' labels.
fn labels(keys: Keys) -> Vec<String> {
    let (modifiers, key) = parts(keys);
    combo_labels(modifiers, Some(key))
}

/// Settles a message; the edit to make when OK is pressed.
pub fn settle(ui: &mut KeysUi, message: KeysMsg) -> Option<Edit> {
    match message {
        KeysMsg::Filter(text) => ui.search = text,
        KeysMsg::Group(group) => ui.group = group,
        KeysMsg::Open(command, replacing) => {
            let (modifiers, key) = match replacing {
                Some(keys) => {
                    let (modifiers, key) = parts(keys);
                    (modifiers, Some(key))
                }
                None => (MOD_CONTROL, None),
            };
            (ui.open, ui.replacing) = (Some(command), replacing);
            (ui.modifiers, ui.key) = (modifiers, key);
            ui.picker = KeyPickerUi::opening_on(key);
        }
        KeysMsg::Key(key) => ui.key = Some(key),
        KeysMsg::Modifier(modifier) => {
            ui.modifiers = HOT_KEY_MODIFIERS(ui.modifiers.0 ^ modifier.0);
        }
        KeysMsg::Category(category) => ui.picker.category = category,
        KeysMsg::Search(text) => ui.picker.search = text,
        KeysMsg::SearchChosen(suggestion) => {
            if let Some(key) = picker_keys::from_suggestion(&suggestion) {
                ui.picker = KeyPickerUi::opening_on(Some(key));
                ui.key = Some(key);
            }
        }
        KeysMsg::Closed { accepted } => {
            let command = ui.open.take();
            if accepted && let (Some(command), Some(key)) = (command, ui.key) {
                let new = combined(ui.modifiers, key);
                return Some(Edit::SetKey(command, ui.replacing, new));
            }
        }
    }
    None
}

/// What choosing `keys` would do that is worth a word, and whether it can be
/// chosen.
fn problem(
    settings: &Settings,
    command: Command,
    replacing: Option<Keys>,
    keys: Keys,
) -> (Option<String>, bool) {
    let label = labels(keys).join("+");
    if !is_shortcut(keys) {
        let why = format!("{label} is typing: add Ctrl or Alt, or take a function key.");
        return (Some(why), false);
    }
    match holder(settings, keys) {
        Some(own) if own == command && Some(keys) != replacing => {
            (Some(format!("{label} is one of its keys already")), false)
        }
        Some(other) if other != command => {
            let (group, words) = title(other);
            let why = format!("⚠ {label} is the key of {group}: {words}, which will lose it");
            (Some(why), true)
        }
        _ => (None, true),
    }
}

/// The dialog, while one is open: over the whole window, bar included.
pub fn dialog(
    settings: &Settings,
    ui: &KeysUi,
    window: Viewport,
    context: &ViewContext<ConfigApp>,
) -> Option<View> {
    let command = ui.open?;
    let (said, fine) = ui.key.map_or((None, false), |key| {
        let keys = combined(ui.modifiers, key);
        problem(settings, command, ui.replacing, keys)
    });
    let events = KeyPickerEvents {
        on_key: context.callback(|key| Msg::Keys(KeysMsg::Key(key))),
        on_modifier: context.callback(|modifier| Msg::Keys(KeysMsg::Modifier(modifier))),
        on_category: context.callback(|category| Msg::Keys(KeysMsg::Category(category))),
        on_search_changed: context.callback(|text| Msg::Keys(KeysMsg::Search(text))),
        on_search_chosen: context.callback(|text| Msg::Keys(KeysMsg::SearchChosen(text))),
    };
    let (group, words) = title(command);
    let heading = match ui.replacing {
        Some(keys) => format!("{group}: {words}, in place of {}", labels(keys).join("+")),
        None => format!("{group}: {words}, another key"),
    };
    Some(modal(
        window,
        heading,
        |viewport| {
            key_picker_with(
                ui.key,
                Some(ui.modifiers),
                &RULES,
                said.as_deref(),
                &ui.picker,
                viewport,
                &events,
            )
        },
        fine,
        context.callback(|()| Msg::Keys(KeysMsg::Closed { accepted: false })),
        context.callback(|()| Msg::Keys(KeysMsg::Closed { accepted: true })),
    ))
}

/// The commands listed: what the search finds among all, else the group's.
fn listed(settings: &Settings, ui: &KeysUi) -> Vec<Command> {
    let wanted = ui.search.trim().to_lowercase();
    let all = commands::all();
    if !wanted.is_empty() {
        return all
            .filter(|&command| {
                let (group, words) = title(command);
                let keys: Vec<String> = keys_of(settings, command)
                    .iter()
                    .map(|k| k.label())
                    .collect();
                format!("{group} {words} {} {}", command.name(), keys.join(" "))
                    .to_lowercase()
                    .contains(&wanted)
            })
            .collect();
    }
    match ui
        .group
        .checked_sub(1)
        .and_then(|at| groups().get(at).copied())
    {
        Some(group) => all.filter(|&command| title(command).0 == group).collect(),
        None => all
            .filter(|&command| !keys_of(settings, command).is_empty())
            .collect(),
    }
}

fn row(settings: &Settings, command: Command, context: &ViewContext<ConfigApp>) -> Row {
    let (group, words) = title(command);
    let mut what = Stack::vertical(space::XXS)
        .child("title", text::body(format!("{group}: {words}")))
        .child(
            "name",
            text::caption(command.name()).opacity(emphasis::SUBTLE),
        );
    if let Some(warning) = clash(settings, command) {
        what = what.child("clash", text::caption(warning));
    }
    let keys = keys_of(settings, command);
    let mut cell = Stack::vertical(space::XS);
    if keys.is_empty() {
        cell = cell.child("none", text::caption("No key").opacity(emphasis::SUBTLE));
    }
    for &own in &keys {
        cell = cell.child(
            own.text(),
            key_field(
                keycaps(&labels(own), false),
                "Change this key",
                context.callback(move |()| Msg::Keys(KeysMsg::Open(command, Some(own)))),
                Some((
                    "Remove this key",
                    true,
                    context.callback(move |()| Msg::Edit(Edit::RemoveKey(command, own))),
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
            context.callback(move |()| Msg::Keys(KeysMsg::Open(command, None))),
        ),
    );
    let reset = icon_button_enabled(
        Symbol::Refresh,
        "Back to its own keys",
        keys != commands::defaults_of(command),
        context.callback(move |()| Msg::Edit(Edit::ResetKeys(command))),
    );
    Row::new(
        command.name().to_string(),
        vec![what.into(), cell.into(), reset],
    )
}

pub fn view(
    settings: &Settings,
    ui: &KeysUi,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let choices: Vec<&str> = std::iter::once(WITH_A_KEY).chain(groups()).collect();
    let group = combo(
        choices,
        Some(ui.group),
        context.callback(|index: Option<usize>| {
            index.map_or(Msg::Ignored, |index| Msg::Keys(KeysMsg::Group(index)))
        }),
    );
    let search = text_box(
        &ui.search,
        "A command, or a key: save, ctrl+s",
        context.callback(|text: String| Msg::Keys(KeysMsg::Filter(text))),
    );
    let filters = AutoGrid::new(220.0)
        .max_columns(2)
        .items([
            ("search", field("Search all commands", search)),
            ("group", field("Or show", group)),
        ])
        .build(viewport);
    let rows: Vec<Row> = listed(settings, ui)
        .into_iter()
        .map(|command| row(settings, command, context))
        .collect();
    let table = Table::new(&COLUMNS)
        .empty_message("No command matches.")
        .rows(rows)
        .build(viewport.inset(CARD_INSET));
    page(
        "Keys",
        "A click on a key changes it, ✕ removes it, ↺ puts the command's own keys back.",
        Stack::vertical(space::L)
            .child("filters", filters)
            .child("table", card().content(table))
            .child(
                "note",
                text::caption(
                    "A key another command has is taken from it. The editor's own keys (arrows, Home, End, \
                     Tab, Enter…) are not listed.",
                ),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_cannot_be_chosen_and_a_taken_key_is_said() {
        crate::tests::ours();
        let settings = Settings::default();
        let letter = Keys::shift(u16::from(b'A'));
        assert!(!problem(&settings, Command::Save, None, letter).1);
        let ctrl_s = Keys::ctrl(u16::from(b'S'));
        assert!(!problem(&settings, Command::Save, None, ctrl_s).1);
        assert_eq!(
            problem(&settings, Command::Save, Some(ctrl_s), ctrl_s),
            (None, true)
        );
        let (said, fine) = problem(&settings, Command::Open, None, ctrl_s);
        assert!(fine && said.is_some_and(|s| s.contains("Save")));

        let mut ui = KeysUi::default();
        assert!(settle(&mut ui, KeysMsg::Open(Command::Open, None)).is_none());
        settle(&mut ui, KeysMsg::Key(VIRTUAL_KEY(u16::from(b'M'))));
        assert_eq!(
            settle(&mut ui, KeysMsg::Closed { accepted: true }),
            Some(Edit::SetKey(
                Command::Open,
                None,
                Keys::ctrl(u16::from(b'M'))
            ))
        );
        assert!(ui.open.is_none());
    }

    #[test]
    fn a_search_goes_through_every_group_and_reads_keys() {
        crate::tests::ours();
        let settings = Settings::default();
        let mut ui = KeysUi::default();
        let with_a_key = listed(&settings, &ui);
        assert!(with_a_key.contains(&Command::Save) && !with_a_key.contains(&Command::CopyPath));
        ui.search = "copy path".to_owned();
        assert_eq!(listed(&settings, &ui), [Command::CopyPath]);
        ui.search = "ctrl+s".to_owned();
        assert!(listed(&settings, &ui).contains(&Command::Save));
        ui.search.clear();
        ui.group = 1;
        let first = title(listed(&settings, &ui)[0]).0;
        assert_eq!(first, groups()[0]);
    }
}
