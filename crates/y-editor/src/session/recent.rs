//! The files opened and closed lately, the latest first: one path to a line,
//! beside the sessions. Read when it is shown and written at each change, so
//! nothing of it is held, and two windows share it.

use std::io;
use std::path::{Path, PathBuf};

use crate::session;

pub(crate) fn file() -> PathBuf {
    crate::config::state_path("recent.txt")
}

pub(crate) fn load(file: &Path) -> Vec<PathBuf> {
    let written = std::fs::read_to_string(file).unwrap_or_default();
    written
        .lines()
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Puts `path` first, `most` being kept.
pub(crate) fn put_first(
    list: &mut Vec<PathBuf>,
    path: &Path,
    most: usize,
    same: impl Fn(&Path) -> bool,
) {
    list.retain(|p| !same(p));
    list.insert(0, path.to_path_buf());
    list.truncate(most);
}

/// Writes `list`; an empty one leaves no file.
pub(crate) fn save(file: &Path, list: &[PathBuf]) -> io::Result<()> {
    if list.is_empty() {
        return match std::fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let lines: String = list.iter().map(|p| format!("{}\n", p.display())).collect();
    session::put(file, lines.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_first_once_and_the_oldest_goes() {
        let mut list = Vec::new();
        for name in ["a", "b", "c", "a", "d"] {
            put_first(&mut list, Path::new(name), 3, |p| p == Path::new(name));
        }
        assert_eq!(list, ["d", "a", "c"].map(PathBuf::from));
    }
}
