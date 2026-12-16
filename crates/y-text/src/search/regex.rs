//! Regular expressions for a [`Query`]: `^` and `$` are the ends of a line,
//! `\n` in a pattern is a line break of either kind, and a replacement can
//! take the groups (`$1`, `${name}`, `$0` for the whole match).

use regex::bytes::{Captures, Regex, RegexBuilder};

use super::{Matcher, Query};

/// The most a compiled pattern, and what is kept to run it, may take.
const COMPILED_MAX: usize = 2 << 20;
const CACHE_MAX: usize = 1 << 20;

/// `\n` outside a class made to take `\r\n` too.
fn any_break(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    let mut classes = 0usize;
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') if classes == 0 => out.push_str(r"(?:\r?\n)"),
                Some(next) => out.extend(['\\', next]),
                None => out.push('\\'),
            },
            '[' => {
                classes += 1;
                out.push('[');
                // A `]` that opens a class is one of it.
                out.extend(chars.next_if_eq(&'^'));
                out.extend(chars.next_if_eq(&']'));
            }
            ']' => {
                classes = classes.saturating_sub(1);
                out.push(']');
            }
            c => out.push(c),
        }
    }
    out
}

fn build(pattern: &str, match_case: bool) -> Result<Regex, String> {
    RegexBuilder::new(pattern)
        .multi_line(true)
        .crlf(true)
        .case_insensitive(!match_case)
        .size_limit(COMPILED_MAX)
        .dfa_size_limit(CACHE_MAX)
        .build()
        .map_err(|error| {
            // The last line says what is wrong; those before draw where.
            let said = error.to_string();
            let last = said.lines().last().unwrap_or_default();
            last.trim_start_matches("error: ").to_string()
        })
}

/// `text` as a pattern that finds it.
pub fn escape(text: &str) -> String {
    regex::escape(text)
}

impl Query {
    /// A regular expression to look for; `Ok(None)` for an empty one.
    ///
    /// # Errors
    ///
    /// What is wrong with the pattern, in a few words.
    pub fn regex(
        pattern: &str,
        match_case: bool,
        whole_word: bool,
    ) -> Result<Option<Self>, String> {
        if pattern.is_empty() {
            return Ok(None);
        }
        let inner = any_break(pattern);
        // Alone first: the words round it could mend a broken one.
        let mut regex = build(&inner, match_case)?;
        if whole_word {
            regex = build(
                &format!(r"\b{{start-half}}(?:{inner})\b{{end-half}}"),
                match_case,
            )?;
        }
        Ok(Some(Self {
            source: pattern.to_string(),
            match_case,
            whole_word,
            matcher: Matcher::Regex(regex),
        }))
    }
}

/// The group `name` stands for, if the match has it.
fn group<'a>(found: &Captures<'a>, name: &str) -> &'a [u8] {
    let group = match name.parse() {
        Ok(number) => found.get(number),
        Err(_) => found.name(name),
    };
    group.map_or(&[], |m| m.as_bytes())
}

/// `template` with the groups of `found`, `\n` being `newline`.
pub(super) fn expand(template: &str, newline: &str, found: &Captures) -> Vec<u8> {
    let mut out = Vec::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find(['$', '\\']) {
        out.extend_from_slice(&rest.as_bytes()[..at]);
        let mark = rest.as_bytes()[at];
        rest = &rest[at + 1..];
        let next = rest.chars().next();
        let mut taken = next.map_or(0, char::len_utf8);
        match (mark, next) {
            (b'\\', Some('n')) => out.extend_from_slice(newline.as_bytes()),
            (b'\\', Some('t')) => out.push(b'\t'),
            (b'\\', Some('r')) => out.push(b'\r'),
            (b'\\', Some('\\')) => out.push(b'\\'),
            (b'$', Some('$')) => out.push(b'$'),
            (b'$', Some('{')) if rest.contains('}') => {
                let end = rest.find('}').unwrap_or(0);
                out.extend_from_slice(group(found, &rest[1..end]));
                taken = end + 1;
            }
            (b'$', Some(c)) if c.is_ascii_digit() => {
                // Two digits only if there is such a group: `$10` of one
                // group is it, then a 0.
                let two = rest.get(..2).and_then(|d| d.parse::<usize>().ok());
                taken = if two.is_some_and(|n| n < found.len()) {
                    2
                } else {
                    1
                };
                out.extend_from_slice(group(found, &rest[..taken]));
            }
            // Anything else is as typed.
            _ => {
                out.push(mark);
                taken = 0;
            }
        }
        rest = &rest[taken..];
    }
    out.extend_from_slice(rest.as_bytes());
    out
}

#[cfg(test)]
mod tests;
