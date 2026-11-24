//! Spike S11: a file's own icon (`.exe`, `.ico`, `.lnk`) for the file list,
//! **without** it being added to the system image list. Which call gives it,
//! what that call loads into the process, and what an image costs in a list
//! of our own. See `docs/design/icons.md`, §2, and `docs/spikes.md`.
//!
//! ```text
//! s11-fileicons [file...]
//! ```
//!
//! No window. Each way of asking runs in **a process of its own** (the sample
//! starts itself again), so what one loads is not counted for another. The
//! files are Windows' own programs, the app's `.ico`, shortcuts made in a
//! temporary folder (removed at the end), and the files given. Nothing else
//! is written. Giving a file reads it, and a shortcut's target.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, WIN32_FIND_DATAW};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources,
};
use windows::Win32::UI::Controls::{
    ILC_COLOR32, ImageList_Create, ImageList_Destroy, ImageList_ReplaceIcon,
    ImageList_SetImageCount,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IExtractIconW, IShellFolder, IShellLinkW, SHBindToParent, SHFILEINFOW, SHGFI_ICON,
    SHGFI_SMALLICON, SHGetFileInfoW, SHParseDisplayName, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, HICON, SM_CXSMICON};
use windows::core::{HSTRING, Interface, PCWSTR};
use y_core::icon::{Icon, IconCache};
use y_plore::icons::{IconIndex, system_image_list_small};

/// The ways of asking, by the name the child process is given.
const METHODS: &[(&str, &str)] = &[
    ("nothing", "control: no file asked about"),
    (
        "reference",
        "SHGetFileInfoW(SHGFI_ICON): what the shell shows",
    ),
    (
        "index",
        "control: SHGetFileInfoW(SHGFI_SYSICONINDEX) on the file, which should grow the list",
    ),
    ("extract", "SHDefExtractIconW on the file itself"),
    (
        "link",
        "IShellLinkW for a .lnk (its icon, else its target's), SHDefExtractIconW",
    ),
    (
        "handler",
        "the shell's icon handler (IExtractIconW), SHDefExtractIconW",
    ),
    ("factory", "IShellItemImageFactory (y-core, at 48 px)"),
    ("ours", "what the app does (listing::fileicons)"),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--method") => run_method(&args[1], Path::new(&args[2])),
        Some("--memory") => run_memory(),
        _ => drive(&args),
    }
}

/// Makes the test files, then runs each method on them in a child process.
fn drive(given: &[String]) {
    com();
    let folder = std::env::temp_dir().join(format!("y-plore-s11-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temporary folder");
    let mut files = test_files(&folder);
    files.extend(given.iter().map(PathBuf::from));
    let list = folder.join("files.txt");
    let text: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    std::fs::write(&list, text.join("\n")).expect("the list of files");

    println!("== files");
    for (i, file) in files.iter().enumerate() {
        println!("  [{i:>2}] {}", file.display());
    }
    let me = std::env::current_exe().expect("this executable");
    for (name, what) in METHODS {
        println!("\n== {name}: {what}");
        let status = std::process::Command::new(&me)
            .args(["--method", name])
            .arg(&list)
            .status();
        if !status.is_ok_and(|s| s.success()) {
            println!("  FAILED: the process did not end well");
        }
    }
    println!("\n== memory of an image list of our own");
    let _ = std::process::Command::new(&me).arg("--memory").status();
    if let Err(error) = std::fs::remove_dir_all(&folder) {
        println!("could not remove {}: {error}", folder.display());
    }
}

fn read_list(list: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(list)
        .expect("the list of files")
        .lines()
        .map(PathBuf::from)
        .collect()
}

fn com() {
    // SAFETY: once per process, on its only thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

fn test_files(folder: &Path) -> Vec<PathBuf> {
    let windows = PathBuf::from(std::env::var("SystemRoot").expect("SystemRoot"));
    let explorer = windows.join("explorer.exe");
    let notepad = windows.join("notepad.exe");
    let ico = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"rsc\y-plore.ico");
    let text = folder.join("notes.txt");
    std::fs::write(&text, "x").expect("a text file");
    let imageres = windows.join(r"System32\imageres.dll");

    let mut files = vec![
        explorer.clone(),
        notepad.clone(),
        windows.join("regedit.exe"),
        // A program with no icon of its own.
        windows.join(r"System32\where.exe"),
        ico.clone(),
    ];
    let links: [Shortcut; 6] = [
        ("to-program.lnk", &explorer, None),
        ("to-program-own-icon.lnk", &notepad, Some((&imageres, 3))),
        ("to-folder.lnk", &windows, None),
        ("to-text.lnk", &text, None),
        ("to-ico.lnk", &ico, None),
        ("broken.lnk", Path::new(r"C:\no\such\program.exe"), None),
    ];
    for (name, target, icon) in links {
        let link = folder.join(name);
        match make_link(&link, target, icon) {
            Ok(()) => files.push(link),
            Err(error) => println!("could not make {name}: {error}"),
        }
    }
    files
}

/// A shortcut to make: its name, its target, an icon of its own.
type Shortcut<'a> = (&'a str, &'a Path, Option<(&'a Path, i32)>);

