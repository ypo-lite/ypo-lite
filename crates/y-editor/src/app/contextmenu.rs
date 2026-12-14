//! The menus. A tab's ([`tab_items`]); the title bar button's holds the
//! commands ([`app_items`]); the
//! one of a right click on the text: the icon row of Windows 11's
//! (Cut, Copy, Paste, Delete) and the rows below it, drawn by
//! `y_core::popmenu` as y-plore's is. The same list will be the menu bar's
//! Edit menu.

use std::path::{Path, PathBuf};

use y_core::keys::KeyTable;
use y_core::popmenu::{Button, Controller, Entry, Item, Submenu};
use y_text::encoding::{Encoding, LineEnding};
use y_textedit::{BinaryView, CellEdit, Command as Editing, Language, Markup};

use crate::commands::{self, Command, HostCommand};
use crate::identity::names;

pub(crate) const ID_CUT: u32 = 1;
pub(crate) const ID_COPY: u32 = 2;
pub(crate) const ID_PASTE: u32 = 3;
pub(crate) const ID_DELETE: u32 = 4;
pub(crate) const ID_UNDO: u32 = 5;
pub(crate) const ID_REDO: u32 = 6;
pub(crate) const ID_SELECT_ALL: u32 = 7;
/// The preview's rows.
pub(crate) const ID_COPY_SHOWN: u32 = 8;
pub(crate) const ID_COPY_SOURCE: u32 = 9;
pub(crate) const ID_SELECT_PAGE: u32 = 10;
pub(crate) const ID_COPY_LINK: u32 = 11;
pub(crate) const ID_COPY_PICTURE: u32 = 12;
pub(crate) const ID_VIEW_PICTURE: u32 = 13;
pub(crate) const ID_CLOSE_PICTURE: u32 = 14;
/// The rows of the app's menu: this plus the command's place in
/// [`commands::COMMANDS`].
const ID_COMMAND: u32 = 100;
/// A recent file's row, by its place: over the commands, under the tabs'.
const ID_RECENT: u32 = 2_000;
/// The most recent files the menu shows; the card has them all.
const RECENT_ROWS: usize = 10;

/// The place of the recent file a row stands for.
pub(crate) fn recent_of(id: u32) -> Option<u32> {
    id.checked_sub(ID_RECENT)
        .filter(|&n| n < RECENT_ROWS as u32)
}

/// The command of a row of the app's menu.
pub(crate) fn command_of(id: u32) -> Option<Command> {
    let index = id.checked_sub(ID_COMMAND)? as usize;
    commands::all().nth(index)
}

/// What picture the preview's menu is opened on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OnPicture {
    No,
    /// One of the page.
    Page,
    /// The one shown larger over the window.
    Enlarged,
}

/// What can be done to a text: it decides which of its rows are on.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TextState {
    pub selection: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The clipboard holds text.
    pub can_paste: bool,
    /// The text may change (no save is running).
    pub can_edit: bool,
    pub empty: bool,
    /// The document has a file, to read again.
    pub has_file: bool,
    pub read_only: bool,
    pub following: bool,
    /// The document is Markdown: it has its helpers.
    pub markdown: bool,
    /// The caret is in one of its tables.
    pub in_table: bool,
    /// The file is binary: it has two views.
    pub binary: bool,
    /// And is shown as bytes: what is said of a text does not apply.
    pub hex: bool,
}

/// What decides which rows are on.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Context<'a> {
    /// `None` for a tab that shows no text: what needs one is off.
    pub text: Option<TextState>,
    /// A closed file can be opened again.
    pub can_reopen: bool,
    /// There are recent files no tab has.
    pub has_recent: bool,
    /// The window has more than one tab.
    pub several: bool,
    /// Cut, copy and paste use the program's own list.
    pub internal_clipboard: bool,
    /// The places of the host's commands that cannot run now.
    pub host_off: &'a [u16],
}

