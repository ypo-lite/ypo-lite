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
}

/// Whether `name` begins with `prefix`, ignoring case (one UTF-16 unit at a
/// time: right for every BMP letter, which is what file names type-ahead on).
pub fn starts_with_ignore_case(name: &[u16], prefix: &[u16]) -> bool {
    fn fold(unit: u16) -> u16 {
        char::from_u32(u32::from(unit))
            .and_then(|c| c.to_lowercase().next())
            .and_then(|c| u16::try_from(u32::from(c)).ok())
            .unwrap_or(unit)
    }
    name.len() >= prefix.len() && name.iter().zip(prefix).all(|(&a, &b)| fold(a) == fold(b))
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

    let (mut i, mut j) = (0, 0);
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

/// One folder's entries.
#[derive(Default)]
pub struct Listing {
    names: Vec<u16>,
    entries: Vec<Entry>,
    /// Display order: indices into the entries.
    pub order: Vec<u32>,
}

impl Listing {
    pub fn len(&self) -> usize {
        self.entries.len()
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

    /// Type-ahead: the first display row, from `start` on and wrapping
    /// around, whose name begins with `prefix` (case ignored). What a list
    /// view asks for (`LVN_ODFINDITEM`) when the user types in an owner-data
    /// list, which cannot search by itself.
    pub fn find_prefix(&self, start: usize, prefix: &[u16]) -> Option<usize> {
        let count = self.len();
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
        self.order.push(self.entries.len() as u32);
        self.entries.push(Entry {
            modified,
            size,
            name_start,
            attributes,
            icon: -1,
            name_len: name.len() as u16,
        });
    }

    /// Moves every entry of `other` to the end of this listing, in its order.
    pub fn append(&mut self, other: Listing) {
        let offset = self.names.len() as u32;
        let base = self.entries.len() as u32;
        self.names.extend_from_slice(&other.names);
        self.entries
            .extend(other.entries.into_iter().map(|mut entry| {
                entry.name_start += offset;
                entry
            }));
        self.order
            .extend(other.order.into_iter().map(|index| index + base));
    }

    /// Folders first, then by `key`, names in natural order (`file2` before
    /// `file10`, case-insensitive) as `collation` defines it.
    pub fn sort(&mut self, key: SortKey, descending: bool, collation: Collation) {
        let entries = &self.entries;
        let names = &self.names;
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
            };
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        });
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
    }

    /// Heap bytes held: the arena, the records and the order.
    pub fn heap_bytes(&self) -> usize {
        self.names.capacity() * 2
            + self.entries.capacity() * size_of::<Entry>()
            + self.order.capacity() * 4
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
        assert_eq!(find(0, "b"), Some(1), "case ignored, first match from row 0");
        assert_eq!(find(2, "b"), Some(2), "a match on the start row itself");
        assert_eq!(find(3, "b"), Some(1), "wraps around to the top");
        assert_eq!(find(0, "br"), Some(2));
        assert_eq!(find(0, "x"), None);
        assert_eq!(find(0, ""), None);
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
