//! Listing one folder into a compact store (spike S1).
//!
//! See `docs/design/file-explorer.md`, "Listing a folder". A directory is
//! opened as a handle and read with
//! `GetFileInformationByHandleEx(FileFullDirectoryInfo)` into a 64 KB buffer,
//! many entries per call, walked in place. (Spike S1 also compared
//! `FindFirstFileExW`, one entry per call; it was dropped with the spikes,
//! 2026-12-05.)
//!
//! It feeds a [`Listing`]: one UTF-16 arena for every name (each one
//! NUL-terminated, so a name can be handed to a Win32 call or to a list
//! control without a copy) and a fixed 32-byte [`Entry`] per item. Sorting
//! and filtering only permute [`Listing::order`]; names never move.
pub mod fileicons;
pub mod icons;
pub mod lister;

use std::cmp::Ordering;
use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_FULL_DIR_INFO,
    FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileFullDirectoryInfo, FileFullDirectoryRestartInfo, GetFileInformationByHandleEx,
    OPEN_EXISTING,
};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::{Error, PCWSTR, Result};

/// Receives (name, attributes, size, modified) for each entry; false stops.
pub type Sink<'a> = &'a mut dyn FnMut(&[u16], u32, u64, i64) -> bool;

/// One directory entry. 32 bytes; the name lives in [`Listing`]'s arena.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// `FILETIME` as one number (100 ns since 1601, UTC).
    pub modified: i64,
    pub size: u64,
    /// Start of the name in the arena, in UTF-16 units.
    name_start: u32,
    pub attributes: u32,
    /// Index into the system image list, `-1` until known.
    pub icon: i32,
    /// Length of the name, without its NUL. A path component is at most 255.
    name_len: u16,
    /// **Not on disk**: a row shown for something deleted (git's, G13). No
    /// action on files may take it: see [`Listing::disk_row`].
    pub ghost: bool,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }
}

/// The sort keys a column can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Size,
    /// The git status column: by the ranks given ([`Listing::set_ranks`]),
    /// then by name.
    Git,
}

/// Whether `name` begins with `prefix`, ignoring case (one UTF-16 unit at a
/// time: right for every BMP letter, which is what file names type-ahead on).
pub fn starts_with_ignore_case(name: &[u16], prefix: &[u16]) -> bool {
    name.len() >= prefix.len()
        && name
            .iter()
            .zip(prefix)
            .all(|(&a, &b)| fold_unit(a) == fold_unit(b))
}

/// One UTF-16 unit in lower case (itself if it has no one-unit lower case).
pub fn fold_unit(unit: u16) -> u16 {
    char::from_u32(u32::from(unit))
        .and_then(|c| c.to_lowercase().next())
        .and_then(|c| u16::try_from(u32::from(c)).ok())
        .unwrap_or(unit)
}

/// Whether `name` has `needle` in it, ignoring case. `needle` is already
/// folded unit by unit ([`fold_unit`]); an empty one is in every name.
pub fn contains_folded(name: &[u16], needle: &[u16]) -> bool {
    if needle.len() > name.len() {
        return false;
    }
    (0..=name.len() - needle.len()).any(|start| {
        name[start..]
            .iter()
            .zip(needle)
            .all(|(&a, &b)| fold_unit(a) == b)
    })
}

const STAR: u16 = b'*' as u16;
const QUESTION: u16 = b'?' as u16;

/// Whether the whole of `name` is what the glob `pattern` describes, ignoring
/// case: `*` is any run of characters (none too), `?` any one. `pattern` is
/// already folded ([`fold_unit`]). A character is a UTF-16 unit, so `?` takes
/// half of an emoji; file names are rarely those.
pub fn glob_folded(name: &[u16], pattern: &[u16]) -> bool {
    let (mut n, mut p) = (0, 0);
    // Where the last `*` is in the pattern and how much of the name it took.
    let (mut star, mut taken) = (None, 0);
    while n < name.len() {
        if p < pattern.len() && pattern[p] == STAR {
            star = Some(p);
            taken = n;
            p += 1;
        } else if p < pattern.len() && (pattern[p] == QUESTION || pattern[p] == fold_unit(name[n]))
        {
            n += 1;
            p += 1;
        } else if let Some(at) = star {
            // The last `*` takes one more character, and we try again.
            p = at + 1;
            taken += 1;
            n = taken;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&unit| unit == STAR)
}

/// What the type-to-filter shows (D9): a text with a `*` or a `?` is a glob
/// the whole name must match (`*.md` is the names that end with `.md`), any
/// other text is a piece the name must contain (`.md` is the names that have
/// it anywhere). `needle` is folded.
pub fn filter_matches(name: &[u16], needle: &[u16]) -> bool {
    if needle.iter().any(|&unit| unit == STAR || unit == QUESTION) {
        glob_folded(name, needle)
    } else {
        contains_folded(name, needle)
    }
}

/// How names compare.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Collation {
    /// `StrCmpLogicalW`, exactly Explorer's order (locale-aware), and slow:
    /// a call into shlwapi per comparison.
    Shell,
    /// [`natural_cmp`]: digit runs by value, simple case folding, in Rust.
    /// Can differ from Explorer on accents and punctuation.
    Fast,
}

