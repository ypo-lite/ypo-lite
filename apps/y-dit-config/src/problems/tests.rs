use y_editor::config::SettingsFile;

use super::*;

fn settings(text: &str) -> Settings {
    crate::tests::ours();
    SettingsFile::parse(text).expect("valid XML").0.settings
}

#[test]
fn the_shipped_file_has_none() {
    let shipped = settings(y_dit::names::NAMES.default_settings);
    let faces = [shipped.editor.face.font.clone()];
    for screen in Screen::ALL {
        assert!(
            !on(screen, &shipped, &Themes::default(), &faces),
            "{screen:?}"
        );
    }
}

#[test]
fn a_font_a_theme_and_a_key_that_answer_to_nothing_are_marked() {
    let wrong = settings(
        "<y-dit><editor font=\"Nope\" theme-dark=\"gone\"/><language name=\"rust\" font=\"CONSOLAS\"/>\
         <keys><key action=\"save\" keys=\"F2\"/><key action=\"open\" keys=\"F2\"/></keys></y-dit>",
    );
    let themes = Themes::default();
    let faces = ["Consolas".to_owned()];
    let marked: Vec<Screen> = Screen::ALL
        .into_iter()
        .filter(|&screen| on(screen, &wrong, &themes, &faces))
        .collect();
    assert_eq!(marked, [Screen::Editor, Screen::Colours, Screen::Keys]);
    assert!(theme(&wrong, &themes, 0).is_none() && theme(&wrong, &themes, 1).is_some());
    assert!(face(&[], "Nope").is_none());
}
