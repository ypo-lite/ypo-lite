//! Colours and styles: what a theme file and `<colors>` may change, for the
//! dark side and the light one, for all languages or one. Only what is written
//! is kept: the rest is the window's own colours and the usual ones of code.

use std::path::Path;

use y_core::color::Color;
use y_core::paint::Rgba;
use y_core::xml::{Document, Element, Warn};
use y_editor::{Language, Style, SyntaxStyles, Theme};

use super::Reader;

/// The attributes of `<colors>`: first what is written in, which takes a style
/// too, then what is only a colour.
pub const NAMES: [&str; 21] = [
    "keyword",
    "string",
    "comment",
    "number",
    "heading",
    "link",
    "code",
    "strong",
    "emphasis",
    "background",
    "text",
    "caret",
    "line-numbers",
    "whitespace",
    "selection",
    "found",
    "current-line",
    "bracket",
    "scrollbar",
    "scrollbar-thumb",
    "bookmark",
];
/// How many of [`NAMES`] take a style.
const STYLED: usize = 9;

/// The themes that need no file.
const SHIPPED: [(&str, &str); 4] = [
    ("monokai", include_str!("../../rsc/themes/monokai.xml")),
    ("solarized-dark", include_str!("../../rsc/themes/solarized-dark.xml")),
    ("solarized-light", include_str!("../../rsc/themes/solarized-light.xml")),
    ("high-contrast", include_str!("../../rsc/themes/high-contrast.xml")),
];

/// Bold, italic, underline.
type Marks = [bool; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    color: Option<Rgba>,
    /// Set as a whole: `normal` is none of them.
    marks: Option<Marks>,
}

/// What was chosen, by its place in [`NAMES`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chosen([Entry; NAMES.len()]);

impl Chosen {
    /// Puts what `other` chose over this.
    fn take(&mut self, other: &Self) {
        for (own, new) in self.0.iter_mut().zip(other.0) {
            own.color = new.color.or(own.color);
            own.marks = new.marks.or(own.marks);
        }
    }

    /// The preview's colours of code (comments, strings, numbers, keywords):
    /// those chosen, over its own.
    #[cfg_attr(not(feature = "preview"), allow(dead_code))]
    pub fn over_preview(&self, own: [Rgba; 4]) -> [Rgba; 4] {
        let [keyword, string, comment, number, ..] = self.0.map(|e| e.color);
        let chosen = [comment, string, number, keyword];
        std::array::from_fn(|i| chosen[i].map_or(own[i], solid))
    }
}

/// What one source (a theme file, the settings) says for one side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer {
    all: Chosen,
    languages: Vec<(Language, Chosen)>,
}

impl Layer {
    fn add(&mut self, language: Option<Language>, chosen: &Chosen) {
        let Some(language) = language else {
            return self.all.take(chosen);
        };
        match self.languages.iter_mut().find(|(l, _)| *l == language) {
            Some((_, own)) => own.take(chosen),
            None => self.languages.push((language, *chosen)),
        }
    }

    fn lay(&self, language: Language, on: &mut Chosen) {
        on.take(&self.all);
        if let Some((_, own)) = self.languages.iter().find(|(l, _)| *l == language) {
            on.take(own);
        }
    }
}

/// A theme file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThemeFile {
    /// The side it was made for, whatever the window is.
    pub dark: bool,
    layer: Layer,
}

/// The window's colours, which the editor has where nothing else is chosen.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub dark: bool,
    pub body: Rgba,
    pub text: Rgba,
    pub track: Rgba,
    pub thumb: Rgba,
    pub accent: Rgba,
}

fn solid(Rgba(r, g, b, _): Rgba) -> Rgba {
    Rgba(r, g, b, 255)
}

