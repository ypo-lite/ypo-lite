//! `file:line:column` from the command line, as compilers and searches write
//! a place. No window.

use std::ffi::OsString;
use std::path::PathBuf;

/// The file `argument` names, and the line and column (from 1) asked for. An
/// argument that is a file's own name is that file, whatever it ends with.
pub(crate) fn read(
    argument: OsString,
    is_file: impl Fn(&str) -> bool,
) -> (PathBuf, Option<(u64, usize)>) {
    let place = argument
        .to_str()
        .filter(|text| !is_file(text))
        .and_then(split)
        .filter(|(file, _, _)| is_file(file));
    match place {
        Some((file, line, column)) => (PathBuf::from(file), Some((line, column))),
        None => (PathBuf::from(argument), None),
    }
}

/// `"a.rs:12:5"` as the name, 12 and 5; a colon at the end is left out, and
/// the column may be.
fn split(text: &str) -> Option<(&str, u64, usize)> {
    let text = text.strip_suffix(':').unwrap_or(text);
    let (rest, last) = number(text)?;
    match number(rest) {
        Some((file, line)) => Some((file, line.max(1), usize::try_from(last.max(1)).ok()?)),
        None => Some((rest, last.max(1), 1)),
    }
}

/// What is before the last colon, and the number after it.
fn number(text: &str) -> Option<(&str, u64)> {
    let (rest, digits) = text.rsplit_once(':')?;
    let all = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    (all && !rest.is_empty()).then(|| digits.parse().ok().map(|n| (rest, n)))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_and_a_column_follow_a_file_that_exists() {
        let files = [r"C:\a.rs", "odd:3"];
        let read = |text: &str| {
            let (path, place) = read(text.into(), |f| files.contains(&f));
            (path.display().to_string(), place)
        };
        assert_eq!(read(r"C:\a.rs"), (r"C:\a.rs".into(), None));
        assert_eq!(read(r"C:\a.rs:12"), (r"C:\a.rs".into(), Some((12, 1))));
        assert_eq!(read(r"C:\a.rs:12:5:"), (r"C:\a.rs".into(), Some((12, 5))));
        assert_eq!(read("odd:3"), ("odd:3".into(), None));
        assert_eq!(
            read(r"C:\b.rs:12"),
            (r"C:\b.rs:12".into(), None),
            "no such file"
        );
    }
}