fn make_link(at: &Path, target: &Path, icon: Option<(&Path, i32)>) -> windows::core::Result<()> {
    // SAFETY: COM is initialised; the strings are NUL-terminated and outlive
    // the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target))?;
        if let Some((file, index)) = icon {
            link.SetIconLocation(&HSTRING::from(file), index)?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

/// One method, in this process: what each file gave, and what it cost.
fn run_method(method: &str, pixels_of: &Path) {
    com();
    let files = read_list(pixels_of);
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    // What the app has done before any file's own icon is wanted: the system
    // image list, and the lookups by extension.
    let _ = system_image_list_small();
    let mut by_type = IconIndex::new(false);
    let dir: Vec<u16> = Vec::new();
    for (name, attributes) in [
        ("x", 0x10),
        ("x.txt", 0x80),
        ("x.exe", 0x80),
        ("x.lnk", 0x80),
        ("x.ico", 0x80),
    ] {
        let name: Vec<u16> = name.encode_utf16().collect();
        by_type.index(&dir, &name, attributes);
    }

    let modules_before = modules();
    let memory_before = private_bytes();
    let (gdi_before, user_before) = gui_objects();

    let mut kept = Vec::new();
    let asked = if method == "nothing" {
        &[][..]
    } else {
        &files[..]
    };
    for (i, file) in asked.iter().enumerate() {
        let (icon, note) = match method {
            "reference" => (reference(file), String::new()),
            "index" => {
                let mut lookup = IconIndex::new(true);
                let (folder, name) = (file.parent(), file.file_name());
                let wide = |s: Option<&std::ffi::OsStr>| -> Vec<u16> {
                    s.map_or_else(Vec::new, |s| s.to_string_lossy().encode_utf16().collect())
                };
                let at = lookup.index(&wide(folder.map(Path::as_os_str)), &wide(name), 0x80);
                (None, format!("index {at}"))
            }
            "extract" => (extract(file, 0, size), String::new()),
            "link" => by_link(file, size),
            "handler" => by_handler(file, size),
            "ours" => match y_plore::fileicons::load(&file.to_string_lossy(), size) {
                Some(found) if found.of_type => (Some(found.icon), "of a type".to_string()),
                found => (found.map(|f| f.icon), String::new()),
            },
            "factory" => (
                IconCache::with_size(48).for_file(&file.to_string_lossy(), None),
                String::new(),
            ),
            _ => (None, "unknown method".to_string()),
        };
        // The reference's pixels are left beside the list of files.
        let reference = pixels_of.with_file_name(format!("reference-{i}.bin"));
        let pixels = icon.as_ref().and_then(|icon| icon.to_pixels(size));
        let look = match &pixels {
            None => "no icon".to_string(),
            Some(pixels) if method == "reference" => {
                let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
                let _ = std::fs::write(&reference, bytes);
                "an icon".to_string()
            }
            Some(pixels) => std::fs::read(&reference)
                .map_or_else(|_| "an icon".to_string(), |bytes| compare(pixels, &bytes)),
        };
        println!("  [{i:>2}] {look:<34} {note}");
        kept.extend(icon);
    }

    let (gdi, user) = gui_objects();
    println!(
        "  private bytes: +{} KB, GDI objects +{}, USER objects +{} ({} icons held, {size} px)",
        (private_bytes() as i64 - memory_before as i64) / 1024,
        gdi as i64 - gdi_before as i64,
        user as i64 - user_before as i64,
        kept.len()
    );
    let new: Vec<String> = modules().difference(&modules_before).cloned().collect();
    println!("  modules loaded: {} {}", new.len(), new.join(" "));
    // Last, so that it weighs on nothing above. The shell hands out the
    // slots of its list in order: the higher the slot a program not asked
    // about yet gets, the more of them the method took.
    let windows = std::env::var("SystemRoot").expect("SystemRoot");
    let probe: Vec<u16> = format!(r"{windows}\System32").encode_utf16().collect();
    let name: Vec<u16> = "cmd.exe".encode_utf16().collect();
    println!(
        "  system image list: a new program now gets slot {}",
        IconIndex::new(true).index(&probe, &name, 0x80)
    );
}

fn extract(file: &Path, index: i32, size: i32) -> Option<Icon> {
    Icon::extract(&file.to_string_lossy(), index, size)
}

fn reference(file: &Path) -> Option<Icon> {
    let mut info = SHFILEINFOW::default();
    // SAFETY: a NUL-terminated path and a buffer of the size given.
    let ok = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(file),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        )
    };
    // SAFETY: with SHGFI_ICON the handle is ours to destroy.
    (ok != 0 && !info.hIcon.is_invalid()).then(|| unsafe { Icon::from_raw(info.hIcon.0 as isize) })
}