/// The colours of a document of `language`: the `theme`'s if there is one,
/// with what `user` chose for that side over it (light, then dark).
pub fn choose(theme: Option<&ThemeFile>, user: &[Layer; 2], window: Window, language: Language) -> (bool, Chosen) {
    let dark = theme.map_or(window.dark, |t| t.dark);
    let mut chosen = Chosen::default();
    if let Some(theme) = theme {
        theme.layer.lay(language, &mut chosen);
    }
    user[usize::from(dark)].lay(language, &mut chosen);
    (dark, chosen)
}

/// What the editor is painted with.
pub fn editor_theme(chosen: &Chosen, dark: bool, window: Window) -> Theme {
    let pick = |dark_one, light_one| if dark { dark_one } else { light_one };
    // A theme of the other side than the window cannot take its colours.
    let own = dark == window.dark;
    let body = pick(Rgba(30, 30, 30, 255), Rgba(255, 255, 255, 255));
    let text = pick(Rgba(212, 212, 212, 255), Rgba(30, 30, 30, 255));
    let color = |name: &str| {
        let at = NAMES.iter().position(|n| *n == name);
        at.and_then(|at| chosen.0[at].color)
    };
    let text = color("text").map_or(if own { window.text } else { text }, solid);
    let grey = if dark { 120 } else { 140 };
    let grey = Rgba(grey, grey, grey, 255);
    let mut syntax = SyntaxStyles::of(dark);
    let SyntaxStyles {
        keyword,
        string,
        comment,
        number,
        heading,
        link,
        code,
        strong,
        emphasis,
    } = &mut syntax;
    let styles: [&mut Style; STYLED] = [
        keyword, string, comment, number, heading, link, code, strong, emphasis,
    ];
    // Headings and links go with the keywords, code with the strings.
    let follows = [None, None, None, None, Some(0), Some(0), Some(1), None, None];
    for (at, style) in styles.into_iter().enumerate() {
        let entry = chosen.0[at];
        let led = follows[at].and_then(|lead: usize| chosen.0[lead].color);
        if let Some(color) = entry.color.or(led) {
            style.color = Some(solid(color));
        }
        if let Some([bold, italic, underline]) = entry.marks {
            (style.bold, style.italic, style.underline) = (bold, italic, underline);
        }
    }
    Theme {
        body: color("background").map_or(if own { window.body } else { body }, solid),
        text,
        caret: color("caret").map_or(text, solid),
        track: color("scrollbar").map_or(if own { window.track } else { body }, solid),
        thumb: color("scrollbar-thumb").map_or(if own { window.thumb } else { grey }, solid),
        line_numbers: color("line-numbers").map_or(grey, solid),
        bookmark: color("bookmark").map_or(window.accent, solid),
        whitespace: color("whitespace").map_or(grey, solid),
        line: color("current-line").unwrap_or(pick(Rgba(255, 255, 255, 14), Rgba(0, 0, 0, 10))),
        selection: color("selection")
            .unwrap_or(pick(Rgba(38, 79, 120, 255), Rgba(173, 214, 255, 255))),
        found: color("found").unwrap_or(pick(Rgba(98, 74, 30, 255), Rgba(255, 225, 140, 255))),
        bracket: color("bracket").unwrap_or(Rgba(128, 128, 128, 90)),
        syntax,
    }
}

/// `"#569CD6 bold italic"`: a colour, a style or both. `Err`: the word that is
/// neither.
fn entry(written: &str, styled: bool) -> Result<Entry, &str> {
    let mut entry = Entry::default();
    for word in written.split_whitespace() {
        let mark = match word {
            "bold" => Some(0),
            "italic" => Some(1),
            "underline" => Some(2),
            _ => None,
        };
        if styled && (mark.is_some() || word == "normal") {
            let marks = entry.marks.get_or_insert([false; 3]);
            if let Some(at) = mark {
                marks[at] = true;
            }
        } else {
            let c = Color::parse(word).ok_or(word)?;
            entry.color = Some(Rgba(c.r, c.g, c.b, c.a));
        }
    }
    Ok(entry)
}

