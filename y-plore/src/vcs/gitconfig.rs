//! Our own reader of git's configuration format, so that a repository's
//! configuration can be looked at **before** git or any library opens it
//! (`docs/design/git-plan.md`, G18). It reads one file's text: following
//! includes is the analysis's job.
//!
//! It follows git's own reading, which a test compares it with on the
//! installed git. What it cannot read is an error, never a guess: the
//! analysis then blocks the repository.

/// One setting of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// In lower case.
    pub section: String,
    /// As written, except in the old `[section.subsection]` form, which git
    /// puts in lower case.
    pub subsection: Option<String>,
    /// In lower case.
    pub name: String,
    /// `None`: the name alone (which means "yes").
    pub value: Option<String>,
}

impl Variable {
    /// `section.name` or `section.subsection.name`, as `git config --list`
    /// writes it.
    pub fn key(&self) -> String {
        match &self.subsection {
            Some(subsection) => format!("{}.{subsection}.{}", self.section, self.name),
            None => format!("{}.{}", self.section, self.name),
        }
    }
}

/// The line (from 1) where the text stopped making sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadLine(pub u32);

/// The characters of the text, with `\r\n` read as `\n`, and the line.
struct Reader<'a> {
    rest: std::iter::Peekable<std::str::Chars<'a>>,
    line: u32,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<char> {
        let mut c = self.rest.next()?;
        if c == '\r' && self.rest.peek() == Some(&'\n') {
            self.rest.next();
            c = '\n';
        }
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn bad(&self) -> BadLine {
        BadLine(self.line)
    }

    fn skip_comment(&mut self) {
        while !matches!(self.next(), None | Some('\n')) {}
    }
}

/// git's blanks.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\x0b' | '\x0c')
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-'
}

/// The settings of a file, in their order.
pub fn parse(text: &str) -> Result<Vec<Variable>, BadLine> {
    let mut reader = Reader {
        rest: text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .chars()
            .peekable(),
        line: 1,
    };
    let mut variables = Vec::new();
    let mut section: Option<(String, Option<String>)> = None;
    while let Some(c) = reader.next() {
        match c {
            '\n' => {}
            c if is_blank(c) => {}
            '#' | ';' => reader.skip_comment(),
            '[' => section = Some(header(&mut reader)?),
            c if c.is_ascii_alphabetic() => {
                let (section, subsection) = section.clone().ok_or(reader.bad())?;
                let (name, value) = variable(&mut reader, c)?;
                variables.push(Variable {
                    section,
                    subsection,
                    name,
                    value,
                });
            }
            _ => return Err(reader.bad()),
        }
    }
    Ok(variables)
}

/// What follows a `[`, up to its `]`.
fn header(reader: &mut Reader) -> Result<(String, Option<String>), BadLine> {
    let mut name = String::new();
    loop {
        match reader.next() {
            Some(']') => {
                if name.is_empty() {
                    return Err(reader.bad());
                }
                let name = name.to_ascii_lowercase();
                return Ok(match name.split_once('.') {
                    Some((section, subsection)) => {
                        (section.to_string(), Some(subsection.to_string()))
                    }
                    None => (name, None),
                });
            }
            Some(c) if is_blank(c) => break,
            Some(c) if is_name_char(c) || c == '.' => name.push(c),
            _ => return Err(reader.bad()),
        }
    }
    // `[section "subsection"]`
    let mut c = reader.next();
    while c.is_some_and(is_blank) {
        c = reader.next();
    }
    if c != Some('"') || name.is_empty() {
        return Err(reader.bad());
    }
    let mut subsection = String::new();
    loop {
        match reader.next() {
            Some('"') => break,
            // A backslash takes the next character, whatever it is.
            Some('\\') => match reader.next() {
                Some(c) if c != '\n' => subsection.push(c),
                _ => return Err(reader.bad()),
            },
            Some(c) if c != '\n' => subsection.push(c),
            _ => return Err(reader.bad()),
        }
    }
    if reader.next() != Some(']') {
        return Err(reader.bad());
    }
    Ok((name.to_ascii_lowercase(), Some(subsection)))
}

/// A setting whose name starts with `first`: its name and its value.
fn variable(reader: &mut Reader, first: char) -> Result<(String, Option<String>), BadLine> {
    let mut name = String::from(first.to_ascii_lowercase());
    let mut c = reader.next();
    while let Some(letter) = c.filter(|&c| is_name_char(c)) {
        name.push(letter.to_ascii_lowercase());
        c = reader.next();
    }
    while matches!(c, Some(' ' | '\t')) {
        c = reader.next();
    }
    match c {
        None | Some('\n') => Ok((name, None)),
        Some('=') => Ok((name, Some(value(reader)?))),
        _ => Err(reader.bad()),
    }
}

/// What follows the `=`, to the end of the line (or lines).
fn value(reader: &mut Reader) -> Result<String, BadLine> {
    let mut text = String::new();
    // Blanks not yet known to be inside the value.
    let mut blanks = String::new();
    let mut quoted = false;
    let mut comment = false;
    loop {
        let c = reader.next();
        let Some(c) = c.filter(|&c| c != '\n') else {
            return if quoted { Err(reader.bad()) } else { Ok(text) };
        };
        if comment {
            continue;
        }
        if is_blank(c) && !quoted {
            if !text.is_empty() {
                blanks.push(c);
            }
            continue;
        }
        if !quoted && (c == ';' || c == '#') {
            comment = true;
            continue;
        }
        text.push_str(&blanks);
        blanks.clear();
        match c {
            '\\' => match reader.next() {
                // The line goes on.
                Some('\n') => {}
                Some('t') => text.push('\t'),
                Some('b') => text.push('\u{8}'),
                Some('n') => text.push('\n'),
                Some(c @ ('\\' | '"')) => text.push(c),
                _ => return Err(reader.bad()),
            },
            '"' => quoted = !quoted,
            c => text.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(text: &str) -> Vec<(String, Option<String>)> {
        parse(text)
            .expect("readable")
            .into_iter()
            .map(|v| (v.key(), v.value))
            .collect()
    }

    fn pair(key: &str, value: &str) -> (String, Option<String>) {
        (key.to_string(), Some(value.to_string()))
    }

    #[test]
    fn sections_names_and_values_are_read() {
        assert_eq!(
            pairs(
                "# c\r\n[Core]\r\n\tFsMonitor = a b  ; c\r\n  bare\r\n\
                 [filter \"My LFS\"] clean = \"x # y\" z\n\
                 [alias.CO]\n co = !sh -c \\\"x\\\" \\\n   more\n"
            ),
            [
                pair("core.fsmonitor", "a b"),
                ("core.bare".to_string(), None),
                pair("filter.My LFS.clean", "x # y z"),
                pair("alias.co.co", "!sh -c \"x\"    more"),
            ]
        );
    }

    #[test]
    fn what_git_would_not_read_is_an_error_with_its_line() {
        for (text, line) in [
            ("name = value\n", 1),
            ("[core]\n= x\n", 2),
            ("[core]\nx = \"open\n", 3),
            ("[core]\nx = a\\q\n", 2),
            ("[core\n", 2),
            ("[a \"b\" ]\n", 1),
            ("[core]\nx # comment\n", 2),
            ("[]\n", 1),
        ] {
            assert_eq!(parse(text), Err(BadLine(line)), "{text:?}");
        }
    }
}
