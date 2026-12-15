use super::{Draft, List};
use crate::folders::Folders;
use crate::look::{IconDef, Look, Source};
use crate::settings::Settings;
use crate::vcs::status::State;
use crate::vcs::style::{StateStyle, Symbol};

const FILE: &str = r#"<y-plore>
  <icons>
    <!-- note-one -->
    <icon name="star" glyph="E734" mine="1"/>
    <!-- note-two -->
    <icon name="heart" glyph="E006"/>
    <icon name="home" glyph="E80F"/>
  </icons>
  <git enabled="yes">
    <!-- the modified ones -->
    <state name="modified" icon="star"/>
  </git>
</y-plore>"#;

fn draft() -> Draft {
    let loaded = Settings::parse(FILE);
    assert!(
        loaded.warnings.iter().all(|w| w.contains("mine")),
        "{:?}",
        loaded.warnings
    );
    Draft::from(loaded)
}

fn names(draft: &Draft) -> Vec<String> {
    let icons = &draft.settings.catalog.icons;
    icons.iter().map(|i| i.name.to_string()).collect()
}

#[test]
fn a_comment_moves_with_its_entry() {
    let mut draft = draft();
    assert_eq!(draft.move_entry(List::Icons, 0, true), Some(1));
    assert_eq!(names(&draft), ["heart", "star", "home"]);
    let xml = draft.to_xml();
    let (second, first) = (xml.find("note-two").unwrap(), xml.find("note-one").unwrap());
    assert!(
        second < xml.find("\"heart\"").unwrap() && first > second,
        "{xml}"
    );
    assert!(xml.find("\"star\"").unwrap() > first);
    assert_eq!(draft.move_entry(List::Icons, 0, false), None, "the top");
    assert_eq!(draft.move_entry(List::Icons, 2, true), None, "the bottom");
}

#[test]
fn a_removed_entry_takes_its_comments() {
    let mut draft = draft();
    assert!(draft.remove_entry(List::Icons, 0));
    assert!(!draft.remove_entry(List::Icons, 9));
    let xml = draft.to_xml();
    assert!(!xml.contains("note-one") && !xml.contains("mine"), "{xml}");
    assert!(xml.contains("note-two"));
}

#[test]
fn a_copy_gets_a_free_name_and_no_comments() {
    let mut draft = draft();
    assert_eq!(draft.duplicate_entry(List::Icons, 0), Some(1));
    assert_eq!(draft.duplicate_entry(List::Icons, 0), Some(1));
    assert_eq!(names(&draft), ["star", "star 3", "star 2", "heart", "home"]);
    let xml = draft.to_xml();
    assert_eq!(xml.matches("note-one").count(), 1, "{xml}");
    assert_eq!(
        xml.matches("mine=\"1\"").count(),
        3,
        "what it does not read"
    );
    let reread = Settings::parse(&xml);
    assert_eq!(reread.settings, draft.settings);
}

#[test]
fn an_inserted_entry_is_written_where_it_is_put() {
    let mut draft = draft();
    let tools = IconDef {
        name: "tools".into(),
        source: Source::File {
            path: r"C:\a.dll".into(),
            index: 3,
        },
    };
    assert_eq!(draft.insert_icon(1, tools), 1);
    assert_eq!(draft.insert_icon(99, names_icon("end")), 4, "at the end");
    assert_eq!(names(&draft), ["star", "tools", "heart", "home", "end"]);
    let reread = Settings::parse(&draft.to_xml());
    assert_eq!(reread.settings.catalog, draft.settings.catalog);
}

fn names_icon(name: &str) -> IconDef {
    IconDef {
        name: name.into(),
        source: Source::Glyph('\u{E734}'),
    }
}

#[test]
fn a_state_set_back_to_its_default_is_no_longer_written() {
    let mut draft = draft();
    assert!(draft.to_xml().contains("the modified ones"));
    draft.set_state(State::Modified, StateStyle::default());
    let xml = draft.to_xml();
    assert!(
        !xml.contains("<state") && !xml.contains("the modified ones"),
        "{xml}"
    );
    draft.set_state(
        State::Ignored,
        StateStyle {
            hidden: true,
            ..StateStyle::default()
        },
    );
    assert!(
        draft
            .to_xml()
            .contains("<state name=\"ignored\" show=\"no\"/>")
    );
}

#[test]
fn a_rename_reports_where_the_old_name_is_used_in_both_files() {
    let mut draft = draft();
    let mut folders = Folders::default();
    folders
        .looks
        .set(r"C:\Photos", Look::parse(Some("STAR"), None));
    folders.favourites.push(crate::settings::Favourite {
        look: Look::parse(Some("star"), Some("red")),
        ..crate::settings::Favourite::new(r"C:\Dev")
    });
    let uses = draft.uses_of_icon("star", &folders);
    assert_eq!(uses.len(), 3, "{uses:?}");
    assert!(uses[0].contains("git state \"modified\""));
    assert!(uses.iter().any(|u| u.contains(r"C:\Photos")));
    assert!(draft.rename_icon(0, "sun"));
    assert!(!draft.rename_icon(0, "sun"), "the same name");
    assert_eq!(
        draft.settings.git.style.of(State::Modified).symbol,
        Some(Symbol::Icon("star".into())),
        "reported, not changed"
    );
    // The default file types colour the archives red; the favourite too.
    let red = draft.uses_of_color("red", &folders);
    assert_eq!(red.len(), 2, "{red:?}");
    assert!(red[0].contains("zip") && red[1].contains("favourite"));
}

