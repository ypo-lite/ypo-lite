//! A file's difference as `git diff` writes it, one column: its lines, each
//! with its numbers on the two sides. Git computes; this only reads. No
//! window.

/// The most lines kept of a difference, and the most characters of one.
const MOST: usize = 5000;
const LONGEST: usize = 500;
/// The most bytes kept for patches.
const RAW: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `@@ -1,3 +1,4 @@ fn name`: what follows is from further on.
    Hunk,
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    /// Its number before and after, from 1.
    pub old: Option<u64>,
    pub new: Option<u64>,
    /// Without its sign; a hunk's line whole.
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    pub lines: Vec<Line>,
    pub added: usize,
    pub removed: usize,
    /// Git does not show the lines of this file.
    pub binary: bool,
    /// There was more than is kept.
    pub cut: bool,
    /// What git wrote, for a part of it to be applied ([`crate::patch`]);
    /// empty when it is cut or large.
    pub raw: Vec<u8>,
}

/// The diff of one file.
pub fn parse(output: &[u8]) -> Diff {
    let mut diff = Diff::default();
    // The next line's numbers; `None` until the first hunk.
    let mut at: Option<(u64, u64)> = None;
    for bytes in output.split(|&b| b == b'\n') {
        let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        let (sign, rest) = match bytes.split_first() {
            Some((&sign, rest)) => (sign, rest),
            None => continue,
        };
        let (kind, old, new, text) = match (at, sign) {
            (_, b'@') => {
                let Some(numbers) = starts(bytes) else {
                    continue;
                };
                at = Some(numbers);
                (Kind::Hunk, None, None, bytes)
            }
            (None, _) => {
                diff.binary |= bytes.starts_with(b"Binary files ");
                continue;
            }
            (Some((old, new)), b' ') => {
                at = Some((old + 1, new + 1));
                (Kind::Context, Some(old), Some(new), rest)
            }
            (Some((old, new)), b'-') => {
                at = Some((old + 1, new));
                diff.removed += 1;
                (Kind::Removed, Some(old), None, rest)
            }
            (Some((old, new)), b'+') => {
                at = Some((old, new + 1));
                diff.added += 1;
                (Kind::Added, None, Some(new), rest)
            }
            // `\ No newline at end of file`.
            _ => continue,
        };
        if diff.lines.len() >= MOST {
            diff.cut = true;
            break;
        }
        let text = String::from_utf8_lossy(text)
            .chars()
            .take(LONGEST)
            .collect();
        diff.lines.push(Line {
            kind,
            old,
            new,
            text,
        });
    }
    if !diff.cut && output.len() <= RAW {
        diff.raw = output.to_vec();
    }
    diff
}

/// Where a hunk's two sides start: `@@ -a,b +c,d @@`.
fn starts(line: &[u8]) -> Option<(u64, u64)> {
    let text = String::from_utf8_lossy(line.strip_prefix(b"@@ -")?);
    let (old, rest) = text.split_once(" +")?;
    let number = |range: &str| {
        let end = range.find([',', ' ']).unwrap_or(range.len());
        range[..end].parse().ok()
    };
    Some((number(old)?, number(rest)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_has_its_numbers_on_its_sides() {
        let diff = parse(
            b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3,2 +3,3 @@ fn a\n keep\r\n-gone\n+new\n+more\n\\ No newline at end of file\n",
        );
        let numbers: Vec<_> = diff.lines.iter().map(|l| (l.kind, l.old, l.new)).collect();
        assert_eq!(
            numbers,
            [
                (Kind::Hunk, None, None),
                (Kind::Context, Some(3), Some(3)),
                (Kind::Removed, Some(4), None),
                (Kind::Added, None, Some(4)),
                (Kind::Added, None, Some(5)),
            ]
        );
        assert_eq!((diff.added, diff.removed), (2, 1));
        assert_eq!(diff.lines[1].text, "keep");
    }

    #[test]
    fn a_binary_file_has_no_lines() {
        let diff = parse(b"diff --git a/x b/x\nBinary files a/x and b/x differ\n");
        assert!(diff.binary && diff.lines.is_empty());
    }
}
