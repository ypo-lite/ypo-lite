//! `<icons>` and `<colors>` of `y-plore.xml` (`docs/design/icons.md`, §1):
//! each list **replaces** the default one. What is wrong in an entry is a
//! warning, and the entry is left out.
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

use y_core::xml::Element;

use super::{FILE_NAME, Loaded};
use crate::look::{ColorDef, IconDef, Source};

/// Reads `<icons>` into `loaded`.
pub(super) fn read_icons(list: Element<'_>, loaded: &mut Loaded) {
    let mut icons: Vec<IconDef> = Vec::new();
    for element in entries(list, "icons", "icon", loaded) {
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
            continue;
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
                    continue;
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
                    continue;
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
                continue;
            }
        };
        icons.push(IconDef {
            name: name.into(),
            source,
        });
    }
    loaded.settings.catalog.icons = icons;
}

/// Reads `<colors>` into `loaded`.
pub(super) fn read_colors(list: Element<'_>, loaded: &mut Loaded) {
    let mut colors: Vec<ColorDef> = Vec::new();
    for element in entries(list, "colors", "color", loaded) {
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
            continue;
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
            continue;
        };
        colors.push(ColorDef {
            name: name.into(),
            light,
            dark,
        });
    }
    loaded.settings.catalog.colors = colors;
}

/// The favourites whose icon or colour the catalog does not have: the name
/// is kept, with a warning. Once both lists and the favourites are read.
pub(super) fn check_favourites(loaded: &mut Loaded) {
    let catalog = &loaded.settings.catalog;
    let mut missing = Vec::new();
    for favourite in &loaded.settings.favourites {
        let icon = favourite.look.icon_text();
        if let Some(name) = icon.filter(|name| catalog.icon(name).is_none()) {
            missing.push(format!(
                "{FILE_NAME}: the favourite \"{}\" has the icon \"{name}\", which is not in the list of icons",
                favourite.name
            ));
        }
        let color = favourite.look.color_text();
        if let Some(name) = color.filter(|name| catalog.color(name).is_none()) {
            missing.push(format!(
                "{FILE_NAME}: the favourite \"{}\" has the colour \"{name}\", which is not in the list of colours",
                favourite.name
            ));
        }
    }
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

/// The `<tag>` children of `list`, warning for the others and for what
/// `list` has of its own.
fn entries<'a>(
    list: Element<'a>,
    list_tag: &str,
    tag: &str,
    loaded: &mut Loaded,
) -> Vec<Element<'a>> {
    for (name, _) in list.attributes() {
        unknown(name, list_tag, list.line(), loaded);
    }
    let mut found = Vec::new();
    for child in list.children() {
        if child.name() == tag {
            found.push(child);
        } else {
            warn(
                loaded,
                format!(
                    "<{}> is not expected in <{list_tag}>, <{tag}> is",
                    child.name()
                ),
                child.line(),
            );
        }
    }
    found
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
fn bad_name(name: &str, reserved: &[&str], taken: bool) -> Option<String> {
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
fn glyph_of(text: &str) -> Option<char> {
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
    }

    #[test]
    fn a_favourite_keeps_a_name_the_catalog_does_not_have_with_a_warning() {
        let loaded = Settings::parse(
            r#"<y-plore><favourites>
<folder path="C:\Dev" icon="rust" color="mauve"/>
</favourites></y-plore>"#,
        );
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
        let look = &loaded.settings.favourites[0].look;
        assert_eq!(
            (look.icon_text(), look.color_text()),
            (Some("rust"), Some("mauve"))
        );
    }
}