/// A `.lnk` read as a file: the icon it names, else its target's if the
/// target carries one. No search for a target that moved.
fn by_link(file: &Path, size: i32) -> (Option<Icon>, String) {
    if !is(file, "lnk") {
        return (extract(file, 0, size), String::new());
    }
    match read_link(file) {
        Err(error) => (None, format!("cannot read the link: {error}")),
        Ok((icon, index, _)) if !icon.is_empty() => {
            let icon = expand(&icon);
            let note = format!("own icon: {icon},{index}");
            (Icon::extract(&icon, index, size), note)
        }
        Ok((_, _, target)) => {
            let target = PathBuf::from(expand(&target));
            if ["exe", "ico", "scr"].iter().any(|e| is(&target, e)) {
                let note = format!("target: {}", target.display());
                (extract(&target, 0, size), note)
            } else {
                (None, format!("by the target's type: {}", target.display()))
            }
        }
    }
}

/// The icon file and index of a link (the file may be empty), and its target.
fn read_link(file: &Path) -> windows::core::Result<(String, i32, String)> {
    let mut icon = [0u16; 1024];
    let mut target = [0u16; 1024];
    let mut index = 0;
    // SAFETY: COM is initialised; the buffers outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(file), STGM_READ)?;
        link.GetIconLocation(&mut icon, &mut index)?;
        let mut data = WIN32_FIND_DATAW::default();
        // 4: SLGP_RAWPATH, the path as stored.
        let _ = link.GetPath(&mut target, &mut data, 4);
    }
    Ok((text(&icon), index, text(&target)))
}

/// Asks the file's icon handler where its icon is, as the shell does.
fn by_handler(file: &Path, size: i32) -> (Option<Icon>, String) {
    match handler(file, size) {
        Ok(result) => result,
        Err(error) => (None, format!("failed: {error}")),
    }
}

fn handler(file: &Path, size: i32) -> windows::core::Result<(Option<Icon>, String)> {
    // SAFETY: COM is initialised; the id list is freed once, after the last
    // use of the child id that points into it.
    unsafe {
        let mut list: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(file), None, &mut list, 0, None)?;
        let mut child: *mut ITEMIDLIST = std::ptr::null_mut();
        let extractor = SHBindToParent::<IShellFolder>(list, Some(&mut child)).and_then(|folder| {
            folder.GetUIObjectOf::<IExtractIconW>(Default::default(), &[child.cast_const()], None)
        });
        CoTaskMemFree(Some(list.cast_const().cast()));
        let extractor = extractor?;
        let mut location = [0u16; 1024];
        let (mut index, mut flags) = (0i32, 0u32);
        extractor.GetIconLocation(0, &mut location, &mut index, &mut flags)?;
        let at = text(&location);
        let note = format!("{at},{index} flags {flags:#x}");
        let mut large = HICON::default();
        // The handler draws it, or leaves it to us (S_FALSE: no handle).
        let drawn = extractor.Extract(
            PCWSTR(location.as_ptr()),
            index as u32,
            Some(&mut large),
            None,
            size as u32,
        );
        if drawn.is_ok() && !large.is_invalid() {
            return Ok((Some(Icon::from_raw(large.0 as isize)), note));
        }
        // 8: GIL_NOTFILENAME, the location is not a file to read.
        let icon = (flags & 8 == 0).then(|| Icon::extract(&at, index, size));
        Ok((icon.flatten(), note))
    }
}

