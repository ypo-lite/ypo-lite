//! The round trip of `y-plore.xml` (Phase 1.4): read, write, read again.

use super::{save_to, to_xml};
use crate::settings::{Loaded, Settings};

const SHIPPED: &str = crate::settings::DEFAULT_XML;

fn saved(loaded: &Loaded) -> String {
    to_xml(&loaded.settings, &loaded.kept)
}

/// `text` read, written, and read again: the second reading.
fn round_trip(text: &str) -> (Loaded, String, Loaded) {
    let first = Settings::parse(text);
    let written = saved(&first);
    let again = Settings::parse(&written);
    (first, written, again)
}

#[test]
fn the_shipped_file_comes_back_with_its_values_and_its_comments() {
    let (first, written, again) = round_trip(SHIPPED);
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);
    assert!(again.warnings.is_empty(), "{:?}\n{written}", again.warnings);
    assert_eq!(again.settings, first.settings);
    assert!(first.kept.comment_count() > 15);
    assert_eq!(
        again.kept.comment_count(),
        first.kept.comment_count(),
        "{written}"
    );
    assert_eq!(again.kept, first.kept, "{written}");
}

#[test]
fn two_saves_give_the_same_bytes() {
    for text in [SHIPPED, "<y-plore/>", ALL_CHANGED] {
        let (_, written, again) = round_trip(text);
        assert_eq!(saved(&again), written);
    }
}

#[test]
fn the_shipped_file_keeps_its_blank_lines_between_the_sections() {
    let (_, written, _) = round_trip(SHIPPED);
    assert!(
        written.contains("/>\n\n\t<!--"),
        "a blank line before each section's comment:\n{written}"
    );
    assert!(written.starts_with("<?xml"));
    assert!(
        written.contains("\t\t  confirm-delete  "),
        "a comment keeps the step of its lines:\n{written}"
    );
    assert!(
        written.contains("<operations confirm-delete=\"yes\" confirm-permanent-delete=\"yes\"/>")
    );
}

/// Every setting away from its default.
const ALL_CHANGED: &str = r##"<y-plore>
  <operations confirm-delete="no" confirm-permanent-delete="no"/>
  <tabs new-tab="D:\Work &amp; play" close-button="active" icons="glyphs"/>
  <start-page title="Home" icon="star" color="blue"/>
  <session restore="pinned" tree="yes"/>
  <instance open="window"/>
  <recent keep="0"/>
  <sidebar tree-reveal="path" tree-network="path" tree-max-folders="0" tree-dot-folders="show"
           places-icons="glyphs" tree-icons="glyphs"/>
  <quick-jump sources="recent tabs" max="30" icons="glyphs"/>
  <path-bar icons="glyphs"/>
  <list icons="glyphs" folder-color="" program-icons="no" layout="grid" size="96" spacing="normal"/>
  <file-types>
    <file-type extensions="rs toml" icon="code"/>
    <file-type extensions="*" color="teal"/>
  </file-types>
  <marks>
    <mark kind="cut" style="tint" bar="dotted" icon="own" opacity="40"/>
    <mark kind="copy" style="none" text-color="teal" background="accent" color="blue"/>
  </marks>
  <icons>
    <icon name="star" glyph="E734"/>
    <icon name="code" file="%SystemRoot%\a.dll" index="-3"/>
    <icon name="tools" file="tools.ico"/>
  </icons>
  <colors>
    <color name="blue" value="#0000FF"/>
    <color name="teal" light="#00727A" dark="#4DD0D6"/>
  </colors>
  <git enabled="yes" program="C:\Git\bin\git.exe" engine="git" show-deleted="no"
       deleted-fade="own" shape="diamond" priority="modified untracked" name-color="yes"
       column="no" status-text="words" folders="no" ignored="yes" timeout="30" view="panel"
       overlay="no" badge-size="12" badge-edge="disc" folder-badge="hollow">
    <state name="modified" color="blue" shape="square"/>
    <state name="untracked" icon="star"/>
    <state name="ignored" show="no"/>
  </git>
  <keys>
    <key action="copy-to-other" keys="F5"/>
    <key action="settings" keys=""/>
    <key action="go-box" keys="Ctrl+L, Ctrl+,"/>
  </keys>
