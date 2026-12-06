//! Making the icon of a type, a folder or a stock icon at a size: plain
//! functions with no state, for any thread (a loader off the UI thread calls
//! them; [`super::cache::IconCache`] is the synchronous map over them). Each
//! answers "this icon, or `None`" and never guesses a default for another:
//! the caller chains them (see `IconCache::for_file`).
//!
//! The first four read a place ([`super::locate`]) and extract it: no DLL, no
//! slot of the system image list, no failure from several threads (spike S21
//! of `y-plore/docs/spikes.md`). [`of_type_by_shell`] is the **costly** one,
//! for the types that have no place.

use std::sync::Mutex;

use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList,
    SHIL_EXTRALARGE, SHIL_JUMBO, SHIL_LARGE, SHIL_SMALL,
};
use windows::core::HSTRING;

use super::locate::{extension_of, folder_location, stock_location, type_location};
use super::{Icon, StockIcon};
use crate::text::expand_env;

/// The icon of the file type `name` has (only its extension counts), from its
/// `DefaultIcon`. `None` for a type that has none to extract: its icon is a
/// package resource (`@{…}`, Notepad's `.txt`), the file's own (`%1`), or it
/// has no extension. The file need not exist, nor is it opened.
pub fn of_type(name: &str, size: i32) -> Option<Icon> {
    let (file, index) = type_location(name)?;
    Icon::extract(&file, index, size)
}

/// The plain closed folder.
pub fn folder(size: i32) -> Option<Icon> {
    let (file, index) = folder_location()?;
    Icon::extract(&expand_env(&file), index, size)
}

/// A shell stock icon.
pub fn stock(wanted: StockIcon, size: i32) -> Option<Icon> {
    let (file, index) = stock_location(wanted)?;
    Icon::extract(&expand_env(&file), index, size)
}

/// Our own icon for what has none: the plain document.
pub fn fallback(size: i32) -> Option<Icon> {
    stock(StockIcon::Document, size)
}

/// The icon of the type of `name`, **from the system image list by extension**
/// (`SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES`: the file is not asked): the
/// way for a type whose icon [`of_type`] cannot extract. Costly (about 6 DLLs
/// and 0.6 MB once, **a slot of the system list per type**, which the shell
/// never gives back, and the 48 and 256 px lists keep every image asked for):
/// call it for those types only. The shell's own list is built from the
/// registry and package manifests; this is the icon Explorer shows.
///
/// Calls take turns: the shell failed this family of calls from several
/// threads at once (S21: 9 of 100).
pub fn of_type_by_shell(name: &str, size: i32) -> Option<Icon> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let probe = match extension_of(name) {
        Some(extension) => format!("x.{extension}"),
        None => "x".to_owned(),
    };
    let mut info = SHFILEINFOW::default();
    // SAFETY: a NUL-terminated name and a buffer of the size given.
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(probe),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES,
        )
    };
    if found == 0 {
        return None;
    }
    let list_size = match size {
        ..=16 => SHIL_SMALL,
        17..=32 => SHIL_LARGE,
        33..=48 => SHIL_EXTRALARGE,
        _ => SHIL_JUMBO,
    };
    // SAFETY: the shell's own list; the icon made is ours to destroy.
    unsafe {
        let list: IImageList = SHGetImageList(list_size as i32).ok()?;
        let icon = list.GetIcon(info.iIcon, ILD_TRANSPARENT.0).ok()?;
        (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draws(icon: Option<Icon>, size: i32) -> bool {
        icon.and_then(|icon| icon.to_pixels(size))
            .is_some_and(|pixels| pixels.iter().any(|&p| p >> 24 != 0))
    }

    #[test]
    fn a_type_with_an_icon_file_gives_it_at_the_size_asked() {
        for size in [16, 20, 24, 32, 48] {
            assert!(draws(of_type("x.dll", size), size), "{size}");
        }
        assert!(of_type("readme", 16).is_none(), "no extension");
    }

    #[test]
    fn the_folder_the_stock_icons_and_the_fallback_draw() {
        for size in [16, 24, 32, 48] {
            assert!(draws(folder(size), size), "folder {size}");
            assert!(draws(fallback(size), size), "document {size}");
            for wanted in [StockIcon::Info, StockIcon::Delete] {
                assert!(draws(stock(wanted, size), size), "{wanted:?} {size}");
            }
            // The cog is an icon that draws nothing through `to_pixels`, by
            // the old `SHGSI_ICON` way as well (checked 2026-12-07): it is
            // there, and that is all this can say.
            assert!(stock(StockIcon::Settings, size).is_some(), "cog {size}");
        }
    }

    #[test]
    fn the_system_list_gives_the_icon_of_any_type() {
        // `.txt` is a package resource on a current Windows: the case it is for.
        for size in [16, 32, 48] {
            assert!(draws(of_type_by_shell("notes.txt", size), size), "{size}");
        }
        assert!(draws(of_type_by_shell("readme", 16), 16), "no extension");
    }

    #[test]
    fn the_system_list_serves_several_threads_at_once() {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    (0..10).all(|_| draws(of_type_by_shell("a.txt", 16), 16))
                })
            })
            .collect();
        for thread in threads {
            assert!(thread.join().unwrap());
        }
    }
}
