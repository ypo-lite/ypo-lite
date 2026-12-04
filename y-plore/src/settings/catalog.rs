//! `<icons>` and `<colors>` of `y-plore.xml` (`docs/design/icons.md`, §1):
//! each list **replaces** the default one. What is wrong in an entry is a
//! warning, and the entry is left out (kept as a comment of its XML for the
//! settings app, see `kept`).
//!
//! ```xml
//! <icons>
//!   <icon name="star" glyph="E734"/>
//!   <icon name="tools" file="%SystemRoot%\System32\imageres.dll" index="3"/>
//! </icons>
//! <colors>
//!   <color name="red" light="#C42B1C" dark="#FF7B72"/>
//!   <color name="amber" value="#E3A21A"/>
//! </colors>
//! ```

use y_core::xml::{Element, kept};

use super::{FILE_NAME, Loaded};
use crate::look::{ColorDef, IconDef, Source};

/// What `<icon>` and `<color>` read: the rest is kept as it is written.
pub(super) const ICON_ATTRS: &[&str] = &["name", "glyph", "file", "index"];
pub(super) const COLOR_ATTRS: &[&str] = &["name", "value", "light", "dark"];

/// Reads `<icons>` into `loaded`.
pub(super) fn read_icons(list: Element<'_>, loaded: &mut Loaded) {
    list_attributes(list, "icons", loaded);
    let mut icons: Vec<IconDef> = Vec::new();
    let (items, tail) = kept::walk(list, |element| {
        if !is_entry(element, "icons", "icon", loaded) {
            return None;
        }
        let line = element.line();
        let (mut name, mut glyph, mut file, mut index) = ("", None, None, None);
        for (attribute, value) in element.attributes() {
            match attribute {
                "name" => name = value.trim(),
                "glyph" => glyph = Some(value.trim()),
                "file" => file = Some(value.trim()),
                "index" => index = Some(value.trim()),
                _ => unknown(attribute, "icon", line, loaded),
            }
        }
        let taken = icons.iter().any(|i| i.name.eq_ignore_ascii_case(name));
        // "folder" is the folder's own icon, "-" is "none" in the state file.
        if let Some(why) = bad_name(name, &["folder", "-"], taken) {
            warn(loaded, format!("an <icon> {why}"), line);
            return None;
        }
        let source = match (glyph, file) {
            (Some(code), None) => {
                if index.is_some() {
                    warn(
                        loaded,
                        format!("the icon \"{name}\" is a glyph: it has no index"),
                        line,
                    );
                }
                let Some(glyph) = glyph_of(code) else {
                    warn(
                        loaded,
                        format!("\"{code}\" is not a glyph's code, as \"E734\""),
                        line,
                    );
                    return None;
                };
                Source::Glyph(glyph)
            }
            (None, Some(path)) if !path.is_empty() => {
                let Ok(index) = index.map_or(Ok(0), str::parse::<i32>) else {
                    warn(
                        loaded,
                        format!("the index of the icon \"{name}\" is not a number"),
                        line,
                    );
                    return None;
                };
                Source::File {
                    path: path.to_string(),
                    index,
                }
            }
            _ => {
                warn(
                    loaded,
                    format!("the icon \"{name}\" needs a glyph or a file, one of the two"),
                    line,
                );
                return None;
            }
        };
        icons.push(IconDef {
            name: name.into(),
            source,
        });
        Some(((), ICON_ATTRS))
    });
    loaded.kept.icons = items.into_iter().map(|(_, part)| part).collect();
    loaded.kept.section_mut("icons").tail = tail;
    loaded.settings.catalog.icons = icons;
}