impl Context<'_> {
    /// The text's state; where there is none, nothing can be done to it.
    pub(crate) fn of_text(self) -> TextState {
        self.text.unwrap_or_default()
    }

    /// Whether `command` has something to act on.
    pub(crate) fn allows(self, command: Command) -> bool {
        if self.text.is_none() && command.needs_text() {
            return false;
        }
        let text = self.of_text();
        let change = text.selection && text.can_edit;
        match command {
            Command::Host(place) => !self.host_off.contains(&place),
            Command::Preview | Command::PreviewOnly => crate::preview::BUILT && text.markdown,
            Command::ShowAs(_) | Command::NextView => cfg!(feature = "hex") && text.binary,
            Command::PasteSystem => text.can_edit,
            Command::Language(_) | Command::IndentSpaces(_) | Command::TabWidth(_) => !text.hex,
            Command::Edit(
                Editing::ToggleBookmark
                | Editing::NextBookmark
                | Editing::PreviousBookmark
                | Editing::ClearBookmarks,
            ) => !text.hex,
            // Reading again changes nothing that is not saved without asking.
            Command::Reopen(_) | Command::Follow => text.has_file,
            Command::CopyPath | Command::ShowInExplorer => text.has_file,
            Command::ReopenTab => self.can_reopen,
            Command::MoveToWindow => self.several,
            Command::Recent | Command::ClearRecent => self.has_recent,
            Command::ReadOnly => !text.following,
            Command::Encode(..) | Command::Breaks(_) => text.can_edit,
            Command::Edit(editing) => match editing {
                Editing::Undo => text.can_undo && text.can_edit,
                Editing::Redo => text.can_redo && text.can_edit,
                Editing::Cut => change,
                Editing::Copy => text.selection,
                Editing::Paste => text.can_paste && text.can_edit,
                Editing::SelectAll => !text.empty,
                Editing::Markdown(Markup::Cells(_) | Markup::AlignTable) => {
                    text.in_table && text.can_edit
                }
                Editing::Markdown(_) => text.markdown && text.can_edit,
                _ => text.can_edit,
            },
            _ => true,
        }
    }
}

/// The menu needs nothing of the app while it is open.
pub(crate) struct Plain;

impl Controller for Plain {}

fn button(id: u32, glyph: char, tip: &'static str, enabled: bool) -> Button {
    Button {
        id,
        glyph,
        tip,
        enabled,
    }
}

fn submenu(glyph: char, label: &str, items: Vec<Item>) -> Item {
    Item::Submenu(Submenu {
        label: label.into(),
        glyph: Some(glyph),
        items,
    })
}

fn entry(id: u32, glyph: char, label: &str, hint: &str, enabled: bool) -> Item {
    Item::Entry(Entry {
        id,
        label: label.into(),
        hint: hint.into(),
        glyph: Some(glyph),
        enabled,
        chevron: false,
    })
}

/// The heading levels, and plain text again: the toolbar's menu, and a
/// sub-menu of the others.
pub(crate) fn heading_items(c: Context, keys: &KeyTable<Command>) -> Vec<Item> {
    (1..=6)
        .map(|level| (level, '\u{E8E9}'))
        .chain([(0, '\u{E8D2}')])
        .map(|(level, glyph)| edit_row(c, keys, Editing::Markdown(Markup::Heading(level)), glyph))
        .collect()
}

/// The rows and columns of the table at the caret: the Table button's menu,
/// and a sub-menu of the others.
pub(crate) fn table_items(c: Context, keys: &KeyTable<Command>) -> Vec<Item> {
    let cells = |edit, glyph| edit_row(c, keys, Editing::Markdown(Markup::Cells(edit)), glyph);
    vec![
        cells(CellEdit::RowAbove, '\u{E74A}'),
        cells(CellEdit::RowBelow, '\u{E74B}'),
        cells(CellEdit::RowUp, '\u{E70E}'),
        cells(CellEdit::RowDown, '\u{E70D}'),
        cells(CellEdit::RowDelete, '\u{E74D}'),
        Item::Separator,
        cells(CellEdit::ColumnLeft, '\u{E72B}'),
        cells(CellEdit::ColumnRight, '\u{E72A}'),
        cells(CellEdit::ColumnMoveLeft, '\u{E76B}'),
        cells(CellEdit::ColumnMoveRight, '\u{E76C}'),
        cells(CellEdit::ColumnDelete, '\u{E74D}'),
        Item::Separator,
        edit_row(c, keys, Editing::Markdown(Markup::AlignTable), '\u{E8E4}'),
    ]
}

/// The Markdown helpers, in the menus of a Markdown document.
fn markdown_menu(c: Context, keys: &KeyTable<Command>) -> Item {
    let markup = |markup, glyph| edit_row(c, keys, Editing::Markdown(markup), glyph);
    let headings = heading_items(c, keys);
    let rows = vec![
        markup(Markup::Bold, '\u{E8DD}'),
        markup(Markup::Italic, '\u{E8DB}'),
        markup(Markup::Strike, '\u{EDE0}'),
        markup(Markup::Code, '\u{E943}'),
        submenu('\u{E8E9}', "Heading", headings),
        Item::Separator,
        markup(Markup::List, '\u{E8FD}'),
        markup(Markup::Numbered, '\u{E9D5}'),
        markup(Markup::Task, '\u{E73A}'),
        markup(Markup::Quote, '\u{E9B2}'),
        Item::Separator,
        markup(Markup::Link, '\u{E71B}'),
        markup(Markup::Image, '\u{EB9F}'),
        if c.of_text().in_table {
            submenu('\u{E80A}', "Table", table_items(c, keys))
        } else {
            markup(Markup::Table, '\u{E80A}')
        },
    ];
    submenu('\u{E8D2}', "Markdown", rows)
}

