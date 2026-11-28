//! What the context menu offers: the entries of our own menu, the icon row
//! first (as in Windows 11's Explorer), then "More options…" for the shell's
//! menu. Only the content is here; the menu itself is `popmenu`, and the
//! shell's is `menuhost`.

use y_plore::menuhost::ID_MORE;
use y_plore::popmenu::{Button, Entry, Item};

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
            "Ctrl+G",
            false,
        ));
    }
    if let Some(shown) = git.shown {
        let (glyph, label) = if shown {
            ('\u{ED1A}', "Git: hide")
        } else {
            ('\u{E7B3}', "Git: show")
        };
        entries.push(entry(ID_GIT_TOGGLE, glyph, label, "Ctrl+G", false));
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
                "Ctrl+D",
                false,
            )
        } else {
            entry(
                ID_FAVOURITE,
                '\u{E734}',
                "Add to favourites",
                "Ctrl+D",
                false,
            )
        }
    };
    let shelf = || {
        if shelved {
            entry(ID_SHELF, '\u{E738}', "Take off shelf", "Ctrl+S", false)
        } else {
            entry(ID_SHELF, '\u{E838}', "Put on shelf", "Ctrl+S", false)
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_ids_are_all_different() {
        let mut all = ids(&items(2, true, true, false, false, GitMenu::default()));
        let before = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), before);
    }
}