/// Reads `<colors>` into `loaded`.
pub(super) fn read_colors(list: Element<'_>, loaded: &mut Loaded) {
    list_attributes(list, "colors", loaded);
    let mut colors: Vec<ColorDef> = Vec::new();
    let (items, tail) = kept::walk(list, |element| {
        if !is_entry(element, "colors", "color", loaded) {
            return None;
        }
        let line = element.line();
        let (mut name, mut value, mut light, mut dark) = ("", None, None, None);
        for (attribute, text) in element.attributes() {
            match attribute {
                "name" => name = text.trim(),
                "value" => value = Some(text.trim()),
                "light" => light = Some(text.trim()),
                "dark" => dark = Some(text.trim()),
                _ => unknown(attribute, "color", line, loaded),
            }
        }
        let taken = colors.iter().any(|c| c.name.eq_ignore_ascii_case(name));
        if let Some(why) = bad_name(name, &["-"], taken) {
            warn(loaded, format!("a <color> {why}"), line);
            return None;
        }
        let both = match (value, light, dark) {
            (Some(value), None, None) => rgb(value).map(|c| (c, c)),
            (None, Some(light), Some(dark)) => rgb(light).zip(rgb(dark)),
            _ => None,
        };
        let Some((light, dark)) = both else {
            warn(
                loaded,
                format!(
                    "the colour \"{name}\" needs value=\"#RRGGBB\", or both light and dark so written"
                ),
                line,
            );
            return None;
        };
        colors.push(ColorDef {
            name: name.into(),
            light,
            dark,
        });
        Some(((), COLOR_ATTRS))
    });
    loaded.kept.colors = items.into_iter().map(|(_, part)| part).collect();
    loaded.kept.section_mut("colors").tail = tail;
    loaded.settings.catalog.colors = colors;
}

/// The favourites (of `y-plore-folders.xml`) whose icon or colour the
/// catalog does not have: the name is kept, with a warning. Once both files
/// are read.
pub(super) fn check_favourites(loaded: &mut Loaded) {
    let file = crate::folders::FILE_NAME;
    let catalog = &loaded.settings.catalog;
    let mut missing = Vec::new();
    for favourite in &loaded.settings.favourites {
        let icon = favourite.look.icon_text();
        if let Some(name) = icon.filter(|name| catalog.icon(name).is_none()) {
            missing.push(format!(
                "{file}: the favourite \"{}\" has the icon \"{name}\", which is not in the list of icons",
                favourite.name
            ));
        }
        let color = favourite.look.color_text();
        if let Some(name) = color.filter(|name| catalog.color(name).is_none()) {
            missing.push(format!(
                "{file}: the favourite \"{}\" has the colour \"{name}\", which is not in the list of colours",
                favourite.name
            ));
        }
    }
    loaded.warnings.extend(missing);
}

/// The start page's icon or colour, if the catalog does not have it.
pub(super) fn check_start_page(loaded: &mut Loaded) {
    let catalog = &loaded.settings.catalog;
    let mut missing = Vec::new();
    let start = &loaded.settings.start_page.look;
    if let Some(name) = start
        .icon_text()
        .filter(|name| catalog.icon(name).is_none())
    {
        missing.push(format!(
            "{FILE_NAME}: the start page has the icon \"{name}\", which is not in the list of icons"
        ));
    }
    if let Some(name) = start
        .color_text()
        .filter(|name| catalog.color(name).is_none())
    {
        missing.push(format!(
            "{FILE_NAME}: the start page has the colour \"{name}\", which is not in the list of colours"
        ));
    }
    loaded.warnings.extend(missing);
}

/// Warns for the attributes of a list (it has none).
pub(super) fn list_attributes(list: Element<'_>, list_tag: &str, loaded: &mut Loaded) {
    for (name, _) in list.attributes() {
        unknown(name, list_tag, list.line(), loaded);
    }
}

/// Whether `element` is a `<tag>` of `<list_tag>`; it warns if not (the
/// element is then kept as a comment).
pub(super) fn is_entry(
    element: Element<'_>,
    list_tag: &str,
    tag: &str,
    loaded: &mut Loaded,
) -> bool {
    if element.name() == tag {
        return true;
    }
    warn(
        loaded,
        format!(
            "<{}> is not expected in <{list_tag}>, <{tag}> is",
            element.name()
        ),
        element.line(),
    );
    false
}

fn warn(loaded: &mut Loaded, what: String, line: u32) {
    loaded
        .warnings
        .push(format!("{FILE_NAME}: {what} (line {line})"));
}

fn unknown(attribute: &str, tag: &str, line: u32, loaded: &mut Loaded) {
    warn(
        loaded,
        format!("unknown setting \"{attribute}\" in <{tag}>"),
        line,
    );
}

/// Why `name` cannot name an entry.
pub(super) fn bad_name(name: &str, reserved: &[&str], taken: bool) -> Option<String> {
    if name.is_empty() {
        Some("needs a name".to_string())
    } else if reserved.iter().any(|r| name.eq_ignore_ascii_case(r)) || name.contains(['\t', '\n']) {
        Some(format!("cannot be called \"{name}\""))
    } else if taken {
        Some(format!(
            "called \"{name}\" is there already: the first one is used"
        ))
    } else {
        None
    }
}

