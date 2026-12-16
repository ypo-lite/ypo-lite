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
            Item::Submenu(_) | Item::Separator => vec![],
        })
        .collect()
}

#[test]
fn the_favourite_entry_is_for_one_folder_or_the_folder_itself() {
    assert!(ids(&items(0, false, false, true, false, GitMenu::default())).contains(&ID_FAVOURITE));
    assert!(ids(&items(1, true, false, false, false, GitMenu::default())).contains(&ID_FAVOURITE));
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
    assert!(ids(&items(1, true, false, false, false, GitMenu::default())).contains(&ID_OPEN_TAB));
    assert!(!ids(&items(1, false, false, false, false, GitMenu::default())).contains(&ID_OPEN_TAB));
    assert!(!ids(&items(0, false, false, false, false, GitMenu::default())).contains(&ID_OPEN_TAB));
}

#[test]
fn paste_is_off_when_the_clipboard_has_no_files() {
    let Item::Icons(buttons) = &items(0, false, false, false, false, GitMenu::default())[0] else {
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
fn properties_is_in_the_menu_of_items_and_of_the_folder() {
    for selection in [0, 1, 3] {
        let menu = items(selection, false, false, false, false, GitMenu::default());
        assert!(ids(&menu).contains(&ID_PROPERTIES));
    }
    assert!(!ids(&deleted_items()).contains(&ID_PROPERTIES));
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
