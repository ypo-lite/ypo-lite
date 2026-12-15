//! `<list>` and `<file-types>` of `y-plore.xml` (`docs/design/icons.md`,
//! §2). As the catalog's lists, `<file-types>` **replaces** the default one.
//!
//! ```xml
//! <list icons="glyphs" folder-color="yellow" layout="grid" size="96" spacing="normal"/>
//! <file-types>
//!   <file-type extensions="rs toml" icon="code" color="orange"/>
//!   <file-type extensions="*" icon="document"/>
//! </file-types>
//! ```

use y_core::xml::{Element, kept};

use super::{FILE_NAME, Loaded, warn};
use crate::look::{FileType, ListIcons, Look, OTHERS};
use crate::model::display::{Layout, Spacing};

/// What `<file-type>` reads: the rest is kept as it is written.
pub(super) const FILE_TYPE_ATTRS: &[&str] = &["extensions", "icon", "color"];

/// Reads `<list>` into `loaded`.
pub(super) fn read_list(list: Element<'_>, loaded: &mut Loaded) {
    let line = list.line();
    // The size is the layout's, whichever attribute comes first.
    let mut size = None;
    for (name, value) in list.attributes() {
        match name {
            "icons" => match value.trim() {
                "windows" => loaded.settings.list.icons = ListIcons::Windows,
                "glyphs" => loaded.settings.list.icons = ListIcons::Glyphs,
                _ => warn(
                    loaded,
                    format!("icons is \"windows\" or \"glyphs\", not \"{value}\""),
                    line,
                ),
            },
            "program-icons" => match list.attr_bool(name) {
                Some(on) => loaded.settings.list.program_icons = on,
                None => warn(
                    loaded,
                    format!("\"{value}\" is not yes or no for program-icons"),
                    line,
                ),
            },
            "layout" => match Layout::parse(value) {
                Some(layout) => loaded.settings.new_tab_display.layout = layout,
                None => warn(
                    loaded,
                    format!(
                        "layout is one of {:?}, not \"{value}\"",
                        Layout::ALL.map(Layout::word)
                    ),
                    line,
                ),
            },
            "folders-first" => match list.attr_bool(name) {
                Some(on) => loaded.settings.folders_first = on,
                None => warn(
                    loaded,
                    format!("\"{value}\" is not yes or no for folders-first"),
                    line,
                ),
            },
            "size" => size = Some(value),
            "spacing" => match Spacing::parse(value) {
                Some(spacing) => loaded.settings.new_tab_display.spacing = spacing,
                None => warn(
                    loaded,
                    format!("spacing is \"compact\" or \"normal\", not \"{value}\""),
                    line,
                ),
            },
            // Empty: the text's colour.
            "folder-color" => loaded.settings.list.folder = Look::parse(None, Some(value)),
            _ => warn(
                loaded,
                format!("unknown setting \"{name}\" in <list>"),
                line,
            ),
        }
    }
    if let Some(value) = size {
        let display = &mut loaded.settings.new_tab_display;
        let sizes = display.layout.sizes();
        match value.trim().parse::<i32>() {
            Ok(size) if sizes.contains(&size) => display.set_size(size),
            _ => {
                let message = format!(
                    "size of {} is one of {sizes:?}, not \"{value}\"",
                    display.layout.word()
                );
                warn(loaded, message, line);
            }
        }
    }
}