pub(crate) fn items(c: Context, keys: &KeyTable<Command>) -> Vec<Item> {
    let hint = |editing| commands::hint(keys, Command::Edit(editing));
    let on = |editing| c.allows(Command::Edit(editing));
    vec![
        Item::Icons(vec![
            button(ID_CUT, '\u{E8C6}', "Cut", on(Editing::Cut)),
            button(ID_COPY, '\u{E8C8}', "Copy", on(Editing::Copy)),
            button(ID_PASTE, '\u{E77F}', "Paste", on(Editing::Paste)),
            button(
                ID_DELETE,
                '\u{E74D}',
                "Delete",
                c.of_text().selection && c.of_text().can_edit,
            ),
        ]),
        Item::Separator,
        entry(
            ID_UNDO,
            '\u{E7A7}',
            "Undo",
            &hint(Editing::Undo),
            on(Editing::Undo),
        ),
        entry(
            ID_REDO,
            '\u{E7A6}',
            "Redo",
            &hint(Editing::Redo),
            on(Editing::Redo),
        ),
        Item::Separator,
        entry(
            ID_SELECT_ALL,
            '\u{E8B3}',
            "Select all",
            &hint(Editing::SelectAll),
            on(Editing::SelectAll),
        ),
        Item::Separator,
        lines_menu(c, keys),
        convert_menu(c, keys),
    ]
    .into_iter()
    .chain(c.of_text().markdown.then(|| markdown_menu(c, keys)))
    .collect()
}

/// Which of the app menu's switches are on.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ticks {
    /// The preview beside the text, or alone.
    pub beside: bool,
    pub alone: bool,
    /// How the binary file is looked at.
    pub view: Option<BinaryView>,
    pub line_numbers: bool,
    pub wrap: bool,
    pub special: bool,
}

/// A row of a command, with its key.
fn row(keys: &KeyTable<Command>, command: Command, glyph: char, on: bool) -> Item {
    let place = commands::all().position(|x| x == command);
    // A menu shows only commands that are listed.
    debug_assert!(place.is_some(), "{command:?} is not listed");
    let id = ID_COMMAND + place.unwrap_or_default() as u32;
    entry(
        id,
        glyph,
        command.title().1,
        &commands::hint(keys, command),
        on,
    )
}

/// A row of an editing command, on as `c` allows it.
fn edit_row(c: Context, keys: &KeyTable<Command>, editing: Editing, glyph: char) -> Item {
    let command = Command::Edit(editing);
    row(keys, command, glyph, c.allows(command))
}

fn lines_menu(c: Context, keys: &KeyTable<Command>) -> Item {
    let edit = |editing, glyph| edit_row(c, keys, editing, glyph);
    let rows = vec![
        edit(Editing::MoveLinesUp, '\u{E74A}'),
        edit(Editing::MoveLinesDown, '\u{E74B}'),
        edit(Editing::DeleteLines, '\u{E74D}'),
        edit(Editing::JoinLines, '\u{E71B}'),
        edit(Editing::ToggleComment, '\u{E90A}'),
        Item::Separator,
        edit(Editing::SortLines, '\u{E8CB}'),
        edit(Editing::RemoveDuplicateLines, '\u{E8E6}'),
        edit(Editing::TrimSpaces, '\u{E75C}'),
    ];
    submenu('\u{E8FD}', "Lines", rows)
}

fn convert_menu(c: Context, keys: &KeyTable<Command>) -> Item {
    let edit = |editing, glyph| edit_row(c, keys, editing, glyph);
    let rows = vec![
        edit(Editing::UpperCase, '\u{E8D2}'),
        edit(Editing::LowerCase, '\u{E8D3}'),
        Item::Separator,
        edit(Editing::TabsToSpaces, '\u{E8AB}'),
        edit(Editing::SpacesToTabs, '\u{E8AB}'),
    ];
    submenu('\u{E8AB}', "Convert", rows)
}

