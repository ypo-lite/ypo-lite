use std::path::Path;

use y_textedit::Language;

use super::*;
use crate::config::Config;

fn read(icons: &str) -> (Rules, Vec<String>) {
    let text = format!("<test-editor><tab-icons>{icons}</tab-icons></test-editor>");
    let (config, warnings) = Config::parse(&text).unwrap();
    (config.tab_icons, warnings)
}

fn look(rules: &Rules, path: &str) -> Look {
    let path = Path::new(path);
    rules.look(Some(path), Language::of(path))
}

#[test]
fn every_default_names_a_language_a_symbol_and_a_colour() {
    for (language, name, colour) in DEFAULTS {
        assert!(Language::find(language).is_some(), "{language}");
        assert!(symbol(name).is_some(), "{name}");
        assert!(colour_of(colour).is_some(), "{colour}");
    }
}

#[test]
fn a_look_comes_back_from_its_key() {
    let look = default_look(Language::named("Rust"));
    assert_eq!(Look::from_key(look.key()), look);
    assert_eq!(
        (look.symbol, look.light, look.dark),
        ('\u{E943}', 0xC75B12, 0xFFA657)
    );
}

#[test]
fn a_name_wins_over_an_extension_and_that_over_a_language() {
    let (rules, warnings) = read(
        r##"<icon name="Build.rs" symbol="package"/>
            <icon extension=".RS LOG" symbol="star" color="red"/>
            <icon language="rust" symbol="heart" color="#010203"/>"##,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let named = look(&rules, r"C:\a\build.rs");
    assert_eq!(Some(named.symbol), symbol("package"));
    // Its colour is the extension's: the name said none.
    assert_eq!(named.light, colour_of("red").unwrap().0);
    assert_eq!(Some(look(&rules, "main.rs").symbol), symbol("star"));
    assert_eq!(Some(look(&rules, "a.log").symbol), symbol("star"));
    let unsaved = rules.look(None, Language::named("Rust"));
    assert_eq!(
        (Some(unsaved.symbol), unsaved.dark),
        (symbol("heart"), 0x010203)
    );
}

#[test]
fn what_is_wrong_is_a_warning_and_the_rest_is_read() {
    let (rules, warnings) = read(
        r##"<icon language="Cobol" symbol="star"/>
            <icon extension="a" name="b" symbol="star"/>
            <icon extension="a"/>
            <icon extension="a" symbol="nothing" color="#01020304"/>
            <icon extension="b" symbol="star" color="mauve"/>
            <icon extension="b" symbol="home"/>
            <other/>"##,
    );
    assert_eq!(warnings.len(), 8, "{warnings:?}");
    assert_eq!(Some(look(&rules, "x.b").symbol), symbol("star"));
    assert_eq!(look(&rules, "x.a"), default_look(Language::PLAIN));
}
