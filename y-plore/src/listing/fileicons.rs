//! A file's **own** icon (`.exe`, `.ico`, `.lnk`) for the file list
//! (`docs/design/icons.md`, §3), read as spike S11 found: without a slot of
//! the system image list, and without the shell's icon handlers.
//!
//! [`load`] reads files: it is for a worker (it makes sure of COM, to read
//! a `.lnk`). A shortcut to the network or to a file only online is not
//! followed (`y_core::icon::guard`); the caller asks of the file itself.

use windows::Win32::UI::Controls::{ILD_TRANSPARENT, ImageList_GetIcon};
use y_core::icon::Icon;
use y_core::icon::link::{LinkIcon, link_arrow, of_link};

use crate::listing::icons::{IconIndex, system_image_list_small};

/// Whether the file called `name` may have an icon of its own: a program, an
/// icon or a shortcut.
pub fn may_have_own_icon(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| {
        ["exe", "ico", "lnk"]
            .iter()
            .any(|own| e.eq_ignore_ascii_case(own))
    })
}

/// An icon read for a file.
pub struct FileIcon {
    pub icon: Icon,
    /// It is not the file's: a shortcut to a folder or a document takes the
    /// Windows icon of **its target's type** (with the arrow).
    pub of_type: bool,
}

/// The icon of the file at `path`, `size` pixels. `None`: it has none of its
/// own, or it cannot or must not be read; its type's icon stays.
pub fn load(path: &str, size: i32) -> Option<FileIcon> {
    let is_link = path
        .rsplit_once('.')
        .is_some_and(|(_, e)| e.eq_ignore_ascii_case("lnk"));
    if !is_link {
        let icon = Icon::extract(path, 0, size)?;
        return Some(FileIcon {
            icon,
            of_type: false,
        });
    }
    let (base, of_type) = match of_link(path, size)? {
        LinkIcon::Own(icon) => (icon, false),
        // The list's own picture of the type, as its rows have it.
        LinkIcon::OfTarget { target, attributes } => (type_icon(&target, attributes)?, true),
    };
    let icon = link_arrow(&base, size).unwrap_or(base);
    Some(FileIcon { icon, of_type })
}

/// A copy of the Windows icon of the type of `path`, as the list's rows have
/// it (by name and attributes, the file is not asked).
fn type_icon(path: &str, attributes: u32) -> Option<Icon> {
    let (folder, name) = path.trim_end_matches('\\').rsplit_once('\\')?;
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let index = IconIndex::new(false).index(&wide(folder), &wide(name), attributes);
    // SAFETY: the system's list; the icon made is ours to destroy.
    unsafe {
        let icon = ImageList_GetIcon(system_image_list_small(), index, ILD_TRANSPARENT);
        (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_icons_and_shortcuts_may_have_their_own() {
        for name in ["a.exe", "A.EXE", "b.ico", "c.lnk", ".lnk"] {
            assert!(may_have_own_icon(name), "{name}");
        }
        for name in ["a.dll", "exe", "a.exe.txt", "a.", ""] {
            assert!(!may_have_own_icon(name), "{name}");
        }
    }
}