/// What an image costs in a list of our own, and whether it comes back.
fn run_memory() {
    com();
    let windows = std::env::var("SystemRoot").expect("SystemRoot");
    for size in [16, 20, 24, 32] {
        let Some(icon) = Icon::extract(&format!(r"{windows}\explorer.exe"), 0, size) else {
            println!("  no icon at {size}");
            continue;
        };
        const IMAGES: i32 = 1000;
        // SAFETY: a list of our own, destroyed at the end; the icon lives on.
        unsafe {
            let (gdi_before, _) = gui_objects();
            let before = private_bytes();
            let list = ImageList_Create(size, size, ILC_COLOR32, 0, 64);
            for _ in 0..IMAGES {
                ImageList_ReplaceIcon(list, -1, icon.handle());
            }
            let full = private_bytes();
            let (gdi, _) = gui_objects();
            // A slot used again must not grow it.
            for i in 0..IMAGES {
                ImageList_ReplaceIcon(list, i, icon.handle());
            }
            let reused = private_bytes();
            let _ = ImageList_SetImageCount(list, 32);
            let shrunk = private_bytes();
            println!(
                "  {size} px: {IMAGES} images +{} KB ({} bytes each, GDI objects +{}); all replaced {:+} KB; cut to 32: {:+} KB",
                kb(before, full),
                kb(before, full) * 1024 / i64::from(IMAGES),
                gdi as i64 - gdi_before as i64,
                kb(full, reused),
                kb(reused, shrunk),
            );
            let _ = ImageList_Destroy(Some(list));
        }
    }
}

fn kb(from: usize, to: usize) -> i64 {
    (to as i64 - from as i64) / 1024
}

fn is(file: &Path, extension: &str) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

fn expand(path: &str) -> String {
    y_plore::look::catalog::resolve(path, Path::new(""), |name| std::env::var(name).ok())
        .to_string_lossy()
        .into_owned()
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// How far `pixels` are from the reference's: the largest difference of any
/// channel, and how many pixels differ by more than rounding.
fn compare(pixels: &[u32], reference: &[u8]) -> String {
    let (mut largest, mut apart) = (0, 0);
    let side = pixels.len().isqrt();
    // Left, top, right, bottom of what differs.
    let mut area = (side, side, 0, 0);
    for (at, (pixel, other)) in pixels.iter().zip(reference.chunks_exact(4)).enumerate() {
        let difference = pixel
            .to_le_bytes()
            .iter()
            .zip(other)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        largest = largest.max(difference);
        if difference > 8 {
            let (x, y) = (at % side, at / side);
            area = (area.0.min(x), area.1.min(y), area.2.max(x), area.3.max(y));
            apart += 1;
        }
    }
    if apart == 0 {
        return format!("same (max {largest})");
    }
    let (left, top, right, bottom) = area;
    format!("{apart:>3} px differ, x {left}-{right} y {top}-{bottom}")
}

fn this_process() -> HANDLE {
    // SAFETY: a pseudo handle, nothing to close.
    unsafe { GetCurrentProcess() }
}

fn private_bytes() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: the extended structure, with its own size.
    let _ = unsafe {
        GetProcessMemoryInfo(
            this_process(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
    };
    counters.PrivateUsage
}

fn gui_objects() -> (u32, u32) {
    // SAFETY: only reads two counters.
    unsafe {
        (
            GetGuiResources(this_process(), GR_GDIOBJECTS),
            GetGuiResources(this_process(), GR_USEROBJECTS),
        )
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
