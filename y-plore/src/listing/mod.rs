//! Listing one folder into a compact store (spike S1).
//!
//! See `docs/design/file-explorer.md`, "Listing a folder". Two ways of reading
//! a directory are kept side by side so the spike can compare them:
//!
//! * [`Method::FindFirstFile`]: `FindFirstFileExW` with `FindExInfoBasic`
//!   (no 8.3 name) and `FIND_FIRST_EX_LARGE_FETCH` (bigger kernel buffers).
//!   One entry per `FindNextFileW` call, copied out of the kernel's buffer.
//! * [`Method::HandleInfo`]: the directory opened as a handle and read with
//!   `GetFileInformationByHandleEx(FileFullDirectoryInfo)` into a 64 KB
//!   buffer, many entries per call, walked in place.
//!
//! Both feed the same [`Listing`]: one UTF-16 arena for every name (each one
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
    FIND_FIRST_EX_LARGE_FETCH, FileFullDirectoryInfo, FileFullDirectoryRestartInfo, FindClose,
    FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    GetFileInformationByHandleEx, OPEN_EXISTING, WIN32_FIND_DATAW,
};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::{Error, HRESULT, PCWSTR, Result};

/// Receives (name, attributes, size, modified) for each entry; false stops.
pub type Sink<'a> = &'a mut dyn FnMut(&[u16], u32, u64, i64) -> bool;

