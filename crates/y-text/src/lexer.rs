//! A line lexer for colouring: one pass over a line, with a small state that
//! goes from a line to the next (inside a block comment, a string, a tag).
//! Each language is a [`Syntax`] (`lexer/syntax.rs`): its comments, strings
//! and keywords. No tree, no memory beyond the state: the state of the first
//! line shown comes from lexing a little before it, or is `State::Normal`.
//!
//! Spike S3 chose it over tree-sitter and syntect (see `docs/spikes.md`).

mod markdown;
mod markup;
mod syntax;

use syntax::Shape;
pub use syntax::{Syntax, handles, syntax_named, syntax_of};

/// What a line leaves open for the next: the lexer's state between lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    /// Nothing is open.
    #[default]
    Normal,
    /// Inside a block comment, nested this deep (Rust nests them).
    Block(u32),
    /// Inside a string of this quote that goes over the end of the line.
    Str(u8),
    /// Inside three of this quote (Python, TOML).
    Triple(u8),
    /// Inside a tag of XML or HTML.
    Tag,
    /// Inside an attribute's value, in a tag.
    TagStr(u8),
    /// Inside a fenced block of Markdown.
    Fence(Fence),
}

/// An open fenced block, and where the code in it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fence {
    /// It was opened by `length` of this mark.
    pub mark: u8,
    pub length: u8,
    /// Which syntax colours its code; none: one colour.
    language: Option<u8>,
    inside: Inside,
}

/// The [`State`] of the code of a fenced block (which holds no fence).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Inside {
    #[default]
    Normal,
    Block(u8),
    Str(u8),
    Triple(u8),
    Tag,
    TagStr(u8),
}

impl From<State> for Inside {
    fn from(state: State) -> Self {
        match state {
            State::Block(depth) => Self::Block(depth.min(255) as u8),
            State::Str(quote) => Self::Str(quote),
            State::Triple(quote) => Self::Triple(quote),
            State::Tag => Self::Tag,
            State::TagStr(quote) => Self::TagStr(quote),
            State::Normal | State::Fence(_) => Self::Normal,
        }
    }
}

impl From<Inside> for State {
    fn from(inside: Inside) -> Self {
        match inside {
            Inside::Normal => Self::Normal,
            Inside::Block(depth) => Self::Block(u32::from(depth)),
            Inside::Str(quote) => Self::Str(quote),
            Inside::Triple(quote) => Self::Triple(quote),
            Inside::Tag => Self::Tag,
            Inside::TagStr(quote) => Self::TagStr(quote),
        }
    }
}

/// What a coloured run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A line or block comment.
    Comment,
    /// A string or character literal.
    Str,
    /// A numeric literal.
    Number,
    /// A keyword; a tag's name, a property, a key or a section.
    Keyword,
    /// Markdown's headings, links and code.
    Heading,
    Link,
    Code,
    /// Markdown's emphasised words: `**a**`, `*a*`, `***a***`.
    Strong,
    Emphasis,
    StrongEmphasis,
}

/// A coloured run of a line: byte offsets in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// The first byte, and the one after the last.
    pub start: usize,
    pub end: usize,
    /// What the run is.
    pub kind: Kind,
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Colours `line` (no line break) of a text in `syntax`, from `state`; the
/// spans are added to `out` and the state at the end of the line is returned.
pub fn lex_line(syntax: &Syntax, state: State, line: &str, out: &mut Vec<Span>) -> State {
    match syntax.shape {
        Shape::Markup => return markup::lex_line(state, line, out),
        Shape::Markdown => return markdown::lex_line(state, line, out),
        Shape::Code | Shape::Css => {}
    }
    let mut lexer = Lexer {
        syntax,
        bytes: line.as_bytes(),
        at: 0,
        out,
    };
    let mut state = lexer.resume(state);
    if state == State::Normal && lexer.at == 0 {
        lexer.head();
    }
    while lexer.at < lexer.bytes.len() {
        state = lexer.step();
    }
    state
}

