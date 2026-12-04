//! Icons as indices into the shell's system image list (spike S1).
//!
//! See `docs/design/file-explorer.md`, "Icons: the memory question".
//! `SHGetFileInfoW(name, attributes, SHGFI_SYSICONINDEX |
//! SHGFI_USEFILEATTRIBUTES)` answers from the extension and the attributes
//! alone: the file is not opened and no per-file icon handler runs. The
//! answer is an index into the process's system image list, where each
//! distinct icon is stored once; a row only keeps the `i32`.
//!
//! [`IconIndex`] caches that index per lower-cased extension (and once for
//! every folder), so a folder of 100 000 `.txt` files costs one shell call.
//!
//! The types that carry their own icon (`.exe`, `.lnk`, `.ico`, ...) need a
//! real lookup that reads the file: [`IconIndex::per_file`] turns that on.
//! The caller must be on a thread that initialised COM, and should not be the
//! UI thread when per-file lookups are on.

use std::collections::HashMap;

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES,
};
use windows::Win32::UI::Controls::HIMAGELIST;
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_ICONLOCATION, SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES,
    SHGetFileInfoW,
};
use windows::core::PCWSTR;

/// Extensions whose icon is inside the file itself.
const PER_FILE: &[&str] = &["exe", "lnk", "ico", "url", "cur", "ani", "scr", "appref-ms"];

/// The system's larger image lists, by the same indices as the small one:
/// [`Larger::Large`] (32 px at 100 %), [`Larger::ExtraLarge`] (48 px) and
/// [`Larger::Jumbo`] (256 px, whatever the scaling; a type without so large an
/// image has its 48 px one in the top left corner).
/// Shared by the whole process, like the small one: never destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Larger {
    Large,
    ExtraLarge,
    Jumbo,
}

/// The system image list `which`, and the side of its images; `None` if the
/// shell does not give it.
pub fn system_image_list(which: Larger) -> Option<(HIMAGELIST, i32)> {
    use windows::Win32::UI::Controls::{IImageList, ImageList_GetIconSize};
    use windows::Win32::UI::Shell::{SHGetImageList, SHIL_EXTRALARGE, SHIL_JUMBO, SHIL_LARGE};
    use windows::core::Interface;
    let id = match which {
        Larger::Large => SHIL_LARGE,
        Larger::ExtraLarge => SHIL_EXTRALARGE,
        Larger::Jumbo => SHIL_JUMBO,
    };
    // SAFETY: the shell's own list, which lives as long as the process: the
    // reference taken here is never given back, so the handle stays good.
    unsafe {
        let list: IImageList = SHGetImageList(id as i32).ok()?;
        let handle = HIMAGELIST(list.into_raw() as _);
        let (mut width, mut height) = (0, 0);
        if !ImageList_GetIconSize(handle, Some(&mut width), Some(&mut height)).as_bool() {
            return None;
        }
        (width > 0).then_some((handle, width))
    }
}

/// Where the icon of a type comes from: a file (a DLL, an EXE, an ICO) and the
/// icon's index or resource number in it, as `SHDefExtractIconW` takes them.
/// `name` is a file's name (only its extension counts) or, with `folder`,
/// anything. `None` when the type's icon has no such place: it is made when
/// asked (a handler, the file's own, `%1`) or is an app's resource
/// (`@{...}`, a Store app's): only the system's lists have it then.
///
/// Read so that a large picture of the type is **loaded by us and freed with
/// our list**: the system's 48 and 256 px lists keep every image they were
/// asked for until the process ends (measured: 5.2 MB for 36 types at 256).
///
/// A folder's place is the shell's own answer; a file's is the `DefaultIcon`
/// of its type as the user's choice of program says (the shell's answer, asked
/// by the extension alone, is empty for files).
pub fn type_icon_location(name: &str, folder: bool) -> Option<(String, i32)> {
    if folder {
        return folder_icon_location();
    }
    use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_DEFAULTICON, AssocQueryStringW};
    use windows::core::{HSTRING, PWSTR};
    let extension = match name.rsplit_once('.') {
        Some((_, extension)) if !extension.is_empty() => format!(".{extension}"),
        // No extension: the shell's plain document, whatever is registered.
        _ => return None,
    };
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: a NUL-terminated extension, a buffer of the length given.
    let found = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_DEFAULTICON,
            &HSTRING::from(extension),
            None,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
        )
    };
    if found.is_err() {
        return None;
    }
    let written = String::from_utf16_lossy(&buffer[..(length as usize).saturating_sub(1)]);
    let (file, index) = parse_icon_location(&written)?;
    let file = crate::look::catalog::resolve(&file, std::path::Path::new(""), |name| {
        std::env::var(name).ok()
    });
    let file = file.to_string_lossy().into_owned();
    std::path::Path::new(&file)
        .is_file()
        .then_some((file, index))
}

