//! The icon of a tab: a symbol and a colour by the document's language, and
//! what `<tab-icons>` changes for a language, an extension or a file name
//! (`docs/design/tabs-plan.md`).

use std::path::Path;

use y_core::color::Color;
use y_core::symbols::{COLORS, SYMBOLS};
use y_core::xml::{Element, Warn};
use y_editor::Language;

use super::Reader;

/// Symbols a file asks for and a folder does not, besides [`SYMBOLS`].
const MORE_SYMBOLS: [(&str, char); 3] = [
    ("terminal", '\u{E756}'),
    ("palette", '\u{E790}'),
    ("database", '\u{EE94}'),
];

/// The colour [`COLORS`] has no name for, light then dark.
const GREY: (u32, u32) = (0x5C5C5C, 0xA8A8A8);

/// Each language's symbol and colour; one that is not here looks like plain
/// text.
const DEFAULTS: [(&str, &str, &str); 25] = [
    ("Plain text", "document", "grey"),
    ("Markdown", "document", "blue"),
    ("C", "code", "blue"),
    ("C#", "code", "purple"),
    ("C++", "code", "blue"),
    ("Go", "code", "teal"),
    ("Java", "code", "red"),
    ("JavaScript", "code", "yellow"),
    ("JSON", "settings", "yellow"),
    ("Kotlin", "code", "purple"),
    ("PHP", "code", "pink"),
    ("Python", "code", "yellow"),
    ("Rust", "code", "orange"),
    ("Swift", "code", "red"),
    ("TOML", "settings", "orange"),
    ("TypeScript", "code", "blue"),
    ("XML", "globe", "green"),
    ("HTML", "globe", "orange"),
    ("CSS", "palette", "blue"),
    ("PowerShell", "terminal", "blue"),
    ("Shell", "terminal", "green"),
    ("Batch", "terminal", "grey"),
    ("SQL", "database", "pink"),
    ("YAML", "settings", "pink"),
    ("INI", "settings", "grey"),
];

/// What a tab's icon looks like: a character of the icon font, and its colour
/// as 0xRRGGBB for a light window and for a dark one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub symbol: char,
    pub light: u32,
    pub dark: u32,
}

impl Look {
    /// The look as a tab label's `icon_key`: the strip repaints when it
    /// changes, and draws from it. The symbols are all in the first 65 536
    /// characters, so they and two colours fit.
    pub fn key(self) -> u64 {
        u64::from(u32::from(self.symbol) & 0xFFFF) << 48
            | u64::from(self.light) << 24
            | u64::from(self.dark)
    }

    pub fn from_key(key: u64) -> Self {
        Self {
            symbol: char::from_u32((key >> 48) as u32).unwrap_or(' '),
            light: (key >> 24) as u32 & 0xFF_FFFF,
            dark: key as u32 & 0xFF_FFFF,
        }
    }

    pub fn rgb(self, dark: bool) -> u32 {
        if dark { self.dark } else { self.light }
    }
}

fn symbol(name: &str) -> Option<char> {
    SYMBOLS
        .iter()
        .chain(&MORE_SYMBOLS)
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|&(_, symbol)| symbol)
}

/// A colour's name, or `#RRGGBB` for both themes.
fn color(written: &str) -> Option<(u32, u32)> {
    if written.eq_ignore_ascii_case("grey") {
        return Some(GREY);
    }
    let named = COLORS
        .iter()
        .find(|(n, ..)| n.eq_ignore_ascii_case(written));
    if let Some(&(_, light, dark)) = named {
        return Some((light, dark));
    }
    // The alpha of #RRGGBBAA would be lost in the key: not taken.
    let c = Color::parse(written).filter(|_| written.len() == 7)?;
    let rgb = u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b);
    Some((rgb, rgb))
}