#[test]
fn a_reset_list_is_the_default_one_without_its_comments() {
    let mut draft = draft();
    assert!(draft.reset_list(List::Icons));
    assert_eq!(
        draft.settings.catalog.icons,
        crate::look::Catalog::default().icons
    );
    assert!(draft.kept.icons.is_empty());
    assert!(!draft.reset_list(List::Icons), "nothing left to change");
    assert!(!draft.reset_list(List::Colors), "the file has no <colors>");
    let again = Settings::parse(&draft.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.settings.catalog, draft.settings.catalog);
}

#[test]
fn a_renamed_icon_leaves_its_uses_naming_one_that_is_not_there() {
    let mut draft = draft();
    let mut folders = Folders::default();
    folders.favourites.push(crate::settings::Favourite {
        look: Look::parse(Some("Star"), Some("mauve")),
        ..crate::settings::Favourite::new(r"C:\Dev")
    });
    // The default file types name icons this short list has not.
    let before = draft.unknown_icons(&folders);
    assert!(before.iter().any(|(name, _)| name == "document"));
    assert!(
        !before
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("star"))
    );
    assert!(draft.rename_icon(0, "sun"));
    let after = draft.unknown_icons(&folders);
    let star: Vec<_> = after
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("star"))
        .collect();
    assert_eq!(star.len(), 1, "once, whatever its case: {after:?}");
    assert_eq!(star[0].0, "star", "as first met");
    assert_eq!(star[0].1.len(), 2, "the git state and the favourite");
    let colors = draft.unknown_colors(&folders);
    assert_eq!(colors.len(), 1, "{colors:?}");
    assert_eq!(colors[0].0, "mauve");
}

#[test]
fn names_and_glyphs_are_judged_as_the_reader_judges_them() {
    use super::{glyph_of, name_problem};
    assert!(name_problem(List::Icons, "folder", false).is_some());
    assert!(name_problem(List::Colors, "folder", false).is_none());
    assert!(name_problem(List::Colors, " ", false).is_some());
    assert!(name_problem(List::Colors, "red", true).is_some());
    assert_eq!(glyph_of("U+E734"), Some('\u{E734}'));
    assert_eq!(glyph_of("E73G"), None);
}

#[test]
fn an_action_s_keys_are_set_taken_from_others_and_reset() {
    use crate::settings::keys::Keys;
    use crate::shortcuts::Shortcut;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F5, VK_F6, VK_F7, VK_F9};
    let loaded = Settings::parse(
        r#"<y-plore><keys>
            <!-- mine -->
            <key action="filter" keys="F5, F9"/>
        </keys></y-plore>"#,
    );
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let mut draft = Draft::from(loaded);
    let (f5, f6, f7, f9) = (
        Keys::plain(VK_F5.0),
        Keys::plain(VK_F6.0),
        Keys::plain(VK_F7.0),
        Keys::plain(VK_F9.0),
    );
    // F5 is filter's, F6 next-part's by default: both taken.
    assert!(draft.set_action_keys(Shortcut::CopyToOther, &[f5, f6, f5]));
    let table = draft.key_table();
    assert_eq!(table.find(f5), Some(Shortcut::CopyToOther));
    assert_eq!(table.find(f6), Some(Shortcut::CopyToOther));
    assert_eq!(table.find(f7), None, "copy-to-other's own is gone");
    assert_eq!(table.keys_of(Shortcut::Filter).collect::<Vec<_>>(), [f9]);
    assert_eq!(table.keys_of(Shortcut::NextPane).count(), 0);
    assert_eq!(draft.settings.keys.len(), 2);
    assert_eq!(draft.kept.keys.len(), 2);
    assert!(
        !draft.set_action_keys(Shortcut::CopyToOther, &[f5, f6]),
        "the same again"
    );
    // Back to the defaults: the entry goes, its key F7 is its again.
    assert!(draft.reset_action_keys(Shortcut::CopyToOther));
    assert_eq!(draft.key_table().find(f7), Some(Shortcut::CopyToOther));
    assert_eq!(draft.settings.keys.len(), 1);
    assert!(
        draft.to_xml().contains("<!-- mine -->"),
        "{}",
        draft.to_xml()
    );
    assert!(!draft.reset_action_keys(Shortcut::CopyToOther));
    // No key at all is an entry too.
    assert!(draft.set_action_keys(Shortcut::Settings, &[]));
    assert!(
        draft
            .to_xml()
            .contains(r#"<key action="settings" keys=""/>"#),
        "{}",
        draft.to_xml()
    );
}
