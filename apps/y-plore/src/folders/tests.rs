use super::*;
use crate::settings::Keys;
use crate::vcs::trust::{Allowed, Entry};

/// A new, empty folder for one test.
fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "y-plore-folders-test-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

fn look(icon: Option<&str>, color: Option<&str>) -> Look {
    Look::parse(icon, color)
}

fn sample() -> Folders {
    let mut folders = Folders::default();
    folders.favourites.push(Favourite {
        name: "Code & more".into(),
        key: Some(Keys {
            ctrl: true,
            alt: true,
            shift: false,
            key: u16::from(b'D'),
        }),
        look: look(Some("code"), Some("blue")),
        ..Favourite::new(r"C:\Dev")
    });
    folders.favourites.push(Favourite::new(r"D:\"));
    folders.looks.set(r"E:\Photos", look(Some("photo"), None));
    folders
        .looks
        .set(r"\\nas\music", look(None, Some("purple")));
    folders.trust.0.push(Entry {
        path: r"C:\Dev".into(),
        trust: Some(true),
        subfolders: true,
        show: Some(true),
        allow: Vec::new(),
    });
    folders.trust.0.push(Entry {
        path: r"C:\Dev\tool".into(),
        trust: Some(true),
        subfolders: false,
        show: None,
        allow: vec![Allowed {
            file: ".git/config".into(),
            key: "core.fsmonitor".into(),
            value: "sh -c \"<x> & 'y'\"\n\ttwo".into(),
        }],
    });
    folders
}

#[test]
fn what_is_written_is_read_back_the_same() {
    let folders = sample();
    let text = to_xml(&folders);
    let loaded = parse(&text);
    assert!(loaded.warnings.is_empty(), "{:?}\n{text}", loaded.warnings);
    assert_eq!(loaded.folders, folders);
    assert_eq!(
        to_xml(&loaded.folders),
        text,
        "written twice: the same bytes"
    );
    assert!(text.contains("<!--"), "a header");
    assert!(
        !text.contains("name=\"D:\""),
        "a default name is not written"
    );
}

#[test]
fn nothing_said_is_an_empty_file_and_reads_as_nothing() {
    let text = to_xml(&Folders::default());
    let loaded = parse(&text);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.folders, Folders::default());
}

#[test]
fn what_is_wrong_is_said() {
    let loaded = parse(
        r#"<y-plore-folders x="1">
  <looks>
    <folder path="D:\a"/>
    <folder icon="star"/>
    <folder path="D:\b" icon="star" size="2"/>
    <folder path="d:\B\" icon="heart"/>
    <icon/>
  </looks>
  <shelf/>
</y-plore-folders>"#,
    );
    // x, no look, no path, size, twice, <icon>, <shelf>.
    assert_eq!(loaded.warnings.len(), 7, "{:?}", loaded.warnings);
    assert_eq!(loaded.folders.looks.list.len(), 1);
    assert_eq!(
        loaded.folders.looks.get(r"D:\b"),
        Some(&look(Some("star"), None))
    );
    let wrong_root = parse("<y-plore/>");
    assert_eq!(wrong_root.warnings.len(), 1);
    assert!(parse("<y-plore-folders>").malformed);
}

#[test]
fn a_folder_has_one_look_favourite_or_not() {
    let mut folders = Folders::default();
    let star = look(Some("star"), Some("red"));
    folders.set_look(r"C:\Dev", star.clone());
    assert_eq!(folders.looks.get(r"C:\Dev"), Some(&star));
    folders.add_favourite(r"c:\dev\").expect("added");
    assert_eq!(folders.favourites[0].look, star, "its look came along");
    assert!(folders.looks.list.is_empty());
    assert!(folders.add_favourite(r"C:\Dev").is_err(), "already one");
    let heart = look(Some("heart"), None);
    folders.set_look(r"C:\Dev", heart.clone());
    assert_eq!(folders.favourites[0].look, heart, "on the favourite's line");
    folders.remove_favourite(r"C:\Dev").expect("removed");
    assert!(folders.favourites.is_empty());
    assert_eq!(folders.looks.get(r"C:\Dev"), Some(&heart), "the look stays");
    assert!(folders.remove_favourite(r"C:\Dev").is_err());
    folders.set_look(r"C:\Dev", Look::default());
    assert_eq!(folders, Folders::default());
}

#[test]
fn trust_changes_are_all_made_or_none() {
    let mut folders = sample();
    let before = folders.clone();
    let changes = [
        Change::Remove(r"C:\Dev\tool".into()),
        Change::Remove(r"C:\Nowhere".into()),
    ];
    assert!(folders.change_trust(&changes).is_err());
    assert_eq!(folders, before);
    folders
        .change_trust(&changes[..1])
        .expect("the first alone");
    assert_eq!(folders.trust.0.len(), 1);
}

#[test]
fn an_update_makes_the_file_and_changes_it_at_once() {
    let file = scratch("update").join(FILE_NAME);
    update(&file, |f| f.add_favourite(r"C:\Dev")).expect("made");
    update(&file, |f| {
        f.set_look(r"D:\x", look(Some("star"), None));
        Ok(())
    })
    .expect("a look");
    let loaded = load_from(&file);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.folders.favourites[0].path, r"C:\Dev");
    assert!(loaded.folders.looks.get(r"D:\x").is_some());
    // No change, no write.
    let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    update(&file, |f| {
        f.set_look(r"D:\x", look(Some("star"), None));
        Ok(())
    })
    .expect("the same");
    assert_eq!(
        std::fs::metadata(&file).and_then(|m| m.modified()).ok(),
        written
    );
    // An error leaves it as it was.
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(update(&file, |f| f.add_favourite(r"C:\Dev")).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn a_change_made_meanwhile_by_the_other_program_is_kept() {
    let file = scratch("meanwhile").join(FILE_NAME);
    update(&file, |f| f.add_favourite(r"C:\A")).expect("made");
    let mut first = true;
    update(&file, |f| {
        if first {
            // The other program writes between our read and our write.
            first = false;
            let mut theirs = load_from(&file).folders;
            theirs.add_favourite(r"C:\Theirs").unwrap();
            std::fs::write(&file, to_xml(&theirs)).unwrap();
        }
        f.add_favourite(r"C:\Mine")
    })
    .expect("made again from their file");
    let paths: Vec<String> = load_from(&file)
        .folders
        .favourites
        .into_iter()
        .map(|f| f.path)
        .collect();
    assert_eq!(paths, [r"C:\A", r"C:\Theirs", r"C:\Mine"]);
}

#[test]
fn a_file_with_a_mistake_is_not_written() {
    let folder = scratch("mistake");
    let file = folder.join(FILE_NAME);
    for text in [
        "<y-plore-folders><favourites>",
        r#"<y-plore-folders><git-trust><folder path="C:\Dev" trust="maybe"><allow in="a" key="b" value="c"/></folder></git-trust></y-plore-folders>"#,
    ] {
        std::fs::write(&file, text).unwrap();
        let error = update(&file, |f| f.add_favourite(r"C:\Dev")).unwrap_err();
        assert!(error.contains("nothing is changed"), "{error}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[test]
fn the_places_are_written_only_when_arranged_and_read_back() {
    assert!(!to_xml(&Folders::default()).contains("<places"));
    let folders = Folders {
        places: crate::arrange::Arrangement::parse("shelf", "wsl, desktop").0,
        ..Folders::default()
    };
    let loaded = parse(&to_xml(&folders));
    assert!(loaded.warnings.is_empty());
    assert_eq!(loaded.folders, folders);
    let wrong = parse(r#"<y-plore-folders><places hidden="attic"/></y-plore-folders>"#);
    assert!(wrong.warnings[0].contains("attic"));
}