fn default_look(language: Language) -> Look {
    let (_, name, colour) = DEFAULTS
        .iter()
        .find(|(n, ..)| *n == language.name())
        .unwrap_or(&DEFAULTS[0]);
    let (light, dark) = color(colour).unwrap_or(GREY);
    Look {
        symbol: symbol(name).unwrap_or(' '),
        light,
        dark,
    }
}

/// What an `<icon>` is for, from the least precise to the most.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Language(Language),
    /// Without its dot, in lower case.
    Extension(String),
    /// In lower case.
    Name(String),
}

impl Target {
    fn precision(&self) -> u8 {
        match self {
            Self::Language(_) => 0,
            Self::Extension(_) => 1,
            Self::Name(_) => 2,
        }
    }

    fn fits(&self, path: Option<&Path>, language: Language) -> bool {
        let is = |part: Option<&std::ffi::OsStr>, wanted: &str| {
            part.is_some_and(|p| p.to_string_lossy().to_lowercase() == wanted)
        };
        match self {
            Self::Language(own) => *own == language,
            Self::Extension(own) => is(path.and_then(Path::extension), own),
            Self::Name(own) => is(path.and_then(Path::file_name), own),
        }
    }
}

/// What one `<icon>` changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Change {
    symbol: Option<char>,
    color: Option<(u32, u32)>,
}

/// The `<icon>`s of the settings, the least precise first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules(Vec<(Target, Change)>);

impl Rules {
    /// The look of the document at `path` (none: not saved yet) of `language`.
    pub fn look(&self, path: Option<&Path>, language: Language) -> Look {
        let mut look = default_look(language);
        for (_, change) in self.0.iter().filter(|(t, _)| t.fits(path, language)) {
            look.symbol = change.symbol.unwrap_or(look.symbol);
            (look.light, look.dark) = change.color.unwrap_or((look.light, look.dark));
        }
        look
    }
}

impl Reader {
    /// `<tab-icons>`.
    pub(super) fn tab_icons(&mut self, list: Element<'_>) -> Rules {
        self.check(list, &[]);
        let mut rules = Rules::default();
        for element in list.children() {
            if element.name() != "icon" {
                let what = format!("<{}> is not expected in <tab-icons>", element.name());
                self.warn(element, what);
                continue;
            }
            self.icon(element, &mut rules);
        }
        rules.0.sort_by_key(|(target, _)| target.precision());
        rules
    }

    fn icon(&mut self, element: Element<'_>, rules: &mut Rules) {
        self.check(
            element,
            &["language", "extension", "name", "symbol", "color"],
        );
        let targets = match (
            element.attr("language"),
            element.attr("extension"),
            element.attr("name"),
        ) {
            (Some(name), None, None) => match self.language(element, name) {
                Some(language) => vec![Target::Language(language)],
                None => return,
            },
            (None, Some(written), None) => written
                .split_whitespace()
                .map(|e| Target::Extension(e.trim_start_matches('.').to_lowercase()))
                .collect(),
            (None, None, Some(name)) => vec![Target::Name(name.trim().to_lowercase())],
            _ => {
                self.warn(
                    element,
                    "an <icon> is for a language, an extension or a name",
                );
                return;
            }
        };
        let mut change = Change::default();
        if let Some(name) = element.attr("symbol") {
            change.symbol = symbol(name);
            if change.symbol.is_none() {
                self.warn(element, format!("{name:?} is not a symbol"));
            }
        }
        if let Some(written) = element.attr("color") {
            change.color = color(written);
            if change.color.is_none() {
                let what = format!("color={written:?} is not a colour's name or #RRGGBB");
                self.warn(element, what);
            }
        }
        if change == Change::default() {
            if element.attr("symbol").is_none() && element.attr("color").is_none() {
                self.warn(element, "an <icon> needs a symbol or a color");
            }
            return;
        }
        for target in targets {
            if rules.0.iter().any(|(t, _)| *t == target) {
                self.warn(element, "this has an <icon> already");
            } else {
                rules.0.push((target, change));
            }
        }
    }
}

#[cfg(test)]
mod tests;
