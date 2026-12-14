//! The shell's system image lists and where a type's icon comes from (spike S1).
//! The index of a type's small icon is `y_core::icon::system`, shared with
//! y-code, and re-exported here.
//!
//! See `docs/design/file-explorer.md`, "Icons: the memory question".

use std::collections::HashMap;

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Controls::HIMAGELIST;
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW};
use windows::core::PCWSTR;
use y_core::icon::locate;
pub use y_core::icon::system::{IconIndex, system_image_list_small};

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
/// icon's index or resource number in it, as `SHDefExtractIconW` takes them
/// (`y_core::icon::locate`). `name` is a file's name (only its extension
/// counts) or, with `folder`, anything. `None` when the type's icon has no such
/// place: it is made when asked (a handler, the file's own, `%1`) or is an
/// app's resource (`@{...}`, a Store app's): only the system's lists have it
/// then.
///
/// Read so that a large picture of the type is **loaded by us and freed with
/// our list**: the system's 48 and 256 px lists keep every image they were
/// asked for until the process ends (measured: 5.2 MB for 36 types at 256).
pub fn type_icon_location(name: &str, folder: bool) -> Option<(String, i32)> {
    if folder {
        locate::folder_location()
    } else {
        locate::type_location(name)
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

#[cfg(test)]
mod tests {

    #[test]
    fn a_type_has_a_name_and_a_folder_too() {
        // The shell is asked from one test thread among others: as in the
        // application, with COM.
        y_core::com::ensure_apartment();
        assert!(!super::type_name("notes.TXT", false).is_empty());
        assert_eq!(
            super::type_name("a.txt", false),
            super::type_name("b.txt", false)
        );
        assert!(!super::type_name("x", true).is_empty());
    }
}
