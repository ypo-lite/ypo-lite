//! The Keys screen of a settings app: the commands of one group, or those a
//! search finds, each with its keys; a click on one opens the key picker over
//! the window.
//!
//! An application describes its commands ([`Commands`]), keeps a [`KeysUi`],
//! gives every [`KeysMsg`] to [`settle`] and makes the edit that comes back.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VIRTUAL_KEY,
};
use windows_reactor::*;
use y_core::keys::{Clash, KeyEdit, KeyTable, Keys};

use crate::editor::modal;
use crate::key_picker::{KeyPickerEvents, KeyPickerUi, KeyRules, combo_labels, key_picker_with};
use crate::keys::{self as picker_keys, KeyCategory};
use crate::prelude::*;

/// A window's shortcut holds Ctrl, Alt and Shift: it gets no Win key.
pub const SHORTCUT_RULES: KeyRules = KeyRules {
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

const WITH_A_KEY: &str = "With a key";
const EVERY_COMMAND: &str = "Every command";

/// What the screen is made of: an application's commands and their keys.
pub struct Commands<A> {
    /// The keys in use, and what the file writes that is not.
    pub table: KeyTable<A>,
    pub clashes: Vec<Clash<A>>,
    /// Every command, in the order they are listed.
    pub all: Vec<A>,
    pub groups: Vec<&'static str>,
    /// A command's group and what it does.
    pub title: fn(A) -> (&'static str, &'static str),
    /// Its name in the file.
    pub name: fn(A) -> &'static str,
    pub defaults_of: fn(A) -> Vec<Keys>,
    /// Keys the application would take for typing cannot be chosen.
    pub is_shortcut: fn(Keys) -> bool,
    /// Whether "Every command" can be listed, besides the groups.
    pub lists_every_command: bool,
    pub search_hint: &'static str,
    /// Under the list.
    pub note: &'static str,
}

impl<A: Copy + PartialEq> Commands<A> {
    fn keys_of(&self, command: A) -> Vec<Keys> {
        self.table.keys_of(command).collect()
    }

    /// The first choices of what is listed: before the groups.
    fn before_groups(&self) -> &'static [&'static str] {
        if self.lists_every_command {
            &[WITH_A_KEY, EVERY_COMMAND]
        } else {
            &[WITH_A_KEY]
        }
    }
}

/// What is listed, and the dialog while open: the command, the key it replaces
/// (`None`: one added), the combination so far and the picker's state.
#[derive(Clone, Debug)]
pub struct KeysUi<A> {
    pub search: String,
    /// A place among the first choices, then in the groups.
    pub shown: usize,
    pub open: Option<A>,
    pub replacing: Option<Keys>,
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: Option<VIRTUAL_KEY>,
    pub picker: KeyPickerUi,
}

