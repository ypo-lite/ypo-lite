//! The go-to box's completion: splitting what was typed into a folder and a
//! fragment, listing that folder's subfolders, and ranking them against the
//! fragment. No UI here; see `docs/design/file-explorer.md`, "Getting to a
//! folder fast".

use std::cmp::Ordering;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesExW, GetFileExInfoStandard, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows::core::{PCWSTR, Result};

use crate::list::read::{self, natural_cmp};

const DIRECTORY: u32 = 0x10;
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
/// The most file names a [`FileNames`] collects before it only counts.
const COLLECTED: usize = 10_000;

/// What the box holds, split at its last separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The folder whose subfolders are suggested, absolute, ending with `\`.
    pub base: String,
    /// What is typed after it: the filter.
    pub fragment: String,
}

/// Expands `~` (the user profile, at the start) and `%NAME%` variables.
pub fn expand(text: &str) -> String {
    let mut text = text.replace('/', "\\");
    if (text == "~" || text.starts_with("~\\"))
        && let Ok(home) = std::env::var("USERPROFILE")
    {
        text = format!("{home}{}", &text[1..]);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match std::env::var(&after[..end]) {
                Ok(value) => {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                }
                Err(_) => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether `path` is absolute: `X:…` or `\\…`.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
        || path.starts_with("\\\\")
}

/// `current` with exactly one trailing `\`.
fn with_separator(current: &str) -> String {
    format!("{}\\", current.trim_end_matches('\\'))
}

/// Splits the box's text. Text without a separator is relative to
/// `current`; `X:` alone means the root of that drive.
pub fn split(text: &str, current: &str) -> Split {
    let text = expand(text);
    let bytes = text.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Split {
            base: format!("{text}\\"),
            fragment: String::new(),
        };
    }
    match text.rfind('\\') {
        Some(cut) => {
            let (base, fragment) = text.split_at(cut + 1);
            let base = if is_absolute(base) {
                base.to_string()
            } else {
                format!("{}{base}", with_separator(current))
            };
            Split {
                base,
                fragment: fragment.to_string(),
            }
        }
        None => Split {
            base: with_separator(current),
            fragment: text,
        },
    }
}

/// The folder above `base` (which ends with `\`), also ending with `\`;
/// `None` at a drive root or a share root.
pub fn parent(base: &str) -> Option<String> {
    let trimmed = base.trim_end_matches('\\');
    let cut = trimmed.rfind('\\')?;
    let parent = &trimmed[..=cut];
    // `\\server\` is no folder: a share root has no parent here.
    if parent.len() <= 2 || (parent.starts_with("\\\\") && parent[2..].matches('\\').count() < 2) {
        return None;
    }
    Some(parent.to_string())
}

/// The longest text all `names` begin with (case ignored), spelt as in the
/// first name: what Tab completes when several folders match, as a terminal
/// does. Empty for no names.
pub fn common_prefix(names: &[&str]) -> String {
    let Some((first, rest)) = names.split_first() else {
        return String::new();
    };
    let mut length = first.chars().count();
    for name in rest {
        length = first
            .chars()
            .zip(name.chars())
            .take(length)
            .take_while(|(a, b)| a == b || a.to_lowercase().eq(b.to_lowercase()))
            .count();
    }
    first.chars().take(length).collect()
}

/// A subfolder, as suggested.
#[derive(Clone, Debug)]
pub struct Folder {
    pub name: String,
    pub hidden: bool,
}

/// `dir` as it is listed.
fn listed_path(dir: &str) -> Vec<u16> {
    let path: Vec<u16> = dir.trim_end_matches('\\').encode_utf16().collect();
    // A drive root keeps its separator: `C:` alone means "current
    // directory of C:".
    if path.len() == 2 {
        dir.encode_utf16().collect()
    } else {
        path
    }
}

/// The subfolders of `dir`, in natural order.
pub fn subfolders(dir: &str) -> Result<Vec<Folder>> {
    let path = listed_path(dir);
    let mut names: Vec<(Vec<u16>, bool)> = Vec::new();
    read::enumerate(&path, &mut |name, attributes, _, _| {
        if attributes & DIRECTORY != 0 {
            names.push((name.to_vec(), attributes & HIDDEN != 0));
        }
        true
    })?;
    names.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    Ok(names
        .into_iter()
        .map(|(name, hidden)| Folder {
            name: String::from_utf16_lossy(&name),
            hidden,
        })
        .collect())
}

/// What [`subfolders_limited`] found: the folders' names, or only how many
/// there are when there are more than it was allowed to keep.
#[derive(Clone, Debug, Default)]
pub struct Subfolders {
    /// The names one after another, each ended by a NUL, in the order they
    /// were read; empty for a big folder.
    names: Vec<u16>,
    /// How many folders there are.
    pub count: usize,
    /// More than the limit: no name is kept.
    pub big: bool,
    /// The folder's last-write time, read before the listing (so a change
    /// made during it is seen later); 0 if unknown.
    pub written: i64,
}

impl Subfolders {
    /// One more folder: kept while there are no more than `max` (0: no
    /// limit); the one after that frees every name, and the rest are only
    /// counted.
    pub fn push(&mut self, name: &[u16], max: usize) {
        self.count += 1;
        if self.big {
            return;
        }
        if max > 0 && self.count > max {
            self.big = true;
            self.names = Vec::new();
        } else {
            self.names.extend_from_slice(name);
            self.names.push(0);
        }
    }

    /// An entry of a folder that was read: counted if the tree shows it (a
    /// folder, not hidden, and with `hide_dots` not a dot folder).
    pub fn entry(&mut self, name: &[u16], attributes: u32, max: usize, hide_dots: bool) {
        if attributes & (DIRECTORY | HIDDEN) == DIRECTORY && !(hide_dots && is_dot_name(name)) {
            self.push(name, max);
        }
    }

    /// What the tree takes of the go-to box's listing; its last-write time
    /// is unknown.
    pub fn of(folders: &[Folder], max: usize, hide_dots: bool) -> Self {
        let mut found = Self::default();
        for folder in folders {
            let hidden = if folder.hidden { HIDDEN } else { 0 };
            let name: Vec<u16> = folder.name.encode_utf16().collect();
            found.entry(&name, DIRECTORY | hidden, max, hide_dots);
        }
        found
    }

    /// The names kept (none for a big folder).
    pub fn names(&self) -> impl Iterator<Item = &[u16]> {
        self.names
            .split(|&c| c == 0)
            .filter(|name| !name.is_empty())
    }
}

/// Whether `name` is a dot folder's (`.git`).
pub fn is_dot_name(name: &[u16]) -> bool {
    name.first() == Some(&u16::from(b'.'))
}

/// The folder tree's listing (`docs/design/folder-tree.md`, §2.1): the
/// subfolders of `dir`, hidden ones left out, and the dot folders too with
/// `hide_dots` (they are not counted either). The folder is read to its end,
/// but no more than `max` names are ever held (0: no limit).
pub fn subfolders_limited(dir: &str, max: usize, hide_dots: bool) -> Result<Subfolders> {
    let path = listed_path(dir);
    let mut found = Subfolders {
        written: last_write(&path),
        ..Default::default()
    };
    read::enumerate(&path, &mut |name, attributes, _, _| {
        found.entry(name, attributes, max, hide_dots);
        true
    })?;
    Ok(found)
}

/// The files of a folder, for a tree that shows them: their names as they
/// were read, kept while there are not too many to hold, and counted.
#[derive(Clone, Debug, Default)]
pub struct FileNames {
    names: Vec<Vec<u16>>,
    count: usize,
}

impl FileNames {
    /// An entry of the folder: kept if it is a file the tree shows (not
    /// hidden nor a system one, and with `hide_dots` not a dot file).
    pub fn entry(&mut self, name: &[u16], attributes: u32, hide_dots: bool) {
        if attributes & (DIRECTORY | HIDDEN | SYSTEM) != 0 || (hide_dots && is_dot_name(name)) {
            return;
        }
        self.count += 1;
        if self.names.len() < COLLECTED {
            self.names.push(name.to_vec());
        }
    }

    /// The first `keep` names in natural order, and how many files there are
    /// besides them.
    pub fn finish(mut self, keep: usize) -> (Vec<String>, usize) {
        self.names.sort_by(|a, b| natural_cmp(a, b));
        self.names.truncate(keep);
        let more = self.count - self.names.len();
        let names = self
            .names
            .iter()
            .map(|name| String::from_utf16_lossy(name))
            .collect();
        (names, more)
    }
}

/// [`subfolders_limited`], and the files of the folder too.
pub fn list_limited(dir: &str, max: usize, hide_dots: bool) -> Result<(Subfolders, FileNames)> {
    let path = listed_path(dir);
    let mut found = Subfolders {
        written: last_write(&path),
        ..Default::default()
    };
    let mut files = FileNames::default();
    read::enumerate(&path, &mut |name, attributes, _, _| {
        found.entry(name, attributes, max, hide_dots);
        files.entry(name, attributes, hide_dots);
        true
    })?;
    Ok((found, files))
}

/// What the disk says of a folder, without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// It is there, last written then (0: the filesystem does not say).
    Written(i64),
    /// There is no such folder.
    Gone,
    /// It cannot be told (no access, a drive not ready, a share away).
    Unreadable,
}