struct Lexer<'a> {
    syntax: &'a Syntax,
    bytes: &'a [u8],
    at: usize,
    out: &'a mut Vec<Span>,
}

impl Lexer<'_> {
    fn push(&mut self, start: usize, kind: Kind) {
        if self.at > start {
            self.out.push(Span {
                start,
                end: self.at,
                kind,
            });
        }
    }

    fn here(&self, token: &str) -> bool {
        self.bytes[self.at..].starts_with(token.as_bytes())
    }

    /// Goes on with what the line before left open.
    fn resume(&mut self, state: State) -> State {
        let start = self.at;
        match state {
            State::Block(depth) => self.block(start, depth),
            State::Str(quote) => self.string(start, quote),
            State::Triple(quote) => self.triple(start, quote),
            // A state of another syntax: nothing is open.
            State::Normal | State::Tag | State::TagStr(_) | State::Fence(_) => State::Normal,
        }
    }

    /// Inside a block comment opened at `start`.
    fn block(&mut self, start: usize, mut depth: u32) -> State {
        let Some((open, close)) = self.syntax.block else {
            return State::Normal;
        };
        while self.at < self.bytes.len() && depth > 0 {
            if self.here(close) {
                self.at += close.len();
                depth -= 1;
            } else if self.syntax.nests && self.here(open) {
                self.at += open.len();
                depth += 1;
            } else {
                self.at += 1;
            }
        }
        self.push(start, Kind::Comment);
        if depth == 0 {
            State::Normal
        } else {
            State::Block(depth)
        }
    }

    /// Inside a string of `quote` opened at `start`.
    fn string(&mut self, start: usize, quote: u8) -> State {
        // The shell and SQL take nothing as it is between single quotes.
        let escape = (quote != b'\'' || !self.syntax.raw_single).then_some(self.syntax.escape);
        let mut closed = false;
        while self.at < self.bytes.len() && !closed {
            let b = self.bytes[self.at];
            if Some(b) == escape.flatten() {
                self.at += 2;
            } else {
                closed = b == quote;
                self.at += 1;
            }
        }
        self.at = self.at.min(self.bytes.len());
        self.push(start, Kind::Str);
        let goes_on = !closed && (self.syntax.multiline.contains(&quote));
        if goes_on {
            State::Str(quote)
        } else {
            State::Normal
        }
    }

    fn triple(&mut self, start: usize, quote: u8) -> State {
        let end = [quote; 3];
        while self.at < self.bytes.len() {
            if self.bytes[self.at..].starts_with(&end) {
                self.at += 3;
                self.push(start, Kind::Str);
                return State::Normal;
            }
            self.at += 1;
        }
        self.push(start, Kind::Str);
        State::Triple(quote)
    }

    /// What only the start of a line can be: a section, a key, a directive,
    /// a comment that is one only there.
    fn head(&mut self) {
        let indent = self
            .bytes
            .iter()
            .take_while(|b| b.is_ascii_whitespace())
            .count();
        self.at = indent;
        let rest = &self.bytes[indent..];
        if self.syntax.comment_here(rest, true) {
            self.at = self.bytes.len();
            self.push(indent, Kind::Comment);
        } else if self.syntax.sections && rest.first() == Some(&b'[') {
            let close = rest.iter().rposition(|&b| b == b']');
            self.at = indent + close.map_or(rest.len(), |n| n + 1);
            self.push(indent, Kind::Keyword);
        } else if self.syntax.directives && rest.first() == Some(&b'#') {
            self.at += 1;
            while self
                .bytes
                .get(self.at)
                .is_some_and(|&b| is_word(b) || b == b' ')
            {
                let space = self.bytes[self.at] == b' ';
                if space && self.at > indent + 1 {
                    break;
                }
                self.at += 1;
            }
            self.push(indent, Kind::Keyword);
        } else if let Some(separator) = self.syntax.key_separator {
            self.key(separator);
        }
    }

    /// `name = value`, `name: value`, `- name: value`.
    fn key(&mut self, separator: u8) {
        while self.bytes[self.at..].starts_with(b"- ") {
            self.at += 2;
        }
        let start = self.at;
        let found = self.bytes[start..].iter().enumerate().position(|(n, &b)| {
            let after = self.bytes.get(start + n + 1);
            // `http://` is not a key: YAML wants a blank after its colon.
            b == separator && (separator != b':' || after.is_none_or(|a| a.is_ascii_whitespace()))
        });
        let Some(length) = found else {
            return;
        };
        let key = &self.bytes[start..start + length];
        if !key.iter().any(|&b| matches!(b, b'#' | b'{' | b'[')) {
            self.at = start + length;
            self.push(start, Kind::Keyword);
        }
    }

    /// One thing from where the lexer is.
    fn step(&mut self) -> State {
        let (start, b) = (self.at, self.bytes[self.at]);
        if self.syntax.comment_here(&self.bytes[start..], false)
            && (!self.syntax.comment_needs_blank
                || start == 0
                || self.bytes[start - 1].is_ascii_whitespace())
        {
            self.at = self.bytes.len();
            self.push(start, Kind::Comment);
        } else if let Some((open, _)) = self.syntax.block
            && self.here(open)
        {
            self.at += open.len();
            return self.block(start, 1);
        } else if self.syntax.triples
            && matches!(b, b'"' | b'\'')
            && self.bytes[start..].starts_with(&[b; 3])
        {
            self.at += 3;
            return self.triple(start, b);
        } else if self.syntax.quotes.contains(&b) && self.may_quote() {
            self.at += 1;
            return self.string(start, b);
        } else if b == b'\'' && self.syntax.characters {
            self.character();
        } else if b.is_ascii_digit() {
            while self
                .bytes
                .get(self.at)
                .is_some_and(|&b| is_word(b) || b == b'.')
            {
                self.at += 1;
            }
            self.push(start, Kind::Number);
        } else if is_word(b) || b == b'@' && self.syntax.shape == Shape::Css {
            self.word();
        } else {
            self.at += 1;
        }
        State::Normal
    }

    /// In YAML a quote starts a string only where a value can: not the one of
    /// `don't`.
    fn may_quote(&self) -> bool {
        !self.syntax.quotes_start_values
            || self.bytes[..self.at]
                .iter()
                .rev()
                .find(|b| !b.is_ascii_whitespace())
                .is_none_or(|&b| matches!(b, b':' | b'-' | b'[' | b',' | b'{' | b'='))
    }

    /// A character (`'a'`, `'\n'`) if it closes within a few bytes; else a
    /// lifetime or a quote: left alone.
    fn character(&mut self) {
        let start = self.at;
        let close = self.bytes[start + 1..]
            .iter()
            .take(6)
            .position(|&b| b == b'\'');
        let escaped = self.bytes.get(start + 1) == Some(&b'\\');
        match close {
            Some(n) if escaped || n <= 4 => {
                self.at += n + 2;
                self.push(start, Kind::Str);
            }
            _ => self.at += 1,
        }
    }

    /// A word: a keyword, or in CSS a property or an `@` rule.
    fn word(&mut self) {
        let start = self.at;
        let css = self.syntax.shape == Shape::Css;
        self.at += 1;
        while self
            .bytes
            .get(self.at)
            .is_some_and(|&b| is_word(b) || b == b'-')
        {
            // A dash is part of a word only where names have them.
            if self.bytes[self.at] == b'-' && !self.syntax.dashed_words {
                break;
            }
            self.at += 1;
        }
        let word = &self.bytes[start..self.at];
        if css {
            let property = self.bytes.get(self.at) == Some(&b':')
                && !self.bytes[self.at..].contains(&b'{')
                && self.bytes[..start]
                    .iter()
                    .rev()
                    .find(|b| !b.is_ascii_whitespace())
                    .is_none_or(|&b| matches!(b, b'{' | b';'));
            if property || word.starts_with(b"@") {
                self.push(start, Kind::Keyword);
            }
        } else if self.syntax.is_keyword(word) {
            self.push(start, Kind::Keyword);
        }
    }
}

#[cfg(test)]
mod tests;