/// How a folder is read. See the module documentation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    FindFirstFile,
    HandleInfo,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::FindFirstFile => "FindFirstFileExW",
            Method::HandleInfo => "GetFileInformationByHandleEx",
        }
    }
}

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

    /// Folders first, then by `key`, names in natural order (`file2` before
    /// `file10`, case-insensitive) as `collation` defines it. The order is
    /// rebuilt from all the entries, so a changed hidden-files setting takes
    /// effect here.
    pub fn sort(&mut self, key: SortKey, descending: bool, collation: Collation) {
        let hide = self.hide_hidden;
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
            if folders != Ordering::Equal {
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
pub fn enumerate(dir: &[u16], method: Method, sink: Sink) -> Result<()> {
    match method {
        Method::FindFirstFile => enumerate_find(dir, sink),
        Method::HandleInfo => enumerate_handle(dir, sink),
    }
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

fn enumerate_find(dir: &[u16], sink: Sink) -> Result<()> {
    let mut pattern = extended_path(dir);
    pattern.extend(r"\*".encode_utf16());
    pattern.push(0);

    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: `pattern` is NUL-terminated, `data` is a valid out-buffer.
    let find = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut c_void,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    }?;

    let result = loop {
        let len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name = &data.cFileName[..len];
        if !is_dot(name) {
            let size = ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64;
            let modified = ((data.ftLastWriteTime.dwHighDateTime as i64) << 32)
                | data.ftLastWriteTime.dwLowDateTime as i64;
            if !sink(name, data.dwFileAttributes, size, modified) {
                break Ok(());
            }
        }
        // SAFETY: `find` is open, `data` is a valid out-buffer.
        if let Err(error) = unsafe { FindNextFileW(find, &mut data) } {
            break if error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0) {
                Ok(())
            } else {
                Err(error)
            };
        }
    };
    // SAFETY: opened above, closed once.
    unsafe { FindClose(find) }?;
    result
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
            return if error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0) {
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

/// Lists `dir` into a fresh listing (unsorted), for the benchmark.
pub fn list(dir: &[u16], method: Method) -> Result<Listing> {
    let mut listing = Listing::default();
    enumerate(dir, method, &mut |name, attributes, size, modified| {
        listing.push(name, attributes, size, modified);
        true
    })?;
    Ok(listing)
}

/// An error that says which folder failed.
pub fn describe(error: &Error) -> String {
    format!("{} (0x{:08X})", error.message(), error.code().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut words: Vec<Vec<u16>> = names.iter().map(|n| n.encode_utf16().collect()).collect();
        words.sort_by(|a, b| natural_cmp(a, b));
        words.iter().map(|w| String::from_utf16_lossy(w)).collect()
    }

    #[test]
    fn a_name_is_found_ignoring_case_and_its_row_is_known() {
        let mut listing = Listing::default();
        for name in ["Zed", "alpha", "Beta"] {
            let name: Vec<u16> = name.encode_utf16().collect();
            listing.push(&name, 0, 0, 0);
        }
        listing.sort(SortKey::Name, false, Collation::Fast);
        let index = listing.find_name("ALPHA").unwrap();
        assert_eq!(
            listing.name(index),
            "alpha".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(listing.row_of(index), Some(0));
        assert_eq!(listing.find_name("gamma"), None);
    }

    fn ghost(name: &str, is_dir: bool) -> (String, bool, i32) {
        (name.to_string(), is_dir, 0)
    }

    #[test]
    fn a_deleted_row_is_shown_and_never_given_to_an_action() {
        let mut listing = filled(&["b", "d"]);
        listing.set_ghosts(&[ghost("c", false), ghost("a", false)]);
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(names_of(&listing), ["a", "b", "c", "d"], "among the others");
        let on_disk: Vec<bool> = (0..4).map(|row| listing.disk_row(row).is_some()).collect();
        assert_eq!(on_disk, [false, true, false, true]);
        assert_eq!(listing.ghost_rows(), (2, 2));
        // Its name is free; it can still be selected by it.
        assert_eq!(listing.find_name("A"), None);
        assert!(listing.find_shown_name("A").is_some());
        let prefix: Vec<u16> = "c".encode_utf16().collect();
        assert_eq!(listing.find_prefix(0, &prefix), Some(2), "found by typing");
    }

    #[test]
    fn a_name_on_disk_comes_before_the_deleted_one() {
        let mut listing = filled(&["Same"]);
        listing.set_ghosts(&[ghost("same", false)]);
        assert_eq!(listing.find_shown_name("same"), listing.find_name("same"));
    }

    #[test]
    fn deleted_rows_are_replaced_and_the_others_keep_their_places() {
        let mut listing = filled(&["b", "d"]);
        let before = (listing.find_name("b"), listing.find_name("d"));
        listing.set_filter("a");
        listing.set_ghosts(&[ghost("a1", false), ghost("zz", true)]);
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(names_of(&listing), ["a1"], "through the filter");
        assert_eq!(listing.ghost_rows(), (1, 2));
        listing.set_ghosts(&[ghost("c", false)]);
        listing.sort(SortKey::Name, false, Collation::Fast);
        listing.set_filter("");
        assert_eq!(names_of(&listing), ["b", "c", "d"]);
        assert_eq!((listing.find_name("b"), listing.find_name("d")), before);
        listing.set_ghosts(&[]);
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!((listing.len(), listing.rows()), (2, 2));
        assert_eq!(listing.ghosts().count(), 0);
    }

    #[test]
    fn a_deleted_folder_sorts_with_the_folders() {
        let mut listing = filled(&["a.txt"]);
        listing.set_ghosts(&[ghost("zed", true), ghost("old.txt", false)]);
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(names_of(&listing), ["zed", "a.txt", "old.txt"]);
        let ghosts: Vec<(String, bool)> = listing.ghosts().collect();
        assert_eq!(ghosts, [("zed".into(), true), ("old.txt".into(), false)]);
    }

    #[test]
    fn a_long_shared_prefix_does_not_change_the_order() {
        let p = "amd64_microsoft-windows-shell_31bf3856ad364e35_";
        let names = [
            format!("{p}10.0.1"),
            format!("{p}10.0.10"),
            format!("{p}10.0.2"),
            format!("{p}010.0.2"),
            format!("{p}Zeta"),
            format!("{p}alpha"),
            p.to_string(),
        ];
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let got = sorted(&refs);
        assert_eq!(got[0], p);
        assert_eq!(got[1], format!("{p}10.0.1"));
        assert_eq!(got[2], format!("{p}010.0.2"));
        assert_eq!(got[3], format!("{p}10.0.2"));
        assert_eq!(got[4], format!("{p}10.0.10"));
        assert_eq!(got[5], format!("{p}alpha"));
        assert_eq!(got[6], format!("{p}Zeta"));
    }

    #[test]
    fn digit_runs_compare_by_value() {
        assert_eq!(
            sorted(&["file10", "file2", "file1"]),
            ["file1", "file2", "file10"]
        );
        assert_eq!(sorted(&["a010", "a10", "a9"]), ["a9", "a010", "a10"]);
        assert_eq!(sorted(&["x_019b", "x_19d"]), ["x_019b", "x_19d"]);
        assert_eq!(
            sorted(&["mrt100", "mrt_map", "he-IL", "HealthA"]),
            ["HealthA", "he-IL", "mrt_map", "mrt100"]
        );
    }

    #[test]
    fn case_is_ignored_then_used_as_a_tie_breaker() {
        assert_eq!(sorted(&["b", "A", "a", "B"]), ["A", "a", "B", "b"]);
        assert_eq!(sorted(&["Éa", "éb"]), ["Éa", "éb"]);
    }

    #[test]
    fn type_ahead_finds_the_next_name_from_the_start_row_and_wraps() {
        let mut listing = Listing::default();
        for name in ["Alpha", "beta", "Bravo", "charlie"] {
            let name: Vec<u16> = name.encode_utf16().collect();
            listing.push(&name, 0, 0, 0);
        }
        let find = |start: usize, text: &str| {
            let text: Vec<u16> = text.encode_utf16().collect();
            listing.find_prefix(start, &text)
        };
        assert_eq!(
            find(0, "b"),
            Some(1),
            "case ignored, first match from row 0"
        );
        assert_eq!(find(2, "b"), Some(2), "a match on the start row itself");
        assert_eq!(find(3, "b"), Some(1), "wraps around to the top");
        assert_eq!(find(0, "br"), Some(2));
        assert_eq!(find(0, "x"), None);
        assert_eq!(find(0, ""), None);
    }

    fn names_of(listing: &Listing) -> Vec<String> {
        (0..listing.rows())
            .map(|row| String::from_utf16_lossy(listing.name(listing.row(row).unwrap().0)))
            .collect()
    }

    fn filled(names: &[&str]) -> Listing {
        let mut listing = Listing::default();
        for name in names {
            listing.push(&name.encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
        }
        listing.sort(SortKey::Name, false, Collation::Fast);
        listing
    }

    #[test]
    fn a_filter_keeps_the_names_that_contain_it_in_the_lists_order() {
        let mut listing = filled(&[
            "Report.txt",
            "notes.md",
            "REPORT final.doc",
            "Résumé.pdf",
            "x.rs",
        ]);
        assert_eq!((listing.rows(), listing.total_rows()), (5, 5));
        assert!(listing.set_filter("rep"));
        assert_eq!(
            names_of(&listing),
            ["REPORT final.doc", "Report.txt"],
            "case ignored, order kept"
        );
        assert_eq!((listing.rows(), listing.total_rows()), (2, 5));
        assert!(
            !listing.set_filter("REP"),
            "the same filter: nothing changes"
        );
        assert!(listing.set_filter(".md"));
        assert_eq!(
            names_of(&listing),
            ["notes.md"],
            "anywhere in the name, not only the start"
        );
        assert!(listing.set_filter("é"));
        assert_eq!(names_of(&listing), ["Résumé.pdf"]);
        assert!(listing.set_filter("zzz"));
        assert_eq!((listing.rows(), listing.total_rows()), (0, 5));
        assert!(listing.set_filter(""));
        assert_eq!(
            listing.rows(),
            5,
            "all of them again, nothing sorted or read"
        );
        assert!(listing.filter().is_empty());
    }

    #[test]
    fn a_filter_widens_again_when_the_text_is_shortened() {
        let mut listing = filled(&["abc", "abd", "xbc"]);
        listing.set_filter("abc");
        assert_eq!(listing.rows(), 1);
        listing.set_filter("ab");
        assert_eq!(names_of(&listing), ["abc", "abd"]);
        listing.set_filter("b");
        assert_eq!(listing.rows(), 3);
    }

    #[test]
    fn a_sort_or_new_entries_go_through_the_filter() {
        let mut listing = filled(&["b1", "a1", "a2", "c"]);
        listing.set_filter("1");
        assert_eq!(names_of(&listing), ["a1", "b1"]);
        // Sorted the other way: the filter is a view of the new order.
        listing.sort(SortKey::Name, true, Collation::Fast);
        assert_eq!(names_of(&listing), ["b1", "a1"]);
        assert_eq!(listing.total_rows(), 4);
        // A batch arriving while filtered: only what matches is shown, all are
        // there when the filter goes.
        let mut batch = Listing::default();
        batch.push(&"z1".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
        batch.push(&"z9".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
        listing.append(batch);
        listing.push(&"q1".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
        assert_eq!(
            (listing.rows(), listing.total_rows()),
            (4, 7),
            "z9 does not match"
        );
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(names_of(&listing), ["a1", "b1", "q1", "z1"]);
        listing.set_filter("");
        assert_eq!(listing.rows(), 7);
    }

    #[test]
    fn the_git_sort_follows_the_ranks_given_then_the_names() {
        let mut listing = filled(&["d", "c", "b", "a"]);
        listing.set_ranks(|name, _| match char::from_u32(u32::from(name[0])) {
            Some('c' | 'd') => 0,
            Some('b') => 1,
            _ => 7,
        });
        listing.sort(SortKey::Git, false, Collation::Fast);
        assert_eq!(names_of(&listing), ["c", "d", "b", "a"]);
        listing.sort(SortKey::Git, true, Collation::Fast);
        assert_eq!(names_of(&listing), ["a", "b", "d", "c"]);
        // What came after the ranks has none: last.
        listing.push(&"0".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
        listing.sort(SortKey::Git, false, Collation::Fast);
        assert_eq!(names_of(&listing), ["c", "d", "b", "a", "0"]);
    }

    #[test]
    fn a_filter_never_shows_what_is_hidden() {
        const HIDDEN: u32 = 0x2;
        let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let mut listing = Listing::default();
        listing.set_hide_hidden(true);
        listing.push(&name("keep.txt"), 0, 0, 0);
        listing.push(&name(".keep-secret"), HIDDEN, 0, 0);
        listing.set_filter("keep");
        assert_eq!(listing.rows(), 1);
        assert_eq!(
            listing.total_rows(),
            1,
            "the hidden one is not among the rows"
        );
        listing.set_hide_hidden(false);
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(listing.rows(), 2, "shown, and it matches");
    }

    #[test]
    fn a_star_or_a_question_mark_makes_the_filter_a_pattern_for_the_whole_name() {
        let mut listing = filled(&[
            "notes.md",
            "Notes.MD.bak",
            "readme.md",
            "report 2026.txt",
            "report-final 2026",
            "a.mdx",
            "md",
            "x",
        ]);
        // Without a star: contained, anywhere.
        listing.set_filter(".md");
        assert_eq!(
            names_of(&listing),
            ["a.mdx", "notes.md", "Notes.MD.bak", "readme.md"]
        );
        // With one: the whole name, so `*.md` ends with `.md`.
        listing.set_filter("*.md");
        assert_eq!(names_of(&listing), ["notes.md", "readme.md"]);
        listing.set_filter("*.MD*");
        assert_eq!(
            names_of(&listing),
            ["a.mdx", "notes.md", "Notes.MD.bak", "readme.md"],
            "a star on each side contains"
        );
        listing.set_filter("report*2026*");
        assert_eq!(names_of(&listing), ["report 2026.txt", "report-final 2026"]);
        listing.set_filter("report*2026");
        assert_eq!(
            names_of(&listing),
            ["report-final 2026"],
            "it must end there"
        );
        listing.set_filter("n*");
        assert_eq!(
            names_of(&listing),
            ["notes.md", "Notes.MD.bak"],
            "starts with"
        );
        listing.set_filter("?");
        assert_eq!(
            names_of(&listing),
            ["x"],
            "any one character, the whole name"
        );
        listing.set_filter("m?");
        assert_eq!(names_of(&listing), ["md"]);
        listing.set_filter("*");
        assert_eq!(listing.rows(), 8, "everything");
        listing.set_filter("");
        assert_eq!(listing.rows(), 8);
    }

    #[test]
    fn a_glob_is_matched_whole_with_backtracking_and_case_ignored() {
        let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let folded = |s: &str| s.encode_utf16().map(fold_unit).collect::<Vec<_>>();
        let matches = |text: &str, pattern: &str| glob_folded(&name(text), &folded(pattern));
        assert!(matches("aXbXc", "a*c"));
        assert!(
            matches("abcabc", "*abc"),
            "the first star must give back what it took"
        );
        assert!(matches("mississippi", "m*iss*pi"));
        assert!(!matches("mississippi", "m*iss*pp"));
        assert!(matches("", "*"));
        assert!(matches("", "**"));
        assert!(!matches("", "?"));
        assert!(matches("ÉTÉ", "été"), "case, accents as given");
        assert!(!matches("abc", "ab"), "whole name");
        assert!(!matches("ab", "abc*d"));
        assert!(
            filter_matches(&name("notes.md"), &folded(".md")),
            "no wildcard: contains"
        );
        assert!(!filter_matches(&name("notes.md"), &folded(".m?x")));
    }

    #[test]
    fn the_filter_costs_no_memory_when_it_is_off() {
        let mut listing = filled(&["a", "b"]);
        let before = listing.heap_bytes();
        listing.set_filter("a");
        assert!(
            listing.heap_bytes() > before - 1,
            "the unfiltered order is held while it is on"
        );
        listing.set_filter("");
        listing.shrink();
        assert!(listing.heap_bytes() <= before, "and given back");
    }

    #[test]
    fn hidden_and_system_entries_are_kept_but_not_shown_when_hidden() {
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let mut listing = Listing::default();
        listing.set_hide_hidden(true);
        listing.push(&name("a"), 0, 0, 0);
        listing.push(&name(".git"), HIDDEN, 0, 0);
        let mut batch = Listing::default();
        batch.push(&name("b"), 0, 0, 0);
        batch.push(&name("pagefile.sys"), HIDDEN | SYSTEM, 0, 0);
        listing.append(batch);
        assert_eq!((listing.len(), listing.rows()), (4, 2), "kept, not shown");

        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(listing.rows(), 2);
        assert_eq!(listing.name(listing.row(1).unwrap().0), name("b"));

        listing.set_hide_hidden(false);
        listing.sort(SortKey::Name, false, Collation::Fast);
        assert_eq!(listing.rows(), 4, "shown again, nothing re-read");
        assert_eq!(listing.find_prefix(0, &name(".g")), Some(0));
    }

    #[test]
    fn a_prefix_comes_first() {
        assert_eq!(sorted(&["readme.md", "readme"]), ["readme", "readme.md"]);
    }

    #[test]
    fn the_extended_path_handles_drives_unc_and_slashes() {
        let ext = |p: &str| {
            String::from_utf16_lossy(&extended_path(&p.encode_utf16().collect::<Vec<_>>()))
        };
        assert_eq!(ext("C:/Dev/x/"), r"\\?\C:\Dev\x");
        assert_eq!(ext(r"\\server\share"), r"\\?\UNC\server\share");
        assert_eq!(ext(r"\\?\C:\a"), r"\\?\C:\a");
    }

    #[test]
    fn a_drive_root_lists_with_both_methods() {
        // The system drive: always there, never needs admin to list.
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        for dir in [format!("{drive}\\"), drive.clone()] {
            let dir: Vec<u16> = dir.encode_utf16().collect();
            for method in [Method::FindFirstFile, Method::HandleInfo] {
                let mut count = 0;
                let result = enumerate(&dir, method, &mut |_, _, _, _| {
                    count += 1;
                    true
                });
                assert!(result.is_ok(), "{method:?}: {result:?}");
                assert!(count > 0, "{method:?}: nothing listed");
            }
        }
    }

    #[test]
    fn append_keeps_names_and_order() {
        let mut first = Listing::default();
        first.push(&"b".encode_utf16().collect::<Vec<_>>(), 0, 1, 0);
        let mut second = Listing::default();
        second.push(&"a".encode_utf16().collect::<Vec<_>>(), 0, 2, 0);
        first.append(second);
        first.sort(SortKey::Name, false, Collation::Fast);
        let (index, entry) = first.row(0).unwrap();
        assert_eq!(first.name(index), "a".encode_utf16().collect::<Vec<_>>());
        assert_eq!(entry.size, 2);
    }
}
