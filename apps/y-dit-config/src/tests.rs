use super::*;

/// The names the tests run under: y-dit's, as `main` sets them. Every test
/// that reads settings starts here.
pub(crate) fn ours() {
    y_editor::identity::names::set(&y_dit::names::NAMES);
}

/// A folder of its own under the temp folder, empty, and the settings file
/// that would be in it.
fn scratch(name: &str) -> (PathBuf, PathBuf) {
    ours();
    let folder = std::env::temp_dir().join(format!("y-dit-config-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(y_dit::names::NAMES.settings_file);
    (folder, path)
}

#[test]
fn every_screen_has_a_tag_that_finds_it_again() {
    for screen in Screen::ALL {
        assert_eq!(Screen::from_tag(screen.tag()), Some(screen));
        assert!(!screen.title().is_empty());
    }
    assert_eq!(Screen::from_tag("nowhere"), None);
    assert_eq!(Screen::default(), Screen::General);
}

#[test]
fn a_missing_file_starts_from_the_shipped_default() {
    let (folder, path) = scratch("missing");
    let app = ConfigApp::new(path);
    assert!(app.missing && app.file.is_ok());
    assert_eq!(app.warnings, Vec::<String>::new());
    assert!(app.status().0.contains("Save creates it"));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn saving_writes_the_file_and_a_second_save_writes_the_same_bytes() {
    let (folder, path) = scratch("save");
    let mut app = ConfigApp::new(path.clone());
    app.save();
    assert!(!app.dirty && !app.missing);
    assert_eq!(app.save_error, None);
    let first = std::fs::read(&path).unwrap();
    app.save();
    assert_eq!(std::fs::read(&path).unwrap(), first);
    let again = ConfigApp::new(path);
    assert_eq!(again.warnings, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn what_is_wrong_with_the_file_and_its_themes_is_listed() {
    let (folder, path) = scratch("warnings");
    std::fs::write(&path, "<y-dit><editor theme=\"nowhere\"/><what/></y-dit>").unwrap();
    let app = ConfigApp::new(path);
    assert_eq!(app.warnings.len(), 2, "{:?}", app.warnings);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_file_that_is_not_xml_says_why_and_is_not_written() {
    let (folder, path) = scratch("broken");
    std::fs::write(&path, "<y-dit>\n<editor").unwrap();
    let mut app = ConfigApp::new(path.clone());
    assert!(app.file.as_ref().is_err_and(|why| why.contains("line 2")));
    app.save();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "<y-dit>\n<editor");
    std::fs::write(&path, "<y-dit/>").unwrap();
    app.reload();
    assert!(app.file.is_ok());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_status_says_what_happened() {
    let (folder, path) = scratch("status");
    std::fs::write(&path, "<y-dit/>").unwrap();
    let mut app = ConfigApp::new(path);
    assert_eq!(app.status().0, "No unsaved changes");
    app.dirty = true;
    assert_eq!(app.status().0, "Unsaved changes");
    app.dirty = false;
    app.applied = Some(false);
    assert!(app.status().0.contains("isn't running"));
    app.save_error = Some("disk full".to_owned());
    let (text, healthy) = app.status();
    assert!(text.contains("disk full") && !healthy);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn an_edit_is_saved_beside_the_comments_and_read_back() {
    let (folder, path) = scratch("edit");
    std::fs::write(
        &path,
        "<y-dit>\n  <!-- mine -->\n  <session restore=\"true\"/>\n</y-dit>\n",
    )
    .unwrap();
    let mut app = ConfigApp::new(path.clone());
    app.apply_edit(edit::Edit::Restore(true));
    assert!(!app.dirty);
    app.apply_edit(edit::Edit::Restore(false));
    app.apply_edit(edit::Edit::Entries(12));
    assert!(app.dirty);
    app.save();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("<!-- mine -->"), "{text}");
    assert!(text.contains("<session restore=\"false\"/>"), "{text}");
    assert!(text.contains("<clipboard entries=\"12\"/>"), "{text}");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_new_language_cancelled_or_deleted_comes_and_goes() {
    let (folder, path) = scratch("languages");
    std::fs::write(&path, "<y-dit/>").unwrap();
    let mut app = ConfigApp::new(path);
    let count = |app: &ConfigApp| app.file.as_ref().unwrap().settings.editor.fonts.len();
    app.add_language();
    assert!(app.dirty && app.editing.is_some());
    app.close_editor(false);
    assert_eq!((count(&app), app.dirty), (0, false));
    app.add_language();
    app.close_editor(true);
    app.apply_edit(edit::Edit::RemoveLanguage(0));
    assert!(app.undo.is_some());
    app.undo();
    assert_eq!(count(&app), 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_pickers_first_report_is_no_choice_and_clearing_is_undone() {
    let (folder, path) = scratch("colours");
    std::fs::write(&path, "<y-dit/>").unwrap();
    let mut app = ConfigApp::new(path);
    app.preview.dark = true;
    app.open_editor(0);
    let shown = {
        let settings = &app.file.as_ref().unwrap().settings;
        painted(&app.colours(settings).painted().1, 0).0
    };
    app.picked(shown);
    assert!(!app.dirty);
    app.picked(Rgba(1, 2, 3, 255));
    assert!(app.dirty);
    // Cancel puts it back.
    app.close_editor(false);
    assert!(!app.dirty);
    app.apply_edit(edit::Edit::Theme(1, Some("monokai".to_owned())));
    app.apply_edit(edit::Edit::Colour(
        app.scope,
        1,
        colours::Change::Color(Some(Rgba(4, 5, 6, 255))),
    ));
    app.apply_edit(edit::Edit::ClearColours(app.scope));
    let rules = |app: &ConfigApp| app.file.as_ref().unwrap().settings.color_rules.len();
    assert_eq!(rules(&app), 0);
    app.undo();
    assert_eq!(rules(&app), 1);
    assert!(app.themes.names().iter().any(|name| name == "monokai"));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_tab_icon_is_typed_cancelled_and_undone() {
    let (folder, path) = scratch("icons");
    std::fs::write(&path, "<y-dit/>").unwrap();
    let mut app = ConfigApp::new(path);
    app.screen = Screen::Tabs;
    let count = |app: &ConfigApp| app.file.as_ref().unwrap().settings.icon_rules.len();
    app.add_icon();
    app.close_editor(false);
    assert_eq!((count(&app), app.dirty), (0, false));
    app.add_icon();
    let kind = icons::IconChange::Kind(icons::Kind::Extension);
    app.apply_edit(edit::Edit::Icon(0, kind));
    assert_eq!(app.draft, "log");
    // What is typed stays in the box, even while the rule cannot take it.
    app.typed(String::new());
    app.typed(".BAK ".to_owned());
    assert_eq!(app.draft, ".BAK ");
    app.close_editor(true);
    app.open_editor(0);
    assert_eq!(app.draft, "bak");
    app.apply_edit(edit::Edit::RemoveIcon(0));
    app.undo();
    assert_eq!(count(&app), 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_theme_is_copied_coloured_saved_and_deleted() {
    let (folder, path) = scratch("themes");
    std::fs::write(&path, "<y-dit/>").unwrap();
    let mut app = ConfigApp::new(path.clone());
    app.go(Screen::Themes);
    let edit = |app: &mut ConfigApp, edit| app.themes_msg(themes_view::ThemesMsg::Edit(edit));
    edit(&mut app, themes::ThemeEdit::Duplicate("monokai".into()));
    assert_eq!(app.themes_ui.shown.as_deref(), Some("monokai copy"));
    app.open_editor(0);
    let settings = app.file.as_ref().unwrap().settings.clone();
    let (_, now) = app.theme_painted(&settings, 0).unwrap();
    app.picked(now);
    app.picked(Rgba(1, 2, 3, 255));
    let shown = |app: &ConfigApp| app.theme_painted(&settings, 0).unwrap().1;
    assert_eq!(shown(&app), Rgba(1, 2, 3, 255));
    app.close_editor(false);
    assert_eq!(shown(&app), now, "Cancel puts the theme back");
    app.apply_edit(edit::Edit::Theme(1, Some("monokai copy".into())));
    app.save();
    let file = folder.join("themes").join("monokai copy.xml");
    assert!(file.is_file() && app.save_error.is_none());
    // In use: asked first.
    app.themes_msg(themes_view::ThemesMsg::Delete("monokai copy".into()));
    assert!(app.themes_ui.confirm.is_some() && !app.dirty);
    edit(&mut app, themes::ThemeEdit::Delete("monokai copy".into()));
    assert!(app.undo.is_some() && file.is_file());
    app.undo();
    app.save();
    assert!(file.is_file());
    assert_eq!(ConfigApp::new(path).warnings, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn going_to_a_screen_remembers_it() {
    let (folder, path) = scratch("go");
    let mut app = ConfigApp::new(path.clone());
    app.go(Screen::Keys);
    assert_eq!(ConfigApp::new(path).screen, Screen::Keys);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_save_over_a_file_changed_elsewhere_is_asked_first() {
    let folder = std::env::temp_dir().join(format!("y-dit-config-outside-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("y-dit.xml");
    let mut app = ConfigApp::new(path.clone());
    app.save();
    std::fs::write(&path, "<y-dit/>").unwrap();

    app.save();
    assert!(app.confirming_overwrite);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "<y-dit/>");

    app.write();
    assert!(!app.confirming_overwrite);
    assert_ne!(std::fs::read_to_string(&path).unwrap(), "<y-dit/>");
    app.save();
    assert!(!app.confirming_overwrite);
    let _ = std::fs::remove_dir_all(folder);
}
