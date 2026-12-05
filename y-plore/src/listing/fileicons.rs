//! A file's **own** icon (`.exe`, `.ico`, `.lnk`) for the file list
//! (`docs/design/icons.md`, §3), read as spike S11 found: without a slot of
//! the system image list, and without the shell's icon handlers.
//!
//! [`load`] reads files: it is for a worker, **with COM initialised** (to read
//! a `.lnk`). Nothing on the network is read, nor a file that is only online:
//! reading it would download it.

use std::path::Path;

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, GetDriveTypeW, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
    WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Controls::{ILD_TRANSPARENT, ImageList_GetIcon};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_LINK, ShellLink,
};
use windows::core::{HSTRING, Interface, PCWSTR};
use y_core::icon::Icon;

use crate::listing::icons::{IconIndex, system_image_list_small};
use crate::look::catalog::resolve;

/// A file that is not on this machine: `FILE_ATTRIBUTE_OFFLINE`,
/// `…_RECALL_ON_OPEN`, `…_RECALL_ON_DATA_ACCESS` (cloud files).
const ONLY_ONLINE: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000;
/// `GetDriveTypeW`'s answer for a network drive.
const DRIVE_REMOTE: u32 = 4;

/// Whether the file called `name` may have an icon of its own: a program, an
/// icon or a shortcut.
pub fn may_have_own_icon(name: &str) -> bool {
    has_extension(name, &["exe", "ico", "lnk"])
}

/// Whether a file with these `attributes` can be read without downloading it.
pub fn is_here(attributes: u32) -> bool {
    attributes & ONLY_ONLINE == 0
}

fn has_extension(name: &str, among: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| among.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

/// The drive `path` is on (`C:\`), or `None` for a share, a distribution of
/// WSL and anything else that is not on a drive letter.
fn drive_of(path: &str) -> Option<String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut characters = path.chars();
    let letter = characters.next().filter(char::is_ascii_alphabetic)?;
    (characters.next() == Some(':')).then(|| format!(r"{letter}:\"))
}

/// Whether `path` is on the network (or is no path of a drive at all). Asks
/// the system what the drive is, never the drive: no wait.
pub fn is_remote(path: &str) -> bool {
    let Some(drive) = drive_of(path) else {
        return true;
    };
    let wide: Vec<u16> = drive.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated root.
    unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) == DRIVE_REMOTE }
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
    if !has_extension(path, &["lnk"]) {
        let icon = Icon::extract(path, 0, size)?;
        return Some(FileIcon {
            icon,
            of_type: false,
        });
    }
    let link = read_link(path).ok()?;
    let (base, of_type) = if !link.icon.is_empty() {
        let file = usable(&link.icon)?.0;
        (Icon::extract(&file, link.index, size)?, false)
    } else {
        let (target, attributes) = usable(&link.target)?;
        let folder = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        if !folder && has_extension(&target, &["exe", "ico", "scr"]) {
            (Icon::extract(&target, 0, size)?, false)
        } else {
            (type_icon(&target, attributes)?, true)
        }
    };
    let icon = with_arrow(&base, size).unwrap_or(base);
    Some(FileIcon { icon, of_type })
}

/// The file a shortcut names, with `%VAR%` replaced, and its attributes, if
/// it is there to be read.
fn usable(written: &str) -> Option<(String, u32)> {
    if written.is_empty() {
        return None;
    }
    let file = resolve(written, Path::new(""), |name| std::env::var(name).ok());
    let file = file.to_string_lossy().into_owned();
    if is_remote(&file) {
        return None;
    }
    // SAFETY: a NUL-terminated path; asks about the file without opening it.
    let attributes = unsafe { GetFileAttributesW(&HSTRING::from(file.as_str())) };
    (attributes != INVALID_FILE_ATTRIBUTES && is_here(attributes)).then_some((file, attributes))
}

/// What a `.lnk` says: either text may be empty.
struct Link {
    icon: String,
    index: i32,
    target: String,
}

fn read_link(path: &str) -> windows::core::Result<Link> {
    let mut icon = [0u16; 1024];
    let mut target = [0u16; 1024];
    let mut index = 0;
    // SAFETY: COM is initialised by the caller; the buffers outlive the
    // calls. The link is read as it is: no search for a target that moved.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(path), STGM_READ)?;
        link.GetIconLocation(&mut icon, &mut index)?;
        let mut data = WIN32_FIND_DATAW::default();
        // 4: SLGP_RAWPATH, the path as stored. A link to what is no file
        // (a control panel, a packaged app) has none.
        let _ = link.GetPath(&mut target, &mut data, 4);
    }
    Ok(Link {
        icon: text(&icon),
        index,
        target: text(&target),
    })
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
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

/// `base` with Windows' shortcut arrow on it.
fn with_arrow(base: &Icon, size: i32) -> Option<Icon> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given; only where the icon is.
    unsafe { SHGetStockIconInfo(SIID_LINK, SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let file = info.szPath;
    let arrow = Icon::extract(&text(&file), info.iIcon, size)?;
    let pixels: Vec<u32> = base
        .to_straight_pixels(size)?
        .into_iter()
        .zip(arrow.to_straight_pixels(size)?)
        .map(|(under, over)| blend(under, over))
        .collect();
    Icon::from_pixels(size, &pixels)
}

/// `over` on `under`, all `0xAARRGGBB` with straight alpha.
fn blend(under: u32, over: u32) -> u32 {
    let top = over >> 24;
    // How much of each shows, in 255²ths.
    let bottom = (under >> 24) * (255 - top);
    let top = top * 255;
    let both = top + bottom;
    if both == 0 {
        return 0;
    }
    let channel = |shift: u32| {
        let sum = ((over >> shift) & 0xFF) * top + ((under >> shift) & 0xFF) * bottom;
        ((sum + both / 2) / both) << shift
    };
    ((both + 127) / 255) << 24 | channel(16) | channel(8) | channel(0)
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

    #[test]
    fn a_file_only_online_is_not_here() {
        assert!(is_here(0x20));
        for attributes in [0x1000, 0x0004_0000, 0x0040_0020] {
            assert!(!is_here(attributes), "{attributes:#x}");
        }
    }

    #[test]
    fn only_a_drives_path_can_be_local() {
        assert_eq!(drive_of(r"c:\Windows").as_deref(), Some(r"c:\"));
        assert_eq!(drive_of(r"\\?\D:\x").as_deref(), Some(r"D:\"));
        for path in [
            r"\\server\share",
            r"\\wsl.localhost\U",
            r"\\?\UNC\s\x",
            "x.exe",
            "",
        ] {
            assert!(drive_of(path).is_none(), "{path}");
            assert!(is_remote(path), "{path}");
        }
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(!is_remote(&windows));
    }

    #[test]
    fn an_arrow_covers_what_is_under_it_by_its_alpha() {
        assert_eq!(blend(0xFF11_2233, 0), 0xFF11_2233);
        assert_eq!(blend(0xFF11_2233, 0xFFAA_BBCC), 0xFFAA_BBCC);
        assert_eq!(blend(0, 0x80FF_0000), 0x80FF_0000);
        assert_eq!(blend(0xFF00_00FF, 0x80FF_0000), 0xFF80_007F);
        assert_eq!(blend(0x0012_3456, 0), 0);
    }
}
