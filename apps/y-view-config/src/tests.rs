use super::*;

/// A folder of its own under the temp folder, empty.
fn scratch(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("y-view-config-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a scratch folder");
    directory
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the file")
}

#[test]
fn every_screen_has_a_tag_that_finds_it_again() {
    for screen in Screen::ALL {
        assert_eq!(Screen::from_tag(screen.tag()), Some(screen));
    }
    assert_eq!(Screen::from_tag("nowhere"), None);
}

#[test]
fn a_missing_file_is_the_defaults_and_save_writes_the_sample() {
    let directory = scratch("missing");
    let path = directory.join("y-view.xml");
    let mut app = ConfigApp::over(path.clone());
    assert!(app.missing && !app.dirty());
    app.save();
    assert!(!app.missing && app.save_error.is_none());
    assert_eq!(read(&path), config::SAMPLE);
    // Nothing edited: the same bytes again.
    app.save();
    assert_eq!(read(&path), config::SAMPLE);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn an_edit_is_saved_and_read_back() {
    let directory = scratch("edit");
    let path = directory.join("y-view.xml");
    std::fs::write(&path, config::SAMPLE).expect("written");
    let mut app = ConfigApp::over(path.clone());
    let edited = app.edited.as_mut().expect("loads");
    assert!(edited.warnings.is_empty(), "{:?}", edited.warnings);
    edited.config.strip = true;
    assert!(app.dirty());
    assert_eq!(app.status().0, "Unsaved changes");
    app.save();
    assert!(!app.dirty());
    assert!(app.edited.as_ref().is_ok_and(|e| e.config.strip));
    assert_eq!(read(&directory.join("y-view.xml.bak")), config::SAMPLE);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_malformed_file_is_told_and_never_written() {
    let directory = scratch("malformed");
    let path = directory.join("y-view.xml");
    std::fs::write(&path, "<y-view><window></y-view>").expect("written");
    let mut app = ConfigApp::over(path.clone());
    assert!(app.edited.is_err() && !app.dirty());
    app.save();
    assert_eq!(read(&path), "<y-view><window></y-view>");
    // Fixed by hand, then read again.
    std::fs::write(&path, "<y-view/>").expect("written");
    app.reload();
    assert!(app.edited.is_ok());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn going_to_a_screen_remembers_it() {
    let directory = scratch("go");
    let path = directory.join("y-view.xml");
    ConfigApp::over(path.clone()).go(Screen::Keys);
    assert_eq!(ConfigApp::over(path).screen, Screen::Keys);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn zoom_sizes_are_taken_when_they_read_as_a_list_and_can_be_undone() {
    let directory = scratch("stops");
    let mut app = ConfigApp::over(directory.join("y-view.xml"));
    let stops = |app: &ConfigApp| {
        let edited = app.edited.as_ref().expect("loads");
        edited.config.zoom_stops.clone()
    };
    let default = stops(&app);
    app.type_zoom_stops("25 x".to_owned());
    assert_eq!(stops(&app), default);
    assert!(!app.dirty());
    app.type_zoom_stops("25 50".to_owned());
    assert_eq!(stops(&app), [25.0, 50.0]);
    app.apply_edit(Edit::DefaultZoomStops);
    assert_eq!(stops(&app), default);
    assert!(app.zoom_stops.is_none());
    app.undo();
    assert_eq!(stops(&app), [25.0, 50.0]);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_key_changed_is_saved_and_can_be_undone() {
    let directory = scratch("keys");
    let path = directory.join("y-view.xml");
    std::fs::write(&path, config::SAMPLE).expect("written");
    let mut app = ConfigApp::over(path.clone());
    let s = y_core::keys::Keys::plain(u16::from(b'S'));
    let rename = y_view::command::Command::Rename;
    let key = Edit::Key(y_core::keys::KeyEdit::Set(rename, None, s));
    app.apply_edit(key.clone());
    assert!(app.dirty());
    app.undo();
    assert!(!app.dirty());
    app.apply_edit(key);
    app.save();
    assert!(!app.dirty() && app.save_error.is_none());
    let edited = app.edited.as_ref().expect("loads");
    assert!(edited.warnings.is_empty(), "{:?}", edited.warnings);
    let table = y_view::command::key_table(&edited.config.keys).0;
    assert_eq!(table.find(s), Some(rename));
    assert!(read(&path).contains("action=\"rename\""));
    let _ = std::fs::remove_dir_all(&directory);
}
