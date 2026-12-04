use super::{Draft, List};
use crate::folders::Folders;
use crate::look::{IconDef, Look, Source};
use crate::settings::Settings;
use crate::vcs::status::State;
use crate::vcs::style::{StateStyle, Symbol};

const FILE: &str = r#"<y-plore>
  <icons>
    <!-- first -->
    <icon name="star" glyph="E734" mine="1"/>
    <!-- second -->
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
    let (second, first) = (xml.find("second").unwrap(), xml.find("first").unwrap());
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
    assert!(!xml.contains("first") && !xml.contains("mine"), "{xml}");
    assert!(xml.contains("second"));
}

#[test]
fn a_copy_gets_a_free_name_and_no_comments() {
    let mut draft = draft();
    assert_eq!(draft.duplicate_entry(List::Icons, 0), Some(1));
    assert_eq!(draft.duplicate_entry(List::Icons, 0), Some(1));
    assert_eq!(names(&draft), ["star", "star 3", "star 2", "heart", "home"]);
    let xml = draft.to_xml();
    assert_eq!(xml.matches("first").count(), 1, "{xml}");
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