/// Whether two UTF-16 names are the same letters, case ignored.
fn eq_ignore_case(a: &[u16], b: &[u16]) -> bool {
    if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y) {
        return true;
    }
    let fold = |s: &[u16]| -> Vec<char> {
        char::decode_utf16(s.iter().copied())
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .flat_map(char::to_lowercase)
            .collect()
    };
    fold(a) == fold(b)
}

/// Natural order on UTF-16 names, close to Explorer's (`StrCmpLogicalW`):
///
/// * runs of ASCII digits compare by value (`2` < `10`); leading zeros only
///   break a tie at the very end (`019b` < `19d`, as in Explorer);
/// * hyphens and apostrophes are skipped (Explorer's "word sort": `he-IL`
///   sorts as `heIL`);
/// * symbols before digits before letters (`mrt_map` < `mrt100`);
/// * letters case-insensitively (`char::to_lowercase` beyond ASCII);
/// * last, plain code-unit order, so the order is total.
///
/// No allocation; accents and non-ASCII punctuation may still differ from
/// Explorer's locale-aware order.
pub fn natural_cmp(a: &[u16], b: &[u16]) -> Ordering {
    let ignored = |c: u16| c == b'-' as u16 || c == b'\'' as u16;
    let digit = |c: u16| (b'0' as u16..=b'9' as u16).contains(&c);
    let rank = |c: u16| -> u32 {
        if digit(c) {
            0x1_0000 | c as u32
        } else if c < 0x80 && !(c as u8).is_ascii_alphabetic() {
            c as u32
        } else if c < 0x80 {
            0x2_0000 | (c as u8).to_ascii_lowercase() as u32
        } else {
            let folded = char::from_u32(c as u32)
                .and_then(|ch| ch.to_lowercase().next())
                .map_or(c as u32, |ch| ch as u32);
            0x2_0000 | folded
        }
    };

    // Fast path: names in a folder often share a long prefix
    // (`amd64_microsoft-windows-...`). Skip what is identical code unit for
    // code unit; the walk below would only reach the same position, having
    // ranked every character on the way. Identical text leaves `zeros_tie`
    // unchanged and skips the same ignored characters on both sides. Back up
    // to the start of a digit run, so a run is always compared whole.
    let mut common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while common > 0 && digit(a[common - 1]) {
        common -= 1;
    }
    let (mut i, mut j) = (common, common);
    let mut zeros_tie = Ordering::Equal;
    loop {
        while i < a.len() && ignored(a[i]) {
            i += 1;
        }
        while j < b.len() && ignored(b[j]) {
            j += 1;
        }
        if i == a.len() || j == b.len() {
            break;
        }
        if digit(a[i]) && digit(b[j]) {
            let (start_a, start_b) = (i, j);
            while i < a.len() && a[i] == b'0' as u16 {
                i += 1;
            }
            while j < b.len() && b[j] == b'0' as u16 {
                j += 1;
            }
            let (zeros_a, zeros_b) = (i - start_a, j - start_b);
            let (value_a, value_b) = (i, j);
            while i < a.len() && digit(a[i]) {
                i += 1;
            }
            while j < b.len() && digit(b[j]) {
                j += 1;
            }
            let (run_a, run_b) = (&a[value_a..i], &b[value_b..j]);
            let ordering = run_a.len().cmp(&run_b.len()).then_with(|| run_a.cmp(run_b));
            if ordering != Ordering::Equal {
                return ordering;
            }
            if zeros_tie == Ordering::Equal {
                zeros_tie = zeros_b.cmp(&zeros_a);
            }
            continue;
        }
        let ordering = rank(a[i]).cmp(&rank(b[j]));
        if ordering != Ordering::Equal {
            return ordering;
        }
        i += 1;
        j += 1;
    }
    let rest = |s: &[u16], from: usize| s[from..].iter().filter(|&&c| !ignored(c)).count();
    rest(a, i)
        .cmp(&rest(b, j))
        .then(zeros_tie)
        .then_with(|| a.cmp(b))
}