/// Reads `<file-types>` into `loaded`.
pub(super) fn read_file_types(list: Element<'_>, loaded: &mut Loaded) {
    for (name, _) in list.attributes() {
        warn(
            loaded,
            format!("unknown setting \"{name}\" in <file-types>"),
            list.line(),
        );
    }
    let mut types: Vec<FileType> = Vec::new();
    let (items, tail) = kept::walk(list, |element| {
        let line = element.line();
        if element.name() != "file-type" {
            warn(
                loaded,
                format!(
                    "<{}> is not expected in <file-types>, <file-type> is",
                    element.name()
                ),
                line,
            );
            return None;
        }
        let (mut written, mut icon, mut color) = ("", None, None);
        for (name, value) in element.attributes() {
            match name {
                "extensions" => written = value,
                "icon" => icon = Some(value),
                "color" => color = Some(value),
                _ => warn(
                    loaded,
                    format!("unknown setting \"{name}\" in <file-type>"),
                    line,
                ),
            }
        }
        let mut extensions = Vec::new();
        for word in written.split([' ', ',', '\t', '\r', '\n']) {
            if word.is_empty() {
                continue;
            }
            // "rs", ".rs" and "*.rs" say the same.
            let extension = if word == OTHERS {
                word
            } else {
                let bare = word.strip_prefix('*').unwrap_or(word);
                bare.strip_prefix('.').unwrap_or(bare)
            };
            if extension.is_empty()
                || (extension != OTHERS && extension.contains(['.', '*', '?', '\\', '/']))
            {
                warn(
                    loaded,
                    format!("\"{word}\" is not an extension, as \"rs\""),
                    line,
                );
                continue;
            }
            let extension = extension.to_ascii_lowercase();
            let taken = |t: &FileType| t.extensions.contains(&extension);
            if types.iter().any(taken) || extensions.contains(&extension) {
                warn(
                    loaded,
                    format!(
                        "the extension \"{extension}\" is there already: the first one is used"
                    ),
                    line,
                );
                continue;
            }
            extensions.push(extension);
        }
        let look = Look::parse(icon, color);
        if extensions.is_empty() {
            warn(loaded, "a <file-type> needs extensions".to_string(), line);
            None
        } else if look.is_default() {
            warn(
                loaded,
                "a <file-type> needs an icon, a color or both".to_string(),
                line,
            );
            None
        } else {
            types.push(FileType { extensions, look });
            Some(((), FILE_TYPE_ATTRS))
        }
    });
    loaded.kept.file_types = items.into_iter().map(|(_, part)| part).collect();
    loaded.kept.section_mut("file-types").tail = tail;
    loaded.settings.list.types = types;
}

/// In glyph style, the names written in `<list>` and `<file-types>` that the
/// catalog does not have (`folder_color`, `types`: whether the file writes
/// them; the defaults say nothing). Once the catalog is read.
pub(super) fn check_names(loaded: &mut Loaded, folder_color: bool, types: bool) {
    let style = &loaded.settings.list;
    if style.icons != ListIcons::Glyphs {
        return;
    }
    let catalog = &loaded.settings.catalog;
    let mut missing: Vec<String> = Vec::new();
    let mut say = |what: String| {
        let warning = format!("{FILE_NAME}: {what}");
        if !missing.contains(&warning) {
            missing.push(warning);
        }
    };
    if folder_color
        && let Some(name) = style.folder.color_text()
        && catalog.color(name).is_none()
    {
        say(format!(
            "the folder-color \"{name}\" is not in the list of colours"
        ));
    }
    for rule in style.types.iter().filter(|_| types) {
        if let Some(name) = rule.look.icon_text()
            && catalog.icon(name).is_none()
        {
            say(format!(
                "a <file-type> has the icon \"{name}\", which is not in the list of icons"
            ));
        }
        if let Some(name) = rule.look.color_text()
            && catalog.color(name).is_none()
        {
            say(format!(
                "a <file-type> has the colour \"{name}\", which is not in the list of colours"
            ));
        }
    }
    loaded.warnings.extend(missing);
}

#[cfg(test)]
mod tests {
    use crate::look::{ListIcons, ListStyle, Look};
    use crate::settings::Settings;