// Not derived: that would ask `A: Default` for nothing.
impl<A> Default for KeysUi<A> {
    fn default() -> Self {
        Self {
            search: String::new(),
            shown: 0,
            open: None,
            replacing: None,
            modifiers: HOT_KEY_MODIFIERS(0),
            key: None,
            picker: KeyPickerUi::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum KeysMsg<A> {
    Filter(String),
    Shown(usize),
    /// The dialog for a command: to change one of its keys, or add one.
    Open(A, Option<Keys>),
    Key(VIRTUAL_KEY),
    Modifier(HOT_KEY_MODIFIERS),
    Category(KeyCategory),
    Search(String),
    SearchChosen(String),
    Closed {
        accepted: bool,
    },
    Remove(A, Keys),
    Reset(A),
    Ignored,
}

/// Keys as the picker holds them.
pub fn parts(keys: Keys) -> (HOT_KEY_MODIFIERS, VIRTUAL_KEY) {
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

/// The keys of what the picker holds: [`parts`], the other way.
pub fn combined(modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) -> Keys {
    Keys {
        ctrl: modifiers.0 & MOD_CONTROL.0 != 0,
        alt: modifiers.0 & MOD_ALT.0 != 0,
        shift: modifiers.0 & MOD_SHIFT.0 != 0,
        key: key.0,
    }
}

/// Keys as keycaps' labels.
pub fn labels(keys: Keys) -> Vec<String> {
    let (modifiers, key) = parts(keys);
    combo_labels(modifiers, Some(key))
}

/// Settles a message; the edit to make, if it asks for one. A key to be added
/// starts with `new_modifiers`.
pub fn settle<A: Copy + PartialEq>(
    ui: &mut KeysUi<A>,
    message: KeysMsg<A>,
    new_modifiers: HOT_KEY_MODIFIERS,
) -> Option<KeyEdit<A>> {
    match message {
        KeysMsg::Filter(text) => ui.search = text,
        KeysMsg::Shown(shown) => ui.shown = shown,
        KeysMsg::Open(command, replacing) => {
            let (modifiers, key) = match replacing {
                Some(keys) => {
                    let (modifiers, key) = parts(keys);
                    (modifiers, Some(key))
                }
                None => (new_modifiers, None),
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
                return Some(KeyEdit::Set(command, ui.replacing, new));
            }
        }
        KeysMsg::Remove(command, keys) => return Some(KeyEdit::Remove(command, keys)),
        KeysMsg::Reset(command) => return Some(KeyEdit::Reset(command)),
        KeysMsg::Ignored => {}
    }
    None
}

/// What choosing `keys` would do that is worth a word, and whether it can be
/// chosen.
pub fn problem<A: Copy + PartialEq>(
    commands: &Commands<A>,
    command: A,
    replacing: Option<Keys>,
    keys: Keys,
) -> (Option<String>, bool) {
    let label = labels(keys).join("+");
    if !(commands.is_shortcut)(keys) {
        let why = format!("{label} is typing: add Ctrl or Alt, or take a function key.");
        return (Some(why), false);
    }
    match commands.table.find(keys) {
        Some(own) if own == command && Some(keys) != replacing => {
            (Some(format!("{label} is one of its keys already")), false)
        }
        Some(other) if other != command => {
            let (group, words) = (commands.title)(other);
            let why = format!("⚠ {label} is the key of {group}: {words}, which will lose it");
            (Some(why), true)
        }
        _ => (None, true),
    }
}

/// What the file writes for `command` that it does not get.
fn clash<A: Copy + PartialEq>(commands: &Commands<A>, command: A) -> Option<String> {
    let clash = commands.clashes.iter().find(|c| c.lost == command)?;
    let (group, words) = (commands.title)(clash.kept);
    Some(format!(
        "⚠ {} is also written for {group}: {words}, which has it",
        clash.keys.label()
    ))
}

/// The dialog, while one is open: over the whole window, bar included.
pub fn dialog<A: Copy + PartialEq + 'static>(
    commands: &Commands<A>,
    ui: &KeysUi<A>,
    window: Viewport,
    send: Callback<KeysMsg<A>>,
) -> Option<View> {
    let command = ui.open?;
    let (said, fine) = ui.key.map_or((None, false), |key| {
        let keys = combined(ui.modifiers, key);
        problem(commands, command, ui.replacing, keys)
    });
    let events = KeyPickerEvents {
        on_key: to(&send, KeysMsg::Key),
        on_modifier: to(&send, KeysMsg::Modifier),
        on_category: to(&send, KeysMsg::Category),
        on_search_changed: to(&send, KeysMsg::Search),
        on_search_chosen: to(&send, KeysMsg::SearchChosen),
    };
    let (group, words) = (commands.title)(command);
    let heading = match ui.replacing {
        Some(keys) => format!("{group}: {words}, in place of {}", labels(keys).join("+")),
        None => format!("{group}: {words}, another key"),
    };
    let closed = |accepted: bool| to(&send, move |()| KeysMsg::Closed { accepted });
    Some(modal(
        window,
        heading,
        |viewport| {
            key_picker_with(
                ui.key,
                Some(ui.modifiers),
                &SHORTCUT_RULES,
                said.as_deref(),
                &ui.picker,
                viewport,
                &events,
            )
        },
        fine,
        closed(false),
        closed(true),
    ))
}

/// A callback that sends what `message` makes of its argument.
fn to<A: 'static, T: 'static>(
    send: &Callback<KeysMsg<A>>,
    message: impl Fn(T) -> KeysMsg<A> + 'static,
) -> Callback<T> {
    let send = send.clone();
    Callback::new(move |value| send.call(message(value)))
}

/// The commands listed: what the search finds among all, else what is asked to
/// be shown.
pub fn listed<A: Copy + PartialEq>(commands: &Commands<A>, ui: &KeysUi<A>) -> Vec<A> {
    let wanted = ui.search.trim().to_lowercase();
    let all = commands.all.iter().copied();
    if !wanted.is_empty() {
        return all
            .filter(|&command| {
                let (group, words) = (commands.title)(command);
                let keys: Vec<String> = commands.keys_of(command).iter().map(Keys::label).collect();
                let name = (commands.name)(command);
                format!("{group} {words} {name} {}", keys.join(" "))
                    .to_lowercase()
                    .contains(&wanted)
            })
            .collect();
    }
    let group = ui
        .shown
        .checked_sub(commands.before_groups().len())
        .and_then(|at| commands.groups.get(at));
    match group {
        Some(&group) => all.filter(|&c| (commands.title)(c).0 == group).collect(),
        None if ui.shown == 0 => all.filter(|&c| !commands.keys_of(c).is_empty()).collect(),
        None => all.collect(),
    }
}

fn row<A: Copy + PartialEq + 'static>(
    commands: &Commands<A>,
    command: A,
    send: &Callback<KeysMsg<A>>,
) -> Row
where
    KeysMsg<A>: Clone,
{
    let (group, words) = (commands.title)(command);
    let name = (commands.name)(command);
    let click = |message: KeysMsg<A>| to(send, move |()| message.clone());
    let mut what = Stack::vertical(space::XXS)
        .child("title", text::body(format!("{group}: {words}")))
        .child("name", text::caption(name).opacity(emphasis::SUBTLE));
    if let Some(warning) = clash(commands, command) {
        what = what.child("clash", text::caption(warning));
    }
    let keys = commands.keys_of(command);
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
                click(KeysMsg::Open(command, Some(own))),
                Some((
                    "Remove this key",
                    true,
                    click(KeysMsg::Remove(command, own)),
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
            click(KeysMsg::Open(command, None)),
        ),
    );
    let reset = icon_button_enabled(
        Symbol::Refresh,
        "Back to its own keys",
        keys != (commands.defaults_of)(command),
        click(KeysMsg::Reset(command)),
    );
    Row::new(name.to_owned(), vec![what.into(), cell.into(), reset])
}

pub fn view<A: Copy + PartialEq + 'static>(
    commands: &Commands<A>,
    ui: &KeysUi<A>,
    viewport: Viewport,
    send: Callback<KeysMsg<A>>,
) -> View
where
    KeysMsg<A>: Clone,
{
    let choices: Vec<&str> = commands
        .before_groups()
        .iter()
        .chain(&commands.groups)
        .copied()
        .collect();
    let shown = combo(
        choices,
        Some(ui.shown),
        to(&send, |index: Option<usize>| {
            index.map_or(KeysMsg::Ignored, KeysMsg::Shown)
        }),
    );
    let search = text_box(&ui.search, commands.search_hint, to(&send, KeysMsg::Filter));
    let filters = AutoGrid::new(220.0)
        .max_columns(2)
        .items([
            ("search", field("Search all commands", search)),
            ("shown", field("Or show", shown)),
        ])
        .build(viewport);
    let rows: Vec<Row> = listed(commands, ui)
        .into_iter()
        .map(|command| row(commands, command, &send))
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
            .child("note", text::caption(commands.note)),
    )
}
