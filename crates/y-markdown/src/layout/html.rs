//! The HTML a README commonly holds: `kbd`, `br`, `sub`, `sup`, `b`, `i`,
//! `code`, `del`, `u`, `a`, `img`, `details`, headings and `align`. Comments
//! are hidden; any other tag is dropped and its text kept.

use super::inline::{HAlign, Picture, Script, Style, Tok};
use super::{Builder, GAP, Join};

/// A part of a piece of HTML, with where it starts in it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Part<'a> {
    Text(&'a str, usize),
    Tag(Element),
}

#[derive(Debug, PartialEq, Eq, Default)]
pub(super) struct Element {
    /// Lowercase.
    pub name: String,
    pub closing: bool,
    pub attributes: Vec<(String, String)>,
}

impl Element {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Splits `html` into its text and its tags; comments and declarations are
/// left out. A `<` that starts no tag is text.
pub(super) fn parts(html: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let (mut at, mut text_from) = (0, 0);
    while let Some(found) = html[at..].find('<') {
        let open = at + found;
        let rest = &html[open..];
        let (tag, len) = if let Some(comment) = rest.strip_prefix("<!--") {
            (None, comment.find("-->").map_or(rest.len(), |end| end + 7))
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            (None, rest.find('>').map_or(rest.len(), |end| end + 1))
        } else {
            match element(rest) {
                Some((element, len)) => (Some(element), len),
                None => {
                    at = open + 1;
                    continue;
                }
            }
        };
        if open > text_from {
            out.push(Part::Text(&html[text_from..open], text_from));
        }
        out.extend(tag.map(Part::Tag));
        at = open + len;
        text_from = at;
    }
    if text_from < html.len() {
        out.push(Part::Text(&html[text_from..], text_from));
    }
    out
}

/// The tag `rest` starts with, and its length.
fn element(rest: &str) -> Option<(Element, usize)> {
    let closing = rest.starts_with("</");
    let mut at = if closing { 2 } else { 1 };
    let name_len = rest[at..]
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len() - at);
    if name_len == 0 || !rest[at..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut element = Element {
        name: rest[at..at + name_len].to_ascii_lowercase(),
        closing,
        attributes: Vec::new(),
    };
    at += name_len;
    loop {
        let tail = &rest[at..];
        let skipped = tail.len()
            - tail
                .trim_start_matches(|c: char| c.is_whitespace() || c == '/')
                .len();
        at += skipped;
        let tail = &rest[at..];
        if tail.starts_with('>') {
            return Some((element, at + 1));
        }
        let key_len = tail.find(|c: char| c.is_whitespace() || "=/>".contains(c))?;
        if key_len == 0 {
            return None;
        }
        let key = tail[..key_len].to_ascii_lowercase();
        at += key_len;
        let mut value = String::new();
        if let Some(after) = rest[at..].trim_start().strip_prefix('=') {
            let after = after.trim_start();
            let start = rest.len() - after.len();
            let (from, to, end) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let len = after[1..].find(quote)?;
                    (start + 1, start + 1 + len, start + len + 2)
                }
                _ => {
                    let len = after.find(|c: char| c.is_whitespace() || c == '>')?;
                    (start, start + len, start + len)
                }
            };
            value = unescape(&rest[from..to]);
            at = end;
        }
        element.attributes.push((key, value));
    }
}

