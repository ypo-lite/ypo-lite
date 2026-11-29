//! The sort, with the setting of **where folders go** (the design's "Where
//! folders go"). No window: unit tested.
//!
//! Spike limit: names are compared in lower case, without the app's natural
//! sort.

use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Type,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Folders {
    /// Before the files in both directions.
    First,
    /// Before the files ascending, after them descending.
    WithSort,
    /// Among the files.
    Mixed,
}

impl Folders {
    pub const ALL: [Folders; 3] = [Folders::First, Folders::WithSort, Folders::Mixed];

    pub fn name(self) -> &'static str {
        match self {
            Folders::First => "Folders always first",
            Folders::WithSort => "Folders follow the sort",
            Folders::Mixed => "Folders among the files",
        }
    }
}

/// What sorting needs of a row.
pub struct SortRow {
    /// In lower case.
    pub name: String,
    pub extension: String,
    pub folder: bool,
    pub modified: i64,
    pub size: u64,
}

fn by_key(a: &SortRow, b: &SortRow, key: SortKey) -> Ordering {
    let first = match key {
        SortKey::Name => Ordering::Equal,
        SortKey::Modified => a.modified.cmp(&b.modified),
        SortKey::Type => a.extension.cmp(&b.extension),
        SortKey::Size => a.size.cmp(&b.size),
    };
    first.then_with(|| a.name.cmp(&b.name))
}

/// The rows' numbers in the order wanted.
pub fn sorted(rows: &[SortRow], key: SortKey, descending: bool, folders: Folders) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let turned = |ordering: Ordering| {
        if descending {
            ordering.reverse()
        } else {
            ordering
        }
    };
    order.sort_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        let apart = b.folder.cmp(&a.folder);
        match folders {
            Folders::First => apart.then_with(|| turned(by_key(a, b, key))),
            Folders::WithSort => turned(apart.then_with(|| by_key(a, b, key))),
            Folders::Mixed => turned(by_key(a, b, key)),
        }
    });
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<SortRow> {
        [
            ("b.rs", false, 3),
            ("dir", true, 2),
            ("a.rs", false, 1),
            ("old", true, 0),
        ]
        .into_iter()
        .map(|(name, folder, modified)| SortRow {
            name: name.to_string(),
            extension: String::new(),
            folder,
            modified,
            size: 0,
        })
        .collect()
    }

    fn names(folders: Folders, descending: bool) -> Vec<String> {
        let rows = rows();
        sorted(&rows, SortKey::Modified, descending, folders)
            .into_iter()
            .map(|at| rows[at].name.clone())
            .collect()
    }

    #[test]
    fn folders_first_stay_first_in_both_directions() {
        assert_eq!(names(Folders::First, false), ["old", "dir", "a.rs", "b.rs"]);
        assert_eq!(names(Folders::First, true), ["dir", "old", "b.rs", "a.rs"]);
    }

    #[test]
    fn folders_that_follow_the_sort_come_last_when_descending() {
        assert_eq!(
            names(Folders::WithSort, false),
            ["old", "dir", "a.rs", "b.rs"]
        );
        // What the screenshot of Explorer shows: files, then folders.
        assert_eq!(
            names(Folders::WithSort, true),
            ["b.rs", "a.rs", "dir", "old"]
        );
    }

    #[test]
    fn mixed_folders_are_where_the_key_puts_them() {
        assert_eq!(names(Folders::Mixed, true), ["b.rs", "dir", "a.rs", "old"]);
    }
}
