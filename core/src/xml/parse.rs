//! Reading: the recursive-descent parser behind
//! [`Document::parse`](super::Document::parse), and the decoding of entity
//! and character references.

use super::{Document, Error, MAX_DEPTH, NodeData};

/// A recursive-descent parser over the source text.
///
/// It walks bytes rather than characters — every delimiter XML cares about is
/// ASCII, and a multi-byte sequence can never contain an ASCII byte, so the
/// slice boundaries it produces are always on character boundaries.
pub(super) struct Parser<'a> {
    text: &'a str,
    position: usize,
    line: u32,
    nodes: Vec<NodeData>,
}

impl<'a> Parser<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            // A byte-order mark is not part of the document.
            text: text.strip_prefix('\u{feff}').unwrap_or(text),
            position: 0,
            line: 1,
            nodes: Vec::new(),
        }
    }

    pub(super) fn document(mut self) -> Result<Document, Error> {
        let mut prolog = Vec::new();
        let blank = self.skip_ignorable(&mut prolog, false)?;

        if self.peek() != Some(b'<') {
            return Err(self.error("expected an element"));
        }
        let root = self.element(0)?;
        self.nodes[root].blank_before = blank && !prolog.is_empty();

        let mut epilog = Vec::new();
        self.skip_ignorable(&mut epilog, true)?;
        if self.position != self.text.len() {
            return Err(self.error("trailing content after the root element"));
        }

        Ok(Document {
            nodes: self.nodes,
            root,
            prolog,
            epilog,
        })
    }

    /// Parses one element, starting at its `<`, and returns its index.
    fn element(&mut self, depth: usize) -> Result<usize, Error> {
        if depth > MAX_DEPTH {
            return Err(self.error("elements nested too deeply"));
        }

        let line = self.line;
        self.advance(1); // '<'

        let name = self.name();
        if name.is_empty() {
            return Err(self.error("expected an element name"));
        }

        // Reserved before the children are parsed, so the root always ends up
        // at index 0 and a child is always pushed after its parent.
        let index = self.nodes.len();
        self.nodes.push(NodeData::element(name, line));

        loop {
            self.skip_whitespace();

            if self.starts_with("/>") {
                self.advance(2);
                return Ok(index); // empty element, no content to parse
            }
            if self.peek() == Some(b'>') {
                self.advance(1);
                break;
            }

            let attribute = self.attribute()?;
            self.nodes[index].attributes.push(attribute);
        }

        self.content(index, depth)?;
        Ok(index)
    }

    /// Parses everything between an element's `>` and its closing tag.
    fn content(&mut self, index: usize, depth: usize) -> Result<(), Error> {
        // An independent copy of the source, so slicing it does not borrow
        // `self` while `self.nodes` is being written to.
        let text = self.text;
        // Whether the last run of text ended in an empty line, for the next
        // element or comment to pick up.
        let mut blank = false;

        loop {
            match self.peek() {
                None => return Err(self.error("unclosed element")),

                Some(b'<') => {
                    if self.starts_with("</") {
                        self.advance(2);
                        let name = self.name();
                        self.skip_whitespace();

                        if self.peek() != Some(b'>') {
                            return Err(self.error("malformed closing tag"));
                        }
                        self.advance(1);

                        if name != self.nodes[index].name {
                            return Err(self.error("closing tag does not match its opening tag"));
                        }
                        return Ok(());
                    }

                    let has_previous = !self.nodes[index].children.is_empty();

                    if self.starts_with("<!--") {
                        let comment = self.comment(blank && has_previous)?;
                        self.nodes[index].children.push(comment);
                        blank = false;
                    } else if self.starts_with("<![CDATA[") {
                        self.advance(9);
                        let start = self.position;
                        self.skip_past("]]>", "unterminated CDATA section")?;
                        let raw = &text[start..self.position - 3];
                        self.nodes[index].text.push_str(raw);
                    } else if self.starts_with("<?") {
                        self.advance(2);
                        self.skip_past("?>", "unterminated processing instruction")?;
                    } else {
                        let child = self.element(depth + 1)?;
                        self.nodes[child].blank_before = blank && has_previous;
                        self.nodes[index].children.push(child);
                        blank = false;
                    }
                }

                Some(_) => {
                    let start = self.position;
                    let Some(offset) = text[start..].find('<') else {
                        return Err(self.error("unclosed element"));
                    };
                    self.advance(offset);

                    blank = ends_in_empty_line(&text[start..self.position]);
                    let decoded = decode(&text[start..self.position], self.line)?;
                    self.nodes[index].text.push_str(&decoded);
                }
            }
        }
    }

    /// Parses `name="value"`, the cursor sitting on the first name character.
    fn attribute(&mut self) -> Result<(String, String), Error> {
        let name = self.name();
        if name.is_empty() {
            return Err(self.error("expected an attribute name"));
        }

        self.skip_whitespace();
        if self.peek() != Some(b'=') {
            return Err(self.error("expected '=' after an attribute name"));
        }
        self.advance(1);
        self.skip_whitespace();

        let Some(quote @ (b'"' | b'\'')) = self.peek() else {
            return Err(self.error("expected a quoted attribute value"));
        };
        self.advance(1);

        let text = self.text;
        let start = self.position;
        let Some(offset) = text[start..].find(quote as char) else {
            return Err(self.error("unterminated attribute value"));
        };
        self.advance(offset);

        let value = decode(&text[start..self.position], self.line)?;
        self.advance(1); // closing quote

        Ok((name, value))
    }

    /// Consumes an element or attribute name. Deliberately permissive: any
    /// byte that cannot start markup is a name character.
    fn name(&mut self) -> String {
        let start = self.position;

        while let Some(byte) = self.peek() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b':' => {
                    self.advance(1)
                }
                _ if byte >= 0x80 => self.advance(1),
                _ => break,
            }
        }

        self.text[start..self.position].to_owned()
    }

    /// Parses a comment, the cursor on its `<!--`, and returns its index.
    fn comment(&mut self, blank_before: bool) -> Result<usize, Error> {
        let text = self.text;
        let line = self.line;

        self.advance(4);
        let start = self.position;
        self.skip_past("-->", "unterminated comment")?;

        let index = self.nodes.len();
        self.nodes.push(NodeData {
            text: tidy_comment(&text[start..self.position - 3]),
            comment: true,
            blank_before,
            ..NodeData::element(String::new(), line)
        });
        Ok(index)
    }

    /// Whitespace, comments, processing instructions and the document type
    /// declaration — everything allowed outside the root element. Comments
    /// are collected into `comments`.
    ///
    /// Returns whether an empty line sits between whatever came last and the
    /// thing the cursor stopped at. `has_previous` says whether the root
    /// element already precedes it.
    fn skip_ignorable(
        &mut self,
        comments: &mut Vec<usize>,
        has_previous: bool,
    ) -> Result<bool, Error> {
        loop {
            let before = self.position;
            self.skip_whitespace();
            let blank = ends_in_empty_line(&self.text[before..self.position]);

            if self.starts_with("<!--") {
                let blank_before = blank && (has_previous || !comments.is_empty());
                comments.push(self.comment(blank_before)?);
            } else if self.starts_with("<!DOCTYPE") {
                self.advance(9);
                self.skip_past(">", "unterminated document type declaration")?;
            } else if self.starts_with("<?") {
                self.advance(2);
                self.skip_past("?>", "unterminated processing instruction")?;
            } else {
                return Ok(blank);
            }
        }
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.advance(1);
        }
    }

    /// Advances past the next occurrence of `marker`.
    fn skip_past(&mut self, marker: &str, message: &'static str) -> Result<(), Error> {
        match self.text[self.position..].find(marker) {
            Some(offset) => {
                self.advance(offset + marker.len());
                Ok(())
            }
            None => Err(self.error(message)),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.text[self.position..].starts_with(prefix)
    }

    /// Moves forward `count` bytes, keeping the line number honest.
    fn advance(&mut self, count: usize) {
        let end = (self.position + count).min(self.text.len());
        self.line += self.text.as_bytes()[self.position..end]
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count() as u32;
        self.position = end;
    }

    fn error(&self, message: &'static str) -> Error {
        Error {
            message,
            line: self.line,
        }
    }
}

