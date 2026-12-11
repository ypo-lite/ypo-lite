//! The menus. A tab's ([`tab_items`]); the title bar button's holds the
//! commands ([`app_items`]); the
//! one of a right click on the text: the icon row of Windows 11's
//! (Cut, Copy, Paste, Delete) and the rows below it, drawn by
//! `y_core::popmenu` as y-plore's is. The same list will be the menu bar's
//! Edit menu.

use std::path::{Path, PathBuf};

use y_core::keys::KeyTable;
use y_core::popmenu::{Button, Controller, Entry, Item, Submenu};
use y_editor::{CellEdit, Command as Editing, Language, Markup, BinaryView};
use y_text::encoding::{Encoding, LineEnding};

use crate::commands::{self, Command};

pub const ID_CUT: u32 = 1;
pub const ID_COPY: u32 = 2;
pub const ID_PASTE: u32 = 3;
pub const ID_DELETE: u32 = 4;
pub const ID_UNDO: u32 = 5;
pub const ID_REDO: u32 = 6;
pub const ID_SELECT_ALL: u32 = 7;
/// The preview's rows.
pub const ID_COPY_SHOWN: u32 = 8;
pub const ID_COPY_SOURCE: u32 = 9;
pub const ID_SELECT_PAGE: u32 = 10;
pub const ID_COPY_LINK: u32 = 11;
pub const ID_COPY_PICTURE: u32 = 12;
pub const ID_VIEW_PICTURE: u32 = 13;
pub const ID_CLOSE_PICTURE: u32 = 14;
/// The rows of the app's menu: this plus the command's place in
/// [`commands::NAMES`].
const ID_COMMAND: u32 = 100;
/// A recent file's row, by its place: over the commands, under the tabs'.
const ID_RECENT: u32 = 2_000;
/// The most recent files the menu shows; the card has them all.
const RECENT_ROWS: usize = 10;

/// The place of the recent file a row stands for.
pub fn recent_of(id: u32) -> Option<u32> {
    id.checked_sub(ID_RECENT).filter(|&n| n < RECENT_ROWS as u32)
}

/// The command of a row of the app's menu.
pub fn command_of(id: u32) -> Option<Command> {
    let index = id.checked_sub(ID_COMMAND)?;
    commands::NAMES.get(index as usize).map(|&(command, _)| command)
}

/// What picture the preview's menu is opened on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnPicture {
    No,
    /// One of the page.
    Page,
    /// The one shown larger over the window.
    Enlarged,
}

/// What decides which rows are on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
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
    /// A closed file can be opened again.
    pub can_reopen: bool,
    /// There are recent files no tab has.
    pub has_recent: bool,
    /// The document is Markdown: it has its helpers.
    pub markdown: bool,
    /// The caret is in one of its tables.
    pub in_table: bool,
    /// The file is binary: it has two views.
    pub binary: bool,
    /// And is shown as bytes: what is said of a text does not apply.
    pub hex: bool,
    /// Cut, copy and paste use y-dit's own list.
    pub internal_clipboard: bool,
}

impl Context {
    /// Whether `command` has something to act on.
    pub fn allows(self, command: Command) -> bool {
        let change = self.selection && self.can_edit;
        match command {
            Command::Preview | Command::PreviewOnly => crate::preview::BUILT && self.markdown,
            Command::ShowAs(_) | Command::NextView => cfg!(feature = "hex") && self.binary,
            Command::PasteSystem => self.can_edit,
            Command::Language(_) | Command::IndentSpaces(_) | Command::TabWidth(_) => !self.hex,
            Command::Edit(
                Editing::ToggleBookmark
                | Editing::NextBookmark
                | Editing::PreviousBookmark
                | Editing::ClearBookmarks,
            ) => !self.hex,
            // Reading again changes nothing that is not saved without asking.
            Command::Reopen(_) | Command::Follow => self.has_file,
            Command::CopyPath | Command::ShowInExplorer => self.has_file,
            Command::ReopenTab => self.can_reopen,
            Command::Recent | Command::ClearRecent => self.has_recent,
            Command::ReadOnly => !self.following,
            Command::Encode(..) | Command::Breaks(_) => self.can_edit,
            Command::Edit(editing) => match editing {
                Editing::Undo => self.can_undo && self.can_edit,
                Editing::Redo => self.can_redo && self.can_edit,
                Editing::Cut => change,
                Editing::Copy => self.selection,
                Editing::Paste => self.can_paste && self.can_edit,
                Editing::SelectAll => !self.empty,
                Editing::Markdown(Markup::Cells(_) | Markup::AlignTable) => {
                    self.in_table && self.can_edit
                }
                Editing::Markdown(_) => self.markdown && self.can_edit,
                _ => self.can_edit,
            },
            _ => true,
        }
    }
}

/// The menu needs nothing of the app while it is open.
pub struct Plain;

impl Controller for Plain {}

