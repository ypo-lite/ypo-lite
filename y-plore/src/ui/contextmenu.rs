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
    let star = || {
        if favourite {
            entry(
                ID_FAVOURITE,
                '\u{E735}',
                "Remove from favourites",
                &key_text(Shortcut::ToggleFavourite),
                false,
            )
        } else {
            entry(
                ID_FAVOURITE,
                '\u{E734}',
                "Add to favourites",
                &key_text(Shortcut::ToggleFavourite),
                false,
            )
        }
    };
    let shelf = || {
        if shelved {
            let key = key_text(Shortcut::ToggleShelf);
            entry(ID_SHELF, '\u{E738}', "Take off shelf", &key, false)
        } else {
            let key = key_text(Shortcut::ToggleShelf);
            entry(ID_SHELF, '\u{E838}', "Put on shelf", &key, false)
        }
    };
    if selection == 0 {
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
            star(),
            shelf(),
        ];
        menu.extend(git_entries(git));
        menu.extend([
            Item::Separator,
            entry(ID_MORE, '\u{E712}', "More options…", "", true),
        ]);
        return menu;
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
            menu.push(star());
            menu.push(shelf());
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
        Item::Separator,
        entry(ID_MORE, '\u{E712}', "More options…", "", true),
    ]);
    menu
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_and_move_to_the_other_pane_come_before_copy_as_path() {
        let mut menu = items(2, false, false, false, false, GitMenu::default());
        add_other_pane(&mut menu);
        let ids = ids(&menu);
        let at = |id| ids.iter().position(|&i| i == id).unwrap();
        assert_eq!(at(ID_COPY_OTHER) + 1, at(ID_MOVE_OTHER));
        assert_eq!(at(ID_MOVE_OTHER) + 1, at(ID_COPY_PATH));
    }

    fn ids(items: &[Item]) -> Vec<u32> {
        items
            .iter()
            .flat_map(|item| match item {
                Item::Icons(buttons) => buttons.iter().map(|b| b.id).collect(),
                Item::Entry(entry) => vec![entry.id],
                Item::Separator => vec![],
            })
            .collect()
    }

    #[test]
    fn the_favourite_entry_is_for_one_folder_or_the_folder_itself() {
        assert!(
            ids(&items(0, false, false, true, false, GitMenu::default())).contains(&ID_FAVOURITE)
        );
        assert!(
            ids(&items(1, true, false, false, false, GitMenu::default())).contains(&ID_FAVOURITE)
        );
        assert!(
            !ids(&items(1, false, false, false, false, GitMenu::default())).contains(&ID_FAVOURITE),
            "a file"
        );
        assert!(
            !ids(&items(2, true, false, false, false, GitMenu::default())).contains(&ID_FAVOURITE),
            "several"
        );
    }

    #[test]
    fn the_shelf_entry_is_for_one_folder_or_the_folder_itself_and_says_which_way() {
        assert!(ids(&items(0, false, false, false, false, GitMenu::default())).contains(&ID_SHELF));
        assert!(ids(&items(1, true, false, false, true, GitMenu::default())).contains(&ID_SHELF));
        assert!(
            !ids(&items(1, false, false, false, false, GitMenu::default())).contains(&ID_SHELF),
            "a file"
        );
        assert!(
            !ids(&items(2, true, false, false, false, GitMenu::default())).contains(&ID_SHELF),
            "several"
        );
        let label = |shelved| {
            items(0, false, false, false, shelved, GitMenu::default())
                .into_iter()
                .find_map(|item| match item {
                    Item::Entry(e) if e.id == ID_SHELF => Some(e.label),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(label(false), "Put on shelf");
        assert_eq!(label(true), "Take off shelf");
    }

    #[test]
    fn the_background_menu_is_for_the_folder_and_ends_with_more_options() {
        let ids = ids(&items(0, false, false, false, false, GitMenu::default()));
        assert_eq!(ids.last(), Some(&ID_MORE));
        assert!(ids.contains(&ID_NEW_FOLDER) && ids.contains(&ID_PASTE));
        assert!(!ids.contains(&ID_DELETE));
    }

    #[test]
    fn an_item_menu_opens_with_the_icon_row_and_rename_needs_exactly_one() {
        for selection in [1, 3] {
            let menu = items(selection, false, true, false, false, GitMenu::default());
            let Item::Icons(buttons) = &menu[0] else {
                panic!("the icon row comes first");
            };
            let rename = buttons.iter().find(|b| b.id == ID_RENAME).unwrap();
            assert_eq!(rename.enabled, selection == 1);
            assert!(buttons.iter().find(|b| b.id == ID_PASTE).unwrap().enabled);
        }
    }

    #[test]
    fn one_folder_can_open_in_the_second_pane() {
        let git = GitMenu::default;
        assert!(ids(&items(1, true, false, false, false, git())).contains(&ID_OPEN_SECOND));
        assert!(!ids(&items(2, false, false, false, false, git())).contains(&ID_OPEN_SECOND));
        assert!(!ids(&items(1, false, false, false, false, git())).contains(&ID_OPEN_SECOND));
    }

    #[test]
    fn only_a_folder_can_open_in_a_new_tab() {
        assert!(
            ids(&items(1, true, false, false, false, GitMenu::default())).contains(&ID_OPEN_TAB)
        );
        assert!(
            !ids(&items(1, false, false, false, false, GitMenu::default())).contains(&ID_OPEN_TAB)
        );
        assert!(
            !ids(&items(0, false, false, false, false, GitMenu::default())).contains(&ID_OPEN_TAB)
        );
    }

    #[test]
    fn paste_is_off_when_the_clipboard_has_no_files() {
        let Item::Icons(buttons) = &items(0, false, false, false, false, GitMenu::default())[0]
        else {
            panic!()
        };
        assert!(!buttons[0].enabled);
    }

    #[test]
    fn git_is_in_the_folders_menu_only_when_there_is_something_to_offer() {
        let of = |selection, git| ids(&items(selection, true, false, false, false, git));
        let all = GitMenu {
            ask: true,
            shown: Some(false),
            by_default: Some(false),
            untrust: true,
        };
        let git_ids = [ID_GIT_TRUST, ID_GIT_TOGGLE, ID_GIT_DEFAULT, ID_GIT_UNTRUST];
        assert!(git_ids.iter().all(|id| of(0, all).contains(id)));
        assert!(
            git_ids.iter().all(|id| !of(1, all).contains(id)),
            "not on items"
        );
        assert!(
            git_ids
                .iter()
                .all(|id| !of(0, GitMenu::default()).contains(id))
        );
        assert_eq!(of(0, all).last(), Some(&ID_MORE));
    }

    #[test]
    fn the_header_menu_ticks_the_columns_shown_and_the_name_cannot_be_hidden() {
        let columns = [(Column::Modified, true), (Column::Size, false)];
        let menu = header_items(&columns, Some(Column::Size), HeaderGit::default());
        let entry = |id| {
            menu.iter()
                .find_map(|item| match item {
                    Item::Entry(e) if e.id == id => Some(e.clone()),
                    _ => None,
                })
                .expect("there")
        };
        let name = entry(ID_COLUMN_NAME);
        assert!(name.glyph.is_some() && !name.enabled);
        assert!(entry(ID_COLUMN_MODIFIED).glyph.is_some());
        assert!(entry(ID_COLUMN_SIZE).glyph.is_none() && entry(ID_COLUMN_SIZE).enabled);
        assert_eq!(entry(ID_FIT).label, "Size \"Size\" to fit");
        let all = ids(&menu);
        assert!(!all.contains(&ID_COLUMN_GIT), "no git column here");
        assert!(!all.contains(&ID_GIT_WORDS) && !all.contains(&ID_GIT_OFF));
        assert_eq!(all.last(), Some(&ID_RESET_COLUMNS));
        assert!(!ids(&header_items(&columns, None, HeaderGit::default())).contains(&ID_FIT));
        for column in [Column::Name, Column::Git, Column::Modified, Column::Size] {
            assert_eq!(id_column(column_id(column)), Some(column));
        }
    }

    #[test]
    fn the_header_menu_offers_git_as_the_folder_shows_it() {
        let with_git = HeaderGit {
            menu: GitMenu {
                shown: Some(true),
                ..GitMenu::default()
            },
            off: false,
            words: Some(false),
        };
        let all = ids(&header_items(
            &[(Column::Git, true), (Column::Size, true)],
            None,
            with_git,
        ));
        assert!(all.contains(&ID_COLUMN_GIT));
        assert!(all.contains(&ID_GIT_WORDS) && all.contains(&ID_GIT_TOGGLE));
        let off = HeaderGit {
            off: true,
            ..HeaderGit::default()
        };
        assert!(ids(&header_items(&[], None, off)).contains(&ID_GIT_OFF));
    }

    #[test]
    fn a_recent_folder_can_be_removed_from_its_tile_and_remembering_stopped() {
        let recent = ids(&start_items(true));
        assert!(recent.contains(&ID_RECENT_REMOVE) && recent.contains(&ID_RECENT_OFF));
        let other = ids(&start_items(false));
        assert_eq!(other, [ID_START_OPEN, ID_START_OPEN_TAB]);
        let list = ids(&items(2, true, true, false, false, GitMenu::default()));
        assert!(
            recent.iter().all(|id| !list.contains(id)),
            "apart from the list's"
        );
    }

    #[test]
    fn the_ids_are_all_different() {
        let mut all = ids(&items(2, true, true, false, false, GitMenu::default()));
        let before = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), before);
        // The header's menu goes to the same handler: none of its ids is one
        // of the list's.
        let git = HeaderGit {
            off: true,
            words: Some(true),
            ..HeaderGit::default()
        };
        let header = ids(&header_items(
            &[(Column::Git, true), (Column::Size, true)],
            Some(Column::Name),
            git,
        ));
        let list: Vec<u32> = all
            .iter()
            .copied()
            .filter(|&id| id != ID_GIT_TOGGLE)
            .collect();
        assert!(
            header.iter().all(|id| !list.contains(id)),
            "{header:?} {list:?}"
        );
    }
}