/// Whether entry `index`'s name has the folded `needle` in it.
fn name_in(names: &[u16], entries: &[Entry], index: u32, needle: &[u16]) -> bool {
    let entry = &entries[index as usize];
    let start = entry.name_start as usize;
    filter_matches(&names[start..start + usize::from(entry.name_len)], needle)
}

/// One folder's entries.
#[derive(Default)]
pub struct Listing {
    names: Vec<u16>,
    entries: Vec<Entry>,
    /// Display order: indices into the entries, those shown only.
    pub order: Vec<u32>,
    /// Hidden and system entries are kept but not shown (not in `order`).
    hide_hidden: bool,
    /// Folders are sorted among the files instead of before them. Off (folders
    /// first) by default.
    mixed: bool,
    /// The type-to-filter text (D9), folded: only the names that contain it
    /// are in `order`. Empty: no filter.
    filter: Vec<u16>,
    /// While a filter is on: the display order without it, so that typing
    /// (or clearing) never sorts again.
    unfiltered: Option<Vec<u32>>,
    /// What [`SortKey::Git`] sorts by, for each entry: the lowest first.
    /// Empty when no sort asked for it; an entry without one comes last.
    ranks: Vec<u8>,
}

const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;

impl Listing {
    /// How many entries were read, shown or not. What a list view shows is
    /// [`rows`](Self::rows).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// How many rows are shown: the entries, less the hidden ones when they
    /// are hidden.
    pub fn rows(&self) -> usize {
        self.order.len()
    }

    /// How many rows there would be without the filter (the same as
    /// [`rows`](Self::rows) when none is on).
    pub fn total_rows(&self) -> usize {
        self.unfiltered.as_ref().map_or(self.order.len(), Vec::len)
    }

    /// Shows only the names that contain `text`, case ignored (plain, not
    /// fuzzy); empty shows them all again. The order is the one the list
    /// has, nothing is sorted. True if what is shown may have changed.
    pub fn set_filter(&mut self, text: &str) -> bool {
        let folded: Vec<u16> = text.encode_utf16().map(fold_unit).collect();
        if folded == self.filter {
            return false;
        }
        self.filter = folded;
        if self.filter.is_empty() {
            if let Some(all) = self.unfiltered.take() {
                self.order = all;
            }
            return true;
        }
        let all = self
            .unfiltered
            .get_or_insert_with(|| std::mem::take(&mut self.order));
        let (names, entries, needle) = (&self.names, &self.entries, &self.filter);
        self.order = all
            .iter()
            .copied()
            .filter(|&index| name_in(names, entries, index, needle))
            .collect();
        true
    }

    /// The text being filtered on, folded; empty when there is no filter.
    pub fn filter(&self) -> &[u16] {
        &self.filter
    }

    /// Entry `index` is shown unless the filter leaves it out: in the order
    /// it was pushed (a sort puts it right).
    fn admit(&mut self, index: u32) {
        if let Some(all) = &mut self.unfiltered {
            all.push(index);
        }
        if self.filter.is_empty() || name_in(&self.names, &self.entries, index, &self.filter) {
            self.order.push(index);
        }
    }

    /// Hides (or shows) the hidden and system entries from the next
    /// [`sort`](Self::sort) on, and from what is pushed or appended now.
    pub fn set_hide_hidden(&mut self, hide: bool) {
        self.hide_hidden = hide;
    }

    /// Lists the folders before the files (the default), or among them, from
    /// the next [`sort`](Self::sort) on.
    pub fn set_folders_first(&mut self, first: bool) {
        self.mixed = !first;
    }

