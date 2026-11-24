//! Windows' icons for the sidebar (`docs/design/icons.md`, §5): which one a
//! folder has, by **what the folder is** (a drive, a known folder, a WSL
//! distribution, else a plain folder), never by reading it; and where each
//! icon is, as spike S12 asked it: a file and an index, which the UI extracts
//! (no slot of the system image list, no handler loaded).
//!
//! [`read`] is for the places worker. Which icon a path has ([`Icons::of`])
//! takes no window and no disk (unit tested).

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, IKnownFolderManager, KNOWNFOLDER_DEFINITION, KnownFolderManager,
    SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO, SIID_DRIVECD,
    SIID_DRIVEFIXED, SIID_DRIVENET, SIID_DRIVEREMOVE, SIID_FOLDER,
};
use windows::core::{GUID, PWSTR};
use y_core::known_folders::{KnownFolder, KnownFolders};

use super::drives::{Drive, DriveKind};
use crate::state::shelf::same_folder;

/// The icons the sidebar tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideIcon {
    /// Every folder that is none of the others, the profile too (Windows
    /// gives it none of its own).
    Folder,
    Drive(DriveKind),
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Wsl,
}

/// The known folders with an icon of their own.
const KNOWN: [(SideIcon, KnownFolder, &GUID); 6] = [
    (SideIcon::Desktop, KnownFolder::Desktop, &FOLDERID_Desktop),
    (
        SideIcon::Documents,
        KnownFolder::Documents,
        &FOLDERID_Documents,
    ),
    (
        SideIcon::Downloads,
        KnownFolder::Downloads,
        &FOLDERID_Downloads,
    ),
    (
        SideIcon::Pictures,
        KnownFolder::Pictures,
        &FOLDERID_Pictures,
    ),
    (SideIcon::Music, KnownFolder::Music, &FOLDERID_Music),
    (SideIcon::Videos, KnownFolder::Videos, &FOLDERID_Videos),
];

/// Which folders are not plain ones, and where the icons are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Icons {
    pub folders: Vec<(String, SideIcon)>,
    /// A file as Windows writes it (it may have a `%VAR%`) and the index of
    /// the icon in it.
    pub files: Vec<(SideIcon, String, i32)>,
}

impl Icons {
    /// Nothing read yet.
    pub const fn new() -> Self {
        Self {
            folders: Vec::new(),
            files: Vec::new(),
        }
    }

    /// What `path` is.
    pub fn kind(&self, path: &str) -> SideIcon {
        self.folders
            .iter()
            .find(|(folder, _)| same_folder(folder, path))
            .map_or(SideIcon::Folder, |&(_, icon)| icon)
    }

    /// Where the icon of `path` is: its own kind's, else the plain folder's.
    /// `None` before they are read.
    pub fn of(&self, path: &str) -> Option<(&str, i32)> {
        let of = |wanted: SideIcon| {
            self.files
                .iter()
                .find(|(icon, ..)| *icon == wanted)
                .map(|(_, file, index)| (file.as_str(), *index))
        };
        of(self.kind(path)).or_else(|| of(SideIcon::Folder))
    }
}

/// The folders that are drives and distributions.
fn roots(drives: &[Drive], distributions: &[(String, Option<u32>)]) -> Vec<(String, SideIcon)> {
    let drives = drives
        .iter()
        .map(|d| (d.root.clone(), SideIcon::Drive(d.kind)));
    let wsl = distributions.iter().flat_map(|(name, _)| {
        [r"\\wsl.localhost", r"\\wsl$"].map(|share| (format!(r"{share}\{name}"), SideIcon::Wsl))
    });
    drives.chain(wsl).collect()
}