fn edit_menu(c: Context, keys: &KeyTable<Command>) -> Item {
    let row = |editing, glyph| edit_row(c, keys, editing, glyph);
    let mut rows = vec![
        row(Editing::Undo, '\u{E7A7}'),
        row(Editing::Redo, '\u{E7A6}'),
        Item::Separator,
        row(Editing::Cut, '\u{E8C6}'),
        row(Editing::Copy, '\u{E8C8}'),
        row(Editing::Paste, '\u{E77F}'),
        row(Editing::SelectAll, '\u{E8B3}'),
        row(Editing::Duplicate, '\u{F413}'),
        row(Editing::SelectNext, '\u{E762}'),
        Item::Separator,
        lines_menu(c, keys),
        convert_menu(c, keys),
    ];
    if c.of_text().markdown {
        rows.push(markdown_menu(c, keys));
    }
    let own = |command, glyph| self::row(keys, command, glyph, c.allows(command));
    let mut internal = choices(
        keys,
        std::iter::once(Command::ClipboardPanel),
        |_| c.internal_clipboard,
        true,
    );
    rows.push(Item::Separator);
    rows.push(internal.remove(0));
    rows.push(own(Command::PasteSystem, '\u{E77F}'));
    submenu('\u{E70F}', "Edit", rows)
}

fn view_menu(c: Context, shown: Ticks, keys: &KeyTable<Command>) -> Item {
    let row = |command, glyph, on| row(keys, command, glyph, on);
    let ticked = |command, on: bool| {
        let mut item = row(command, '\u{E73E}', true);
        if let Item::Entry(entry) = &mut item
            && !on
        {
            entry.glyph = None;
        }
        item
    };
    let switch =
        |command, on| choices(keys, std::iter::once(command), |_| on, c.allows(command)).remove(0);
    let rows = vec![
        switch(Command::Preview, shown.beside),
        switch(Command::PreviewOnly, shown.alone),
        Item::Separator,
        switch(
            Command::ShowAs(BinaryView::Hex),
            shown.view == Some(BinaryView::Hex),
        ),
        switch(
            Command::ShowAs(BinaryView::Binary),
            shown.view == Some(BinaryView::Binary),
        ),
        switch(
            Command::ShowAs(BinaryView::Plain),
            shown.view == Some(BinaryView::Plain),
        ),
        Item::Separator,
        ticked(Command::LineNumbers, shown.line_numbers),
        ticked(Command::WordWrap, shown.wrap),
        ticked(Command::SpecialCharacters, shown.special),
        Item::Separator,
        row(Command::ZoomIn, '\u{E8A3}', true),
        row(Command::ZoomOut, '\u{E71F}', true),
        row(Command::ZoomReset, '\u{E71E}', true),
    ];
    submenu('\u{E7B3}', "View", rows)
}

/// What decides which rows of a tab's menu are on.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TabContext {
    pub pinned: bool,
    /// A host's tab that stays: it cannot be unpinned.
    pub fixed: bool,
    /// There are unpinned tabs: besides this one, after it, at all.
    pub others: bool,
    pub right: bool,
    pub any: bool,
    pub has_file: bool,
    pub can_reopen: bool,
    /// There is another tab: this one can leave.
    pub several: bool,
}

/// The menu of a right click on a tab.
pub(crate) fn tab_items(c: TabContext, keys: &KeyTable<Command>) -> Vec<Item> {
    // Most rows have no glyph: those that do are found at a glance.
    let plain = |command, on| {
        let mut item = row(keys, command, ' ', on);
        if let Item::Entry(entry) = &mut item {
            entry.glyph = None;
        }
        item
    };
    let marked = |command, glyph, on| row(keys, command, glyph, on);
    let mut pin = marked(
        Command::PinTab,
        if c.pinned { '\u{E77A}' } else { '\u{E718}' },
        !c.fixed,
    );
    if let Item::Entry(entry) = &mut pin {
        entry.label = if c.pinned { "Unpin tab" } else { "Pin tab" }.into();
    }
    let mut close = marked(Command::CloseTab, '\u{E711}', !c.pinned);
    if let Item::Entry(entry) = &mut close {
        entry.label = "Close".into();
    }
    vec![
        close,
        plain(Command::CloseOthers, c.others),
        plain(Command::CloseRight, c.right),
        plain(Command::CloseAll, c.any),
        Item::Separator,
        pin,
        plain(Command::ReopenTab, c.can_reopen),
        Item::Separator,
        marked(Command::Save, '\u{E74E}', true),
        marked(Command::SaveAs, '\u{E792}', true),
        marked(Command::Reload, '\u{E72C}', c.has_file),
        Item::Separator,
        marked(Command::CopyPath, '\u{E8C8}', c.has_file),
        plain(Command::CopyName, true),
        marked(Command::ShowInExplorer, '\u{E838}', c.has_file),
        Item::Separator,
        marked(Command::MoveToWindow, '\u{E8A7}', c.several),
    ]
}