    fn shown(&self, entry: &Entry) -> bool {
        !(self.hide_hidden && entry.attributes & HIDDEN_OR_SYSTEM != 0)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entry(&self, index: usize) -> &Entry {
        &self.entries[index]
    }

    pub fn entry_mut(&mut self, index: usize) -> &mut Entry {
        &mut self.entries[index]
    }

    /// The entry shown at display position `row`.
    pub fn row(&self, row: usize) -> Option<(usize, &Entry)> {
        let index = *self.order.get(row)? as usize;
        Some((index, &self.entries[index]))
    }

    /// The name, without its NUL.
    pub fn name(&self, index: usize) -> &[u16] {
        let entry = &self.entries[index];
        let start = entry.name_start as usize;
        &self.names[start..start + entry.name_len as usize]
    }

    /// The entry **on disk** (hidden ones too) called `name`, case ignored:
    /// what decides whether a new name is taken.
    pub fn find_name(&self, name: &str) -> Option<usize> {
        let wanted: Vec<u16> = name.encode_utf16().collect();
        (0..self.entries.len())
            .find(|&index| !self.entries[index].ghost && eq_ignore_case(self.name(index), &wanted))
    }

    /// The entry called `name`, case ignored, one on disk before a deleted
    /// one: what to select.
    pub fn find_shown_name(&self, name: &str) -> Option<usize> {
        let wanted: Vec<u16> = name.encode_utf16().collect();
        // The deleted ones come after those on disk.
        (0..self.entries.len()).find(|&index| eq_ignore_case(self.name(index), &wanted))
    }

    /// The entry at display position `row` **if it is on disk**: what any
    /// action on a file must ask, rather than [`row`](Self::row).
    pub fn disk_row(&self, row: usize) -> Option<(usize, &Entry)> {
        self.row(row).filter(|(_, entry)| !entry.ghost)
    }

    /// The deleted entries: their names, and whether each is a folder.
    pub fn ghosts(&self) -> impl Iterator<Item = (String, bool)> + '_ {
        (0..self.entries.len())
            .filter(|&index| self.entries[index].ghost)
            .map(|index| {
                let name = String::from_utf16_lossy(self.name(index));
                (name, self.entries[index].is_dir())
            })
    }

    /// How many rows are of deleted entries, shown and without the filter.
    pub fn ghost_rows(&self) -> (usize, usize) {
        let count = |order: &[u32]| {
            order
                .iter()
                .filter(|&&index| self.entries[index as usize].ghost)
                .count()
        };
        let shown = count(&self.order);
        (shown, self.unfiltered.as_deref().map_or(shown, count))
    }

    /// Takes the deleted entries away and adds `ghosts` (name, whether a
    /// folder, icon) in their place, after those on disk, whose places do not
    /// change. **The order must be sorted again after.** Only once the folder
    /// is read: nothing may be appended after them.
    pub fn set_ghosts(&mut self, ghosts: &[(String, bool, i32)]) {
        if let Some(first) = self.entries.iter().position(|entry| entry.ghost) {
            self.names.truncate(self.entries[first].name_start as usize);
            self.entries.truncate(first);
            let kept = |&index: &u32| (index as usize) < first;
            self.order.retain(kept);
            if let Some(all) = &mut self.unfiltered {
                all.retain(kept);
            }
            self.ranks.truncate(first);
        }
        for (name, is_dir, icon) in ghosts {
            let name: Vec<u16> = name.encode_utf16().collect();
            let attributes = if *is_dir {
                FILE_ATTRIBUTE_DIRECTORY.0
            } else {
                0
            };
            self.push(&name, attributes, 0, 0);
            if let Some(entry) = self.entries.last_mut() {
                entry.ghost = true;
                entry.icon = *icon;
            }
        }
    }

    /// The display row showing entry `index`, if it is shown.
    pub fn row_of(&self, index: usize) -> Option<usize> {
        self.order.iter().position(|&i| i as usize == index)
    }

    /// Type-ahead: the first display row, from `start` on and wrapping
    /// around, whose name begins with `prefix` (case ignored). What a list
    /// view asks for (`LVN_ODFINDITEM`) when the user types in an owner-data
    /// list, which cannot search by itself.
    pub fn find_prefix(&self, start: usize, prefix: &[u16]) -> Option<usize> {
        let count = self.rows();
        if count == 0 || prefix.is_empty() {
            return None;
        }
        (0..count).map(|step| (start + step) % count).find(|&row| {
            self.row(row)
                .is_some_and(|(index, _)| starts_with_ignore_case(self.name(index), prefix))
        })
    }

    /// The name as a NUL-terminated string that stays valid as long as the
    /// listing is neither changed nor dropped.
    pub fn name_ptr(&self, index: usize) -> PCWSTR {
        PCWSTR(self.names[self.entries[index].name_start as usize..].as_ptr())
    }

    pub fn push(&mut self, name: &[u16], attributes: u32, size: u64, modified: i64) {
        let name_start = self.names.len() as u32;
        self.names.extend_from_slice(name);
        self.names.push(0);
        let entry = Entry {
            modified,
            size,
            name_start,
            attributes,
            icon: -1,
            name_len: name.len() as u16,
            ghost: false,
        };
        let visible = self.shown(&entry);
        let index = self.entries.len() as u32;
        self.entries.push(entry);
        if visible {
            self.admit(index);
        }
    }

