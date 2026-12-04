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
    SHFILEINFOW, SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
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
