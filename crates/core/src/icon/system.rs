//! The Windows icon of a file's type, as an index into the system's small
//! image list, and the drawing of it.
//!
//! `SHGetFileInfoW(name, attributes, SHGFI_SYSICONINDEX |
//! SHGFI_USEFILEATTRIBUTES)` answers from the extension and the attributes
//! alone: the file is not opened and no per-file icon handler runs. Each
//! distinct icon is stored once, by the shell; a row only keeps the `i32`.
//!
//! [`IconIndex`] caches that index per lower-cased extension (and once for
//! every folder), so a folder of 100 000 `.txt` files costs one shell call.
//!
//! The types that carry their own icon (`.exe`, `.lnk`, `.ico`, ...) need a
//! real lookup that reads the file: `IconIndex::per_file` turns that on.
//! The caller must be on a thread that initialised COM, and should not be the
//! UI thread when per-file lookups are on.

use std::collections::HashMap;

use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES,
};
use windows::Win32::UI::Controls::{HIMAGELIST, ILD_SCALE, ILD_TRANSPARENT, ImageList_DrawEx};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
};
use windows::core::PCWSTR;

/// Extensions whose icon is inside the file itself.
const PER_FILE: &[&str] = &["exe", "lnk", "ico", "url", "cur", "ani", "scr", "appref-ms"];

/// Draws image `index` of the small system list on `dc`, `size` pixels wide
/// and high, its top left corner at (`x`, `y`).
pub fn draw_small(dc: HDC, index: i32, (x, y): (i32, i32), size: i32) {
    let list = system_image_list_small();
    // SAFETY: the shell's own list and a DC the caller owns. An image that
    // cannot be drawn leaves the pixels as they were.
    let _ = unsafe {
        ImageList_DrawEx(
            list,
            index,
            dc,
            x,
            y,
            size,
            size,
            windows::Win32::Foundation::COLORREF(u32::MAX), // CLR_NONE
            windows::Win32::Foundation::COLORREF(u32::MAX),
            ILD_TRANSPARENT | ILD_SCALE,
        )
    };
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
