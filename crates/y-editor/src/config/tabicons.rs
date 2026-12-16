//! The icon of a tab: a symbol and a colour by the document's language, and
//! what `<tab-icons>` changes for a language, an extension or a file name
//! (`apps/y-dit/docs/design/tabs-plan.md`).

use std::path::Path;

use y_core::color::Color;
use y_core::symbols::{COLORS, SYMBOLS};
use y_core::xml::kept::{self, Note, Part};
use y_core::xml::{Element, Warn};
use y_textedit::Language;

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
    /// A character of the icon font.
    pub symbol: char,
    /// Its colour in a light window.
    pub light: u32,
    /// Its colour in a dark one.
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

    /// The look [`Look::key`] made `key` of.
    pub fn from_key(key: u64) -> Self {
        Self {
            symbol: char::from_u32((key >> 48) as u32).unwrap_or(' '),
            light: (key >> 24) as u32 & 0xFF_FFFF,
            dark: key as u32 & 0xFF_FFFF,
        }
    }

    /// The colour for a window of that side.
    pub fn rgb(self, dark: bool) -> u32 {
        if dark { self.dark } else { self.light }
    }
}

/// The symbols a rule can name.
pub fn symbols() -> impl Iterator<Item = (&'static str, char)> {
    SYMBOLS.into_iter().chain(MORE_SYMBOLS)
}

/// The colours a rule can name, with their values for a light window and for a
/// dark one. `#RRGGBB` is taken too.
pub fn colours() -> impl Iterator<Item = (&'static str, u32, u32)> {
    COLORS.into_iter().chain([("grey", GREY.0, GREY.1)])
}

fn symbol(name: &str) -> Option<char> {
    symbols()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, symbol)| symbol)
}

/// A colour's name, or `#RRGGBB` for both themes: its values, light then dark.
#[must_use]
pub fn colour_of(written: &str) -> Option<(u32, u32)> {
    let named = colours().find(|(n, ..)| n.eq_ignore_ascii_case(written));
    if let Some((_, light, dark)) = named {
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
    let (light, dark) = colour_of(colour).unwrap_or(GREY);
    Look {
        symbol: symbol(name).unwrap_or(' '),
        light,
        dark,
    }
}

/// What an `<icon>` is for, from the least precise to the most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The documents of a language.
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

/// One `<icon>`, as written: what it is for (several extensions in one), and
/// the symbol and colour it gives, at least one of the two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconRule {
    /// What it is for.
    pub on: Vec<Target>,
    /// The symbol, as written.
    pub symbol: Option<String>,
    /// The colour, as written.
    pub color: Option<String>,
}

/// What one `<icon>` changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Change {
    symbol: Option<char>,
    color: Option<(u32, u32)>,
}

/// The `<icon>`s of the settings, the least precise first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules(Vec<(Target, Change)>);

impl Rules {
    /// The rules of the `<icon>`s as written.
    pub fn new(written: &[IconRule]) -> Self {
        let mut rules: Vec<(Target, Change)> = written
            .iter()
            .flat_map(|rule| {
                let change = Change {
                    symbol: rule.symbol.as_deref().and_then(symbol),
                    color: rule.color.as_deref().and_then(colour_of),
                };
                rule.on.iter().map(move |target| (target.clone(), change))
            })
            .collect();
        rules.sort_by_key(|(target, _)| target.precision());
        Self(rules)
    }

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
    /// `<tab-icons>`: each rule with what goes with it, and what follows the
    /// last.
    pub(super) fn tab_icons(&mut self, list: Element<'_>) -> (Vec<(IconRule, Part)>, Vec<Note>) {
        self.check(list, &[]);
        let mut taken = Vec::new();
        kept::walk(list, |element| {
            if element.name() != "icon" {
                let what = format!("<{}> is not expected in <tab-icons>", element.name());
                self.warn(element, what);
                return None;
            }
            let rule = self.icon(element, &taken)?;
            taken.extend(rule.on.iter().cloned());
            Some((rule, &[]))
        })
    }

    /// One `<icon>`, but for what another has already (`taken`).
    fn icon(&mut self, element: Element<'_>, taken: &[Target]) -> Option<IconRule> {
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
                None => return None,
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
                return None;
            }
        };
        let mut rule = IconRule {
            on: Vec::new(),
            symbol: None,
            color: None,
        };
        if let Some(name) = element.attr("symbol") {
            match symbol(name) {
                Some(_) => rule.symbol = Some(name.to_string()),
                None => self.warn(element, format!("{name:?} is not a symbol")),
            }
        }
        if let Some(written) = element.attr("color") {
            match colour_of(written) {
                Some(_) => rule.color = Some(written.to_string()),
                None => {
                    let what = format!("color={written:?} is not a colour's name or #RRGGBB");
                    self.warn(element, what);
                }
            }
        }
        if rule.symbol.is_none() && rule.color.is_none() {
            if element.attr("symbol").is_none() && element.attr("color").is_none() {
                self.warn(element, "an <icon> needs a symbol or a color");
            }
            return None;
        }
        for target in targets {
            if taken.contains(&target) || rule.on.contains(&target) {
                self.warn(element, "this has an <icon> already");
            } else {
                rule.on.push(target);
            }
        }
        (!rule.on.is_empty()).then_some(rule)
    }
}

#[cfg(test)]
mod tests;