/// The menu of the title bar's button: what is used most, then the commands in
/// groups. `c` says what the editing commands can act on.
pub(crate) fn app_items(
    c: Context,
    shown: Ticks,
    keys: &KeyTable<Command>,
    recent: &[PathBuf],
) -> Vec<Item> {
    let switch = |command, on| {
        let mut ticked = choices(keys, std::iter::once(command), |_| on, c.allows(command));
        ticked.remove(0)
    };
    let (read_only, follow) = (
        switch(Command::ReadOnly, c.of_text().read_only),
        switch(Command::Follow, c.of_text().following),
    );
    let row = |command, glyph| row(keys, command, glyph, c.allows(command));
    let file = vec![
        row(Command::SaveAs, '\u{E792}'),
        row(Command::Reload, '\u{E72C}'),
        row(Command::CloseTab, '\u{E711}'),
        Item::Separator,
        read_only,
        follow,
    ];
    let mut search = vec![
        row(Command::Find, '\u{E721}'),
        row(Command::Replace, '\u{E8AB}'),
        row(Command::GoToLine, '\u{E8AD}'),
    ];
    if cfg!(feature = "bookmarks") {
        search.extend([
            Item::Separator,
            row(Command::Edit(Editing::ToggleBookmark), '\u{E8A4}'),
            row(Command::Edit(Editing::NextBookmark), '\u{E70D}'),
            row(Command::Edit(Editing::PreviousBookmark), '\u{E70E}'),
            row(Command::Bookmarks, '\u{E8FD}'),
            row(Command::Edit(Editing::ClearBookmarks), '\u{E74D}'),
        ]);
    }
    let mut items = vec![
        row(Command::New, '\u{E710}'),
        row(Command::Open, '\u{E8E5}'),
        recent_menu(c, keys, recent),
        row(Command::Save, '\u{E74E}'),
        Item::Separator,
        submenu('\u{E8A5}', "File", file),
        edit_menu(c, keys),
        submenu('\u{E721}', "Search", search),
        submenu(
            '\u{E8B7}',
            "Sessions",
            vec![
                row(Command::SessionSave, '\u{E74E}'),
                row(Command::SessionLoad, '\u{E8E5}'),
                row(Command::SessionRename, '\u{E8AC}'),
                row(Command::SessionDelete, '\u{E74D}'),
            ],
        ),
        view_menu(c, shown, keys),
    ];
    items.extend(host_menus(c, keys, names::get().commands));
    items.extend([
        Item::Separator,
        row(Command::Palette, '\u{E756}'),
        row(Command::Settings, '\u{E713}'),
        row(Command::Exit, '\u{E7E8}'),
    ]);
    items
}

/// The host's commands, in a sub-menu for each of their groups.
fn host_menus(c: Context, keys: &KeyTable<Command>, host: &[HostCommand]) -> Vec<Item> {
    let mut menus: Vec<(&str, char, Vec<Item>)> = Vec::new();
    for (place, one) in (0..).zip(host) {
        let command = Command::Host(place);
        let id = ID_COMMAND + commands::COMMANDS.len() as u32 + u32::from(place);
        let hint = commands::hint(keys, command);
        let row = entry(id, one.glyph, one.label, &hint, c.allows(command));
        match menus.iter_mut().find(|(group, ..)| *group == one.group) {
            Some((.., rows)) => rows.push(row),
            None => menus.push((one.group, one.glyph, vec![row])),
        }
    }
    menus
        .into_iter()
        .map(|(group, glyph, rows)| submenu(glyph, group, rows))
        .collect()
}

fn recent_menu(c: Context, keys: &KeyTable<Command>, recent: &[PathBuf]) -> Item {
    let mut rows: Vec<Item> = (0..)
        .zip(recent.iter().take(RECENT_ROWS))
        .map(|(n, path)| {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            let folder = path.parent().map(folder_shown).unwrap_or_default();
            entry(ID_RECENT + n, '\u{E7C3}', &name, &folder, true)
        })
        .collect();
    if !rows.is_empty() {
        rows.push(Item::Separator);
    }
    let own = |command, glyph| row(keys, command, glyph, c.allows(command));
    rows.push(own(Command::Recent, '\u{E721}'));
    rows.push(own(Command::ClearRecent, '\u{E74D}'));
    submenu('\u{E81C}', "Open recent", rows)
}

