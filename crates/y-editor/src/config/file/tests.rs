use y_core::keys::{KeyEntry, parse_key_list};
use y_core::xml::{Document, Element, Node};
use y_textedit::Language;

use super::*;
use crate::config::tabicons::Target;
use crate::config::themefile::ThemeDocument;

fn load(text: &str) -> SettingsFile {
    SettingsFile::parse(text).expect("valid XML").0
}

/// Writing, reading what was written and writing again gives the same; the
/// values survive.
fn saved(file: &SettingsFile) -> String {
    let text = file.to_xml();
    let again = load(&text);
    assert_eq!(again.settings, file.settings, "{text}");
    assert_eq!(again.to_xml(), text);
    text
}

/// Every comment of a document, its lines trimmed.
fn comments(text: &str) -> Vec<String> {
    fn inside(element: Element<'_>, out: &mut Vec<String>) {
        for node in element.children_with_comments() {
            match node {
                Node::Comment(comment) => out.push(trimmed(comment.text())),
                Node::Element(child) => inside(child, out),
            }
        }
    }
    fn trimmed(text: &str) -> String {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
    let document = Document::parse(text).expect("valid XML");
    let mut out: Vec<String> = document
        .prolog_comments()
        .map(|c| trimmed(c.text()))
        .collect();
    inside(document.root(), &mut out);
    out.extend(document.epilog_comments().map(|c| trimmed(c.text())));
    out
}

#[test]
fn the_shipped_themes_come_back_whole() {
    for name in [
        "monokai",
        "solarized-dark",
        "solarized-light",
        "high-contrast",
    ] {
        let path = format!("{}/rsc/themes/{name}.xml", env!("CARGO_MANIFEST_DIR"));
        let original = std::fs::read_to_string(path).unwrap();
        let (file, warnings) = ThemeDocument::parse(&original).unwrap();
        assert_eq!(warnings, Vec::<String>::new(), "{name}");
        let text = file.to_xml();
        assert_eq!(comments(&text), comments(&original), "{name}");
        let (again, warnings) = ThemeDocument::parse(&text).unwrap();
        assert_eq!(warnings, Vec::<String>::new(), "{name}");
        assert_eq!(again.theme, file.theme, "{name}");
        assert_eq!(again.to_xml(), text, "{name}");
    }
}

#[test]
fn what_is_not_changed_is_spelled_as_it_was_and_nothing_is_added() {
    let original = "<test-editor>\n\t<files read-only-above=\"10240KB\" new-encoding=\"utf-8\"/>\n\
        \t<editor wrap=\"TRUE\" font-size=\"200\" mine=\"1\"/>\n</test-editor>\n";
    let mut file = load(original);
    let text = saved(&file);
    assert!(text.ends_with(original), "{text}");
    file.settings.read_only_above = 1 << 30;
    file.settings.editor.wrap = false;
    file.settings.editor.tab_width = 2;
    let text = saved(&file);
    assert!(text.contains("read-only-above=\"1GB\""), "{text}");
    assert!(
        text.contains("<editor wrap=\"false\" font-size=\"200\" mine=\"1\" tab-width=\"2\"/>"),
        "{text}"
    );
    assert!(
        !text.contains("<show"),
        "a section nothing changed is not added"
    );
}

#[test]
fn a_section_the_file_has_not_takes_its_place() {
    let mut file = load(
        "<test-editor>\n  <!-- look -->\n  <editor/>\n  <!-- k -->\n  <keys/>\n</test-editor>",
    );
    file.settings.restore_session = false;
    file.settings.theme_names = [Some("monokai".into()), Some("monokai".into())];
    file.colors().push(ColorsRule {
        dark: Some(true),
        language: Some(Language::named("Rust")),
        chosen: Default::default(),
    });
    let text = saved(&file);
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("{what} in {text}"))
    };
    assert!(at("<editor theme=\"monokai\"/>") < at("<colors theme=\"dark\" language=\"Rust\"/>"));
    assert!(at("<colors ") < at("<session restore=\"false\"/>"));
    assert!(
        at("<session") < at("<!-- k -->"),
        "before what comes after it, comment and all"
    );
    file.settings.theme_names = [None, None];
    assert!(!saved(&file).contains("theme=\"monokai\""));
}

#[test]
fn entries_take_their_comments_along() {
    let mut file = load(
        r##"<test-editor><keys>
            <!-- saving -->
            <key action="save" keys="Ctrl+E"/>
            <!-- finding -->
            <key action="find" keys="F4"/>
        </keys><tab-icons>
            <!-- logs -->
            <icon extension=".LOG txt" symbol="history"/>
        </tab-icons></test-editor>"##,
    );
    file.keys().swap(0, 1);
    file.settings.key_entries[0].keys = parse_key_list("F6, Ctrl+,").unwrap();
    file.keys().push(KeyEntry {
        action: Command::New,
        keys: Vec::new(),
    });
    let text = saved(&file);
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("{what} in {text}"))
    };
    assert!(at("<!-- finding -->") < at("keys=\"F6, Ctrl+,\""));
    assert!(at("keys=\"F6") < at("<!-- saving -->"));
    assert!(at("<!-- saving -->") < at("action=\"new\" keys=\"\""));
    assert!(text.contains("extension=\".LOG txt\""), "{text}");
    file.icons().remove(0);
    file.settings.icon_rules.clear();
    assert!(!saved(&file).contains("logs"));
    file.icons().push(IconRule {
        on: vec![Target::Extension("a".into()), Target::Extension("b".into())],
        symbol: Some("star".into()),
        color: None,
    });
    assert!(saved(&file).contains("<icon extension=\"a b\" symbol=\"star\"/>"));
}

#[test]
fn what_cannot_be_used_is_kept_as_a_comment() {
    let original = r##"<test-editor>
        <editor><nothing/></editor>
        <editor wrap="true"/>
        <unknown a="1"/>
        <colors theme="blue"/>
        <language name="Cobol" font="x"/>
        <keys><key action="dance" keys="F1"/></keys>
    </test-editor>"##;
    let (file, warnings) = SettingsFile::parse(original).unwrap();
    assert_eq!(warnings.len(), 6, "{warnings:#?}");
    let text = file.to_xml();
    for kept in [
        "<nothing/>",
        "<editor wrap=\"true\"/>",
        "<unknown a=\"1\"/>",
        "theme=\"blue\"",
        "Cobol",
        "dance",
    ] {
        assert!(text.contains(kept), "{kept} in {text}");
    }
    let (_, warnings) = SettingsFile::parse(&text).unwrap();
    assert_eq!(warnings, Vec::<String>::new(), "{text}");
}

#[test]
fn a_save_is_whole_and_keeps_the_file_it_found() {
    let folder = std::env::temp_dir().join(format!("test-editor-save-{}", std::process::id()));
    let path = folder.join("deep").join("test-editor.xml");
    let mut file = load("<test-editor><session restore=\"true\"/></test-editor>");
    file.save_to(&path).unwrap();
    let first = std::fs::read_to_string(&path).unwrap();
    for restore in [false, true] {
        file.settings.restore_session = restore;
        file.save_to(&path).unwrap();
    }
    let backup = std::fs::read_to_string(path.with_file_name("test-editor.xml.bak")).unwrap();
    assert_eq!(backup, first, "of before the first save over a file");
    assert!(!path.with_file_name("test-editor.xml.tmp").exists());
    std::fs::remove_dir_all(folder).unwrap();
}