</y-plore>"##;

#[test]
fn every_setting_away_from_its_default_comes_back() {
    let (first, written, again) = round_trip(ALL_CHANGED);
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);
    assert!(again.warnings.is_empty(), "{:?}\n{written}", again.warnings);
    assert_eq!(again.settings, first.settings, "{written}");
    // Each of these differs from the default.
    let (s, d) = (&first.settings, &Settings::default());
    assert_ne!(s.git, d.git);
    assert_ne!(s.marks, d.marks);
    assert_ne!(s.new_tab_display, d.new_tab_display);
    assert_ne!(s.quick_jump, d.quick_jump);
    assert_ne!(s.list, d.list);
    assert_ne!(s.keys, d.keys);
    assert!(
        written.contains("<state name=\"ignored\" show=\"no\"/>"),
        "{written}"
    );
}

#[test]
fn what_y_plore_does_not_read_is_kept_and_what_it_cannot_use_becomes_a_comment() {
    let text = r#"<?xml version="1.0"?>
<!-- mine, before -->
<y-plore>
  <!-- about the tabs -->
  <tabs new-tab="home" later="1"/>
  <future-section a="b"/>
  <favourites><folder path="C:\Dev"/></favourites>
  <icons>
    <!-- the first -->
    <icon name="star" glyph="E734" size="2"/>
    <icon name="bad" glyph="xyz"/>
    <!-- at the end -->
  </icons>
  <git enabled="yes">
    <folder path="C:\Dev" trust="yes"/>
  </git>
  <tabs new-tab="start"/>
</y-plore>
<!-- mine, after -->
"#;
    let (first, written, again) = round_trip(text);
    // An unknown attribute, an unknown section, the favourites that moved,
    // a bad icon, a git folder, a second <tabs>; plus the unknown size.
    assert!(first.warnings.len() >= 5, "{:?}", first.warnings);
    // Read again, only the attributes still warn: the rest are comments now.
    assert_eq!(again.warnings.len(), 2, "{:?}\n{written}", again.warnings);
    assert!(again.warnings.iter().all(|w| w.contains("unknown setting")));
    assert_eq!(again.settings, first.settings);
    for kept in [
        "mine, before",
        "mine, after",
        "about the tabs",
        "the first",
        "at the end",
        "later=\"1\"",
        "size=\"2\"",
        "<future-section a=\"b\"/>",
        "<icon name=\"bad\" glyph=\"xyz\"/>",
        "C:\\Dev",
        "<tabs new-tab=\"start\"/>",
    ] {
        assert!(written.contains(kept), "{kept} in:\n{written}");
    }
    let tabs = written.find("<tabs").unwrap();
    assert!(
        written.find("about the tabs").unwrap() < tabs,
        "a comment stays before what it goes with"
    );
}

#[test]
fn a_save_keeps_a_backup_once_and_leaves_no_temporary() {
    let directory = std::env::temp_dir().join(format!("y-plore-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("y-plore.xml");
    std::fs::write(&file, SHIPPED).unwrap();
    let mut loaded = Settings::parse(SHIPPED);
    loaded.settings.recent_keep = 0;
    save_to(&file, &loaded.settings, &loaded.kept, true).unwrap();
    let backup = std::fs::read_to_string(directory.join("y-plore.xml.bak")).unwrap();
    assert_eq!(backup, SHIPPED, "what was there before the first save");
    let written = std::fs::read_to_string(&file).unwrap();
    assert_eq!(Settings::parse(&written).settings.recent_keep, 0);
    let names: Vec<_> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    std::fs::remove_dir_all(&directory).unwrap();
}