/// The end of a folder's path, which says most.
fn folder_shown(folder: &Path) -> String {
    const MOST: usize = 36;
    let whole = folder.to_string_lossy();
    let count = whole.chars().count();
    if count <= MOST {
        return whole.into_owned();
    }
    let end: String = whole.chars().skip(count - MOST).collect();
    format!("\u{2026}{end}")
}

/// What the document has now, ticked in the status bar's menus.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Now {
    /// The encoding and byte-order mark of the next save.
    pub encoding: (Encoding, bool),
    pub line_ending: LineEnding,
    pub language: Language,
    pub spaces: bool,
    pub tab_width: usize,
}

/// A row of a command for each of `choices`, the current one ticked.
fn choices(
    keys: &KeyTable<Command>,
    choices: impl Iterator<Item = Command>,
    current: impl Fn(Command) -> bool,
    on: bool,
) -> Vec<Item> {
    choices
        .map(|command| {
            let mut item = row(keys, command, '\u{E73E}', on);
            if let Item::Entry(entry) = &mut item
                && !current(command)
            {
                entry.glyph = None;
            }
            item
        })
        .collect()
}

/// Every command there is of a kind, in the order of the names.
fn every(kind: impl Fn(Command) -> bool) -> impl Iterator<Item = Command> {
    commands::COMMANDS
        .iter()
        .map(|listed| listed.command)
        .filter(move |&command| kind(command))
}

pub(crate) fn encoding_items(c: Context, now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let reopen = every(|x| matches!(x, Command::Reopen(_)));
    let change = every(|x| matches!(x, Command::Encode(..)));
    let current = |x| x == Command::Encode(now.encoding.0, now.encoding.1);
    let can_reopen = c.of_text().has_file;
    vec![
        submenu(
            '\u{E72C}',
            "Reopen with encoding",
            choices(keys, reopen, |_| false, can_reopen),
        ),
        submenu(
            '\u{E74E}',
            "Change encoding",
            choices(keys, change, current, c.of_text().can_edit),
        ),
    ]
}

pub(crate) fn line_ending_items(c: Context, now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let all = every(|x| matches!(x, Command::Breaks(_)));
    choices(
        keys,
        all,
        |x| x == Command::Breaks(now.line_ending),
        c.of_text().can_edit,
    )
}

/// The languages by kind: all in one list, the menu would be taller than the
/// screen.
const LANGUAGE_GROUPS: [(&str, char, &[&str]); 4] = [
    (
        "Programming",
        '\u{E943}',
        &[
            "C", "C#", "C++", "Go", "Java", "Kotlin", "Python", "Rust", "Swift",
        ],
    ),
    (
        "Web",
        '\u{E774}',
        &["CSS", "HTML", "JavaScript", "PHP", "TypeScript"],
    ),
    (
        "Scripts",
        '\u{E756}',
        &["Batch", "PowerShell", "Shell", "SQL"],
    ),
    (
        "Data and settings",
        '\u{E713}',
        &["INI", "JSON", "TOML", "XML", "YAML"],
    ),
];

pub(crate) fn language_items(now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let ticked = |names: &[&str]| {
        let commands = names.iter().map(|n| Command::Language(Language::named(n)));
        choices(
            keys,
            commands,
            |x| x == Command::Language(now.language),
            true,
        )
    };
    let mut items = ticked(&["Plain text", "Markdown"]);
    items.push(Item::Separator);
    items.extend(
        LANGUAGE_GROUPS
            .iter()
            .map(|&(name, glyph, names)| submenu(glyph, name, ticked(names))),
    );
    items
}

/// The views of a binary file, the one shown ticked.
pub(crate) fn view_items(now: BinaryView, keys: &KeyTable<Command>) -> Vec<Item> {
    let views = every(|x| matches!(x, Command::ShowAs(_)));
    choices(keys, views, |x| x == Command::ShowAs(now), true)
}

pub(crate) fn indentation_items(c: Context, now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let kinds = every(|x| matches!(x, Command::IndentSpaces(_)));
    let widths = every(|x| matches!(x, Command::TabWidth(_)));
    let mut items = choices(
        keys,
        kinds,
        |x| x == Command::IndentSpaces(now.spaces),
        c.of_text().can_edit,
    );
    items.push(Item::Separator);
    items.extend(choices(
        keys,
        widths,
        |x| x == Command::TabWidth(now.tab_width),
        true,
    ));
    items
}

