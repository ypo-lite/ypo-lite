use std::path::PathBuf;

use y_core::paint::Rgba;

use super::*;

const RED: Rgba = Rgba(255, 0, 0, 255);

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("y-dit-themes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn settings(text: &str) -> SettingsFile {
    crate::tests::ours();
    SettingsFile::parse(text).expect("valid XML").0
}

fn named(file: &SettingsFile) -> [Option<&str>; 2] {
    file.settings.theme_names.each_ref().map(Option::as_deref)
}

fn colour(name: &str) -> ThemeEdit {
    ThemeEdit::Colour(name.into(), Scope::default(), 0, Change::Color(Some(RED)))
}

#[test]
fn a_copy_is_changed_renamed_and_written_at_save_only() {
    let folder = scratch("copy");
    let mut file = settings("<y-dit><editor theme-dark=\"monokai copy\"/></y-dit>");
    let mut themes = Themes::load(&folder);
    assert!(!themes.dirty());
    // A shipped one is not changed.
    assert_eq!(themes.apply(&mut file, colour("monokai")), None);
    let copy = themes.apply(&mut file, ThemeEdit::Duplicate("monokai".into()));
    assert_eq!(copy.as_deref(), Some("monokai copy"));
    let again = themes.apply(&mut file, ThemeEdit::Duplicate("monokai".into()));
    assert_eq!(again.as_deref(), Some("monokai copy 2"));
    themes.apply(&mut file, ThemeEdit::Delete("monokai copy 2".into()));
    assert!(themes.apply(&mut file, colour("monokai copy")).is_some());
    assert_eq!(
        themes.apply(&mut file, colour("monokai copy")),
        None,
        "the same colour"
    );
    let rename = ThemeEdit::Rename("monokai copy".into(), "mine".into());
    assert_eq!(themes.apply(&mut file, rename).as_deref(), Some("mine"));
    assert_eq!(named(&file), [None, Some("mine")]);
    assert!(!folder.join("themes").exists(), "nothing before Save");

    themes.save(&folder).unwrap();
    assert!(!themes.dirty());
    let read = Themes::load(&folder);
    assert!(
        read.text("mine")
            .unwrap()
            .rules
            .iter()
            .any(|r| r.chosen.color(0) == Some(RED))
    );
    assert!(read.text("monokai copy 2").is_none());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_renamed_or_deleted_file_is_put_aside_and_names_can_be_swapped() {
    let folder = scratch("swap");
    std::fs::create_dir_all(folder.join("themes")).unwrap();
    for (name, base) in [("a", "dark"), ("b", "light")] {
        let text = format!("<theme base=\"{base}\"/>");
        std::fs::write(file_of(&folder, name), text).unwrap();
    }
    let mut file = settings("<y-dit><editor theme-light=\"a\" theme-dark=\"b\"/></y-dit>");
    let mut themes = Themes::load(&folder);
    for (from, to) in [("a", "c"), ("b", "a"), ("c", "B")] {
        themes.apply(&mut file, ThemeEdit::Rename(from.into(), to.into()));
    }
    assert_eq!(named(&file), [Some("B"), Some("a")]);
    themes.save(&folder).unwrap();
    let read = Themes::load(&folder);
    assert!(read.text("b").unwrap().dark && !read.text("a").unwrap().dark);
    assert!(
        themes
            .apply(&mut file, ThemeEdit::Delete("a".into()))
            .is_some()
    );
    assert_eq!(named(&file), [Some("B"), None]);
    themes.save(&folder).unwrap();
    assert!(!file_of(&folder, "a").exists());
    assert!(folder.join("themes").join("a.xml.bak").is_file());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_name_is_a_files_and_one_of_yours_takes_a_shipped_ones_place() {
    let folder = scratch("names");
    std::fs::create_dir_all(folder.join("themes")).unwrap();
    std::fs::write(file_of(&folder, "bad"), "<theme").unwrap();
    let mut file = settings("<y-dit><editor theme=\"monokai\"/></y-dit>");
    let mut themes = Themes::load(&folder);
    assert_eq!(themes.origin("bad"), Some(Origin::Broken));
    themes.apply(&mut file, ThemeEdit::Duplicate("monokai".into()));
    for wrong in ["", "a/b", "x..y", "con", "com1.old", "end.", " a", "bad"] {
        assert!(themes.refusal("monokai copy", wrong).is_some(), "{wrong:?}");
    }
    assert_eq!(themes.refusal("monokai copy", "Monokai Copy"), None);
    let over = ThemeEdit::Rename("monokai copy".into(), "monokai".into());
    themes.apply(&mut file, over);
    assert_eq!(themes.origin("monokai"), Some(Origin::Over));
    // The shipped one is under it: the settings keep the name.
    themes.apply(&mut file, ThemeEdit::Delete("monokai".into()));
    assert_eq!(themes.origin("monokai"), Some(Origin::Shipped));
    assert_eq!(named(&file), [Some("monokai"), Some("monokai")]);
    assert!(
        !themes.dirty(),
        "a theme that was never written leaves nothing to do"
    );
    let _ = std::fs::remove_dir_all(folder);
}
