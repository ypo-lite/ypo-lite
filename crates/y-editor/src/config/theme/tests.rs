use super::*;
use crate::config::Config;

const WINDOW: Window = Window {
    dark: false,
    body: Rgba(250, 250, 250, 255),
    text: Rgba(1, 1, 1, 255),
    track: Rgba(2, 2, 2, 255),
    thumb: Rgba(3, 3, 3, 255),
    accent: Rgba(4, 4, 4, 255),
};

fn painted(theme: Option<&ThemeFile>, config: &Config, language: &str) -> Theme {
    let (dark, chosen) = choose(theme, &config.colors, WINDOW, Language::named(language));
    editor_theme(&chosen, dark, WINDOW)
}

fn read(text: &str) -> (Config, Vec<String>) {
    Config::parse(text).expect("valid XML")
}

#[test]
fn colours_and_styles_by_side_and_language_over_the_usual_ones() {
    let (config, warnings) = read(
        r##"<test-editor>
            <colors keyword="#102030 italic" heading="normal"/>
            <colors language="Rust" keyword="bold underline"/>
            <colors theme="dark" comment="#FF0000"/>
            <colors theme="blue" keyword="#000000"/>
            <colors language="Cobol" keyword="#000000"/>
            <colors background="nope" link="#00FF00"/>
        </test-editor>"##,
    );
    assert_eq!(warnings.len(), 3, "{warnings:#?}");
    let chosen = Some(Rgba(0x10, 0x20, 0x30, 255));
    let c = painted(None, &config, "C").syntax;
    assert_eq!(
        (c.keyword.color, c.keyword.italic, c.keyword.bold),
        (chosen, true, false)
    );
    assert_eq!((c.heading.color, c.heading.bold), (chosen, false));
    assert_eq!(c.link.color, Some(Rgba(0, 255, 0, 255)));
    assert_eq!(c.comment, SyntaxStyles::of(false).comment);
    let rust = painted(None, &config, "Rust").syntax.keyword;
    assert_eq!(
        (rust.color, rust.bold, rust.italic, rust.underline),
        (chosen, true, false, true)
    );
    assert_eq!(painted(None, &config, "C").body, WINDOW.body);
}

#[test]
fn a_theme_brings_its_side_and_the_settings_go_over_it() {
    let (theme, warnings) = parse(
        r##"<theme base="dark">
            <colors background="#272822" keyword="#F92672" selection="#49483E"/>
            <colors language="Rust" keyword="#66D9EF"/>
        </theme>"##,
    )
    .expect("valid XML");
    assert_eq!(warnings, Vec::<String>::new());
    let (config, _) =
        read(r##"<test-editor><colors theme="dark" selection="#010101"/></test-editor>"##);
    let painted = painted(Some(&theme), &config, "Rust");
    assert_eq!(painted.body, Rgba(0x27, 0x28, 0x22, 255));
    assert_eq!(painted.selection, Rgba(1, 1, 1, 255));
    assert_eq!(
        painted.syntax.keyword.color,
        Some(Rgba(0x66, 0xD9, 0xEF, 255))
    );
    assert_ne!(painted.text, WINDOW.text, "a dark theme in a light window");
}

#[test]
fn the_shipped_themes_are_without_fault() {
    for (name, text) in SHIPPED {
        let (_, warnings) = parse(text).expect("valid XML");
        assert_eq!(warnings, Vec::<String>::new(), "{name}");
    }
    let mut warnings = Vec::new();
    assert!(load("Monokai", Path::new("nowhere"), &mut warnings).is_some());
    assert!(load("..\\x", Path::new("nowhere"), &mut warnings).is_none());
    assert!(load("none", Path::new("nowhere"), &mut warnings).is_none());
    assert_eq!(warnings.len(), 2);
}
