//! Where an icon is, without loading it: a file and the index of the icon in
//! it, which [`Icon::extract`](super::Icon::extract) turns into an icon at any
//! size. Reading a place costs no DLL and takes no slot of the system image
//! list (spikes S12 and S21 of `apps/y-plore/docs/spikes.md`); the shell calls that
//! *make* the icon (`SHGetFileInfoW(SHGFI_ICON)`, `SHGSI_ICON`) do both.
//!
//! None of these reads the file an icon is for: only the registry and the
//! shell's own tables are asked, so none can wait on a share. A place is
//! `None` when there is none to give: a type whose icon is a package resource
//! (`@{…}`, Notepad's `.txt`), or the file's own (`%1`).
//!
//! The functions that ask a COM object ([`known_folder_location`]) need an
//! apartment on the calling thread (`crate::com::ensure_apartment`).

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_DEFAULTICON, AssocQueryStringW, IKnownFolderManager,
    KNOWNFOLDER_DEFINITION, KnownFolderManager, SHGSI_ICONLOCATION, SHGetStockIconInfo,
    SHSTOCKICONINFO,
};
use windows::core::{GUID, HSTRING, PWSTR};

use super::StockIcon;
use crate::text::expand_env;

/// The place of the icon of the file type `name` has (only the extension
/// counts), `%VAR%` replaced, if it is a file that exists. `None` for a name
/// with no extension, a type with no `DefaultIcon`, and one that names no
/// file (see the module doc).
pub fn type_location(name: &str) -> Option<(String, i32)> {
    let extension = format!(".{}", extension_of(name)?);
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: a NUL-terminated extension, and a buffer of the length given.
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
    // `length` counts the NUL.
    let end = (length as usize).saturating_sub(1).min(buffer.len());
    let (file, index) = parse_icon_location(&String::from_utf16_lossy(&buffer[..end]))?;
    let file = expand_env(&file);
    std::path::Path::new(&file)
        .is_file()
        .then_some((file, index))
}

/// The extension of the file `name` is (a path or a name), without the dot:
/// what follows the last dot **of its last part** (`C:\a.b\readme` has none).
/// `None` when there is none or it is empty.
pub fn extension_of(name: &str) -> Option<&str> {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    match file.rsplit_once('.') {
        Some((_, extension)) if !extension.is_empty() => Some(extension),
        _ => None,
    }
}

/// The place of the plain folder's icon, as Windows writes it (it may hold a
/// `%VAR%`).
pub fn folder_location() -> Option<(String, i32)> {
    stock_location(StockIcon::Folder)
}

/// The place of a stock icon, as Windows writes it (it may hold a `%VAR%`).
pub fn stock_location(stock: StockIcon) -> Option<(String, i32)> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given; only where the icon is.
    unsafe { SHGetStockIconInfo(stock.id(), SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let path = info.szPath;
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    let file = String::from_utf16_lossy(&path[..end]);
    (!file.is_empty()).then_some((file, info.iIcon))
}

/// The place of a known folder's icon, from its definition (the folder is not
/// touched), as Windows writes it. `None` for a folder whose definition has
/// none (the profile). Needs COM.
pub fn known_folder_location(id: &GUID) -> Option<(String, i32)> {
    // SAFETY: COM is initialised by the caller; every string of the
    // definition is read, if at all, and freed once.
    let written = unsafe {
        let manager: IKnownFolderManager =
            CoCreateInstance(&KnownFolderManager, None, CLSCTX_INPROC_SERVER).ok()?;
        let folder = manager.GetFolder(id).ok()?;
        let mut definition = KNOWNFOLDER_DEFINITION::default();
        folder.GetFolderDefinition(&mut definition).ok()?;
        let free = |text: PWSTR| CoTaskMemFree(Some(text.0.cast_const().cast()));
        let icon = definition.pszIcon;
        let written = (!icon.is_null()).then(|| icon.to_string().ok()).flatten();
        for text in [
            definition.pszName,
            definition.pszDescription,
            definition.pszRelativePath,
            definition.pszParsingName,
            definition.pszTooltip,
            definition.pszLocalizedName,
            definition.pszIcon,
            definition.pszSecurity,
        ] {
            free(text);
        }
        written?
    };
    place_after_comma(&written)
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

/// `file,index` as a known folder's definition writes it.
fn place_after_comma(written: &str) -> Option<(String, i32)> {
    let (file, index) = written.rsplit_once(',')?;
    let index = index.trim().parse().ok()?;
    (!file.is_empty()).then(|| (file.to_string(), index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_Profile};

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
    fn a_definitions_icon_is_a_file_and_an_index() {
        assert_eq!(
            place_after_comma(r"%SystemRoot%\system32\imageres.dll,-112"),
            Some((r"%SystemRoot%\system32\imageres.dll".into(), -112))
        );
        assert_eq!(
            place_after_comma(r"a,b.dll, 3"),
            Some(("a,b.dll".into(), 3))
        );
        for none in ["", "a.dll", "a.dll,x", ",3"] {
            assert_eq!(place_after_comma(none), None, "{none}");
        }
    }

    #[test]
    fn the_extension_is_that_of_the_last_part_of_the_path() {
        assert_eq!(extension_of("a.TXT"), Some("TXT"));
        assert_eq!(extension_of(r"C:\x.d\notes.md"), Some("md"));
        assert_eq!(extension_of("a/b.c/d.rs"), Some("rs"));
        for none in ["", "readme", "x.", r"C:\a.b\readme"] {
            assert_eq!(extension_of(none), None, "{none}");
        }
    }

    #[test]
    fn a_type_without_an_extension_has_no_place() {
        for name in ["", "readme", "x."] {
            assert_eq!(type_location(name), None, "{name}");
        }
    }

    #[test]
    fn a_library_type_has_a_place_that_exists() {
        // Windows' own, on every installation.
        let (file, _) = type_location("x.dll").expect("a place for .dll");
        assert!(std::path::Path::new(&file).is_file(), "{file}");
    }

    #[test]
    fn windows_says_where_its_stock_icons_are() {
        for stock in [StockIcon::Folder, StockIcon::Info, StockIcon::Document] {
            let (file, _) = stock_location(stock).expect("a place");
            assert!(std::path::Path::new(&expand_env(&file)).is_file(), "{file}");
        }
        assert_eq!(folder_location(), stock_location(StockIcon::Folder));
    }

    #[test]
    fn a_known_folder_has_a_place_unless_its_definition_has_none() {
        // A thread of its own: COM is initialised per thread.
        std::thread::spawn(|| {
            crate::com::ensure_apartment();
            assert!(known_folder_location(&FOLDERID_Documents).is_some());
            assert_eq!(known_folder_location(&FOLDERID_Profile), None);
        })
        .join()
        .unwrap();
    }
}
