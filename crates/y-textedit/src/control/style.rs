//! What the host chooses of the look: the colours ([`Theme`]), how each kind
//! of run is written ([`Style`]), and the faces ([`Face`], [`LanguageFont`]).

use y_core::paint::{Font, Rgba};
use y_text::lexer::Kind;

use crate::Language;

/// How a run of one kind is written.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    /// None: the colour of plain text. Opaque: text has no alpha.
    pub color: Option<Rgba>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// One [`Style`] for each [`Kind`] of run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntaxStyles {
    pub keyword: Style,
    pub string: Style,
    pub comment: Style,
    pub number: Style,
    /// Markdown's headings, links, code, and emphasised words.
    pub heading: Style,
    pub link: Style,
    pub code: Style,
    pub strong: Style,
    pub emphasis: Style,
}

impl SyntaxStyles {
    /// The set for a dark body, or for a light one.
    pub fn of(dark: bool) -> Self {
        let (keyword, string, comment, number) = if dark {
            (
                Rgba(86, 156, 214, 255),
                Rgba(206, 145, 120, 255),
                Rgba(106, 153, 85, 255),
                Rgba(181, 206, 168, 255),
            )
        } else {
            (
                Rgba(0, 0, 255, 255),
                Rgba(163, 21, 21, 255),
                Rgba(0, 128, 0, 255),
                Rgba(9, 134, 88, 255),
            )
        };
        let plain = Style {
            color: None,
            bold: false,
            italic: false,
            underline: false,
        };
        let colored = |color| Style {
            color: Some(color),
            ..plain
        };
        Self {
            keyword: colored(keyword),
            string: colored(string),
            comment: colored(comment),
            number: colored(number),
            heading: Style {
                bold: true,
                ..colored(keyword)
            },
            link: colored(keyword),
            code: colored(string),
            strong: Style {
                bold: true,
                ..plain
            },
            emphasis: Style {
                italic: true,
                ..plain
            },
        }
    }

    pub(super) fn of_kind(&self, kind: Kind) -> Style {
        match kind {
            Kind::Keyword => self.keyword,
            Kind::Str => self.string,
            Kind::Comment => self.comment,
            Kind::Number => self.number,
            Kind::Heading => self.heading,
            Kind::Link => self.link,
            Kind::Code => self.code,
            Kind::Strong => self.strong,
            Kind::Emphasis => self.emphasis,
            Kind::StrongEmphasis => Style {
                italic: true,
                ..self.strong
            },
        }
    }
}

/// The colours the host chooses.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// The background of the text.
    pub body: Rgba,
    /// Plain text.
    pub text: Rgba,
    pub caret: Rgba,
    /// The scrollbar's track and its thumb.
    pub track: Rgba,
    /// The scrollbar's thumb.
    pub thumb: Rgba,
    /// The numbers of the lines, and the labels of what is invisible.
    pub line_numbers: Rgba,
    /// The bar in the margin of a bookmarked line.
    pub bookmark: Rgba,
    /// The bar in the margin of a line that is not saved.
    pub unsaved: Rgba,
    pub whitespace: Rgba,
    /// Behind the caret's line, over the body (with some transparency).
    pub line: Rgba,
    /// Behind the selected text.
    pub selection: Rgba,
    /// Behind the matches of a search.
    pub found: Rgba,
    /// Behind the bracket by the caret and its pair.
    pub bracket: Rgba,
    /// The styles of coloured text.
    pub syntax: SyntaxStyles,
}

/// The face of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// A monospaced one, since the text is a grid.
    pub font: String,
    /// The text's size, in device-independent pixels.
    pub size: f32,
    /// 100 (thin) to 900 (black); 400 is the usual one.
    pub weight: u16,
    /// A line is this many times the size high.
    pub line_height: f32,
    /// Added to each cell, in device-independent pixels.
    pub letter_spacing: f32,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            font: "Consolas".to_string(),
            size: 14.0,
            weight: 400,
            line_height: 1.4,
            letter_spacing: 0.0,
        }
    }
}

/// What one language's documents have of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct LanguageFont {
    pub language: Language,
    pub font: Option<String>,
    pub size: Option<f32>,
    pub weight: Option<u16>,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
}

impl LanguageFont {
    /// `base` with what this language changes.
    pub fn over(&self, base: &Face) -> Face {
        Face {
            font: self.font.clone().unwrap_or_else(|| base.font.clone()),
            size: self.size.unwrap_or(base.size),
            weight: self.weight.unwrap_or(base.weight),
            line_height: self.line_height.unwrap_or(base.line_height),
            letter_spacing: self.letter_spacing.unwrap_or(base.letter_spacing),
        }
    }
}

/// The painter's font for a weight and a slant.
pub(super) fn mono(weight: u16, italic: bool) -> Font {
    if weight == 400 && !italic {
        Font::Mono
    } else {
        Font::MonoStyled { weight, italic }
    }
}
