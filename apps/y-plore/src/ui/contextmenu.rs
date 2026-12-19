//! What the context menu offers: the entries of our own menu, the icon row
//! first (as in Windows 11's Explorer), then "More options…" for the shell's
//! menu. Only the content is here; the menu itself is `popmenu`, and the
//! shell's is `menuhost`. The header's menu too ([`header_items`]).

use y_plore::controls::popmenu::{Button, Entry, Item};
use y_plore::shell::menuhost::ID_MORE;

use crate::ui::navbar::{Shortcut, key_text};

use crate::ui::view::control::Column;

pub const ID_CUT: u32 = 1;
pub const ID_COPY: u32 = 2;
pub const ID_PASTE: u32 = 3;
pub const ID_RENAME: u32 = 4;
pub const ID_DELETE: u32 = 5;
pub const ID_DELETE_PERMANENT: u32 = 6;
/// Windows' *Properties* of the selection, or of the folder.
pub const ID_PROPERTIES: u32 = 7;
pub const ID_OPEN: u32 = 10;
pub const ID_COPY_PATH: u32 = 11;
pub const ID_NEW_FOLDER: u32 = 12;
pub const ID_REFRESH: u32 = 13;
pub const ID_OPEN_TAB: u32 = 14;
/// A folder opened in the second pane (dual pane), made if there was none.
pub const ID_OPEN_SECOND: u32 = 21;
/// The selection copied, or moved, into the other pane's folder (dual pane).
pub const ID_COPY_OTHER: u32 = 22;
pub const ID_MOVE_OTHER: u32 = 23;
/// A file opened with the program Windows has, when `<open-with>` gives it
/// another.
pub const ID_OPEN_SYSTEM: u32 = 24;
/// Add the folder to the favourites, or remove it.
pub const ID_FAVOURITE: u32 = 15;
/// Put the folder on the shelf, or take it off.
pub const ID_SHELF: u32 = 16;
/// Look at the repository's configuration and ask whether to trust it.
pub const ID_GIT_TRUST: u32 = 17;
/// Show or hide git here.
pub const ID_GIT_TOGGLE: u32 = 18;
/// Show (or hide) git here by default.
pub const ID_GIT_DEFAULT: u32 = 19;
pub const ID_GIT_UNTRUST: u32 = 20;

// The header's menu.
pub const ID_COLUMN_NAME: u32 = 30;
pub const ID_COLUMN_GIT: u32 = 31;
pub const ID_COLUMN_MODIFIED: u32 = 32;
pub const ID_COLUMN_SIZE: u32 = 33;
/// The git column in words, or in symbols (for this session).
pub const ID_GIT_WORDS: u32 = 34;
/// Size the column clicked to fit.
pub const ID_FIT: u32 = 35;
pub const ID_FIT_ALL: u32 = 36;
pub const ID_RESET_COLUMNS: u32 = 37;
/// "Git is off": says why, does nothing.
pub const ID_GIT_OFF: u32 = 38;

// The start page's menu of a tile.
pub const ID_START_OPEN: u32 = 40;
pub const ID_START_OPEN_TAB: u32 = 41;
/// Remove this folder from the recent ones.
pub const ID_RECENT_REMOVE: u32 = 42;
pub const ID_RECENT_CLEAR: u32 = 43;
/// Stop remembering folders: opens the settings app on `<recent keep>`.
pub const ID_RECENT_OFF: u32 = 44;

/// The menu of a start page's tile: open it here or in a tab; for a recent
/// folder, remove it, clear them all, or stop remembering them.
pub fn start_items(recent: bool) -> Vec<Item> {
    let mut menu = vec![
        entry(ID_START_OPEN, '\u{E8DA}', "Open", "Enter", false),
        entry(
            ID_START_OPEN_TAB,
            '\u{E8A7}',
            "Open in a new tab",
            "Middle click",
            false,
        ),
    ];
    if recent {
        menu.push(Item::Separator);
        menu.push(entry(
            ID_RECENT_REMOVE,
            '\u{E711}',
            "Remove from recent",
            "",
            false,
        ));
        menu.push(entry(
            ID_RECENT_CLEAR,
            '\u{E74D}',
            "Clear recent folders",
            "",
            false,
        ));
        menu.push(entry(
            ID_RECENT_OFF,
            '\u{E8F8}',
            "Stop remembering folders…",
            "",
            false,
        ));
    }
    menu
}

/// The entry of a column in the header's menu.
pub fn column_id(column: Column) -> u32 {
    match column {
        Column::Name => ID_COLUMN_NAME,
        Column::Git => ID_COLUMN_GIT,
        Column::Modified => ID_COLUMN_MODIFIED,
        Column::Size => ID_COLUMN_SIZE,
    }
}

/// The column an entry of the header's menu is about.
pub fn id_column(id: u32) -> Option<Column> {
    [Column::Name, Column::Git, Column::Modified, Column::Size]
        .into_iter()
        .find(|&column| column_id(column) == id)
}

/// What the header's menu shows of git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeaderGit {
    /// What the folder's menu offers of git (show or hide here, trust).
    pub menu: GitMenu,
    /// git is off in `y-plore.xml`: said, greyed.
    pub off: bool,
    /// The git column is there: whether in words.
    pub words: Option<bool>,
}

