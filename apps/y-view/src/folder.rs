//! What is listed of a folder, in order.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::PCWSTR;
use y_explorer::list::read::Listing;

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

    fn extension(&self) -> String {
        Path::new(&self.name)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    }
}

/// A listing's time (`FILETIME`: 100 ns since 1601), exactly as the standard
/// library reads it, so that the two compare.
fn system_time(filetime: i64) -> SystemTime {
    const TO_1970: i64 = 116_444_736_000_000_000;
    const PER_SECOND: u64 = 10_000_000;
    let since = filetime.saturating_sub(TO_1970);
    let ticks = since.unsigned_abs();
    let away = Duration::new(ticks / PER_SECOND, (ticks % PER_SECOND) as u32 * 100);
    if since < 0 {
        UNIX_EPOCH - away
    } else {
        UNIX_EPOCH + away
    }
}

/// What `show` asks of a folder's listing, unsorted.
pub fn entries(listing: &Listing, show: Show) -> Vec<Entry> {
    let mut entries = Vec::new();
    for index in 0..listing.len() {
        let about = listing.entry(index);
        let hidden = about.attributes & HIDDEN_OR_SYSTEM != 0;
        if hidden && !show.hidden {
            continue;
        }
        let name = OsString::from_wide(listing.name(index));
        let kind = if about.is_dir() {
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
        let mut entry = Entry::new(name, about.size, system_time(about.modified));
        entry.kind = kind;
        entry.hidden = hidden;
        entries.push(entry);
    }
    entries
}

/// The entry `listing` has for `name`, case ignored, whatever is asked to be
/// shown: a file asked for by name is walked from though it would not be
/// listed. It keeps the name as asked, and counts as a picture.
pub fn named(listing: &Listing, name: &OsStr) -> Option<Entry> {
    let wanted = name.to_string_lossy().to_lowercase();
    let at = (0..listing.len())
        .find(|&at| String::from_utf16_lossy(listing.name(at)).to_lowercase() == wanted)?;
    let about = listing.entry(at);
    let mut entry = Entry::new(name.into(), about.size, system_time(about.modified));
    if about.is_dir() {
        entry.kind = Kind::Folder;
    }
    Some(entry)
}

/// The entry of a file the listing could not tell of: its size and date are
/// not known.
pub fn unlisted(name: &OsStr) -> Entry {
    Entry::new(name.into(), 0, UNIX_EPOCH)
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

    fn entry(name: &str, size: u64, age: u64) -> Entry {
        Entry::new(name.into(), size, UNIX_EPOCH + Duration::from_secs(age))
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
    fn a_listing_time_is_the_one_the_file_system_says() {
        use std::os::windows::fs::MetadataExt;
        let found = std::fs::metadata(env!("CARGO_MANIFEST_DIR")).unwrap();
        let listed = system_time(found.last_write_time() as i64);
        assert_eq!(listed, found.modified().unwrap());
    }

    #[test]
    fn folders_come_first_and_each_mode_lists_its_kinds() {
        const HIDDEN: u32 = 0x2;
        const FOLDER: u32 = 0x10;
        let mut listing = Listing::default();
        for (name, attributes) in [("b.txt", 0), ("a.jpg", 0), ("z", FOLDER), ("h.jpg", HIDDEN)] {
            let name: Vec<u16> = name.encode_utf16().collect();
            listing.push(&name, attributes, 1, 0);
        }
        let names = |kinds, hidden| {
            let mut entries = entries(&listing, Show { kinds, hidden });
            sort(&mut entries, Sort::default());
            entries
                .iter()
                .map(|e| e.name.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Kinds::Pictures, false), ["a.jpg"]);
        assert_eq!(names(Kinds::Pictures, true), ["a.jpg", "h.jpg"]);
        assert_eq!(names(Kinds::Folders, false), ["z", "a.jpg"]);
        assert_eq!(names(Kinds::All, false), ["z", "a.jpg", "b.txt"]);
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
