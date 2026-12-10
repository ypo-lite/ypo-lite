//! The icons and colours a folder can be given (`docs/design/icons.md`, §1):
//! the lists of `y-plore.xml` (`<icons>`, `<colors>`), or the defaults. A
//! folder's [`Look`](super::Look) refers to both by name, so changing an
//! entry changes every folder using it.
//!
//! No window, no disk (unit tested): reading an icon file is the UI's, on a
//! worker.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The default glyphs, by name (Segoe Fluent Icons; also in Segoe MDL2
/// Assets, which Windows 10 has).
const GLYPHS: [(&str, char); 25] = [
    ("star", '\u{E734}'),
    ("heart", '\u{E006}'),
    ("home", '\u{E80F}'),
    ("work", '\u{E821}'),
    ("code", '\u{E943}'),
    ("music", '\u{E8D6}'),
    ("photo", '\u{E91B}'),
    ("video", '\u{E714}'),
    ("game", '\u{E7FC}'),
    ("book", '\u{E8F1}'),
    ("mail", '\u{E715}'),
    ("calendar", '\u{E787}'),
    ("camera", '\u{E722}'),
    ("cloud", '\u{E753}'),
    ("globe", '\u{E774}'),
    ("lock", '\u{E72E}'),
    ("shop", '\u{E719}'),
    ("settings", '\u{E713}'),
    ("flag", '\u{E7C1}'),
    ("tag", '\u{E8EC}'),
    ("package", '\u{E7B8}'),
    ("download", '\u{E896}'),
    ("document", '\u{E8A5}'),
    ("history", '\u{E81C}'),
    ("app", '\u{ECAA}'),
];

/// The default colours, by name, as 0xRRGGBB for a light theme and for a
/// dark one.
const COLORS: [(&str, u32, u32); 8] = [
    ("red", 0xC42B1C, 0xFF7B72),
    ("orange", 0xC75B12, 0xFFA657),
    ("yellow", 0x9A6700, 0xE3B341),
    ("green", 0x107C10, 0x6CCB5F),
    ("teal", 0x00727A, 0x4DD0D6),
    ("blue", 0x0F6CBD, 0x60CDFF),
    ("purple", 0x6B4FBB, 0xB4A0FF),
    ("pink", 0xBF2F7A, 0xFF8CC6),
];

/// What an icon of the catalog is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A character of the icon font: it takes a colour.
    Glyph(char),
    /// An icon of a file (`.ico`, or an `.exe`/`.dll` and the index of the
    /// icon in it), shown as it is. The path is as written (see [`resolve`]).
    File { path: String, index: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconDef {
    pub name: Arc<str>,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorDef {
    pub name: Arc<str>,
    /// 0xRRGGBB, for a light theme.
    pub light: u32,
    /// The same, for a dark one.
    pub dark: u32,
}

impl ColorDef {
    /// 0xRRGGBB for a light or a dark theme.
    pub fn rgb(&self, dark: bool) -> u32 {
        if dark { self.dark } else { self.light }
    }
}

/// The icons and the colours, in the order the picker shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    pub icons: Vec<IconDef>,
    pub colors: Vec<ColorDef>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            icons: GLYPHS
                .iter()
                .map(|&(name, glyph)| IconDef {
                    name: name.into(),
                    source: Source::Glyph(glyph),
                })
                .collect(),
            colors: COLORS
                .iter()
                .map(|&(name, light, dark)| ColorDef {
                    name: name.into(),
                    light,
                    dark,
                })
                .collect(),
        }
    }
}

impl Catalog {
    /// The icon called `name` (ASCII case ignored).
    pub fn icon(&self, name: &str) -> Option<&Source> {
        self.icons
            .iter()
            .find(|i| i.name.eq_ignore_ascii_case(name))
            .map(|i| &i.source)
    }

    /// The colour called `name`.
    pub fn color(&self, name: &str) -> Option<&ColorDef> {
        self.colors
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }
}

/// The file a catalog's `path` names: `%VAR%` replaced by what `variable`
/// gives (one it does not know stays as written), and a relative path taken
/// from `base`, the folder of `y-plore.xml`.
pub fn resolve(path: &str, base: &Path, variable: impl Fn(&str) -> Option<String>) -> PathBuf {
    let mut out = String::new();
    let mut rest = path;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let known = after
            .split_once('%')
            .and_then(|(name, tail)| Some((variable(name)?, tail)));
        match known {
            Some((value, tail)) => {
                out.push_str(&value);
                rest = tail;
            }
            // Not a variable: this `%` is a character; the next one may
            // start one.
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    let file = PathBuf::from(&out);
    // Rooted (`\\server\…`, `\tools\…`) or with a drive: taken as it is.
    if file.is_absolute() || file.has_root() {
        file
    } else {
        base.join(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_have_distinct_names_found_whatever_their_case() {
        let catalog = Catalog::default();
        assert_eq!((catalog.icons.len(), catalog.colors.len()), (25, 8));
        let mut names: Vec<&str> = catalog.icons.iter().map(|i| &*i.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 25);
        assert_eq!(catalog.icon("STAR"), Some(&Source::Glyph('\u{E734}')));
        assert_eq!(catalog.color("Blue").map(|c| c.rgb(false)), Some(0x0F6CBD));
        assert_eq!(catalog.color("blue").map(|c| c.rgb(true)), Some(0x60CDFF));
        assert_eq!(catalog.icon("mauve"), None);
    }

    #[test]
    fn a_path_takes_variables_and_is_relative_to_the_settings_folder() {
        let variable = |name: &str| name.eq_ignore_ascii_case("root").then(|| r"C:\Win".into());
        let base = Path::new(r"D:\Portable");
        let resolve = |path| resolve(path, base, variable);
        assert_eq!(resolve(r"%Root%\a.dll"), PathBuf::from(r"C:\Win\a.dll"));
        assert_eq!(
            resolve(r"icons\rust.ico"),
            PathBuf::from(r"D:\Portable\icons\rust.ico")
        );
        assert_eq!(resolve(r"E:\x.ico"), PathBuf::from(r"E:\x.ico"));
        assert_eq!(resolve(r"\\srv\s\x.ico"), PathBuf::from(r"\\srv\s\x.ico"));
        assert_eq!(
            resolve(r"C:\100% sure\%nope%\%root%.ico"),
            PathBuf::from(r"C:\100% sure\%nope%\C:\Win.ico")
        );
    }
}