    /// Moves every entry of `other` to the end of this listing, in its order
    /// (leaving out the hidden ones, if they are hidden here).
    pub fn append(&mut self, other: Listing) {
        let offset = self.names.len() as u32;
        let base = self.entries.len() as u32;
        let shown: Vec<u32> = other
            .order
            .iter()
            .copied()
            .filter(|&index| self.shown(&other.entries[index as usize]))
            .map(|index| index + base)
            .collect();
        self.names.extend_from_slice(&other.names);
        self.entries
            .extend(other.entries.into_iter().map(|mut entry| {
                entry.name_start += offset;
                entry
            }));
        for index in shown {
            self.admit(index);
        }
    }

    /// Gives every entry the rank [`SortKey::Git`] sorts by, from its name.
    /// `rank` is told each name, and whether it is a folder **on disk**.
    pub fn set_ranks(&mut self, mut rank: impl FnMut(&[u16], bool) -> u8) {
        self.ranks = (0..self.entries.len())
            .map(|index| {
                let entry = &self.entries[index];
                rank(self.name(index), entry.is_dir() && !entry.ghost)
            })
            .collect();
    }

    /// Folders first (unless [`set_folders_first`](Self::set_folders_first)
    /// turned it off), then by `key`, names in natural order (`file2` before
    /// `file10`, case-insensitive) as `collation` defines it. The order is
    /// rebuilt from all the entries, so a changed hidden-files setting takes
    /// effect here.
    pub fn sort(&mut self, key: SortKey, descending: bool, collation: Collation) {
        let hide = self.hide_hidden;
        let mixed = self.mixed;
        let all = &self.entries;
        self.order.clear();
        self.order
            .extend((0..all.len() as u32).filter(|&index| {
                !(hide && all[index as usize].attributes & HIDDEN_OR_SYSTEM != 0)
            }));
        let entries = &self.entries;
        let names = &self.names;
        let ranks = &self.ranks;
        let rank_of = |index: u32| ranks.get(index as usize).copied().unwrap_or(u8::MAX);
        let name_of =
            |index: u32| PCWSTR(names[entries[index as usize].name_start as usize..].as_ptr());
        let slice_of = |index: u32| {
            let entry = &entries[index as usize];
            let start = entry.name_start as usize;
            &names[start..start + entry.name_len as usize]
        };
        let by_name = |a: u32, b: u32| match collation {
            // SAFETY: both pointers are NUL-terminated names inside `names`.
            Collation::Shell => unsafe { StrCmpLogicalW(name_of(a), name_of(b)) }.cmp(&0),
            Collation::Fast => natural_cmp(slice_of(a), slice_of(b)),
        };
        self.order.sort_by(|&a, &b| {
            let (ea, eb) = (&entries[a as usize], &entries[b as usize]);
            let folders = eb.is_dir().cmp(&ea.is_dir());
            if !mixed && folders != Ordering::Equal {
                return folders;
            }
            let ordering = match key {
                SortKey::Name => by_name(a, b),
                SortKey::Modified => ea.modified.cmp(&eb.modified).then_with(|| by_name(a, b)),
                SortKey::Size => ea.size.cmp(&eb.size).then_with(|| by_name(a, b)),
                SortKey::Git => rank_of(a).cmp(&rank_of(b)).then_with(|| by_name(a, b)),
            };
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        });
        // The filter is a view of the order just made.
        if self.filter.is_empty() {
            self.unfiltered = None;
        } else {
            let (names, entries, needle) = (&self.names, &self.entries, &self.filter);
            let all = self.order.clone();
            self.order
                .retain(|&index| name_in(names, entries, index, needle));
            self.unfiltered = Some(all);
        }
    }

    /// The baseline [`sort`](Self::sort) is measured against: folders first,
    /// then plain UTF-16 code-unit order.
    pub fn sort_ordinal(&mut self) {
        let entries = &self.entries;
        let names = &self.names;
        let name = |index: u32| {
            let entry = &entries[index as usize];
            let start = entry.name_start as usize;
            &names[start..start + entry.name_len as usize]
        };
        self.order.sort_by(|&a, &b| {
            let (ea, eb) = (&entries[a as usize], &entries[b as usize]);
            eb.is_dir()
                .cmp(&ea.is_dir())
                .then_with(|| name(a).cmp(name(b)))
        });
    }

