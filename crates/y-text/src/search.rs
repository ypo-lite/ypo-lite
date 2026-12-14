//! Looking for text in a text of any size: a window at a time, never whole.
//!
//! A [`Query`] is plain text or (feature `regex`) a regular expression, with
//! or without the case and whole words. The matches of a range are those found
//! from its start, one after the other, without overlapping: what "3 of 12"
//! counts and what *Replace all* replaces.
//!
//! Every search may take long on a big text: it is meant for a worker, and
//! stops when `cancel` is set (it then answers `None`).

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::text::TextSource;

#[cfg(feature = "regex")]
mod regex;
#[cfg(feature = "regex")]
pub use self::regex::escape;

/// The bytes looked through at a time.
const CHUNK: u64 = 256 * 1024;
/// The bytes around a window that tell whether a match is a whole word.
const CONTEXT: u64 = 4;
/// A match of a regular expression longer than this is not one.
pub const REGEX_MATCH_MAX: u64 = 64 * 1024;
/// *Replace all* does not write more than this.
const REPLACED_MAX: usize = 64 << 20;

/// What is looked for.
#[derive(Clone, Debug)]
pub struct Query {
    /// As it was typed.
    source: String,
    match_case: bool,
    whole_word: bool,
    matcher: Matcher,
}

impl PartialEq for Query {
    fn eq(&self, other: &Self) -> bool {
        (
            &self.source,
            self.match_case,
            self.whole_word,
            self.is_regex(),
        ) == (
            &other.source,
            other.match_case,
            other.whole_word,
            other.is_regex(),
        )
    }
}

impl Eq for Query {}

