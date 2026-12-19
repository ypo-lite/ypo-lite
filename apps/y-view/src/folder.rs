//! What is listed of a folder, in order.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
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

/// What an entry is. Folders come before the files, whatever the sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Picture,
    /// A file no codec is asked about.
    Other,
}

/// Which of a folder's entries are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kinds {
    #[default]
    Pictures,
    Folders,
    All,
}

impl Kinds {
    /// As written in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Kinds::Pictures => "pictures",
            Kinds::Folders => "folders",
            Kinds::All => "all",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Show {
    pub kinds: Kinds,
    /// Hidden and system entries too.
    pub hidden: bool,
}

/// `FILE_ATTRIBUTE_HIDDEN` and `FILE_ATTRIBUTE_SYSTEM`, as y-plore hides both.
const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;

/// A file or folder of the folder listed.
#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    /// Hidden or system, listed because asked for.
    pub hidden: bool,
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
            kind: Kind::Picture,
            hidden: false,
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

/// What `show` asks of `dir`, unsorted. An entry that cannot be asked about
/// is left out.
///
/// # Errors
///
/// The folder cannot be listed.
pub fn read(dir: &Path, show: Show) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for found in std::fs::read_dir(dir)?.flatten() {
        // On Windows all of it comes with the listing: no file is opened.
        let Ok(about) = found.metadata() else {
            continue;
        };
        let hidden = about.file_attributes() & HIDDEN_OR_SYSTEM != 0;
        if hidden && !show.hidden {
            continue;
        }
        let name = found.file_name();
        // A link to a folder is a folder to browse.
        let folder = about.is_dir() || about.is_symlink() && found.path().is_dir();
        let kind = if folder {
            Kind::Folder
        } else if formats::is_picture(&name) {
            Kind::Picture
        } else {
            Kind::Other
        };
        let listed = match show.kinds {
            Kinds::Pictures => kind == Kind::Picture,
            Kinds::Folders => kind != Kind::Other,
            Kinds::All => true,
        };
        if !listed {
            continue;
        }
        let modified = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let mut entry = Entry::new(name, about.len(), modified);
        entry.kind = kind;
        entry.hidden = hidden;
        entries.push(entry);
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
        // Folders first, in the direction asked among themselves.
        let folders = (b.kind == Kind::Folder).cmp(&(a.kind == Kind::Folder));
        let order = match sort.key {
            SortKey::Name => std::cmp::Ordering::Equal,
            SortKey::Date => a.modified.cmp(&b.modified),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Type => a.extension().cmp(&b.extension()),
        }
        .then_with(|| by_name(a, b));
        folders.then(if sort.descending {
            order.reverse()
        } else {
            order
        })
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
    fn folders_come_first_and_each_mode_lists_its_kinds() {
        let dir = std::env::temp_dir().join(format!("y-view-kinds-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("z")).expect("folder");
        std::fs::write(dir.join("a.jpg"), "a").expect("write");
        std::fs::write(dir.join("b.txt"), "b").expect("write");
        let names = |kinds| {
            let show = Show {
                kinds,
                hidden: false,
            };
            let mut entries = read(&dir, show).expect("listed");
            sort(&mut entries, Sort::default());
            entries
                .iter()
                .map(|e| e.name.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Kinds::Pictures), ["a.jpg"]);
        assert_eq!(names(Kinds::Folders), ["z", "a.jpg"]);
        assert_eq!(names(Kinds::All), ["z", "a.jpg", "b.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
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
