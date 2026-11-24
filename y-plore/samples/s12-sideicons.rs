//! Spike S12: Windows' icons for the **sidebar** (drives, the known folders,
//! a plain folder, WSL), asked as spike S11 found is cheap: **where** the icon
//! is (a file and an index), then `SHDefExtractIconW`. No path of the user's
//! is read.
//!
//! ```text
//! s12-sideicons [folder-for-pictures]
//! ```
//!
//! No window. With a folder, each icon is written there as a PNG (16 and
//! 32 px). Ends with what the process then has: the slot of the system image
//! list a new program gets (59 when none was taken, as in S11) and the
//! modules loaded.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_Videos, IKnownFolderManager, KNOWNFOLDER_DEFINITION,
    KnownFolderManager, SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO,
    SIID_DRIVECD, SIID_DRIVEFIXED, SIID_DRIVENET, SIID_DRIVERAM, SIID_DRIVEREMOVE,
    SIID_DRIVEUNKNOWN, SIID_FOLDER,
};
use windows::core::{GUID, PWSTR};
use y_core::icon::Icon;
use y_plore::icons::{IconIndex, system_image_list_small};

fn main() {
    let pictures = std::env::args().nth(1).map(PathBuf::from);
    // SAFETY: once, on the only thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _ = system_image_list_small();
    let before = modules();

    println!("== stock icons (SHGetStockIconInfo, where they are)");
    let stock: [(&str, SHSTOCKICONID); 7] = [
        ("folder", SIID_FOLDER),
        ("drive-fixed", SIID_DRIVEFIXED),
        ("drive-removable", SIID_DRIVEREMOVE),
        ("drive-network", SIID_DRIVENET),
        ("drive-cd", SIID_DRIVECD),
        ("drive-ram", SIID_DRIVERAM),
        ("drive-unknown", SIID_DRIVEUNKNOWN),
    ];
    for (name, id) in stock {
        show(name, stock_location(id), pictures.as_deref());
    }

    println!("\n== known folders (their definition's icon)");
    let known: [(&str, &GUID); 7] = [
        ("home", &FOLDERID_Profile),
        ("desktop", &FOLDERID_Desktop),
        ("documents", &FOLDERID_Documents),
        ("downloads", &FOLDERID_Downloads),
        ("pictures", &FOLDERID_Pictures),
        ("music", &FOLDERID_Music),
        ("videos", &FOLDERID_Videos),
    ];
    for (name, id) in known {
        show(name, known_location(id), pictures.as_deref());
    }

    println!("\n== Home: its definition has none; the user folder's, by resource id");
    show(
        "home-candidate",
        Ok((r"%SystemRoot%\system32\imageres.dll".to_string(), -123)),
        pictures.as_deref(),
    );

    println!("\n== WSL");
    let windows = std::env::var("SystemRoot").expect("SystemRoot");
    show(
        "wsl",
        Ok((format!(r"{windows}\System32\wsl.exe"), 0)),
        pictures.as_deref(),
    );

    let new: Vec<String> = modules().difference(&before).cloned().collect();
    println!("\nmodules loaded: {} {}", new.len(), new.join(" "));
    let probe: Vec<u16> = format!(r"{windows}\System32").encode_utf16().collect();
    let name: Vec<u16> = "cmd.exe".encode_utf16().collect();
    println!(
        "system image list: a new program now gets slot {}",
        IconIndex::new(true).index(&probe, &name, 0x80)
    );
}

fn show(name: &str, location: Result<(String, i32), String>, pictures: Option<&Path>) {
    let (file, index) = match location {
        Ok(location) => location,
        Err(why) => {
            println!("  {name:<16} no location: {why}");
            return;
        }
    };
    let expanded = y_plore::look::catalog::resolve(&file, Path::new(""), |v| std::env::var(v).ok());
    let mut got = Vec::new();
    for size in [16, 32] {
        let Some(icon) = Icon::extract(&expanded.to_string_lossy(), index, size) else {
            continue;
        };
        got.push(size);
        if let Some(folder) = pictures
            && let Some(png) = icon.to_png(size)
            && let Err(error) = std::fs::write(folder.join(format!("{name}-{size}.png")), png)
        {
            println!("  cannot write a picture: {error}");
        }
    }
    println!("  {name:<16} {file},{index}  extracted at {got:?}");
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

fn stock_location(id: SHSTOCKICONID) -> Result<(String, i32), String> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given.
    unsafe { SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info) }.map_err(|e| e.message())?;
    let file = info.szPath;
    Ok((text(&file), info.iIcon))
}

/// `"file,index"` of a known folder's definition (read from the registry; the
/// folder is not touched).
fn known_location(id: &GUID) -> Result<(String, i32), String> {
    // SAFETY: COM is initialised; every string of the definition is freed once.
    unsafe {
        let manager: IKnownFolderManager =
            CoCreateInstance(&KnownFolderManager, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.message())?;
        let folder = manager.GetFolder(id).map_err(|e| e.message())?;
        let mut definition = KNOWNFOLDER_DEFINITION::default();
        folder
            .GetFolderDefinition(&mut definition)
            .map_err(|e| e.message())?;
        let take = |s: PWSTR| {
            let text = (!s.is_null()).then(|| s.to_string().unwrap_or_default());
            CoTaskMemFree(Some(s.0 as *const _));
            text.unwrap_or_default()
        };
        let icon = take(definition.pszIcon);
        for other in [
            definition.pszName,
            definition.pszDescription,
            definition.pszRelativePath,
            definition.pszParsingName,
            definition.pszTooltip,
            definition.pszLocalizedName,
            definition.pszSecurity,
        ] {
            take(other);
        }
        let Some((file, index)) = icon.rsplit_once(',') else {
            return Err(format!("the definition's icon is \"{icon}\""));
        };
        let index = index.trim().parse().map_err(|_| format!("\"{icon}\""))?;
        Ok((file.to_string(), index))
    }
}

fn modules() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    // SAFETY: a snapshot of this process, walked with a sized entry, closed.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0) else {
            return names;
        };
        let mut entry = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Module32FirstW(snapshot, &mut entry).is_ok();
        while more {
            names.insert(text(&entry.szModule).to_ascii_lowercase());
            more = Module32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snapshot);
    }
    names
}