    /// Gives back the spare capacity growth left behind.
    pub fn shrink(&mut self) {
        self.names.shrink_to_fit();
        self.entries.shrink_to_fit();
        self.order.shrink_to_fit();
        if let Some(all) = &mut self.unfiltered {
            all.shrink_to_fit();
        }
    }

    /// Heap bytes held: the arena, the records and the order.
    pub fn heap_bytes(&self) -> usize {
        self.names.capacity() * 2
            + self.entries.capacity() * size_of::<Entry>()
            + self.order.capacity() * 4
            + self.ranks.capacity()
            + self.unfiltered.as_ref().map_or(0, |all| all.capacity() * 4)
    }
}

/// Reads `dir` (a NUL-free UTF-16 path, without a trailing separator) and
/// calls `sink` for every entry but `.` and `..`, with (name, attributes,
/// size, modified). Returns early, with `Ok`, as soon as `sink` returns false.
pub fn enumerate(dir: &[u16], sink: Sink) -> Result<()> {
    enumerate_handle(dir, sink)
}

fn is_dot(name: &[u16]) -> bool {
    name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16]
}

/// `\\?\` + the path, so long paths work; UNC paths become `\\?\UNC\...`.
pub fn extended_path(dir: &[u16]) -> Vec<u16> {
    // `\\?\` turns path normalisation off: separators must already be `\`.
    let text: Vec<u16> = dir
        .iter()
        .map(|&c| if c == b'/' as u16 { b'\\' as u16 } else { c })
        .collect();
    let starts = |prefix: &str| text.starts_with(&prefix.encode_utf16().collect::<Vec<_>>());
    let mut out: Vec<u16> = Vec::with_capacity(text.len() + 10);
    if starts(r"\\?\") {
        out.extend_from_slice(&text);
    } else if starts(r"\\") {
        out.extend(r"\\?\UNC\".encode_utf16());
        out.extend_from_slice(&text[2..]);
    } else {
        out.extend(r"\\?\".encode_utf16());
        out.extend_from_slice(&text);
    }
    while out.last() == Some(&(b'\\' as u16)) {
        out.pop();
    }
    out
}

/// 64 KB: the largest buffer a directory query over SMB accepts in one go.
const BUFFER_BYTES: usize = 64 * 1024;

fn enumerate_handle(dir: &[u16], sink: Sink) -> Result<()> {
    let mut path = extended_path(dir);
    // A drive root keeps its separator: `\\?\C:` is the volume itself
    // (opening it needs admin rights), `\\?\C:\` its root folder.
    if path.last() == Some(&(b':' as u16)) {
        path.push(b'\\' as u16);
    }
    path.push(0);
    // SAFETY: `path` is NUL-terminated.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }?;
    let result = read_handle(handle, sink);
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(handle) }?;
    result
}

fn read_handle(handle: HANDLE, sink: Sink) -> Result<()> {
    // u64 elements: the records need 8-byte alignment.
    let mut buffer = vec![0u64; BUFFER_BYTES / 8];
    let mut class = FileFullDirectoryRestartInfo;
    loop {
        // SAFETY: the buffer is valid for its size.
        let read = unsafe {
            GetFileInformationByHandleEx(
                handle,
                class,
                buffer.as_mut_ptr() as *mut c_void,
                BUFFER_BYTES as u32,
            )
        };
        if let Err(error) = read {
            return if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                Ok(())
            } else {
                Err(error)
            };
        }
        class = FileFullDirectoryInfo;

        let base = buffer.as_ptr() as *const u8;
        let mut offset = 0usize;
        loop {
            // SAFETY: the system wrote a chain of records into the buffer,
            // each one starting at the previous one's `NextEntryOffset`.
            let info = unsafe { &*(base.add(offset) as *const FILE_FULL_DIR_INFO) };
            let len = info.FileNameLength as usize / 2;
            // SAFETY: the name runs `FileNameLength` bytes from `FileName`.
            let name = unsafe { std::slice::from_raw_parts(info.FileName.as_ptr(), len) };
            if !is_dot(name)
                && !sink(
                    name,
                    info.FileAttributes,
                    info.EndOfFile as u64,
                    info.LastWriteTime,
                )
            {
                return Ok(());
            }
            if info.NextEntryOffset == 0 {
                break;
            }
            offset += info.NextEntryOffset as usize;
        }
    }
}

/// An error that says which folder failed.
pub fn describe(error: &Error) -> String {
    format!("{} (0x{:08X})", error.message(), error.code().0)
}

#[cfg(test)]
mod tests;