/// The text with the common entities resolved.
pub(super) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let entity = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{A0}'),
                "copy" => Some('\u{A9}'),
                "mdash" => Some('\u{2014}'),
                "ndash" => Some('\u{2013}'),
                "rarr" => Some('\u{2192}'),
                _ => name.strip_prefix('#').and_then(|number| {
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => number.parse().ok(),
                    };
                    code.and_then(char::from_u32)
                }),
            };
            c.map(|c| (c, end + 1))
        });
        match entity {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

impl Builder<'_> {
    /// The end of an HTML block: its parts are laid out as they come.
    pub(super) fn end_html_block(&mut self) {
        let Some((html, start)) = self.html.take() else {
            return;
        };
        let depth = self.aligns.len();
        let style = self.style;
        self.html_fragment(&html, start);
        self.flush(GAP * self.s);
        // Tags left open end with their block.
        self.aligns.truncate(depth);
        self.style = style;
        self.link = None;
        self.heading = 0;
        self.mark_if_top();
    }

    /// Some HTML that starts at `start` of the source.
    pub(super) fn html_fragment(&mut self, html: &str, start: u32) {
        for part in parts(html) {
            match part {
                Part::Text(text, at) => {
                    let from = start as usize + at;
                    // Inside a block the lines may be indented or quoted, and
                    // the offsets drift: words then map as a whole.
                    let range =
                        from.min(self.source.len())..(from + text.len()).min(self.source.len());
                    let range = if self.source.is_char_boundary(range.start)
                        && self.source.is_char_boundary(range.end)
                    {
                        range
                    } else {
                        start as usize..start as usize
                    };
                    self.words(&unescape(text), range);
                }
                Part::Tag(element) => self.html_element(&element),
            }
        }
    }

    fn html_element(&mut self, element: &Element) {
        let open = !element.closing;
        match element.name.as_str() {
            "br" => self.tok(Tok::Break),
            "b" | "strong" => count(&mut self.style, open, |s| &mut s.bold),
            "i" | "em" => count(&mut self.style, open, |s| &mut s.italic),
            "code" | "tt" => count(&mut self.style, open, |s| &mut s.code),
            "kbd" => count(&mut self.style, open, |s| &mut s.key),
            "del" | "s" | "strike" => count(&mut self.style, open, |s| &mut s.strike),
            "u" | "ins" => count(&mut self.style, open, |s| &mut s.underline),
            "sup" => self.style.script = if open { Script::Sup } else { Script::None },
            "sub" => self.style.script = if open { Script::Sub } else { Script::None },
            "a" => {
                self.link = element
                    .attribute("href")
                    .filter(|_| open)
                    .map(|h| self.add_link(h));
            }
            "img" if open => self.html_picture(element),
            "summary" => {
                self.flush(if open { 0.0 } else { GAP * self.s / 2.0 });
                if open {
                    // Always open: the triangle says what it is.
                    self.style.bold += 1;
                    self.words("\u{25BE} ", 0..0);
                } else {
                    self.style.bold = self.style.bold.saturating_sub(1);
                }
            }
            "p" | "div" | "center" => {
                self.flush(if open { 0.0 } else { GAP * self.s });
                self.align(element, open);
                self.join = self.join.max(Join::Paragraph);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = usize::from(element.name.as_bytes()[1] - b'0');
                if open {
                    self.start_heading(level);
                    self.align(element, true);
                } else {
                    self.end_heading(level);
                    self.align(element, false);
                }
            }
            "details" | "ul" | "ol" | "table" | "tr" | "blockquote" => self.flush(0.0),
            "li" if open => {
                self.flush(0.0);
                self.words("\u{2022} ", 0..0);
            }
            _ => {}
        }
    }

    fn align(&mut self, element: &Element, open: bool) {
        if !open {
            self.aligns.pop();
            return;
        }
        let asked = match element.attribute("align") {
            _ if element.name == "center" => HAlign::Center,
            Some(a) if a.eq_ignore_ascii_case("center") => HAlign::Center,
            Some(a) if a.eq_ignore_ascii_case("right") => HAlign::Right,
            Some(_) => HAlign::Left,
            None => self.aligns.last().copied().unwrap_or_default(),
        };
        self.aligns.push(asked);
    }

    fn html_picture(&mut self, element: &Element) {
        let Some(src) = element.attribute("src") else {
            return;
        };
        let number = |name| {
            let value = element
                .attribute(name)?
                .trim_end_matches("px")
                .parse::<f32>()
                .ok()?;
            (value.is_finite() && value > 0.0).then_some(value)
        };
        let mut picture = Picture::new(src);
        picture.alt = element.attribute("alt").unwrap_or_default().to_string();
        picture.width = number("width");
        picture.height = number("height");
        self.push_picture(picture);
    }
}

fn count(style: &mut Style, open: bool, field: impl FnOnce(&mut Style) -> &mut u8) {
    let value = field(style);
    *value = if open {
        value.saturating_add(1)
    } else {
        value.saturating_sub(1)
    };
}