/// Reads them, for the drives and distributions found. On a worker: asking a
/// known folder's path may wait on where it is.
pub fn read(
    known: &mut KnownFolders,
    drives: &[Drive],
    distributions: &[(String, Option<u32>)],
) -> Icons {
    // SAFETY: this thread's own apartment, left below.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let mut icons = Icons {
        folders: roots(drives, distributions),
        files: Vec::new(),
    };
    let add = |icons: &mut Icons, icon, location: Option<(String, i32)>| {
        if let Some((file, index)) = location {
            icons.files.push((icon, file, index));
        }
    };
    add(&mut icons, SideIcon::Folder, stock(SIID_FOLDER));
    // A RAM disk, and a drive of no type: as a local one.
    for (kind, id) in [
        (DriveKind::Fixed, SIID_DRIVEFIXED),
        (DriveKind::Other, SIID_DRIVEFIXED),
        (DriveKind::Removable, SIID_DRIVEREMOVE),
        (DriveKind::Network, SIID_DRIVENET),
        (DriveKind::Optical, SIID_DRIVECD),
    ] {
        add(&mut icons, SideIcon::Drive(kind), stock(id));
    }
    for (icon, folder, id) in KNOWN {
        if let Some(path) = known.get(folder) {
            icons.folders.push((path.to_string(), icon));
            add(&mut icons, icon, definition(id));
        }
    }
    if !distributions.is_empty() {
        let wsl = r"%SystemRoot%\System32\wsl.exe".to_string();
        add(&mut icons, SideIcon::Wsl, Some((wsl, 0)));
    }
    if com {
        // SAFETY: balances the call above; its objects are gone.
        unsafe { CoUninitialize() };
    }
    icons
}

fn stock(id: SHSTOCKICONID) -> Option<(String, i32)> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given; only where the icon is.
    unsafe { SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let path = info.szPath;
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Some((String::from_utf16_lossy(&path[..end]), info.iIcon))
}

/// The icon of a known folder's definition (the folder is not touched).
fn definition(id: &GUID) -> Option<(String, i32)> {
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
    location(&written)
}

/// `file,index` as a definition writes it.
fn location(written: &str) -> Option<(String, i32)> {
    let (file, index) = written.rsplit_once(',')?;
    let index = index.trim().parse().ok()?;
    (!file.is_empty()).then(|| (file.to_string(), index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(root: &str, kind: DriveKind) -> Drive {
        Drive {
            root: root.into(),
            kind,
            label: String::new(),
            free: None,
            total: None,
            fs: String::new(),
            ready: true,
        }
    }

    #[test]
    fn a_folder_has_the_icon_of_what_it_is() {
        let mut folders = roots(
            &[
                drive(r"C:\", DriveKind::Fixed),
                drive(r"E:\", DriveKind::Optical),
            ],
            &[("Ubuntu".into(), Some(2))],
        );
        folders.push((r"C:\Users\me\Documents".into(), SideIcon::Documents));
        let icons = Icons {
            folders,
            files: vec![
                (SideIcon::Folder, "folder.dll".into(), -3),
                (SideIcon::Documents, "docs.dll".into(), -112),
            ],
        };
        assert_eq!(icons.kind("c:"), SideIcon::Drive(DriveKind::Fixed));
        assert_eq!(icons.kind(r"E:\"), SideIcon::Drive(DriveKind::Optical));
        assert_eq!(icons.kind(r"\\wsl.localhost\Ubuntu"), SideIcon::Wsl);
        assert_eq!(icons.kind(r"\\WSL$\ubuntu\"), SideIcon::Wsl);
        assert_eq!(icons.kind(r"\\wsl.localhost\Ubuntu\home"), SideIcon::Folder);
        assert_eq!(icons.of(r"c:\users\ME\documents"), Some(("docs.dll", -112)));
        assert_eq!(icons.of(r"C:\Users\me"), Some(("folder.dll", -3)));
        assert_eq!(
            icons.of(r"E:\"),
            Some(("folder.dll", -3)),
            "the plain folder's for an icon that was not found"
        );
        assert_eq!(Icons::new().of(r"C:\"), None);
    }

    #[test]
    fn a_definitions_icon_is_a_file_and_an_index() {
        assert_eq!(
            location(r"%SystemRoot%\system32\imageres.dll,-112"),
            Some((r"%SystemRoot%\system32\imageres.dll".into(), -112))
        );
        assert_eq!(location(r"a,b.dll, 3"), Some(("a,b.dll".into(), 3)));
        for none in ["", "a.dll", "a.dll,x", ",3"] {
            assert_eq!(location(none), None, "{none}");
        }
    }

    #[test]
    fn windows_says_where_its_icons_are() {
        let windows = std::thread::spawn(|| read(&mut KnownFolders::new(), &[], &[]))
            .join()
            .unwrap();
        for icon in [SideIcon::Folder, SideIcon::Documents] {
            assert!(
                windows.files.iter().any(|(i, ..)| *i == icon),
                "{icon:?} in {:?}",
                windows.files
            );
        }
        assert!(!windows.files.iter().any(|(i, ..)| *i == SideIcon::Wsl));
    }
}