impl Reader {
    /// The attributes of one `<colors>`, and the language it is for. `None`,
    /// with a warning, if that is not one.
    pub(super) fn chosen(&mut self, element: Element<'_>) -> Option<(Option<Language>, Chosen)> {
        let mut known = vec!["theme", "language"];
        known.extend(NAMES);
        self.check(element, &known);
        let language = match element.attr("language") {
            None => None,
            Some(name) => Some(self.language(element, name)?),
        };
        let mut chosen = Chosen::default();
        for (at, name) in NAMES.into_iter().enumerate() {
            let Some(written) = element.attr(name) else {
                continue;
            };
            match entry(written, at < STYLED) {
                Ok(read) => chosen.0[at] = read,
                Err(word) => {
                    let what = if at < STYLED {
                        format!("{name}: {word:?} is not a colour (#RRGGBB), bold, italic, underline or normal")
                    } else {
                        format!("{name}: {word:?} is not a colour (#RRGGBB)")
                    };
                    self.warn(element, what);
                }
            }
        }
        Some((language, chosen))
    }

    /// The `<colors>` of the settings: for the side it names, or for both.
    pub(super) fn colors(&mut self, element: Element<'_>, sides: &mut [Layer; 2]) {
        let wanted = match element.attr("theme") {
            None => [true, true],
            Some("light") => [true, false],
            Some("dark") => [false, true],
            Some(other) => {
                let what = format!("theme={other:?} is not \"light\" or \"dark\"");
                self.warn(element, what);
                return;
            }
        };
        if let Some((language, chosen)) = self.chosen(element) {
            for (side, wanted) in sides.iter_mut().zip(wanted) {
                if wanted {
                    side.add(language, &chosen);
                }
            }
        }
    }

    /// A theme file: `<theme base="dark">` holding `<colors>`.
    fn theme(&mut self, document: &Document) -> ThemeFile {
        let root = document.root();
        if root.name() != "theme" {
            self.warn(root, "the root element is not <theme>");
        }
        self.check(root, &["base"]);
        let mut theme = ThemeFile {
            dark: match root.attr("base") {
                Some("light") => false,
                Some("dark") => true,
                _ => {
                    self.warn(root, "base is \"light\" or \"dark\"");
                    true
                }
            },
            layer: Layer::default(),
        };
        for element in root.children() {
            if element.name() != "colors" {
                self.warn(element, format!("<{}> is not expected in a theme", element.name()));
            } else if let Some((language, chosen)) = self.chosen(element) {
                theme.layer.add(language, &chosen);
            }
        }
        theme
    }
}

/// The theme called `name`: `themes\<name>.xml` in `folder`, else the shipped
/// one. What is wrong with it goes to `warnings`.
pub fn load(name: &str, folder: &Path, warnings: &mut Vec<String>) -> Option<ThemeFile> {
    // A name, not a path.
    if name.contains(['/', '\\', ':']) || name.contains("..") {
        warnings.push(format!("theme {name:?} is not a name"));
        return None;
    }
    let file = folder.join("themes").join(format!("{name}.xml"));
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let shipped = SHIPPED.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
            let Some(&(_, text)) = shipped else {
                warnings.push(format!("there is no theme {name:?}"));
                return None;
            };
            text.to_string()
        }
        Err(error) => {
            warnings.push(format!("theme {name}: {error}"));
            return None;
        }
    };
    parse(&text)
        .map(|(theme, wrong)| {
            warnings.extend(wrong.iter().map(|w| format!("theme {name}: {w}")));
            theme
        })
        .map_err(|error| warnings.push(format!("theme {name} not read: {error}")))
        .ok()
}

/// The theme `text` gives, and what is wrong with it.
fn parse(text: &str) -> Result<(ThemeFile, Vec<String>), y_core::xml::Error> {
    let document = Document::parse(text)?;
    let mut reader = Reader::default();
    let theme = reader.theme(&document);
    Ok((theme, reader.warnings))
}

#[cfg(test)]
mod tests;