fn button(id: u32, glyph: char, tip: &'static str, enabled: bool) -> Button {
    Button { id, glyph, tip, enabled }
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
pub fn heading_items(c: Context, keys: &KeyTable<Command>) -> Vec<Item> {
    (1..=6)
        .map(|level| (level, '\u{E8E9}'))
        .chain([(0, '\u{E8D2}')])
        .map(|(level, glyph)| {
            edit_row(c, keys, Editing::Markdown(Markup::Heading(level)), glyph)
        })
        .collect()
}

/// The rows and columns of the table at the caret: the Table button's menu,
/// and a sub-menu of the others.
pub fn table_items(c: Context, keys: &KeyTable<Command>) -> Vec<Item> {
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
        if c.in_table {
            submenu('\u{E80A}', "Table", table_items(c, keys))
        } else {
            markup(Markup::Table, '\u{E80A}')
        },
    ];
    submenu('\u{E8D2}', "Markdown", rows)
}

pub fn items(c: Context, keys: &KeyTable<Command>) -> Vec<Item> {
    let hint = |editing| commands::hint(keys, Command::Edit(editing));
    vec![
        Item::Icons(vec![
            button(ID_CUT, '\u{E8C6}', "Cut", c.selection && c.can_edit),
            button(ID_COPY, '\u{E8C8}', "Copy", c.selection),
            button(ID_PASTE, '\u{E77F}', "Paste", c.can_paste && c.can_edit),
            button(ID_DELETE, '\u{E74D}', "Delete", c.selection && c.can_edit),
        ]),
        Item::Separator,
        entry(ID_UNDO, '\u{E7A7}', "Undo", &hint(Editing::Undo), c.can_undo && c.can_edit),
        entry(ID_REDO, '\u{E7A6}', "Redo", &hint(Editing::Redo), c.can_redo && c.can_edit),
        Item::Separator,
        entry(ID_SELECT_ALL, '\u{E8B3}', "Select all", &hint(Editing::SelectAll), !c.empty),
        Item::Separator,
        lines_menu(c, keys),
        convert_menu(c, keys),
    ]
    .into_iter()
    .chain(c.markdown.then(|| markdown_menu(c, keys)))
    .collect()
}

/// Which of the app menu's switches are on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ticks {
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
    let place = commands::NAMES.iter().position(|&(x, _)| x == command);
    // Every command has its place: see the test of the names.
    let id = ID_COMMAND + place.unwrap_or_default() as u32;
    entry(id, glyph, command.title().1, &commands::hint(keys, command), on)
}