/// The menu of a right click on the preview, where nothing can be changed.
pub(crate) fn preview_items(
    selection: bool,
    on_link: bool,
    picture: OnPicture,
    keys: &KeyTable<Command>,
) -> Vec<Item> {
    let hint = |editing| commands::hint(keys, Command::Edit(editing));
    let copy_picture = entry(ID_COPY_PICTURE, '\u{EB9F}', "Copy image", "", true);
    if picture == OnPicture::Enlarged {
        return vec![
            copy_picture,
            entry(ID_CLOSE_PICTURE, '\u{E711}', "Close", "Esc", true),
        ];
    }
    let mut items = Vec::new();
    // Only where there is a link or a picture: elsewhere these rows would
    // always be grey.
    if on_link {
        items.push(entry(ID_COPY_LINK, '\u{E71B}', "Copy link", "", true));
    }
    if picture == OnPicture::Page {
        items.push(entry(ID_VIEW_PICTURE, '\u{E740}', "View larger", "", true));
        items.push(copy_picture);
    }
    if !items.is_empty() {
        items.push(Item::Separator);
    }
    items.extend([
        entry(
            ID_COPY_SHOWN,
            '\u{E8C8}',
            "Copy",
            &hint(Editing::Copy),
            selection,
        ),
        entry(
            ID_COPY_SOURCE,
            '\u{E943}',
            "Copy as Markdown",
            "Ctrl+Shift+C",
            selection,
        ),
        Item::Separator,
        entry(
            ID_SELECT_PAGE,
            '\u{E8B3}',
            "Select all",
            &hint(Editing::SelectAll),
            true,
        ),
    ]);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> KeyTable<Command> {
        commands::table(&[]).0
    }

    fn enabled(items: &[Item], id: u32) -> bool {
        items.iter().any(|item| match item {
            Item::Icons(buttons) => buttons.iter().any(|b| b.id == id && b.enabled),
            Item::Entry(e) => e.id == id && e.enabled,
            Item::Submenu(sub) => enabled(&sub.items, id),
            Item::Separator => false,
        })
    }

    /// The context of a tab that shows a text in this state.
    fn with_text(text: TextState) -> Context<'static> {
        Context {
            text: Some(text),
            ..Context::default()
        }
    }

    #[test]
    fn rows_follow_the_selection_the_clipboard_and_the_history() {
        let nothing = items(
            with_text(TextState {
                can_edit: true,
                empty: true,
                ..TextState::default()
            }),
            &keys(),
        );
        for id in [
            ID_CUT,
            ID_COPY,
            ID_PASTE,
            ID_DELETE,
            ID_UNDO,
            ID_REDO,
            ID_SELECT_ALL,
        ] {
            assert!(!enabled(&nothing, id), "{id} is off with nothing to act on");
        }
        let some = items(
            with_text(TextState {
                selection: true,
                can_undo: true,
                can_paste: true,
                can_edit: true,
                ..TextState::default()
            }),
            &keys(),
        );
        for id in [ID_CUT, ID_COPY, ID_PASTE, ID_DELETE, ID_UNDO, ID_SELECT_ALL] {
            assert!(enabled(&some, id), "{id}");
        }
        assert!(!enabled(&some, ID_REDO));
    }

    /// The commands of every row, those of the sub-menus included.
    fn commands_of(items: &[Item]) -> Vec<Command> {
        items
            .iter()
            .flat_map(|item| match item {
                Item::Entry(e) => vec![command_of(e.id).expect("a command")],
                Item::Submenu(sub) => commands_of(&sub.items),
                _ => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn every_language_is_in_the_menu_once() {
        let now = Now {
            encoding: (Encoding::Utf8, false),
            line_ending: LineEnding::Lf,
            language: Language::PLAIN,
            spaces: false,
            tab_width: 4,
        };
        let listed = commands_of(&language_items(now, &keys()));
        let known: Vec<_> = every(|x| matches!(x, Command::Language(_))).collect();
        assert_eq!(listed.len(), known.len());
        assert!(known.iter().all(|c| listed.contains(c)));
    }

    #[test]
    fn each_row_of_the_app_menu_leads_to_its_command() {
        let items = app_items(
            with_text(TextState::default()),
            Ticks::default(),
            &keys(),
            &[],
        );
        let commands = commands_of(&items);
        let count = if cfg!(feature = "bookmarks") { 58 } else { 53 };
        assert_eq!(commands.len(), count);
        assert_eq!(commands[0], Command::New);
        assert_eq!(commands[count - 1], Command::Exit);
        for (n, command) in commands.iter().enumerate() {
            assert!(
                !commands[..n].contains(command),
                "{command:?} is there twice"
            );
        }
        assert_eq!(command_of(ID_CUT), None);
    }

    /// Whether the app menu's row of `command` is on with such a context.
    fn app_row_on(context: Context, command: Command) -> bool {
        let items = app_items(context, Ticks::default(), &keys(), &[]);
        let place = commands::all().position(|c| c == command);
        enabled(&items, ID_COMMAND + place.expect("a command") as u32)
    }

    #[test]
    fn the_app_menus_rows_are_on_as_their_commands_are() {
        for command in [Command::Save, Command::Find, Command::New] {
            assert!(app_row_on(with_text(TextState::default()), command));
        }
        // A tab with no text.
        assert!(!app_row_on(Context::default(), Command::Save));
        assert!(!app_row_on(Context::default(), Command::Find));
        assert!(app_row_on(Context::default(), Command::New));
        if cfg!(feature = "bookmarks") {
            let toggle = Command::Edit(Editing::ToggleBookmark);
            let hex = TextState {
                hex: true,
                ..TextState::default()
            };
            assert!(app_row_on(with_text(TextState::default()), toggle));
            assert!(!app_row_on(with_text(hex), toggle));
        }
    }

    #[test]
    fn a_tabs_rows_follow_the_tab() {
        let alone = TabContext {
            any: true,
            ..TabContext::default()
        };
        let pinned = TabContext {
            pinned: true,
            others: true,
            has_file: true,
            ..TabContext::default()
        };
        let on = |context, command: Command| {
            let id = ID_COMMAND + command.code() as u32 - 1;
            enabled(&tab_items(context, &keys()), id)
        };
        assert!(on(alone, Command::CloseTab) && on(alone, Command::CloseAll));
        assert!(!on(alone, Command::CloseOthers) && !on(alone, Command::Reload));
        assert!(!on(alone, Command::CopyPath) && !on(alone, Command::ReopenTab));
        assert!(!on(pinned, Command::CloseTab) && on(pinned, Command::CloseOthers));
        assert!(on(pinned, Command::Reload) && on(pinned, Command::ShowInExplorer));
    }

    #[test]
    fn the_hosts_commands_are_a_menu_for_each_group() {
        let one = |name, group| HostCommand {
            name,
            group,
            label: name,
            glyph: 'x',
            keys: &[],
        };
        let host = [
            one("stage", "Git"),
            one("tree", "Project"),
            one("commit", "Git"),
        ];
        let context = Context {
            host_off: &[2],
            ..Context::default()
        };
        let menus = host_menus(context, &keys(), &host);
        let said: Vec<_> = menus
            .iter()
            .map(|item| match item {
                Item::Submenu(menu) => {
                    let rows = menu.items.iter().map(|row| match row {
                        Item::Entry(entry) => (entry.id - ID_COMMAND, entry.enabled),
                        _ => panic!("a row"),
                    });
                    (menu.label.to_string(), rows.collect::<Vec<_>>())
                }
                _ => panic!("a sub-menu"),
            })
            .collect();
        let first = commands::COMMANDS.len() as u32;
        assert_eq!(
            said,
            [
                ("Git".to_string(), vec![(first, true), (first + 2, false)]),
                ("Project".to_string(), vec![(first + 1, true)]),
            ]
        );
    }

    #[test]
    fn any_of_the_hosts_commands_can_be_off() {
        let context = Context {
            host_off: &[70],
            ..Context::default()
        };
        assert!(!context.allows(Command::Host(70)));
        assert!(context.allows(Command::Host(6)));
    }

    #[test]
    fn a_tab_with_no_text_keeps_what_needs_none() {
        let context = Context::default();
        for command in [
            Command::Save,
            Command::Find,
            Command::GoToLine,
            Command::Preview,
        ] {
            assert!(!context.allows(command), "{command:?}");
        }
        for command in [
            Command::New,
            Command::Open,
            Command::Settings,
            Command::CloseTab,
        ] {
            assert!(context.allows(command), "{command:?}");
        }
    }

    #[test]
    fn nothing_that_changes_the_text_is_on_while_saving() {
        let saving = items(
            with_text(TextState {
                selection: true,
                can_undo: true,
                can_redo: true,
                can_paste: true,
                can_edit: false,
                has_file: true,
                ..TextState::default()
            }),
            &keys(),
        );
        assert!(enabled(&saving, ID_COPY) && enabled(&saving, ID_SELECT_ALL));
        for id in [ID_CUT, ID_PASTE, ID_DELETE, ID_UNDO, ID_REDO] {
            assert!(!enabled(&saving, id), "{id}");
        }
    }
}