#[derive(Clone, Debug)]
enum Matcher {
    Plain {
        /// The text, in lower case if the case does not matter.
        needle: String,
        chars: Vec<char>,
        /// The bytes a match can start with.
        leads: [u8; 2],
    },
    #[cfg(feature = "regex")]
    Regex(::regex::bytes::Regex),
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn lead_byte(c: char) -> u8 {
    c.encode_utf8(&mut [0; 4]).as_bytes()[0]
}

/// The character that starts at `at`, and its length. `None` for bytes that
/// are not UTF-8.
fn char_at(bytes: &[u8], at: usize) -> Option<(char, usize)> {
    let len = match *bytes.get(at)? {
        0..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => return None,
    };
    let text = std::str::from_utf8(bytes.get(at..at + len)?).ok()?;
    text.chars().next().map(|c| (c, len))
}

/// Whether the character that ends at `at` is part of a word.
fn word_before(bytes: &[u8], at: usize) -> bool {
    let mut start = at;
    while start > 0 && at - start < 4 {
        start -= 1;
        if bytes[start] & 0xC0 != 0x80 {
            break;
        }
    }
    start < at && char_at(bytes, start).is_some_and(|(c, _)| is_word(c))
}

fn word_after(bytes: &[u8], at: usize) -> bool {
    char_at(bytes, at).is_some_and(|(c, _)| is_word(c))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Query {
    /// `None` for an empty text.
    pub fn new(text: &str, match_case: bool, whole_word: bool) -> Option<Self> {
        let needle: String = if match_case {
            text.to_string()
        } else {
            text.chars().map(fold).collect()
        };
        let first = needle.chars().next()?;
        let upper = if match_case {
            first
        } else {
            first.to_uppercase().next().unwrap_or(first)
        };
        Some(Self {
            source: text.to_string(),
            match_case,
            whole_word,
            matcher: Matcher::Plain {
                chars: needle.chars().collect(),
                leads: [lead_byte(first), lead_byte(upper)],
                needle,
            },
        })
    }

    /// Whether it is a regular expression: its matches may hold line breaks,
    /// be empty, and each have its own replacement.
    pub fn is_regex(&self) -> bool {
        !matches!(self.matcher, Matcher::Plain { .. })
    }

    /// The most bytes a match can take.
    fn span(&self) -> u64 {
        match &self.matcher {
            Matcher::Plain { chars, .. } => chars.len() as u64 * 4,
            #[cfg(feature = "regex")]
            Matcher::Regex(_) => REGEX_MATCH_MAX,
        }
    }

    /// The first match that starts in `[from, to)` of `bytes`. What is before
    /// `from` is still read, for what the match must follow.
    fn next_in(&self, bytes: &[u8], from: usize, to: usize) -> Option<(usize, usize)> {
        match &self.matcher {
            Matcher::Plain {
                needle,
                chars,
                leads,
            } => {
                let mut at = from;
                let to = to.min(bytes.len());
                while at < to {
                    at += bytes[at..to]
                        .iter()
                        .position(|&b| b == leads[0] || b == leads[1])?;
                    if let Some(end) = self.plain_at(needle, chars, bytes, at) {
                        return Some((at, end));
                    }
                    at += 1;
                }
                None
            }
            #[cfg(feature = "regex")]
            Matcher::Regex(regex) => {
                if from > bytes.len() {
                    return None;
                }
                let found = regex.find_at(bytes, from)?;
                (found.start() < to).then_some((found.start(), found.end()))
            }
        }
    }

    /// Where the plain match that starts at `at` ends.
    fn plain_at(&self, needle: &str, chars: &[char], bytes: &[u8], at: usize) -> Option<usize> {
        let end = if self.match_case {
            let needle = needle.as_bytes();
            bytes[at..]
                .starts_with(needle)
                .then_some(at + needle.len())?
        } else {
            let mut end = at;
            for &wanted in chars {
                let (c, len) = char_at(bytes, end)?;
                if fold(c) != wanted {
                    return None;
                }
                end += len;
            }
            end
        };
        let whole = !self.whole_word || (!word_before(bytes, at) && !word_after(bytes, end));
        whole.then_some(end)
    }

    /// The matches of `bytes` (a line shown), one after the other; the empty
    /// ones have nothing to mark.
    pub fn matches_in(&self, bytes: &[u8]) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut from = 0;
        while let Some((start, end)) = self.next_in(bytes, from, bytes.len()) {
            if end > start {
                found.push((start, end));
            }
            from = end.max(start + 1);
        }
        found
    }

    /// What goes in place of the match at `at` of `bytes`: `with` as it is,
    /// or for a regular expression with its groups and `newline` for `\n`.
    #[cfg_attr(not(feature = "regex"), allow(unused_variables))]
    fn replacement(&self, bytes: &[u8], at: usize, (with, newline): (&str, &str)) -> Vec<u8> {
        match &self.matcher {
            Matcher::Plain { .. } => with.as_bytes().to_vec(),
            #[cfg(feature = "regex")]
            Matcher::Regex(regex) => match regex.captures_at(bytes, at) {
                Some(found) => self::regex::expand(with, newline, &found),
                None => Vec::new(),
            },
        }
    }

    /// The replacement of the match `[start, end)` of `text`; `None` if it is
    /// not there any more.
    pub fn replacement_for<S: TextSource + ?Sized>(
        &self,
        text: &mut S,
        (start, end): (u64, u64),
        with: (&str, &str),
    ) -> Option<Vec<u8>> {
        let base = start.saturating_sub(CONTEXT);
        let bytes = text.read(base, (start - base + self.span() + CONTEXT) as usize);
        let at = (start - base) as usize;
        let (found, after) = self.next_in(&bytes, at, at + 1)?;
        (found == at && base + after as u64 == end).then(|| self.replacement(&bytes, at, with))
    }
}

/// Hands `found` the matches that start in `[from, stop)` and end by `hi`,
/// with the bytes read and where in them each starts, until it breaks. An
/// empty match at the very end of the text is one of a `stop` there. `None` if
/// cancelled.
fn walk<S: TextSource + ?Sized>(
    text: &mut S,
    query: &Query,
    (from, stop, hi): (u64, u64, u64),
    cancel: &AtomicBool,
    mut found: impl FnMut(u64, u64, &[u8], usize) -> ControlFlow<()>,
) -> Option<()> {
    let len = text.len();
    let hi = hi.min(len);
    let stop = stop.min(hi);
    let (mut at, mut next) = (from, from);
    // Where the match before ended: an empty one there is not another.
    let mut last_end = None;
    while at < stop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let end = (at + CHUNK).min(stop);
        let base = at.saturating_sub(CONTEXT);
        let want = end + query.span() + CONTEXT - base;
        let bytes = text.read(base, want as usize);
        if bytes.is_empty() {
            break;
        }
        let mut here = (next.max(at) - base) as usize;
        let limit = (end - base) as usize + usize::from(end == len);
        while let Some((start, after)) = query.next_in(&bytes, here, limit) {
            let (first, last) = (base + start as u64, base + after as u64);
            let empty = start == after;
            here = after.max(start + 1);
            if empty && last_end == Some(first) {
                continue;
            }
            // Out of the range, or too long to be one.
            if last > hi || last - first > query.span() {
                if query.is_regex() {
                    // Passed over whole: its tail is not a match either.
                    next = last;
                } else {
                    here = start + 1;
                }
                continue;
            }
            next = last + u64::from(empty);
            last_end = Some(last);
            if found(first, last, &bytes, start).is_break() {
                return Some(());
            }
        }
        at = end;
    }
    Some(())
}

/// The first match of `[lo, hi)` that starts at `from` or after, else (round
/// again) the first of the range. The inner `None`: there is none.
pub fn find_next<S: TextSource + ?Sized>(
    text: &mut S,
    query: &Query,
    (lo, hi): (u64, u64),
    from: u64,
    cancel: &AtomicBool,
) -> Option<Option<(u64, u64)>> {
    let from = from.clamp(lo, hi);
    for start in [from, lo] {
        let mut first = None;
        walk(text, query, (start, hi, hi), cancel, |a, b, _, _| {
            first = Some((a, b));
            ControlFlow::Break(())
        })?;
        if first.is_some() {
            return Some(first);
        }
    }
    Some(None)
}