/// A row of an editing command, on while the text may change.
fn edit_row(c: Context, keys: &KeyTable<Command>, editing: Editing, glyph: char) -> Item {
    row(keys, Command::Edit(editing), glyph, c.can_edit)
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
    let row = |editing, glyph| {
        let command = Command::Edit(editing);
        row(keys, command, glyph, c.allows(command))
    };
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
    if c.markdown {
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
    let switch = |command, on| {
        choices(keys, std::iter::once(command), |_| on, c.allows(command)).remove(0)
    };
    let rows = vec![
        switch(Command::Preview, shown.beside),
        switch(Command::PreviewOnly, shown.alone),
        Item::Separator,
        switch(Command::ShowAs(BinaryView::Hex), shown.view == Some(BinaryView::Hex)),
        switch(Command::ShowAs(BinaryView::Binary), shown.view == Some(BinaryView::Binary)),
        switch(Command::ShowAs(BinaryView::Plain), shown.view == Some(BinaryView::Plain)),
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
pub struct TabContext {
    pub pinned: bool,
    /// There are unpinned tabs: besides this one, after it, at all.
    pub others: bool,
    pub right: bool,
    pub any: bool,
    pub has_file: bool,
    pub can_reopen: bool,
}

/// The menu of a right click on a tab.
pub fn tab_items(c: TabContext, keys: &KeyTable<Command>) -> Vec<Item> {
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
        true,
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
    ]
}

/// The menu of the title bar's button: what is used most, then the commands in
/// groups. `c` says what the editing commands can act on.
pub fn app_items(
    c: Context,
    shown: Ticks,
    keys: &KeyTable<Command>,
    recent: &[PathBuf],
) -> Vec<Item> {
    let switch = |command, on| {
        let mut ticked = choices(keys, std::iter::once(command), |_| on, c.allows(command));
        ticked.remove(0)
    };
    let (read_only, follow) = (switch(Command::ReadOnly, c.read_only), switch(Command::Follow, c.following));
    let row = |command, glyph| row(keys, command, glyph, true);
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
    vec![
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
        Item::Separator,
        row(Command::Palette, '\u{E756}'),
        row(Command::Settings, '\u{E713}'),
        row(Command::Exit, '\u{E7E8}'),
    ]
}

fn recent_menu(c: Context, keys: &KeyTable<Command>, recent: &[PathBuf]) -> Item {
    let mut rows: Vec<Item> = (0..)
        .zip(recent.iter().take(RECENT_ROWS))
        .map(|(n, path)| {
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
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
pub struct Now {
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
    commands::NAMES
        .iter()
        .map(|&(command, _)| command)
        .filter(move |&command| kind(command))
}

pub fn encoding_items(c: Context, now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let reopen = every(|x| matches!(x, Command::Reopen(_)));
    let change = every(|x| matches!(x, Command::Encode(..)));
    let current = |x| x == Command::Encode(now.encoding.0, now.encoding.1);
    let can_reopen = c.has_file;
    vec![
        submenu('\u{E72C}', "Reopen with encoding", choices(keys, reopen, |_| false, can_reopen)),
        submenu('\u{E74E}', "Change encoding", choices(keys, change, current, c.can_edit)),
    ]
}

pub fn line_ending_items(c: Context, now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let all = every(|x| matches!(x, Command::Breaks(_)));
    choices(keys, all, |x| x == Command::Breaks(now.line_ending), c.can_edit)
}

/// The languages by kind: all in one list, the menu would be taller than the
/// screen.
const LANGUAGE_GROUPS: [(&str, char, &[&str]); 4] = [
    (
        "Programming",
        '\u{E943}',
        &["C", "C#", "C++", "Go", "Java", "Kotlin", "Python", "Rust", "Swift"],
    ),
    ("Web", '\u{E774}', &["CSS", "HTML", "JavaScript", "PHP", "TypeScript"]),
    ("Scripts", '\u{E756}', &["Batch", "PowerShell", "Shell", "SQL"]),
    ("Data and settings", '\u{E713}', &["INI", "JSON", "TOML", "XML", "YAML"]),
];

pub fn language_items(now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let ticked = |names: &[&str]| {
        let commands = names.iter().map(|n| Command::Language(Language::named(n)));
        choices(keys, commands, |x| x == Command::Language(now.language), true)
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
pub fn view_items(now: BinaryView, keys: &KeyTable<Command>) -> Vec<Item> {
    let views = every(|x| matches!(x, Command::ShowAs(_)));
    choices(keys, views, |x| x == Command::ShowAs(now), true)
}

pub fn indentation_items(c: Context, now: Now, keys: &KeyTable<Command>) -> Vec<Item> {
    let kinds = every(|x| matches!(x, Command::IndentSpaces(_)));
    let widths = every(|x| matches!(x, Command::TabWidth(_)));
    let mut items = choices(keys, kinds, |x| x == Command::IndentSpaces(now.spaces), c.can_edit);
    items.push(Item::Separator);
    items.extend(choices(keys, widths, |x| x == Command::TabWidth(now.tab_width), true));
    items
}

/// The menu of a right click on the preview, where nothing can be changed.
pub fn preview_items(
    selection: bool,
    on_link: bool,
    picture: OnPicture,
    keys: &KeyTable<Command>,
) -> Vec<Item> {
    let hint = |editing| commands::hint(keys, Command::Edit(editing));
    let copy_picture = entry(ID_COPY_PICTURE, '\u{EB9F}', "Copy image", "", true);
    if picture == OnPicture::Enlarged {
        return vec![copy_picture, entry(ID_CLOSE_PICTURE, '\u{E711}', "Close", "Esc", true)];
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
        entry(ID_COPY_SHOWN, '\u{E8C8}', "Copy", &hint(Editing::Copy), selection),
        entry(ID_COPY_SOURCE, '\u{E943}', "Copy as Markdown", "Ctrl+Shift+C", selection),
        Item::Separator,
        entry(ID_SELECT_PAGE, '\u{E8B3}', "Select all", &hint(Editing::SelectAll), true),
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

    #[test]
    fn rows_follow_the_selection_the_clipboard_and_the_history() {
        let nothing = items(Context { can_edit: true, empty: true, ..Context::default() }, &keys());
        for id in [ID_CUT, ID_COPY, ID_PASTE, ID_DELETE, ID_UNDO, ID_REDO, ID_SELECT_ALL] {
            assert!(!enabled(&nothing, id), "{id} is off with nothing to act on");
        }
        let some = items(Context {
            selection: true,
            can_undo: true,
            can_paste: true,
            can_edit: true,
            ..Context::default()
        }, &keys());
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
        let items = app_items(Context::default(), Ticks::default(), &keys(), &[]);
        let commands = commands_of(&items);
        let count = if cfg!(feature = "bookmarks") { 58 } else { 53 };
        assert_eq!(commands.len(), count);
        assert_eq!(commands[0], Command::New);
        assert_eq!(commands[count - 1], Command::Exit);
        for (n, command) in commands.iter().enumerate() {
            assert!(!commands[..n].contains(command), "{command:?} is there twice");
        }
        assert_eq!(command_of(ID_CUT), None);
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
    fn nothing_that_changes_the_text_is_on_while_saving() {
        let saving = items(Context {
            selection: true,
            can_undo: true,
            can_redo: true,
            can_paste: true,
            can_edit: false,
            empty: false,
            has_file: true,
            read_only: false,
            following: false,
            can_reopen: false,
            markdown: false,
            in_table: false,
            binary: false,
            hex: false,
            internal_clipboard: false,
            has_recent: false,
        }, &keys());
        assert!(enabled(&saving, ID_COPY) && enabled(&saving, ID_SELECT_ALL));
        for id in [ID_CUT, ID_PASTE, ID_DELETE, ID_UNDO, ID_REDO] {
            assert!(!enabled(&saving, id), "{id}");
        }
    }
}