/// The folder's icon, as the shell says where it is.
fn folder_icon_location() -> Option<(String, i32)> {
    let probe: Vec<u16> = "f".encode_utf16().chain([0]).collect();
    let mut info = SHFILEINFOW::default();
    // SAFETY: a NUL-terminated name, `info` a valid buffer; nothing is read
    // from the disk (the attributes are given).
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(probe.as_ptr()),
            FILE_ATTRIBUTE_DIRECTORY,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICONLOCATION | SHGFI_USEFILEATTRIBUTES,
        )
    };
    let length = info
        .szDisplayName
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(info.szDisplayName.len());
    let file = String::from_utf16_lossy(&info.szDisplayName[..length]);
    (ok != 0 && !file.is_empty() && !file.starts_with('*')).then_some((file, info.iIcon))
}

/// A `DefaultIcon` value read: `"C:\a.dll",-67`, `C:\b.exe,5` or a lone
/// `C:\c.ico` (index 0). `None` for what names no file: `%1` (the file's own
/// icon), an app's resource `@{...}`, nothing.
pub fn parse_icon_location(written: &str) -> Option<(String, i32)> {
    let written = written.trim();
    if written.is_empty() || written.starts_with('@') || written.contains("%1") {
        return None;
    }
    let (file, index) = match written.rsplit_once(',') {
        Some((file, index)) if index.trim().parse::<i32>().is_ok() => {
            (file, index.trim().parse().unwrap_or(0))
        }
        _ => (written, 0),
    };
    let file = file.trim().trim_matches('"').trim();
    (!file.is_empty()).then(|| (file.to_string(), index))
}

#[cfg(test)]
mod tests {
    use super::parse_icon_location;

    #[test]
    fn a_default_icon_value_names_a_file_and_an_icon() {
        let read = |text| parse_icon_location(text);
        assert_eq!(
            read(r#""C:\a b\x.dll",-67"#),
            Some((r"C:\a b\x.dll".into(), -67))
        );
        assert_eq!(read(r"C:\b.exe,5"), Some((r"C:\b.exe".into(), 5)));
        assert_eq!(read(r"C:\c.ico"), Some((r"C:\c.ico".into(), 0)));
        assert_eq!(
            read(r"%SystemRoot%\x.dll, 3"),
            Some((r"%SystemRoot%\x.dll".into(), 3))
        );
        assert_eq!(read("%1"), None, "the file's own");
        assert_eq!(read(r#""%1""#), None);
        assert_eq!(
            read("@{Microsoft.WindowsNotepad?ms-resource://x.png}"),
            None
        );
        assert_eq!(read(""), None);
    }

    #[test]
    fn a_type_has_a_name_and_a_folder_too() {
        assert!(!super::type_name("notes.TXT", false).is_empty());
        assert_eq!(
            super::type_name("a.txt", false),
            super::type_name("b.txt", false)
        );
        assert!(!super::type_name("x", true).is_empty());
    }
}

/// The name of the type of `name` (only its extension counts) or of a
/// folder, as Explorer's *Type* says it ("Text Document", "File folder").
/// Asked once per extension and kept (per thread: the list's). Empty if the
/// shell has none.
pub fn type_name(name: &str, folder: bool) -> String {
    use std::cell::RefCell;
    use windows::Win32::UI::Shell::SHGFI_TYPENAME;
    thread_local! {
        static NAMES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    }
    let key = if folder {
        "/".to_string()
    } else {
        match name.rsplit_once('.') {
            Some((_, extension)) => extension.to_lowercase(),
            None => String::new(),
        }
    };
    if let Some(found) = NAMES.with_borrow(|names| names.get(&key).cloned()) {
        return found;
    }
    let probe: Vec<u16> = if folder || key.is_empty() {
        "x".encode_utf16().chain([0]).collect()
    } else {
        format!("x.{key}").encode_utf16().chain([0]).collect()
    };
    let attributes = if folder {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    let mut info = SHFILEINFOW::default();
    // SAFETY: a NUL-terminated name, `info` a valid buffer; nothing is read
    // from the disk (the attributes are given).
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(probe.as_ptr()),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        )
    };
    let length = info
        .szTypeName
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(info.szTypeName.len());
    let found = if ok == 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&info.szTypeName[..length])
    };
    NAMES.with_borrow_mut(|names| names.insert(key, found.clone()));
    found
}