/// The last match of `[lo, hi)` that starts before `before`, else the last of
/// the range.
pub fn find_previous<S: TextSource + ?Sized>(
    text: &mut S,
    query: &Query,
    (lo, hi): (u64, u64),
    before: u64,
    cancel: &AtomicBool,
) -> Option<Option<(u64, u64)>> {
    let hi = hi.min(text.len());
    // A regular expression is read from a little before: a match that starts
    // there must not leave its tail to be found.
    let lookback = if query.is_regex() { query.span() } else { 0 };
    for (top, again) in [(before.clamp(lo, hi), false), (hi, true)] {
        let mut stop = top;
        while stop > lo {
            let from = stop.saturating_sub(CHUNK).max(lo);
            let mut last = None;
            let range = (from.saturating_sub(lookback).max(lo), stop, hi);
            walk(text, query, range, cancel, |a, b, _, _| {
                if a >= from && (a < stop || again) {
                    last = Some((a, b));
                }
                ControlFlow::Continue(())
            })?;
            if last.is_some() {
                return Some(last);
            }
            stop = from;
        }
    }
    Some(None)
}

/// How many matches `[lo, hi)` has, and which one (from 1) starts at `at`.
pub fn count<S: TextSource + ?Sized>(
    text: &mut S,
    query: &Query,
    (lo, hi): (u64, u64),
    at: u64,
    cancel: &AtomicBool,
) -> Option<(u64, u64)> {
    let (mut before, mut total) = (0, 0);
    walk(text, query, (lo, hi, hi), cancel, |start, _, _, _| {
        total += 1;
        before += u64::from(start < at);
        ControlFlow::Continue(())
    })?;
    Some((before + 1, total))
}

/// A match and the line breaks between the one before it and it (0 for the
/// first): what [`crate::buffer::Buffer::replace_all`] takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub start: u64,
    pub end: u64,
    pub breaks_before: u64,
}

fn breaks<S: TextSource + ?Sized>(
    text: &mut S,
    mut from: u64,
    to: u64,
    cancel: &AtomicBool,
) -> Option<u64> {
    let mut found = 0;
    while from < to {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let bytes = text.read(from, (to - from).min(CHUNK) as usize);
        if bytes.is_empty() {
            break;
        }
        found += bytes.iter().filter(|&&b| b == b'\n').count() as u64;
        from += bytes.len() as u64;
    }
    Some(found)
}

/// Every match of `[lo, hi)`. The inner `None`: there are more than `limit`.
pub fn all<S: TextSource + ?Sized>(
    text: &mut S,
    query: &Query,
    (lo, hi): (u64, u64),
    limit: usize,
    cancel: &AtomicBool,
) -> Option<Option<Vec<Match>>> {
    let mut found = Vec::new();
    walk(text, query, (lo, hi, hi), cancel, |start, end, _, _| {
        found.push(Match {
            start,
            end,
            breaks_before: 0,
        });
        if found.len() > limit {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })?;
    if found.len() > limit {
        return Some(None);
    }
    for i in 1..found.len() {
        found[i].breaks_before = breaks(text, found[i - 1].end, found[i].start, cancel)?;
    }
    Some(Some(found))
}

/// Every match of `[lo, hi)` with what goes in its place (`with` and the
/// text's line break): what [`crate::buffer::Buffer::replace_each`] takes. The
/// inner `None`: more than `limit` of them, or too much to write.
#[allow(clippy::type_complexity)]
pub fn replacements<S: TextSource + ?Sized>(
    text: &mut S,
    query: &Query,
    (lo, hi): (u64, u64),
    with: (&str, &str),
    limit: usize,
    cancel: &AtomicBool,
) -> Option<Option<Vec<(u64, u64, Vec<u8>)>>> {
    let mut found = Vec::new();
    let (mut written, mut over) = (0, false);
    walk(
        text,
        query,
        (lo, hi, hi),
        cancel,
        |start, end, bytes, at| {
            let new = query.replacement(bytes, at, with);
            written += new.len();
            over = found.len() >= limit || written > REPLACED_MAX;
            if over {
                return ControlFlow::Break(());
            }
            found.push((start, end, new));
            ControlFlow::Continue(())
        },
    )?;
    Some((!over).then_some(found))
}

/// The start of line `number` (from 1); of the last line if there are fewer.
pub fn line_start<S: TextSource + ?Sized>(
    text: &mut S,
    number: u64,
    cancel: &AtomicBool,
) -> Option<u64> {
    let (mut at, mut line, mut start) = (0, 1, 0);
    while line < number {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let bytes = text.read(at, CHUNK as usize);
        if bytes.is_empty() {
            break;
        }
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'\n' {
                line += 1;
                start = at + i as u64 + 1;
                if line == number {
                    break;
                }
            }
        }
        at += bytes.len() as u64;
    }
    Some(start)
}

#[cfg(test)]
mod tests;
