//! The pictures of a folder, in order.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::SystemTime;

use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::PCWSTR;

use crate::formats;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    #[default]
    Name,
    Date,
    Size,
    Type,
}

impl SortKey {
    /// As written in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Date => "date",
            SortKey::Size => "size",
            SortKey::Type => "type",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

/// A file of the folder.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: OsString,
    pub size: u64,
    pub modified: SystemTime,
    /// `name`, NUL-terminated, for the comparison.
    wide: Vec<u16>,
}

impl Entry {
    pub fn new(name: OsString, size: u64, modified: SystemTime) -> Entry {
        let wide = name.encode_wide().chain([0]).collect();
        Entry {
            name,
            size,
            modified,
            wide,
        }
    }

    /// The entry of a file named by its path, if there is such a file.
    pub fn of(file: &Path) -> Option<Entry> {
        let found = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
        let modified = found.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        Some(Entry::new(file.file_name()?.into(), found.len(), modified))
    }

    fn extension(&self) -> String {
        Path::new(&self.name)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    }
}

/// The pictures in `dir`, unsorted. A file that cannot be asked about is
/// left out.
///
/// # Errors
///
/// The folder cannot be listed.
pub fn read(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for found in std::fs::read_dir(dir)?.flatten() {
        let name = found.file_name();
        if !formats::is_picture(&name) {
            continue;
        }
        // On Windows both come with the listing: no file is opened.
        let Ok(about) = found.metadata() else {
            continue;
        };
        if about.is_file() {
            let modified = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            entries.push(Entry::new(name, about.len(), modified));
        }
    }
    Ok(entries)
}

/// Explorer's order of names: 2 before 10.
fn by_name(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    // SAFETY: both are NUL-terminated.
    let order = unsafe { StrCmpLogicalW(PCWSTR(a.wide.as_ptr()), PCWSTR(b.wide.as_ptr())) };
    order.cmp(&0)
}

pub fn sort(entries: &mut [Entry], sort: Sort) {
    entries.sort_by(|a, b| {
        let order = match sort.key {
            SortKey::Name => std::cmp::Ordering::Equal,
            SortKey::Date => a.modified.cmp(&b.modified),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Type => a.extension().cmp(&b.extension()),
        }
        .then_with(|| by_name(a, b));
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    });
}

/// Where `name` is.
pub fn position(entries: &[Entry], name: &OsStr) -> Option<usize> {
    entries.iter().position(|entry| entry.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn entry(name: &str, size: u64, age: u64) -> Entry {
        let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(age);
        Entry::new(name.into(), size, modified)
    }

    fn sorted(key: SortKey, descending: bool) -> Vec<String> {
        let mut entries = vec![
            entry("b10.jpg", 1, 3),
            entry("b2.png", 3, 2),
            entry("a.jpg", 2, 1),
        ];
        sort(&mut entries, Sort { key, descending });
        entries
            .iter()
            .map(|e| e.name.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn each_key_sorts_and_names_count_numbers() {
        assert_eq!(sorted(SortKey::Name, false), ["a.jpg", "b2.png", "b10.jpg"]);
        assert_eq!(sorted(SortKey::Name, true), ["b10.jpg", "b2.png", "a.jpg"]);
        assert_eq!(sorted(SortKey::Date, false), ["a.jpg", "b2.png", "b10.jpg"]);
        assert_eq!(sorted(SortKey::Size, false), ["b10.jpg", "a.jpg", "b2.png"]);
        assert_eq!(sorted(SortKey::Type, false), ["a.jpg", "b10.jpg", "b2.png"]);
    }
}