/// The small system image list. Shared by the whole process: never destroy
/// it, and give it to a list view with `LVS_SHAREIMAGELISTS`.
pub fn system_image_list_small() -> HIMAGELIST {
    let mut info = SHFILEINFOW::default();
    // SAFETY: the name is a NUL-terminated literal, `info` a valid buffer.
    let list = unsafe {
        SHGetFileInfoW(
            windows::core::w!(".txt"),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    HIMAGELIST(list as _)
}

#[derive(Default)]
pub struct IconIndex {
    by_extension: HashMap<Vec<u16>, i32>,
    folder: Option<i32>,
    per_file: bool,
    /// Shell calls made, by extension and by file.
    pub extension_lookups: u32,
    pub file_lookups: u32,
}

impl IconIndex {
    pub fn new(per_file: bool) -> Self {
        Self {
            per_file,
            ..Self::default()
        }
    }

    pub fn distinct(&self) -> usize {
        self.by_extension.len() + usize::from(self.folder.is_some())
    }

    /// The icon of `name` (a bare file name) in `dir`, which is only read
    /// when per-file lookups are on and the type carries its own icon.
    pub fn index(&mut self, dir: &[u16], name: &[u16], attributes: u32) -> i32 {
        if attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
            if let Some(index) = self.folder {
                return index;
            }
            let index = self.lookup(&[b'f' as u16], FILE_ATTRIBUTE_DIRECTORY.0, false);
            self.folder = Some(index);
            return index;
        }

        let extension: Vec<u16> = match name.iter().rposition(|&c| c == b'.' as u16) {
            Some(dot) => name[dot + 1..]
                .iter()
                .map(|&c| {
                    if (b'A' as u16..=b'Z' as u16).contains(&c) {
                        c + 32
                    } else {
                        c
                    }
                })
                .collect(),
            None => Vec::new(),
        };

        if self.per_file
            && PER_FILE
                .iter()
                .any(|known| known.encode_utf16().eq(extension.iter().copied()))
        {
            let mut path = dir.to_vec();
            if path.last() != Some(&(b'\\' as u16)) {
                path.push(b'\\' as u16);
            }
            path.extend_from_slice(name);
            self.file_lookups += 1;
            return self.lookup(&path, attributes, true);
        }

        if let Some(&index) = self.by_extension.get(&extension) {
            return index;
        }
        // "x.ext" (or "x" without one): the extension is all the shell looks at.
        let mut probe = vec![b'x' as u16];
        if !extension.is_empty() {
            probe.push(b'.' as u16);
            probe.extend_from_slice(&extension);
        }
        let index = self.lookup(&probe, FILE_ATTRIBUTE_NORMAL.0, false);
        self.by_extension.insert(extension, index);
        index
    }

    fn lookup(&mut self, path: &[u16], attributes: u32, real_file: bool) -> i32 {
        if !real_file {
            self.extension_lookups += 1;
        }
        let mut text = path.to_vec();
        text.push(0);
        let mut flags = SHGFI_SYSICONINDEX | SHGFI_SMALLICON;
        if !real_file {
            flags |= SHGFI_USEFILEATTRIBUTES;
        }
        let mut info = SHFILEINFOW::default();
        // SAFETY: `text` is NUL-terminated, `info` a valid buffer.
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(text.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(attributes),
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                flags,
            )
        };
        if ok == 0 { 0 } else { info.iIcon }
    }
}