/// Whether trailing whitespace holds an empty line: two line breaks with
/// nothing but blanks between them.
fn ends_in_empty_line(gap: &str) -> bool {
    let trimmed = gap.trim_end_matches([' ', '\t', '\r', '\n']);
    gap[trimmed.len()..]
        .bytes()
        .filter(|&byte| byte == b'\n')
        .count()
        >= 2
}

/// A comment's text as the editor wants it: trimmed, line breaks as `\n`, and
/// the indentation shared by the lines after the first removed. When `<!--`
/// is alone on its line, the first line of text is indented as the others
/// are, and counts with them: a later line indented deeper keeps its step.
fn tidy_comment(raw: &str) -> String {
    let raw = raw.replace("\r\n", "\n");
    let opens_alone = raw
        .split('\n')
        .next()
        .is_some_and(|line| line.trim().is_empty())
        && !raw.trim().is_empty();
    let (first, rest): (&str, Vec<&str>) = if opens_alone {
        let mut lines = raw
            .trim_end()
            .split('\n')
            .skip_while(|line| line.trim().is_empty());
        let first = lines.next().unwrap_or("");
        (first, std::iter::once(first).chain(lines).collect())
    } else {
        let mut lines = raw.trim().split('\n');
        let first = lines.next().unwrap_or("");
        (first, lines.collect())
    };

    // The longest run of blanks every non-empty later line starts with.
    let mut indent: Option<&str> = None;
    for line in rest.iter().filter(|line| !line.trim().is_empty()) {
        let own = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        indent = Some(match indent {
            None => own,
            Some(shared) => {
                let length = shared
                    .bytes()
                    .zip(own.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                &shared[..length]
            }
        });
    }
    let indent = indent.unwrap_or("");

    // Opened alone, `first` is `rest[0]`, dedented with the others.
    let mut tidy = String::new();
    if !opens_alone {
        tidy.push_str(first.trim_end());
    }
    for (at, line) in rest.iter().enumerate() {
        if at > 0 || !opens_alone {
            tidy.push('\n');
        }
        tidy.push_str(
            line.strip_prefix(indent)
                .unwrap_or(line.trim_start())
                .trim_end(),
        );
    }
    tidy
}

/// Resolves entity and character references in text or an attribute value.
fn decode(raw: &str, line: u32) -> Result<String, Error> {
    if !raw.contains('&') {
        return Ok(raw.to_owned());
    }

    let fail = |message| Error { message, line };
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;

    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);

        let after = &rest[start + 1..];
        let Some(end) = after.find(';') else {
            return Err(fail("unterminated entity reference"));
        };

        match &after[..end] {
            "amp" => decoded.push('&'),
            "lt" => decoded.push('<'),
            "gt" => decoded.push('>'),
            "quot" => decoded.push('"'),
            "apos" => decoded.push('\''),

            // Only the five predefined entities exist without a DTD, so
            // anything else has to be a character reference.
            reference => {
                let Some(digits) = reference.strip_prefix('#') else {
                    return Err(fail("unknown entity reference"));
                };
                let code = match digits.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => digits.parse(),
                }
                .map_err(|_| fail("malformed character reference"))?;

                let Some(character) = char::from_u32(code) else {
                    return Err(fail("character reference out of range"));
                };
                decoded.push(character);
            }
        }

        rest = &after[end + 1..];
    }

    decoded.push_str(rest);
    Ok(decoded)
}
