use super::*;

fn file(text: &str) -> SettingsFile {
    crate::tests::ours();
    SettingsFile::parse(text).expect("valid XML").0
}

#[test]
fn a_rule_stays_one_the_reader_takes() {
    let mut file = file(
        "<y-dit><tab-icons><!-- logs --><icon extension=\"log\" symbol=\"history\"/></tab-icons></y-dit>",
    );
    add(&mut file);
    assert_eq!(file.settings.icon_rules.len(), 2);
    let rules = |file: &SettingsFile| file.settings.icon_rules.clone();
    // Not both gone: the symbol is all it has.
    let before = rules(&file);
    change(&mut file, 1, IconChange::Symbol(None));
    assert_eq!(rules(&file), before);
    change(&mut file, 1, IconChange::Kind(Kind::Extension));
    assert_eq!(rules(&file)[1].on, [Target::Extension("bak".to_owned())]);
    // Taken by the other rule, then empty.
    for text in ["LOG", "  "] {
        change(&mut file, 1, IconChange::Text(text.to_owned()));
        assert_eq!(rules(&file)[1].on, [Target::Extension("bak".to_owned())]);
        assert!(problem(&file.settings, 1, Kind::Extension, text).is_some());
    }
    change(&mut file, 1, IconChange::Text(".Tmp tmp old".to_owned()));
    assert_eq!(text_of(&rules(&file)[1]), "tmp old");
    let (_, warnings) = SettingsFile::parse(&file.to_xml()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(file.to_xml().contains("logs"));
}

#[test]
fn an_unchanged_spelling_stays_as_written() {
    let text = "<y-dit>\n  <tab-icons>\n    <icon name=\"Cargo.lock\" symbol=\"lock\"/>\n  </tab-icons>\n</y-dit>\n";
    let mut file = file(text);
    let typed = text_of(&file.settings.icon_rules[0]);
    change(&mut file, 0, IconChange::Text(typed));
    assert!(file.to_xml().contains("Cargo.lock"), "{}", file.to_xml());
}

#[test]
fn a_rule_shows_the_look_a_tab_has() {
    let mut file = file("<y-dit/>");
    add(&mut file);
    let settings = &file.settings;
    let own = look(settings, &settings.icon_rules[0]);
    assert_eq!(own.symbol, '\u{E734}');
}