/// `E734`, `U+E734` or `0xE734`.
pub fn glyph_of(text: &str) -> Option<char> {
    let digits = ["U+", "u+", "0x", "0X"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16)
        .ok()
        .and_then(char::from_u32)
        .filter(|c| !c.is_control())
}

/// `#RRGGBB` as 0xRRGGBB.
fn rgb(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use crate::look::{Catalog, Source};
    use crate::settings::Settings;

    #[test]
    fn without_the_lists_the_defaults_are_the_catalog() {
        let loaded = Settings::parse("<y-plore/>");
        assert_eq!(loaded.settings.catalog, Catalog::default());
    }

    #[test]
    fn each_list_replaces_its_default_and_keeps_its_order() {
        let loaded = Settings::parse(
            r#"<y-plore>
  <icons>
    <icon name="rust" file="icons\rust.ico"/>
    <icon name="star" glyph="U+E734"/>
    <icon name="tools" file="%SystemRoot%\a.dll" index="-3"/>
  </icons>
</y-plore>"#,
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let catalog = loaded.settings.catalog;
        let names: Vec<&str> = catalog.icons.iter().map(|i| &*i.name).collect();
        assert_eq!(names, ["rust", "star", "tools"]);
        assert_eq!(catalog.icon("star"), Some(&Source::Glyph('\u{E734}')));
        assert_eq!(
            catalog.icon("tools"),
            Some(&Source::File {
                path: r"%SystemRoot%\a.dll".into(),
                index: -3
            })
        );
        assert_eq!(catalog.colors, Catalog::default().colors, "not given");
        let loaded = Settings::parse(
            r##"<y-plore><colors>
<color name="one" value="#010203"/>
<color name="two" light="#000000" dark="#FFffFF"/>
</colors></y-plore>"##,
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let colors = &loaded.settings.catalog.colors;
        assert_eq!((colors[0].light, colors[0].dark), (0x010203, 0x010203));
        assert_eq!((colors[1].light, colors[1].dark), (0, 0xFFFFFF));
    }

    #[test]
    fn a_wrong_entry_warns_and_is_left_out() {
        let loaded = Settings::parse(
            r##"<y-plore>
  <icons size="big">
    <icon glyph="E734"/>
    <icon name="folder" glyph="E734"/>
    <icon name="a" glyph="star"/>
    <icon name="b"/>
    <icon name="c" glyph="E734" file="x.ico"/>
    <icon name="d" file="x.ico" index="two"/>
    <icon name="ok" glyph="E734"/>
    <icon name="OK" glyph="E735"/>
    <picture name="e"/>
  </icons>
  <colors>
    <color name="f" value="red"/>
    <color name="g" light="#000000"/>
    <color name="h" value="#000000" dark="#000000"/>
    <color name="i" value="#+12345"/>
  </colors>
</y-plore>"##,
        );
        // The list's attribute, eight icons and four colours.
        assert_eq!(loaded.warnings.len(), 13, "{:#?}", loaded.warnings);
        assert_eq!(loaded.settings.catalog.icons.len(), 1);
        assert!(loaded.settings.catalog.colors.is_empty());
        assert!(!loaded.malformed);
        // What was left out is kept for the settings app, as comments: six
        // ahead of "ok", two after it.
        assert_eq!(loaded.kept.icons.len(), 1);
        assert_eq!(loaded.kept.icons[0].lead.len(), 6);
        assert_eq!(loaded.kept.section("icons").unwrap().tail.len(), 2);
        assert_eq!(loaded.kept.section("colors").unwrap().tail.len(), 4);
    }

    #[test]
    fn a_favourite_keeps_a_name_the_catalog_does_not_have_with_a_warning() {
        let loaded = Settings::parse_both(
            Some("<y-plore/>"),
            Some(
                r#"<y-plore-folders><favourites>
<folder path="C:\Dev" icon="rust" color="mauve"/>
</favourites></y-plore-folders>"#,
            ),
        );
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
        let look = &loaded.settings.favourites[0].look;
        assert_eq!(
            (look.icon_text(), look.color_text()),
            (Some("rust"), Some("mauve"))
        );
    }
}
