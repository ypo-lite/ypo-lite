//! The app driven without a window, over files in a scratch folder (plan 3.6).

use super::*;

use std::path::PathBuf;

/// A folder of its own under the temp folder, empty.
fn scratch(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("y-plore-config-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn files_in(directory: &Path) -> Files {
    Files {
        settings: directory.join(y_plore::settings::FILE_NAME),
        folders: directory.join(folders::FILE_NAME),
    }
}

/// The app over the files of `directory`, as `create` makes it.
fn test_app(directory: &Path) -> ConfigApp {
    ConfigApp::open(files_in(directory), None)
}

const FOLDERS: &str = r#"<y-plore-folders>
	<favourites>
		<folder path="C:\Work" name="Work"/>
	</favourites>
</y-plore-folders>
"#;

#[test]
fn a_missing_file_starts_from_the_shipped_one_and_save_creates_it() {
    let directory = scratch("missing");
    let mut app = test_app(&directory);
    assert!(app.missing && app.disk.is_none());
    assert!(app.draft.is_ok());
    assert!(
        app.settings_warnings.is_empty(),
        "{:?}",
        app.settings_warnings
    );
    assert!(
        app.status(app.draft.as_ref().unwrap())
            .0
            .contains("Save creates it")
    );

    app.dirty = true;
    app.save();
    assert!(!app.dirty && !app.missing && app.save_error.is_none());
    let written = std::fs::read_to_string(&app.files.settings).unwrap();
    assert_eq!(app.disk.as_deref(), Some(written.as_str()));
    // The shipped file's explanations came with it.
    assert!(written.contains("<!--"));
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn two_saves_write_the_same_bytes_and_y_plore_reads_them_without_a_warning() {
    let directory = scratch("save");
    let mut app = test_app(&directory);
    app.save();
    let first = std::fs::read(&app.files.settings).unwrap();
    app.save();
    assert_eq!(std::fs::read(&app.files.settings).unwrap(), first);
    let again = Settings::load_from(&app.files.settings, &app.files.folders);
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert!(app.saved.is_some());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_file_that_is_not_xml_is_not_edited() {
    let directory = scratch("broken");
    let files = files_in(&directory);
    std::fs::write(&files.settings, "<y-plore><tabs></y-plore>").unwrap();
    let mut app = test_app(&directory);
    assert!(app.draft.is_err());
    // Save does nothing to it.
    app.dirty = true;
    app.save();
    assert_eq!(
        std::fs::read_to_string(&files.settings).unwrap(),
        "<y-plore><tabs></y-plore>"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_folders_file_is_read_and_read_again_when_it_changes() {
    let directory = scratch("folders");
    let files = files_in(&directory);
    std::fs::write(&files.settings, y_plore::settings::DEFAULT_XML).unwrap();
    let mut app = test_app(&directory);
    assert!(app.folders.folders.favourites.is_empty());

    std::fs::write(&files.folders, FOLDERS).unwrap();
    let stamps = watch::wait(&files, app.stamps, || false).unwrap();
    app.files_changed(stamps);
    assert_eq!(app.folders.folders.favourites.len(), 1);
    assert!(
        app.status(app.draft.as_ref().unwrap())
            .0
            .contains("1 favourite")
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_hand_edit_is_read_again_when_nothing_is_pending_and_asked_about_otherwise() {
    let directory = scratch("hand");
    let files = files_in(&directory);
    let mut app = test_app(&directory);
    app.save();

    // Our own save changed the stamp: nothing happens.
    let stamps = files.stamps();
    app.files_changed(stamps);
    assert!(!app.reread && !app.changed_on_disk);

    // Changed by hand, nothing pending: read again.
    let edited = app.disk.clone().unwrap().replace("<!--", "<!-- by hand.");
    std::fs::write(&files.settings, &edited).unwrap();
    app.files_changed(watch::wait(&files, app.stamps, || false).unwrap());
    assert!(app.reread && !app.dirty);
    assert_eq!(app.disk.as_deref(), Some(edited.as_str()));

    // Changed by hand with edits pending: asked, and Save waits.
    app.dirty = true;
    let edited = edited.replace("by hand.", "by hand, twice.");
    std::fs::write(&files.settings, &edited).unwrap();
    app.files_changed(watch::wait(&files, app.stamps, || false).unwrap());
    assert!(app.changed_on_disk && app.dirty);
    app.save();
    assert_eq!(std::fs::read_to_string(&files.settings).unwrap(), edited);

    // Keep mine: the next Save overwrites it.
    app.keep_mine();
    app.save();
    assert!(!app.dirty && !app.changed_on_disk);
    assert_ne!(std::fs::read_to_string(&files.settings).unwrap(), edited);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn reload_asks_first_when_there_are_unsaved_changes() {
    let directory = scratch("reload");
    let mut app = test_app(&directory);
    app.dirty = true;
    app.confirming_reload = true;
    app.reload();
    assert!(!app.dirty && !app.confirming_reload);
    assert!(app.missing, "the file is still not there");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_status_says_what_happened() {
    let directory = scratch("status");
    let files = files_in(&directory);
    std::fs::write(&files.settings, y_plore::settings::DEFAULT_XML).unwrap();
    let mut app = test_app(&directory);
    let draft = app.draft.clone().unwrap();

    assert!(app.status(&draft).0.contains("favourites"));
    app.dirty = true;
    assert_eq!(app.status(&draft).0, "Unsaved changes");
    app.dirty = false;
    app.saved = Some(false);
    assert!(app.status(&draft).0.contains("isn't running"));
    app.saved = Some(true);
    assert!(app.status(&draft).0.contains("at once"));
    app.saved = None;
    app.screen = Screen::Looks;
    assert!(app.status(&draft).0.contains("written at once"));
    app.save_error = Some("disk full".to_owned());
    let (text, healthy) = app.status(&draft);
    assert!(text.contains("disk full") && !healthy);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_screen_comes_from_the_command_line_else_from_last_time() {
    let directory = scratch("screen");
    let mut app = test_app(&directory);
    assert_eq!(app.screen, Screen::General);
    app.go(Screen::Marks);
    assert_eq!(test_app(&directory).screen, Screen::Marks, "remembered");
    let asked = ConfigApp::open(files_in(&directory), Some(Screen::GitTrust));
    assert_eq!(asked.screen, Screen::GitTrust, "--screen wins");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_navigation_lists_every_screen_once() {
    let directory = scratch("nav");
    let app = test_app(&directory);
    let items = app.nav_items();
    assert_eq!(items.len(), screens::GROUPS.len());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn an_edit_makes_the_file_dirty_only_when_it_changes_something() {
    let directory = scratch("edit");
    let mut app = test_app(&directory);
    let keep = app.draft.as_ref().unwrap().settings.recent_keep;
    app.saved = Some(true);

    // What a control reports when it is first set: the current value.
    app.apply_edit(edit::Edit::RecentKeep(keep));
    assert!(!app.dirty && app.saved.is_some());

    app.apply_edit(edit::Edit::RecentKeep(keep + 1));
    assert!(app.dirty && app.saved.is_none());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn an_edited_file_is_saved_and_read_back_with_its_comments() {
    let directory = scratch("edit-save");
    let mut app = test_app(&directory);
    app.apply_edit(edit::Edit::RecentKeep(0));
    app.apply_edit(edit::Edit::NewTabKind(
        edit::NewTabKind::Start,
        String::new(),
    ));
    app.apply_edit(edit::Edit::StartTitle("Home".into()));
    app.save();
    let text = std::fs::read_to_string(&app.files.settings).unwrap();
    let saved = Settings::parse(&text);
    assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
    assert_eq!(saved.settings.recent_keep, 0);
    assert_eq!(saved.settings.start_page.title, "Home");
    assert!(text.contains("Stop remembering"), "the comments are kept");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn removing_a_file_type_offers_an_undo_that_gives_it_back() {
    let directory = scratch("undo");
    let mut app = test_app(&directory);
    let before = app.draft.clone().unwrap();
    app.apply_edit(edit::Edit::RemoveType(0));
    assert!(app.dirty);
    let label = app.undo.as_ref().map(|undo| undo.label.clone());
    assert!(label.is_some_and(|label| label.contains("txt")));

    // An edit that takes nothing away leaves the Undo there.
    app.apply_edit(edit::Edit::ProgramIcons(false));
    assert!(app.undo.is_some());

    app.undo();
    assert!(app.undo.is_none() && app.dirty);
    assert_eq!(app.draft.as_ref().unwrap(), &before);
    // Reload forgets it.
    app.apply_edit(edit::Edit::RemoveType(0));
    app.reload();
    assert!(app.undo.is_none());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn an_extensions_box_keeps_what_is_typed_until_its_line_moves() {
    let directory = scratch("typing");
    let mut app = test_app(&directory);
    app.apply_edit(edit::Edit::TypeExtensions(0, "txt md ".into()));
    assert_eq!(
        app.typing,
        Some((edit::TextField::Extensions(0), "txt md ".to_owned()))
    );
    assert_eq!(
        app.draft.as_ref().unwrap().settings.list.types[0].extensions,
        ["txt", "md"]
    );
    // A line that moves takes the box's place: its text is the model's again.
    app.apply_edit(edit::Edit::MoveType(0, true));
    assert_eq!(app.typing, None);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_colour_picker_cancelled_puts_the_colour_back() {
    use catalog_view::CatalogMsg;
    let directory = scratch("colour");
    let mut app = test_app(&directory);
    let before = app.draft.as_ref().unwrap().settings.catalog.colors[2].clone();
    app.catalog(CatalogMsg::OpenColor(2, edit::Shade::Dark));
    assert!(app.catalog_ui.color.is_some());
    app.apply_edit(edit::Edit::ColorRgb(2, edit::Shade::Dark, 0x010203));
    assert!(app.dirty);
    app.catalog(CatalogMsg::CloseColor { revert: true });
    assert!(app.catalog_ui.color.is_none());
    assert_eq!(
        app.draft.as_ref().unwrap().settings.catalog.colors[2],
        before
    );

    // Done keeps it.
    app.catalog(CatalogMsg::OpenColor(2, edit::Shade::Light));
    app.apply_edit(edit::Edit::ColorRgb(2, edit::Shade::Light, 0x010203));
    app.catalog(CatalogMsg::CloseColor { revert: false });
    assert_eq!(
        app.draft.as_ref().unwrap().settings.catalog.colors[2].light,
        0x010203
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn an_icon_picker_opens_on_its_page_and_a_removal_closes_it() {
    use catalog_view::{CatalogMsg, IconEdit};
    let directory = scratch("icon-picker");
    let mut app = test_app(&directory);
    app.catalog(CatalogMsg::ToggleIcon(1));
    let page = glyph_page_of(icon_font_glyphs(), Some('\u{E006}'));
    assert_eq!(app.catalog_ui.icon, Some(IconEdit { index: 1, page }));
    app.catalog(CatalogMsg::Page(3));
    assert_eq!(app.catalog_ui.icon.map(|edit| edit.page), Some(3));
    app.catalog(CatalogMsg::ToggleIcon(1));
    assert_eq!(app.catalog_ui.icon, None, "toggled shut");

    app.catalog(CatalogMsg::ToggleIcon(4));
    app.apply_edit(edit::Edit::IconName(4, "cafe ".into()));
    assert!(app.catalog_ui.icon.is_some(), "typing leaves it open");
    assert_eq!(
        app.typing,
        Some((edit::TextField::IconName(4), "cafe ".to_owned()))
    );
    app.apply_edit(edit::Edit::RemoveIcon(0));
    assert_eq!((app.catalog_ui.icon, &app.typing), (None, &None));
    assert!(app.undo.is_some());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_choice_by_name_is_applied_and_closes_its_picker() {
    let directory = scratch("pick");
    let mut app = test_app(&directory);
    app.settle(Msg::Pick(Some(pickers::Pick::StartIcon)));
    assert_eq!(app.picking, Some(pickers::Pick::StartIcon));
    app.settle(Msg::Picked(edit::Edit::StartIcon(Some("star".into()))));
    assert_eq!(app.picking, None);
    assert_eq!(
        app.draft
            .as_ref()
            .unwrap()
            .settings
            .start_page
            .look
            .icon_text(),
        Some("star")
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn trusting_a_folder_asks_first_and_undo_writes_the_file_back() {
    use folders_edit::FolderEdit;
    let directory = scratch("trust");
    let mut app = test_app(&directory);
    app.go(Screen::GitTrust);
    let dev = r"C:\Dev".to_owned();

    app.settle(Msg::Folder(FolderEdit::AddTrust(dev.clone(), false)));
    assert!(app.confirm_trust.is_some(), "asked, not written");
    assert!(!app.files.folders.exists());
    app.settle(Msg::TrustSubfolders(true));
    app.settle(Msg::ConfirmTrust(false));
    assert!(app.confirm_trust.is_none() && !app.files.folders.exists());

    app.settle(Msg::Folder(FolderEdit::AddTrust(dev.clone(), false)));
    app.settle(Msg::TrustSubfolders(true));
    app.settle(Msg::ConfirmTrust(true));
    let entry = app.folders.folders.trust.entry(&dev).cloned().unwrap();
    assert!(entry.subfolders && entry.trust == Some(true));

    // Turning trust off is written at once; on again asks.
    app.settle(Msg::Folder(FolderEdit::Trust(dev.clone(), Some(false))));
    assert_eq!(app.folders.folders.trust.0[0].trust, Some(false));
    app.settle(Msg::Folder(FolderEdit::Trust(dev.clone(), Some(true))));
    assert!(app.confirm_trust.is_some());
    app.settle(Msg::ConfirmTrust(false));

    app.settle(Msg::Undo);
    assert_eq!(app.folders.folders.trust.0[0].trust, Some(true), "back");
    assert!(app.undo.is_none() && app.folder_error.is_none());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_typed_name_is_written_at_once_and_undone_as_one() {
    use folders_edit::FolderEdit;
    let directory = scratch("typed-name");
    std::fs::write(directory.join(folders::FILE_NAME), FOLDERS).unwrap();
    let mut app = test_app(&directory);
    app.go(Screen::Favourites);
    let work = r"C:\Work".to_owned();
    for text in ["W", "Wo ", "Wo r"] {
        app.settle(Msg::FolderTyped(
            0,
            FolderEdit::FavouriteName(work.clone(), text.into()),
        ));
    }
    assert_eq!(app.folders.folders.favourites[0].name, "Wo r");
    let typed = app.typing.as_ref().map(|(_, text)| text.as_str());
    assert_eq!(typed, Some("Wo r"));
    app.settle(Msg::Undo);
    assert_eq!(
        app.folders.folders.favourites[0].name, "Work",
        "before the typing"
    );

    // A file y-plore cannot read is not written.
    std::fs::write(
        &app.files.folders,
        "<y-plore-folders><x/></y-plore-folders>",
    )
    .unwrap();
    app.reload();
    app.settle(Msg::Folder(FolderEdit::RemoveFavourite(work)));
    assert!(app.folder_error.is_some());
    assert!(
        app.status(app.draft.as_ref().unwrap())
            .0
            .starts_with("Not written")
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_favourite_opens_on_a_click_and_follows_its_new_folder() {
    use folders_edit::FolderEdit;
    let directory = scratch("open-favourite");
    std::fs::write(directory.join(folders::FILE_NAME), FOLDERS).unwrap();
    let mut app = test_app(&directory);
    app.go(Screen::Favourites);
    app.settle(Msg::OpenRow(Some(r"C:\Work".into())));
    app.settle(Msg::Pick(Some(pickers::Pick::FavouriteIcon(0))));
    app.settle(Msg::Folder(FolderEdit::FavouritePath(
        r"C:\Work".into(),
        "D:/Jobs".into(),
    )));
    assert_eq!(app.open_row.as_deref(), Some(r"D:\Jobs"));
    assert_eq!(app.folders.folders.favourites[0].name, "Jobs");
    app.settle(Msg::OpenRow(None));
    assert!(app.open_row.is_none() && app.picking.is_none());
    app.settle(Msg::OpenRow(Some(r"D:\Jobs".into())));
    app.go(Screen::Looks);
    assert!(app.open_row.is_none(), "closed with the screen");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn missing_folders_are_listed_selected_and_removed_in_one_undo() {
    use folders_edit::FolderKind;
    let directory = scratch("missing-folders");
    let here = directory.to_string_lossy().into_owned();
    let gone = directory.join("gone").to_string_lossy().into_owned();
    std::fs::write(
        directory.join(folders::FILE_NAME),
        format!(
            r#"<y-plore-folders>
	<favourites>
		<folder path="{here}"/>
		<folder path="{gone}"/>
	</favourites>
	<git-trust>
		<folder path="E:\Away" trust="yes"/>
	</git-trust>
</y-plore-folders>
"#
        ),
    )
    .unwrap();
    let mut app = test_app(&directory);
    app.go(Screen::Missing);
    // What the worker would answer.
    let found = folders::check::check(&[here.clone(), gone.clone()], CHECK_LIMIT);
    let mut answers: Vec<(String, FolderState)> =
        vec![here, gone.clone()].into_iter().zip(found).collect();
    answers.push((
        r"E:\Away".into(),
        FolderState::Unreachable("drive E: is not connected".into()),
    ));
    app.settle(Msg::FoldersChecked(answers));

    let missing = folders_view::missing_entries(&app.folders.folders, &app.folder_states);
    assert_eq!(missing.len(), 2, "{missing:?}");
    app.settle(Msg::SelectNotFound);
    assert_eq!(
        app.missing_selected.len(),
        1,
        "the unreachable one is not selected for you"
    );
    app.settle(Msg::SelectMissing(
        FolderKind::Trust,
        r"e:\away".into(),
        true,
    ));
    app.settle(Msg::RemoveSelected);
    let folders = &app.folders.folders;
    assert_eq!((folders.favourites.len(), folders.trust.0.len()), (1, 0));
    assert!(app.missing_selected.is_empty());

    app.settle(Msg::Undo);
    let folders = &app.folders.folders;
    assert_eq!(
        (folders.favourites.len(), folders.trust.0.len()),
        (2, 1),
        "one Undo"
    );
    app.settle(Msg::CheckAgain);
    assert!(app.folder_states.is_empty());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_problem_shows_on_its_screen_or_its_line() {
    use y_plore::vcs::status::State;
    let directory = scratch("problems");
    std::fs::write(
        directory.join(y_plore::settings::FILE_NAME),
        r#"<y-plore>
	<tabs bogus="1"/>
	<git>
		<state name="modified" odd="2"/>
	</git>
</y-plore>
"#,
    )
    .unwrap();
    let app = test_app(&directory);
    let tabs = app.problems.on_screen(Screen::Tabs);
    assert!(
        tabs.len() == 1 && tabs[0].contains("bogus"),
        "{:?}",
        app.problems
    );
    let said = app.problems.on_line(problems::Line::State(State::Modified));
    assert!(
        said.len() == 1 && said[0].contains("odd"),
        "{:?}",
        app.problems
    );
    assert!(
        app.problems.on_screen(Screen::Git).is_empty(),
        "on its line only"
    );
    assert_eq!(app.problems.count(Screen::Git), 1);
    let _ = std::fs::remove_dir_all(&directory);
}
