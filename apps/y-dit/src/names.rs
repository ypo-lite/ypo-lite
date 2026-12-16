//! What makes the editor Y-Dit: the names of its files, windows and settings
//! app, which `y-editor` is given at start and `y-dit-config` takes too.

use y_editor::identity::names::Names;

pub static NAMES: Names = Names {
    name: "y-dit",
    title: "Y-Dit",
    settings_file: "y-dit.xml",
    default_settings: include_str!("../rsc/y-dit.xml"),
    class_prefix: "YpoLite.YDit",
    main_class: "YpoLite.YDit.Main",
    ghost_class: "YpoLite.YDit.TabGhost",
    // "YDIT".
    carry_magic: 0x5944_4954,
    config_exe: "y-dit-config.exe",
    config_instance: "YpoLite.YDitConfig",
    config_title: "Y-Dit \u{2014} Configuration",
    // y-dit is the editor alone.
    commands: &[],
    host_sections: &[],
    magnifier: None,
};

#[cfg(test)]
mod tests {
    use y_core::xml::{Document, Element, Node};
    use y_editor::config::{Config, SettingsFile};

    use super::*;

    /// The files a user already has, and the windows other versions look for:
    /// none of these may change by accident.
    #[test]
    fn y_dit_keeps_its_names() {
        let ours = &NAMES;
        assert_eq!(ours.settings_file, format!("{}.xml", ours.name));
        assert_eq!(ours.class("Main"), ours.main_class);
        assert_eq!(ours.class("TabGhost"), ours.ghost_class);
        y_editor::identity::names::set(ours);
        // In a folder of its own name, apart from the other applications'.
        let state = y_editor::config::state_path("sessions.xml");
        assert_eq!(state.file_name().unwrap(), "sessions.xml");
        let folder = state.parent().and_then(|folder| folder.file_name());
        assert_eq!(folder.unwrap(), ours.name);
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
    fn the_shipped_file_says_the_defaults_and_comes_back_whole() {
        y_editor::identity::names::set(&NAMES);
        let shipped = NAMES.default_settings;
        let (config, warnings) = Config::parse(shipped).unwrap();
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(config, Config::default());

        let (file, warnings) = SettingsFile::parse(shipped).unwrap();
        assert_eq!(warnings, Vec::<String>::new());
        let text = file.to_xml();
        let (again, _) = SettingsFile::parse(&text).unwrap();
        assert_eq!(again.settings, file.settings, "{text}");
        assert_eq!(again.to_xml(), text);
        assert_eq!(comments(&text), comments(shipped));
        assert_eq!(Config::parse(&text).unwrap(), (config, warnings));
    }
}