/// One call, no listing: the last-write time of the folder `dir`, which
/// changes when an entry is created, deleted or renamed in it (NTFS, ReFS;
/// not FAT).
pub fn probe(dir: &str) -> Probe {
    probe_wide(&listed_path(dir))
}

/// The last-write time of the folder `dir`; 0 if it cannot be read.
pub fn last_write(dir: &[u16]) -> i64 {
    match probe_wide(dir) {
        Probe::Written(written) => written,
        Probe::Gone | Probe::Unreadable => 0,
    }
}

/// Whether the extended path `path` is a drive's root or a share's.
fn needs_separator(path: &[u16]) -> bool {
    let text = String::from_utf16_lossy(path);
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => share.matches('\\').count() == 1,
        None => text.ends_with(':'),
    }
}

fn probe_wide(dir: &[u16]) -> Probe {
    let mut path = read::extended_path(dir);
    // A drive's root and a share's need their separator.
    if needs_separator(&path) {
        path.push(u16::from(b'\\'));
    }
    path.push(0);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    // SAFETY: `path` is NUL-terminated, `data` is a valid out-buffer of the
    // type `GetFileExInfoStandard` asks for.
    let read = unsafe {
        GetFileAttributesExW(
            PCWSTR(path.as_ptr()),
            GetFileExInfoStandard,
            std::ptr::from_mut(&mut data).cast(),
        )
    };
    match read {
        // A file by that name now: the folder is not there.
        Ok(()) if data.dwFileAttributes & DIRECTORY == 0 => Probe::Gone,
        Ok(()) => Probe::Written(
            (i64::from(data.ftLastWriteTime.dwHighDateTime) << 32)
                | i64::from(data.ftLastWriteTime.dwLowDateTime),
        ),
        Err(error)
            if error.code() == ERROR_FILE_NOT_FOUND.to_hresult()
                || error.code() == ERROR_PATH_NOT_FOUND.to_hresult() =>
        {
            Probe::Gone
        }
        Err(_) => Probe::Unreadable,
    }
}

