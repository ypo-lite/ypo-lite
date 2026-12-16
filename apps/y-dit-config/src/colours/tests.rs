use y_editor::config::Config;
use y_editor::config::theme::{NAMES, painted};
use y_editor::sample::painted_with;

use super::*;

const RED: Rgba = Rgba(255, 0, 0, 255);
const BLUE: Rgba = Rgba(0, 0, 255, 255);

fn file(text: &str) -> SettingsFile {
    crate::tests::ours();
    SettingsFile::parse(text).expect("valid XML").0
}

#[test]
fn every_entry_is_painted_as_chosen() {
    for (at, name) in NAMES.iter().enumerate() {
        let mut file = file("<y-dit/>");
        change(&mut file, Scope::default(), at, Change::Color(Some(RED)));
        let config = Config::from(file.settings.clone());
        for dark in [false, true] {
            let (_, theme) = painted_with(&config, Language::PLAIN, dark);
            assert_eq!(painted(&theme, at).0, RED, "{name}");
        }
    }
}

#[test]
fn a_colour_goes_in_the_scopes_rule_and_the_last_one_reset_takes_it_away() {
    let mut file = file("<y-dit><!-- mine --><colors theme=\"dark\" keyword=\"#010203\"/></y-dit>");
    let dark = Scope {
        dark: Some(true),
        language: None,
    };
    change(&mut file, dark, 1, Change::Color(Some(RED)));
    assert_eq!(file.settings.color_rules.len(), 1);
    // A rule for both sides goes before, so that the dark one stays over it.
    change(&mut file, Scope::default(), 1, Change::Color(Some(BLUE)));
    assert_eq!(file.settings.color_rules[0].dark, None);
    let config = Config::from(file.settings.clone());
    let (_, theme) = painted_with(&config, Language::PLAIN, true);
    assert_eq!(painted(&theme, 1).0, RED);
    change(&mut file, dark, 1, Change::Color(None));
    assert!(
        file.to_xml().contains("mine"),
        "the other colour keeps the rule"
    );
    change(&mut file, dark, 0, Change::Color(None));
    assert_eq!(file.settings.color_rules.len(), 1);
    assert!(!file.to_xml().contains("mine"));
}

#[test]
fn styles_are_set_as_a_whole_and_only_where_text_is_written() {
    let mut file = file("<y-dit/>");
    let rust = Scope {
        dark: None,
        language: Some(Language::named("Rust")),
    };
    change(&mut file, rust, 0, Change::Marks(Some([false; 3])));
    assert!(
        file.to_xml().contains("keyword=\"normal\""),
        "{}",
        file.to_xml()
    );
    change(&mut file, rust, 9, Change::Marks(Some([true; 3])));
    assert_eq!(marks_in(file.all(), rust, 9), None);
    assert!(chooses(file.all(), rust));
    clear(&mut file, rust);
    assert!(!chooses(file.all(), rust) && file.settings.color_rules.is_empty());
}
