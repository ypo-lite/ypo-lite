use super::*;
use crate::command::Command;
use crate::config::{FileStart, ReadAhead, StripSide, TabMode, Underlay, Wheel, parse};
use crate::decode::Depth;
use crate::folder::{Kinds, Show, Sort, SortKey};
use y_core::keys::{KeyEntry, parse_key_list};

/// Every setting at another value than its default.
fn all_changed() -> Config {
    Config {
        background: Background::Dark,
        status_bar: false,
        strip: true,
        strip_side: StripSide::Left,
        double_click_new_tab: true,
        middle_click_new_tab: false,
        sidebar: false,
        sidebar_width: 300,
        sidebar_folders: true,
        keys: vec![
            KeyEntry {
                action: Command::Sidebar,
                keys: parse_key_list("Ctrl+Shift+B, Plus").expect("keys"),
            },
            KeyEntry {
                action: Command::Strip,
                keys: Vec::new(),
            },
        ],
        tabs: TabMode::OneBrowser,
        open_in_tab: true,
        restore_session: false,
        with_file: FileStart::Everything,
        transparency: Transparency::Plain,
        sort: Sort {
            key: SortKey::Date,
            descending: true,
        },
        ahead: ReadAhead::Both,
        depth: Depth::Bits32,
        keep_zoom: true,
        zoom_stops: vec![33.33, 100.0],
        smooth: true,
        underlay: Underlay::Soft,
        wheel: Wheel {
            plain: WheelAction::Picture,
            ctrl: WheelAction::Rotate,
            shift: WheelAction::None,
        },
        show: Show {
            kinds: Kinds::All,
            hidden: true,
        },
        names: Some(false),
        confirm_delete: false,
        confirm_unsaved: false,
    }
}

/// The comments of `text`, in order.
fn comments(text: &str) -> Vec<&str> {
    text.split("<!--")
        .skip(1)
        .filter_map(|after| after.split_once("-->"))
        .map(|(comment, _)| comment)
        .collect()
}

#[test]
fn every_setting_changed_is_read_back_and_the_comments_stay() {
    let (loaded, edited) = (Config::default(), all_changed());
    let new = changed(SAMPLE, &loaded, &edited).expect("changed");
    assert_eq!(parse(&new), (edited.clone(), Vec::new()));
    assert_eq!(comments(&new), comments(SAMPLE));
    // And back again, with no file to start from but the root.
    let bare = changed("<y-view>\n</y-view>\n", &loaded, &edited).expect("changed");
    assert_eq!(parse(&bare), (edited.clone(), Vec::new()));
    let back = changed(&new, &edited, &loaded).expect("changed");
    assert_eq!(parse(&back), (loaded, Vec::new()));
}

#[test]
fn nothing_edited_changes_no_byte() {
    let edited = all_changed();
    assert_eq!(changed(SAMPLE, &edited, &edited).as_deref(), Some(SAMPLE));
}

#[test]
fn a_save_keeps_what_was_written_meanwhile_and_a_backup() {
    let directory = std::env::temp_dir().join(format!("y-view-write-{}", std::process::id()));
    let path = directory.join(FILE_NAME);
    let _ = std::fs::remove_dir_all(&directory);
    let loaded = Config::default();
    // No file yet: the sample is written.
    let ahead = Config {
        ahead: ReadAhead::Next,
        ..loaded.clone()
    };
    save_changes(&path, &loaded, &ahead, false).expect("saved");
    let edited = Config {
        strip: true,
        ..loaded.clone()
    };
    save_changes(&path, &loaded, &edited, true).expect("saved");
    let (read, warnings) = parse(&std::fs::read_to_string(&path).expect("read"));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((read.strip, read.ahead), (true, ReadAhead::Next));
    assert!(beside(&path, ".bak").is_file());

    std::fs::write(&path, "<y-view><window></y-view>").expect("written");
    assert!(save_changes(&path, &loaded, &edited, false).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "<y-view><window></y-view>"
    );
    std::fs::remove_dir_all(&directory).expect("removed");
}
