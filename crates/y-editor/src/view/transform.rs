//! What the line commands make of a run of text. Bytes in, bytes out: no view,
//! no buffer. A line's break goes with its place, not with its content, so a
//! last line without one stays without.

use std::collections::HashSet;

/// A rewrite of whole lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rewrite {
    /// The lines in the order of their bytes.
    Sort,
    /// The first of each line that is there more than once.
    Unique,
    /// Without the blanks at the ends of the lines.
    Trim,
    /// Every tab as the spaces it is shown as.
    TabsToSpaces,
    /// The indent of each line in tabs, what is left in spaces.
    SpacesToTabs,
    /// One line, a space where each break was.
    Join,
}

/// A line: what it says, and its break (none for a last line).
fn lines(text: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    text.split_inclusive(|&b| b == b'\n').map(|line| {
        let breaks = if line.ends_with(b"\r\n") {
            2
        } else {
            usize::from(line.ends_with(b"\n"))
        };
        line.split_at(line.len() - breaks)
    })
}

fn is_blank(b: &u8) -> bool {
    *b == b' ' || *b == b'\t'
}

fn trim_end(line: &[u8]) -> &[u8] {
    &line[..line.len() - line.iter().rev().take_while(|b| is_blank(b)).count()]
}

fn trim_start(line: &[u8]) -> &[u8] {
    &line[line.iter().take_while(|b| is_blank(b)).count()..]
}

/// `text` rewritten; `tab` is the cells a tab takes.
pub(super) fn rewrite(how: Rewrite, text: &[u8], tab: usize) -> Vec<u8> {
    match how {
        Rewrite::Sort => sorted(text),
        Rewrite::Unique => unique(text),
        Rewrite::Join => joined(text),
        Rewrite::Trim => per_line(text, |line, out| out.extend_from_slice(trim_end(line))),
        Rewrite::TabsToSpaces => per_line(text, |line, out| {
            for &b in line {
                match b {
                    b'\t' => out.extend(std::iter::repeat_n(b' ', tab)),
                    _ => out.push(b),
                }
            }
        }),
        Rewrite::SpacesToTabs => per_line(text, |line, out| {
            let rest = trim_start(line);
            let indent = &line[..line.len() - rest.len()];
            let cells: usize = indent
                .iter()
                .map(|&b| if b == b'\t' { tab } else { 1 })
                .sum();
            out.extend(std::iter::repeat_n(b'\t', cells / tab));
            out.extend(std::iter::repeat_n(b' ', cells % tab));
            out.extend_from_slice(rest);
        }),
    }
}

fn per_line(text: &[u8], change: impl Fn(&[u8], &mut Vec<u8>)) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for (line, breaks) in lines(text) {
        change(line, &mut out);
        out.extend_from_slice(breaks);
    }
    out
}

fn sorted(text: &[u8]) -> Vec<u8> {
    let (mut contents, breaks): (Vec<_>, Vec<_>) = lines(text).unzip();
    contents.sort_unstable();
    contents
        .into_iter()
        .zip(breaks)
        .flat_map(|(line, breaks)| [line, breaks])
        .flatten()
        .copied()
        .collect()
}

fn unique(text: &[u8]) -> Vec<u8> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(text.len());
    let mut last_break = 0;
    for (line, breaks) in lines(text) {
        if seen.insert(line) {
            out.extend_from_slice(line);
            out.extend_from_slice(breaks);
            last_break = breaks.len();
        }
    }
    // The text ends as it did: without a break if it had none.
    if !text.ends_with(b"\n") {
        out.truncate(out.len() - last_break);
    }
    out
}

fn joined(text: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(text.len());
    let mut all = lines(text).peekable();
    let mut first = true;
    while let Some((line, breaks)) = all.next() {
        let line = if first { line } else { trim_start(line) };
        let line = if all.peek().is_some() {
            trim_end(line)
        } else {
            line
        };
        if !out.is_empty() && !line.is_empty() {
            out.push(b' ');
        }
        out.extend_from_slice(line);
        first = false;
        if all.peek().is_none() {
            out.extend_from_slice(breaks);
        }
    }
    out
}

/// `text` in upper or lower case; what is not UTF-8 is left as it is.
pub(super) fn cased(text: &[u8], upper: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for chunk in text.utf8_chunks() {
        let valid = chunk.valid();
        let changed = if upper {
            valid.to_uppercase()
        } else {
            valid.to_lowercase()
        };
        out.extend_from_slice(changed.as_bytes());
        out.extend_from_slice(chunk.invalid());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(how: Rewrite, text: &str) -> String {
        String::from_utf8(rewrite(how, text.as_bytes(), 4)).expect("UTF-8")
    }

    #[test]
    fn sorting_and_removing_duplicates_keep_the_end_of_the_text() {
        assert_eq!(run(Rewrite::Sort, "b\r\nc\r\na"), "a\r\nb\r\nc");
        assert_eq!(run(Rewrite::Sort, "b\na\n"), "a\nb\n");
        assert_eq!(run(Rewrite::Unique, "a\nb\na\nb"), "a\nb");
        assert_eq!(run(Rewrite::Unique, "a\na\n"), "a\n");
    }

    #[test]
    fn blanks_are_trimmed_and_converted() {
        assert_eq!(run(Rewrite::Trim, "a \t\r\n  \nb "), "a\r\n\nb");
        assert_eq!(run(Rewrite::TabsToSpaces, "\ta\tb\n"), "    a    b\n");
        assert_eq!(
            run(Rewrite::SpacesToTabs, "      a    b\n  \tc"),
            "\t  a    b\n\t  c",
            "only the indent"
        );
    }

    #[test]
    fn joined_lines_have_one_space_between_them() {
        assert_eq!(
            run(Rewrite::Join, "  one  \n   two\n\n three \n"),
            "  one two three \n"
        );
        assert_eq!(run(Rewrite::Join, "\nx"), "x");
    }

    #[test]
    fn case_leaves_stray_bytes_alone() {
        assert_eq!(cased(b"ab\xFF\xC3\xA9", true), b"AB\xFF\xC3\x89");
        assert_eq!(cased(b"ABC", false), b"abc");
    }
}
