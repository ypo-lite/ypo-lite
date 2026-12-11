//! Where the bookmarks of each file are kept from one run to the next: a small
//! file beside the settings, one line per file, `offsets <tab> path`, the file
//! last changed first. No window.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "y-dit-bookmarks.txt";
/// The most files remembered.
const MOST: usize = 500;

pub fn path() -> PathBuf {
    crate::config::path().with_file_name(FILE_NAME)
}

/// The file a line is of, and its offsets as written.
fn split(line: &str) -> Option<(&str, &str)> {
    line.split_once('\t').map(|(offsets, file)| (file, offsets))
}

/// Whether two paths as written name one file.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The offsets `text` keeps for `file`.
fn offsets_in(text: &str, file: &str) -> Vec<u64> {
    text.lines()
        .filter_map(split)
        .find(|(of, _)| same(of, file))
        .map(|(_, offsets)| offsets.split(',').filter_map(|o| o.parse().ok()).collect())
        .unwrap_or_default()
}

/// `text` with `offsets` for `file`, or without it if there are none.
fn with(text: &str, file: &str, offsets: &[u64]) -> String {
    let mut lines = Vec::new();
    if !offsets.is_empty() {
        let offsets: Vec<String> = offsets.iter().map(u64::to_string).collect();
        lines.push(format!("{}\t{file}", offsets.join(",")));
    }
    let others = text.lines().filter(|line| split(line).is_some_and(|(of, _)| !same(of, file)));
    lines.extend(others.map(str::to_string));
    lines.truncate(MOST);
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// The bookmarks `store` keeps for `file`.
pub fn load(store: &Path, file: &Path) -> Vec<u64> {
    fs::read_to_string(store).map_or_else(|_| Vec::new(), |t| offsets_in(&t, &file.to_string_lossy()))
}

/// Keeps `offsets` for `file` in `store`, which is written only if that
/// changes it.
///
/// # Errors
///
/// The store cannot be read or written.
pub fn keep(store: &Path, file: &Path, offsets: &[u64]) -> io::Result<()> {
    let old = match fs::read_to_string(store) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let file = file.to_string_lossy();
    if offsets_in(&old, &file) == offsets {
        return Ok(());
    }
    if let Some(folder) = store.parent() {
        fs::create_dir_all(folder)?;
    }
    // Whole or not at all.
    let draft = store.with_extension("tmp");
    fs::write(&draft, with(&old, &file, offsets))?;
    fs::rename(&draft, store)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_offsets_are_put_first_replaced_and_removed() {
        let text = with("", r"C:\a.txt", &[4, 9]);
        let text = with(&text, r"C:\b.txt", &[1]);
        assert_eq!(text, "1\tC:\\b.txt\n4,9\tC:\\a.txt\n");
        assert_eq!(offsets_in(&text, r"c:\A.TXT"), [4, 9]);
        let text = with(&text, r"C:\A.txt", &[7]);
        assert_eq!(text, "7\tC:\\A.txt\n1\tC:\\b.txt\n");
        assert_eq!(with(&text, r"C:\b.txt", &[]), "7\tC:\\A.txt\n");
    }
}