/// The suggestions for `fragment`, as indices into `folders`: names that
/// start with it first, then names that contain it, each group in the
/// folders' order. Case-insensitive. An empty fragment suggests everything.
pub fn rank(folders: &[Folder], fragment: &str) -> Vec<usize> {
    if fragment.is_empty() {
        return (0..folders.len()).collect();
    }
    let fragment = fragment.to_lowercase();
    let mut matches: Vec<(Ordering, usize)> = folders
        .iter()
        .enumerate()
        .filter_map(|(index, folder)| {
            let name = folder.name.to_lowercase();
            if name.starts_with(&fragment) {
                Some((Ordering::Less, index))
            } else if name.contains(&fragment) {
                Some((Ordering::Greater, index))
            } else {
                None
            }
        })
        .collect();
    matches.sort_by_key(|&(group, index)| (group, index));
    matches.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_tells_a_folder_from_what_is_not_there() {
        let here = env!("CARGO_MANIFEST_DIR").replace('/', "\\");
        assert!(matches!(probe(&here), Probe::Written(t) if t > 0));
        assert_eq!(probe(&format!(r"{here}\Cargo.toml")), Probe::Gone, "a file");
        assert_eq!(probe(&format!(r"{here}\no-such-folder")), Probe::Gone);
        assert_eq!(
            probe(&format!(r"{here}\no-such-folder\deeper")),
            Probe::Gone
        );
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert!(needs_separator(&wide(r"\\?\C:")));
        assert!(needs_separator(&wide(r"\\?\UNC\server\share")));
        assert!(!needs_separator(&wide(r"\\?\UNC\server\share\a")));
        assert!(!needs_separator(&wide(r"\\?\C:\a")));
    }

    #[test]
    fn tab_completes_what_all_matches_share() {
        assert_eq!(
            common_prefix(&["Program Files", "Program Files (x86)", "ProgramData"]),
            "Program"
        );
        assert_eq!(
            common_prefix(&["Users", "users2"]),
            "Users",
            "case ignored, first spelling"
        );
        assert_eq!(common_prefix(&["Windows"]), "Windows");
        assert_eq!(common_prefix(&["abc", "xyz"]), "");
        assert_eq!(common_prefix(&[]), "");
    }

    fn folders(names: &[&str]) -> Vec<Folder> {
        names
            .iter()
            .map(|name| Folder {
                name: name.to_string(),
                hidden: false,
            })
            .collect()
    }

    #[test]
    fn splits_at_the_last_separator() {
        let s = split("C:\\Dev\\Git", "D:\\x");
        assert_eq!(s.base, "C:\\Dev\\");
        assert_eq!(s.fragment, "Git");
        let s = split("C:\\Dev\\", "D:\\x");
        assert_eq!((s.base.as_str(), s.fragment.as_str()), ("C:\\Dev\\", ""));
    }

    #[test]
    fn relative_text_is_under_the_current_folder() {
        let s = split("src", "C:\\Dev\\ypo-lite");
        assert_eq!(
            (s.base.as_str(), s.fragment.as_str()),
            ("C:\\Dev\\ypo-lite\\", "src")
        );
        let s = split("core/sr", "C:\\");
        assert_eq!((s.base.as_str(), s.fragment.as_str()), ("C:\\core\\", "sr"));
    }

    #[test]
    fn a_drive_letter_is_its_root() {
        let s = split("d:", "C:\\Dev");
        assert_eq!((s.base.as_str(), s.fragment.as_str()), ("d:\\", ""));
    }

    #[test]
    fn shares_are_absolute() {
        let s = split("\\\\server\\share\\do", "C:\\");
        assert_eq!(s.base, "\\\\server\\share\\");
    }

    #[test]
    fn parents_stop_at_roots() {
        assert_eq!(parent("C:\\Dev\\Github\\").as_deref(), Some("C:\\Dev\\"));
        assert_eq!(parent("C:\\Dev\\").as_deref(), Some("C:\\"));
        assert_eq!(parent("C:\\"), None);
        assert_eq!(parent("\\\\server\\share\\"), None);
        assert_eq!(
            parent("\\\\server\\share\\docs\\").as_deref(),
            Some("\\\\server\\share\\")
        );
    }

    #[test]
    fn expands_variables() {
        // SAFETY: tests in this module do not read this variable concurrently.
        unsafe { std::env::set_var("YPLORE_TEST_DIR", "C:\\Temp") };
        assert_eq!(expand("%YPLORE_TEST_DIR%\\x"), "C:\\Temp\\x");
        assert_eq!(expand("100%"), "100%");
        assert_eq!(expand("%NO_SUCH_VARIABLE_HERE%"), "%NO_SUCH_VARIABLE_HERE%");
    }

    #[test]
    fn a_big_folder_is_counted_and_keeps_no_name() {
        let push = |found: &mut Subfolders, names: &[&str], max| {
            for name in names {
                found.push(&name.encode_utf16().collect::<Vec<_>>(), max);
            }
        };
        let kept = |found: &Subfolders| -> Vec<String> {
            found.names().map(String::from_utf16_lossy).collect()
        };
        let mut found = Subfolders::default();
        push(&mut found, &["b", "a"], 2);
        assert_eq!((found.count, found.big), (2, false), "at the limit");
        assert_eq!(kept(&found), ["b", "a"], "as read");
        push(&mut found, &["c", "d"], 2);
        assert_eq!((found.count, found.big), (4, true));
        assert!(
            kept(&found).is_empty() && found.names.capacity() == 0,
            "freed"
        );
        let mut unlimited = Subfolders::default();
        push(&mut unlimited, &["a", "b", "c"], 0);
        assert_eq!((kept(&unlimited).len(), unlimited.big), (3, false));
    }

    #[test]
    fn a_listing_reads_the_folders_and_the_last_write_time() {
        let source = concat!(env!("CARGO_MANIFEST_DIR"), r"\src");
        let found = subfolders_limited(source, 0, false).unwrap();
        assert!(found.names().any(|n| String::from_utf16_lossy(n) == "tab"));
        assert_eq!(found.names().count(), found.count);
        assert!(found.written > 0);
        let big = subfolders_limited(source, 1, false).unwrap();
        assert!(big.big && big.count == found.count);
    }

    #[test]
    fn the_trees_listing_leaves_the_dot_folders_out_if_asked() {
        let dir = std::env::temp_dir().join(format!("yplore-dots-{}", std::process::id()));
        for name in [".git", "src", "a.b"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        let list = |hide| {
            let found = subfolders_limited(dir.to_str().unwrap(), 0, hide).unwrap();
            let mut names: Vec<String> = found.names().map(String::from_utf16_lossy).collect();
            names.sort();
            (names, found.count)
        };
        let hidden = list(true);
        let shown = list(false);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(hidden, (vec!["a.b".to_string(), "src".to_string()], 2));
        assert_eq!(shown.1, 3);
    }

    #[test]
    fn prefix_matches_come_first() {
        let list = folders(&["docs", "my-docs", "Documents", "src", "Downloads"]);
        let ranked: Vec<&str> = rank(&list, "do")
            .into_iter()
            .map(|i| list[i].name.as_str())
            .collect();
        assert_eq!(ranked, ["docs", "Documents", "Downloads", "my-docs"]);
        assert_eq!(rank(&list, "").len(), 5);
        assert!(rank(&list, "zz").is_empty());
    }
}