/// The header's menu (own list plan, N2): the columns, ticked when shown (the
/// name always, greyed: it cannot be hidden), git, then fitting and reset.
/// `columns` are the optional ones the list has, and whether each is shown;
/// `about` the column right-clicked.
pub fn header_items(
    columns: &[(Column, bool)],
    about: Option<Column>,
    git: HeaderGit,
) -> Vec<Item> {
    const TICK: char = '\u{E73E}';
    let column = |column: Column, shown: bool, enabled: bool| {
        Item::Entry(Entry {
            id: column_id(column),
            label: column.title().into(),
            hint: String::new(),
            glyph: shown.then_some(TICK),
            enabled,
            chevron: false,
        })
    };
    let mut menu = vec![column(Column::Name, true, false)];
    menu.extend(columns.iter().map(|&(c, shown)| column(c, shown, true)));
    if let Some(words) = git.words {
        menu.push(entry(
            ID_GIT_WORDS,
            '\u{E8D2}',
            if words {
                "Git column: symbols"
            } else {
                "Git column: words"
            },
            "",
            false,
        ));
    }
    menu.extend(git_entries(git.menu));
    if git.off {
        menu.push(Item::Separator);
        menu.push(Item::Entry(Entry {
            id: ID_GIT_OFF,
            label: "Git is off: <git enabled> in y-plore.xml".into(),
            hint: String::new(),
            glyph: None,
            enabled: false,
            chevron: false,
        }));
    }
    menu.push(Item::Separator);
    if let Some(about) = about {
        menu.push(entry(
            ID_FIT,
            '\u{E9A6}',
            &format!("Size \"{}\" to fit", about.title()),
            "",
            false,
        ));
    }
    menu.push(entry(
        ID_FIT_ALL,
        '\u{E9A6}',
        "Size all columns to fit",
        "",
        false,
    ));
    menu.push(entry(
        ID_RESET_COLUMNS,
        '\u{E777}',
        "Reset columns",
        "",
        false,
    ));
    menu
}

/// What the folder's menu offers of git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GitMenu {
    /// "Trust this repository".
    pub ask: bool,
    /// git can be shown or hidden: whether it is shown now.
    pub shown: Option<bool>,
    /// Whether it is shown by default here, if that can be changed.
    pub by_default: Option<bool>,
    pub untrust: bool,
}

/// The git entries, after a line of their own if there are any.
fn git_entries(git: GitMenu) -> Vec<Item> {
    let mut entries = Vec::new();
    if git.ask {
        entries.push(entry(
            ID_GIT_TRUST,
            '\u{E8D7}',
            "Git: trust this repository…",
            &key_text(Shortcut::Git),
            false,
        ));
    }
    if let Some(shown) = git.shown {
        let (glyph, label) = if shown {
            ('\u{ED1A}', "Git: hide")
        } else {
            ('\u{E7B3}', "Git: show")
        };
        entries.push(entry(
            ID_GIT_TOGGLE,
            glyph,
            label,
            &key_text(Shortcut::Git),
            false,
        ));
    }
    if let Some(by_default) = git.by_default {
        let label = if by_default {
            "Git: hide by default here"
        } else {
            "Git: show by default here"
        };
        entries.push(entry(ID_GIT_DEFAULT, '\u{E718}', label, "", false));
    }
    if git.untrust {
        entries.push(entry(
            ID_GIT_UNTRUST,
            '\u{E711}',
            "Git: remove trust",
            "",
            false,
        ));
    }
    if !entries.is_empty() {
        entries.insert(0, Item::Separator);
    }
    entries
}

fn button(id: u32, glyph: char, tip: &'static str, enabled: bool) -> Button {
    Button {
        id,
        glyph,
        tip,
        enabled,
    }
}

fn entry(id: u32, glyph: char, label: &str, hint: &str, chevron: bool) -> Item {
    Item::Entry(Entry {
        id,
        label: label.into(),
        hint: hint.into(),
        glyph: Some(glyph),
        enabled: true,
        chevron,
    })
}

/// The menu when only deleted rows are selected: they are not on disk, so
/// their paths can be copied and no more.
pub fn deleted_items() -> Vec<Item> {
    vec![entry(
        ID_COPY_PATH,
        '\u{E8C8}',
        "Copy as path",
        "Ctrl+Shift+C",
        false,
    )]
}

