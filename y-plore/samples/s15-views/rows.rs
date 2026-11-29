//! The rows shown: a real folder, **read only**, or made-up ones to reach any
//! count.
//!
//! Spike limits: the folder is read on the UI thread, once, at start; names
//! are ordered without the app's natural sort.

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use y_plore::icons::IconIndex;

/// `FILETIME` ticks in a day.
pub const DAY: i64 = 864_000_000_000;

pub struct Row {
    /// NUL-terminated, for the control.
    pub name: Vec<u16>,
    pub folder: bool,
    pub size: u64,
    /// A `FILETIME`; 0: unknown.
    pub modified: i64,
    /// In the system image list, by type.
    pub icon: i32,
}

impl Row {
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.name[..self.name.len() - 1])
    }

    /// The extension in lower case; empty for a folder or without one.
    pub fn extension(&self) -> String {
        if self.folder {
            return String::new();
        }
        let text = self.text();
        match text.rfind('.') {
            Some(dot) if dot > 0 => text[dot + 1..].to_lowercase(),
            _ => String::new(),
        }
    }
}

fn row(lookup: &mut IconIndex, name: &str, folder: bool, size: u64, modified: i64) -> Row {
    let units: Vec<u16> = name.encode_utf16().collect();
    let attributes = if folder {
        FILE_ATTRIBUTE_DIRECTORY.0
    } else {
        FILE_ATTRIBUTE_NORMAL.0
    };
    let icon = lookup.index(&[], &units, attributes);
    Row {
        name: units.into_iter().chain(Some(0)).collect(),
        folder,
        size,
        modified,
        icon,
    }
}

/// Folders first, then by name.
fn sort(rows: &mut [Row]) {
    rows.sort_by_cached_key(|row| (!row.folder, row.text().to_lowercase()));
}

/// What `folder` holds. Nothing is opened: the times and sizes are the
/// directory's own.
pub fn of_folder(folder: &str) -> std::io::Result<Vec<Row>> {
    use std::os::windows::fs::MetadataExt;
    let mut lookup = IconIndex::new(false);
    let mut rows = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let Ok(entry) = entry else { continue };
        let Ok(data) = entry.metadata() else { continue };
        let is_folder = data.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        let size = if is_folder { 0 } else { data.file_size() };
        let name = entry.file_name().to_string_lossy().into_owned();
        let modified = data.last_write_time() as i64;
        rows.push(row(&mut lookup, &name, is_folder, size, modified));
    }
    sort(&mut rows);
    Ok(rows)
}

/// `count` rows with a spread of names, types, sizes and ages; `now` is a
/// `FILETIME`. One in twenty is a folder.
pub fn made_up(count: usize, now: i64) -> Vec<Row> {
    const WORDS: [&str; 12] = [
        "alpha",
        "budget",
        "crate",
        "delta",
        "engine",
        "frame",
        "gamma",
        "holiday",
        "index",
        "journal",
        "kernel",
        "a much longer name that has to wrap or be cut somewhere",
    ];
    const TYPES: [&str; 8] = ["rs", "md", "txt", "png", "jpg", "pdf", "zip", "exe"];
    const AGES: [i64; 10] = [0, 1, 2, 5, 9, 20, 40, 100, 400, 2000];
    let mut lookup = IconIndex::new(false);
    let mut rows: Vec<Row> = (0..count)
        .map(|at| {
            let folder = at % 20 == 0;
            let word = WORDS[at % WORDS.len()];
            let name = if folder {
                format!("{word} {at:06}")
            } else {
                format!("{word} {at:06}.{}", TYPES[at / 3 % TYPES.len()])
            };
            let size = if folder {
                0
            } else {
                [0u64, 900, 40_000, 3_000_000, 200_000_000, 2_000_000_000][at / 7 % 6]
            };
            let modified = now - AGES[at / 11 % AGES.len()] * DAY;
            row(&mut lookup, &name, folder, size, modified)
        })
        .collect();
    sort(&mut rows);
    rows
}