    #[test]
    fn the_list_shows_windows_icons_unless_said_otherwise() {
        let loaded = Settings::parse("<y-plore/>");
        assert_eq!(loaded.settings.list, ListStyle::default());
        let loaded =
            Settings::parse(r#"<y-plore><list icons="glyphs" folder-color="blue"/></y-plore>"#);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let style = loaded.settings.list;
        assert_eq!(style.icons, ListIcons::Glyphs);
        assert_eq!(style.folder, Look::parse(None, Some("blue")));
        assert_eq!(style.types, ListStyle::default().types, "not given");
        let loaded = Settings::parse(r#"<y-plore><list folder-color=""/></y-plore>"#);
        assert!(loaded.settings.list.folder.is_default());
        let loaded = Settings::parse(r#"<y-plore><list icons="big" size="2"/></y-plore>"#);
        assert_eq!(loaded.settings.list.icons, ListIcons::Windows);
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    }

    #[test]
    fn a_new_tab_lists_the_folders_first_unless_said_otherwise() {
        assert!(Settings::default().folders_first);
        let loaded = Settings::parse(r#"<y-plore><list folders-first="no"/></y-plore>"#);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(!loaded.settings.folders_first);
        let loaded = Settings::parse(r#"<y-plore><list folders-first="maybe"/></y-plore>"#);
        assert!(loaded.settings.folders_first, "kept");
        assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
    }

    #[test]
    fn a_new_tab_shows_compact_details_unless_said_otherwise() {
        use crate::model::display::{Display, Layout, Spacing};
        assert_eq!(Settings::default().new_tab_display, Display::default());
        let loaded =
            Settings::parse(r#"<y-plore><list layout="details" spacing="normal"/></y-plore>"#);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.settings.new_tab_display.spacing, Spacing::Normal);
        let loaded = Settings::parse(r#"<y-plore><list size="24"/></y-plore>"#);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.settings.new_tab_display.size(), 24);
        let loaded = Settings::parse(r#"<y-plore><list size="25"/></y-plore>"#);
        assert_eq!(loaded.settings.new_tab_display.size(), 16);
        assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><list size="96" layout="grid"/></y-plore>"#);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.settings.new_tab_display.size(), 96, "the grid's");
        assert_eq!(loaded.settings.new_tab_display.size_of(Layout::Details), 16);
        let loaded = Settings::parse(r#"<y-plore><list layout="grid" size="24"/></y-plore>"#);
        assert_eq!(loaded.warnings.len(), 1, "not a grid's size");
        let loaded =
            Settings::parse(r#"<y-plore><list layout="tiles" spacing="roomy"/></y-plore>"#);
        assert_eq!(loaded.settings.new_tab_display, Display::default());
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    }

    #[test]
    fn programs_show_their_own_icons_unless_said_otherwise() {
        assert!(Settings::default().list.program_icons);
        let loaded = Settings::parse(r#"<y-plore><list program-icons="no"/></y-plore>"#);
        assert!(!loaded.settings.list.program_icons);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><list program-icons="some"/></y-plore>"#);
        assert!(loaded.settings.list.program_icons, "kept its default");
        assert_eq!(loaded.warnings.len(), 1);
    }

    #[test]
    fn the_file_types_replace_the_default_ones() {
        let loaded = Settings::parse(
            r#"<y-plore><file-types>
  <file-type extensions="RS, .toml *.lock" icon="code" color="orange"/>
  <file-type extensions="*" color="blue"/>
</file-types></y-plore>"#,
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let style = loaded.settings.list;
        assert_eq!(style.types.len(), 2);
        assert_eq!(style.types[0].extensions, ["rs", "toml", "lock"]);
        assert_eq!(
            style.of_file("a.png"),
            Some(&Look::parse(None, Some("blue")))
        );
    }

    #[test]
    fn a_wrong_file_type_warns_and_what_is_right_stays() {
        let loaded = Settings::parse(
            r#"<y-plore><file-types sorted="no">
  <file-type extensions="rs tar.gz rs *." icon="code" name="x"/>
  <file-type extensions="rs" icon="star"/>
  <file-type extensions="md"/>
  <folder-type icon="star"/>
</file-types></y-plore>"#,
        );
        // The list's attribute; three words and an attribute of the first
        // rule; the second's word, then no extension left; no look; the tag.
        assert_eq!(loaded.warnings.len(), 9, "{:#?}", loaded.warnings);
        assert_eq!(loaded.settings.list.types.len(), 1);
        assert_eq!(loaded.settings.list.types[0].extensions, ["rs"]);
    }

    #[test]
    fn names_the_catalog_does_not_have_are_said_in_glyph_style_only() {
        let text = |icons: &str| {
            format!(
                r#"<y-plore><list icons="{icons}" folder-color="mauve"/><file-types>
<file-type extensions="a" icon="rust" color="mauve"/>
<file-type extensions="b" icon="rust"/>
</file-types></y-plore>"#
            )
        };
        assert!(Settings::parse(&text("windows")).warnings.is_empty());
        let loaded = Settings::parse(&text("glyphs"));
        assert_eq!(loaded.warnings.len(), 3, "{:?}", loaded.warnings);
        // The default rules and colour say nothing about a shorter catalog.
        let loaded = Settings::parse(
            r##"<y-plore><list icons="glyphs"/><icons><icon name="a" glyph="E734"/></icons>
<colors><color name="b" value="#000000"/></colors></y-plore>"##,
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    }
}