/// The menu for `selection` selected items (0: the folder's background);
/// `is_dir` when the one selected item is a folder, `can_paste` when the
/// clipboard has files; `favourite` when the folder the menu is about (the
/// one selected, or the folder itself) is a favourite, `shelved` when it is
/// on the shelf; `git`, what the folder's menu offers of git.
pub fn items(
    selection: usize,
    is_dir: bool,
    can_paste: bool,
    favourite: bool,
    shelved: bool,
    git: GitMenu,
) -> Vec<Item> {
    if selection == 0 {
        return background_items(can_paste, favourite, shelved, git);
    }
    let mut menu = vec![
        Item::Icons(vec![
            button(ID_CUT, '\u{E8C6}', "Cut", true),
            button(ID_COPY, '\u{E8C8}', "Copy", true),
            button(ID_PASTE, '\u{E77F}', "Paste", can_paste),
            button(ID_RENAME, '\u{E8AC}', "Rename", selection == 1),
            button(ID_DELETE, '\u{E74D}', "Delete", true),
        ]),
        Item::Separator,
        entry(
            ID_OPEN,
            '\u{E8E5}',
            if is_dir { "Open folder" } else { "Open" },
            "Enter",
            false,
        ),
    ];
    if is_dir {
        menu.push(entry(
            ID_OPEN_TAB,
            '\u{E8A7}',
            "Open in new tab",
            "Ctrl+Enter",
            false,
        ));
        if selection == 1 {
            menu.push(entry(
                ID_OPEN_SECOND,
                '\u{E8A0}',
                "Open in second pane",
                "",
                false,
            ));
            menu.push(favourite_entry(favourite));
            menu.push(shelf_entry(shelved));
        }
    }
    menu.extend([
        entry(
            ID_COPY_PATH,
            '\u{E8C8}',
            "Copy as path",
            "Ctrl+Shift+C",
            false,
        ),
        entry(
            ID_DELETE_PERMANENT,
            '\u{E74D}',
            "Delete permanently",
            "Shift+Del",
            false,
        ),
        properties_entry(),
        Item::Separator,
        entry(ID_MORE, '\u{E712}', "More options…", "", true),
    ]);
    menu
}

/// The menu of the folder's background: paste, new folder, refresh, the
/// folder's path, favourite, shelf, git.
fn background_items(can_paste: bool, favourite: bool, shelved: bool, git: GitMenu) -> Vec<Item> {
    let mut menu = vec![
        Item::Icons(vec![button(ID_PASTE, '\u{E77F}', "Paste", can_paste)]),
        Item::Separator,
        entry(
            ID_NEW_FOLDER,
            '\u{E8F4}',
            "New folder",
            "Ctrl+Shift+N",
            false,
        ),
        entry(ID_REFRESH, '\u{E72C}', "Refresh", "F5", false),
        entry(ID_COPY_PATH, '\u{E8C8}', "Copy folder path", "", false),
        favourite_entry(favourite),
        shelf_entry(shelved),
    ];
    menu.extend(git_entries(git));
    menu.extend([
        Item::Separator,
        properties_entry(),
        entry(ID_MORE, '\u{E712}', "More options…", "", true),
    ]);
    menu
}

fn properties_entry() -> Item {
    let key = key_text(Shortcut::Properties);
    entry(ID_PROPERTIES, '\u{E946}', "Properties", &key, false)
}

/// *Add to* or *Remove from favourites*, as the folder is one or not.
fn favourite_entry(favourite: bool) -> Item {
    let key = key_text(Shortcut::ToggleFavourite);
    if favourite {
        entry(
            ID_FAVOURITE,
            '\u{E735}',
            "Remove from favourites",
            &key,
            false,
        )
    } else {
        entry(ID_FAVOURITE, '\u{E734}', "Add to favourites", &key, false)
    }
}

/// *Put on* or *Take off shelf*, as the folder is on it or not.
fn shelf_entry(shelved: bool) -> Item {
    let key = key_text(Shortcut::ToggleShelf);
    if shelved {
        entry(ID_SHELF, '\u{E738}', "Take off shelf", &key, false)
    } else {
        entry(ID_SHELF, '\u{E838}', "Put on shelf", &key, false)
    }
}

/// *Copy to other pane* and *Move to other pane* in the menu of a selection,
/// before *Copy as path*: while there are two panes and the other one shows
/// a folder.
pub fn add_other_pane(menu: &mut Vec<Item>) {
    let at = menu
        .iter()
        .position(|item| matches!(item, Item::Entry(entry) if entry.id == ID_COPY_PATH))
        .unwrap_or(menu.len());
    menu.splice(
        at..at,
        [
            entry(
                ID_COPY_OTHER,
                '\u{E8C8}',
                "Copy to other pane",
                &key_text(Shortcut::CopyToOther),
                false,
            ),
            entry(
                ID_MOVE_OTHER,
                '\u{E8DE}',
                "Move to other pane",
                &key_text(Shortcut::MoveToOther),
                false,
            ),
        ],
    );
}

/// For files `<open-with>` opens with the program `program` of its own:
/// *Open* says which (*Open with y-dit*), and with `system`, *Open with system
/// choice* comes under it.
pub fn add_open_system(menu: &mut Vec<Item>, program: &str, system: bool) {
    let Some(at) = menu
        .iter()
        .position(|item| matches!(item, Item::Entry(entry) if entry.id == ID_OPEN))
    else {
        return;
    };
    if let Item::Entry(open) = &mut menu[at] {
        open.label = format!("Open with {program}");
    }
    if !system {
        return;
    }
    menu.insert(
        at + 1,
        entry(
            ID_OPEN_SYSTEM,
            '\u{E7AC}',
            "Open with system choice",
            "",
            false,
        ),
    );
}

#[cfg(test)]
mod tests;
