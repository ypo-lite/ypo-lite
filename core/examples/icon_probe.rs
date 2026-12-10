//! Probe S21 (phase 0 of `docs/design/file-icons-core-plan.md`): what each way
//! of getting an icon loads into the process, and whether it holds when asked
//! from several threads at once. The numbers go to `y-plore/docs/spikes.md`.
//!
//! ```text
//! cargo run --release -p y-core --example icon_probe            # everything
//! cargo run --release -p y-core --example icon_probe -- types [.ext ...]
//! cargo run --release -p y-core --example icon_probe -- compare
//! cargo run --release -p y-core --example icon_probe -- sheet      # PNGs to look at
//! ```
//!
//! No window, nothing written but a temporary folder (a text file and two
//! shortcuts, removed at the end). The user runs it: nothing here is started by
//! the build.
//!
//! * **cases**: each way of asking runs in **a process of its own** (the probe
//!   starts itself again), after what an app has done by then (the system image
//!   list and the lookups by extension, as `y-plore` does), so DLLs and private
//!   bytes are the way's own. Slot: the slot a program nobody asked about gets
//!   at the end (the baseline `nothing` says which is "none taken").
//! * **threads**: the cases that make icons, 4 threads x 25 rounds each, a fresh
//!   cache or call per round, as y-pop-config's loader does. Counts the rounds
//!   that gave no icon. (y-pop-config serialises stock and folder icons with a
//!   mutex since the shell failed from several threads at once.)
//! * **types**: where each type's icon is by `AssocQueryStringW(DEFAULTICON)`,
//!   and which types have none (those fall back to our own document icon).
//! * **compare**: the lean way's pixels against today's `IconCache`, at 16, 20,
//!   24, 32 and 48 px.
//!
//! The "lean" functions below are prototypes of what phase 1 to 3 put in
//! `y-core`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, WIN32_FIND_DATAW};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
    STGM_READ,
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
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_DEFAULTICON, AssocQueryStringW, ExtractIconExW, IShellLinkW, SHFILEINFOW,
    SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGSI_ICONLOCATION,
    SHGetFileInfoW, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO, SIID_DELETE,
    SIID_DOCNOASSOC, SIID_FOLDER, SIID_INFO, SIID_SETTINGS, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, HICON, SM_CXSMICON};
use windows::core::{HSTRING, Interface, PWSTR};
use y_core::icon::{Icon, IconCache, StockIcon};

const THREADS: usize = 4;
const ROUNDS: usize = 25;

/// Name, what it does. The first group is today's `IconCache`, the second the
/// lean prototypes.
const CASES: &[(&str, &str)] = &[
    ("nothing", "control: no icon asked for"),
    (
        "cache_txt",
        "IconCache::for_file(a .txt): SHGetFileInfoW(SHGFI_ICON)",
    ),
    (
        "cache_exe",
        "IconCache::for_file(two programs): ExtractIconExW",
    ),
    (
        "cache_index",
        "IconCache::for_file(imageres.dll, 3): ExtractIconExW",
    ),
    (
        "cache_exe48",
        "IconCache::with_size(48).for_file(a program): image factory",
    ),
    (
        "cache_lnk",
        "IconCache::for_file(two .lnk): SHGetFileInfoW(SHGFI_ICON)",
    ),
    (
        "cache_dir",
        "IconCache::for_directory: SHGetFileInfoW(SHGFI_ICON)",
    ),
    (
        "cache_stock",
        "IconCache::for_stock(Info, Delete, Settings): SHGSI_ICON",
    ),
    (
        "cache_store",
        "IconCache::for_store_app(the first installed one): image factory",
    ),
    ("lean_extractex", "ExtractIconExW on two programs, directly"),
    (
        "lean_extract",
        "SHDefExtractIconW on two programs (Icon::extract)",
    ),
    (
        "lean_extract48",
        "SHDefExtractIconW on two programs at 48 px",
    ),
    (
        "lean_type",
        "the type's DefaultIcon (.txt .png .zip .pdf), SHDefExtractIconW",
    ),
    ("lean_folder", "SIID_FOLDER's place, SHDefExtractIconW"),
    (
        "lean_stock",
        "SIID_INFO/DELETE/SETTINGS' places, SHDefExtractIconW",
    ),
    (
        "lean_doc",
        "SIID_DOCNOASSOC's place (our fallback), SHDefExtractIconW",
    ),
    ("lean_link", "IShellLinkW on two .lnk, SHDefExtractIconW"),
];

/// The cases run from several threads: what makes icons, not the controls.
const THREADED: &[&str] = &[
    "cache_txt",
    "cache_dir",
    "cache_stock",
    "cache_exe",
    "lean_extract",
    "lean_type",
    "lean_folder",
    "lean_stock",
    "lean_doc",
];

/// The files a case is given, in the order the driver writes them.
struct Files {
    explorer: String,
    notepad: String,
    imageres: String,
    text: String,
    link_program: String,
    link_icon: String,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--case") => run_case_process(&args[1], Path::new(&args[2])),
        Some("--threads") => run_threads_process(&args[1], Path::new(&args[2])),
        Some("types") => types(&args[1..]),
        Some("compare") => compare_all(),
        Some("sheet") => sheet(),
        _ => drive(),
    }
}

// ---- the driver -------------------------------------------------------------

fn drive() {
    com();
    let folder = std::env::temp_dir().join(format!("y-core-s16-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temporary folder");
    let files = test_files(&folder);
    let list = folder.join("files.txt");
    std::fs::write(&list, files.join("\n")).expect("the list of files");
    println!("== files");
    for file in &files {
        println!("  {file}");
    }

    let me = std::env::current_exe().expect("this executable");
    for (name, what) in CASES {
        println!("\n== {name}: {what}");
        child(&me, &["--case", name], &list);
    }
    println!("\n== threads: {THREADS} threads x {ROUNDS} rounds, a process per case");
    for name in THREADED {
        child(&me, &["--threads", name], &list);
    }
    println!("\n(run `types` and `compare` too: see the head of this file)");
    if let Err(error) = std::fs::remove_dir_all(&folder) {
        println!("could not remove {}: {error}", folder.display());
    }
}

fn child(me: &Path, args: &[&str], list: &Path) {
    let status = std::process::Command::new(me).args(args).arg(list).status();
    if !status.is_ok_and(|s| s.success()) {
        println!("  FAILED: the process did not end well");
    }
}

fn test_files(folder: &Path) -> Vec<String> {
    let windows = PathBuf::from(std::env::var("SystemRoot").expect("SystemRoot"));
    let explorer = windows.join("explorer.exe");
    let notepad = windows.join("notepad.exe");
    let imageres = windows.join(r"System32\imageres.dll");
    let text = folder.join("notes.txt");
    std::fs::write(&text, "x").expect("a text file");
    let program = folder.join("to-program.lnk");
    let icon = folder.join("to-program-own-icon.lnk");
    make_link(&program, &explorer, None).expect("a shortcut to a program");
    make_link(&icon, &notepad, Some((&imageres, 3))).expect("a shortcut with an icon");
    [explorer, notepad, imageres, text, program, icon]
        .iter()
        .map(|p| p.display().to_string())
        .collect()
}

fn make_link(at: &Path, target: &Path, icon: Option<(&Path, i32)>) -> windows::core::Result<()> {
    // SAFETY: COM is initialised; the strings outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target))?;
        if let Some((file, index)) = icon {
            link.SetIconLocation(&HSTRING::from(file), index)?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

fn read_files(list: &Path) -> Files {
    let text = std::fs::read_to_string(list).expect("the list of files");
    let mut lines = text.lines().map(str::to_owned);
    let mut next = || lines.next().expect("six files");
    Files {
        explorer: next(),
        notepad: next(),
        imageres: next(),
        text: next(),
        link_program: next(),
        link_icon: next(),
    }
}

// ---- one case, in this process ---------------------------------------------

fn run_case_process(name: &str, list: &Path) {
    com();
    let files = read_files(list);
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    prewarm();
    let modules_before = modules();
    let memory_before = private_bytes();
    let (gdi_before, user_before) = gui_objects();

    let found = if name == "nothing" {
        Vec::new()
    } else {
        run_case(name, &files, size)
    };
    for (label, icon) in &found {
        println!(
            "  {label:<34} {}",
            if icon.is_some() { "an icon" } else { "NO ICON" }
        );
    }

    let (gdi, user) = gui_objects();
    println!(
        "  private bytes: {:+} KB, GDI objects {:+}, USER objects {:+} ({size} px)",
        (private_bytes() as i64 - memory_before as i64) / 1024,
        gdi as i64 - gdi_before as i64,
        user as i64 - user_before as i64,
    );
    let new: Vec<String> = modules().difference(&modules_before).cloned().collect();
    println!("  modules loaded: {} {}", new.len(), new.join(" "));
    // Last, so that it weighs on nothing above: the slot a program nobody asked
    // about gets. The shell hands them out in order; `nothing` is "none taken".
    println!(
        "  system image list: a new program now gets slot {}",
        new_slot()
    );
    drop(found);
}

/// What the app has done before any icon is wanted: the system image list and
/// the lookups by extension (`y-plore`'s list does exactly this).
fn prewarm() {
    for (name, attributes) in [("x", 0x10u32), ("x.txt", 0x80), ("x.exe", 0x80)] {
        index_of(name, attributes, true);
    }
}

fn index_of(name: &str, attributes: u32, by_name_only: bool) -> i32 {
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_SYSICONINDEX
        | SHGFI_SMALLICON
        | if by_name_only {
            SHGFI_USEFILEATTRIBUTES
        } else {
            Default::default()
        };
    // SAFETY: a NUL-terminated name and a buffer of the size given.
    unsafe {
        SHGetFileInfoW(
            &HSTRING::from(name),
            FILE_FLAGS_AND_ATTRIBUTES(attributes),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    info.iIcon
}

fn new_slot() -> i32 {
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    index_of(&format!(r"{windows}\System32\cmd.exe"), 0, false)
}

type Found = Vec<(String, Option<Icon>)>;

fn run_case(name: &str, files: &Files, size: i32) -> Found {
    let programs = [&files.explorer, &files.notepad];
    let mut found: Found = Vec::new();
    let mut add = |label: String, icon: Option<Icon>| found.push((label, icon));
    match name {
        "cache_txt" => add(
            "notes.txt".into(),
            IconCache::with_size(size).for_file(&files.text, None),
        ),
        "cache_exe" => {
            let mut cache = IconCache::with_size(size);
            for file in programs {
                add(short(file), cache.for_file(file, None));
            }
        }
        "cache_index" => add(
            "imageres.dll,3".into(),
            IconCache::with_size(size).for_file(&files.imageres, Some(3)),
        ),
        "cache_exe48" => add(
            "explorer.exe at 48".into(),
            IconCache::with_size(48).for_file(&files.explorer, None),
        ),
        "cache_lnk" => {
            let mut cache = IconCache::with_size(size);
            for file in [&files.link_program, &files.link_icon] {
                add(short(file), cache.for_file(file, None));
            }
        }
        "cache_dir" => add("folder".into(), IconCache::with_size(size).for_directory()),
        "cache_stock" => {
            let mut cache = IconCache::with_size(size);
            for (label, stock) in [
                ("Info", StockIcon::Info),
                ("Delete", StockIcon::Delete),
                ("Settings", StockIcon::Settings),
            ] {
                add(label.into(), cache.for_stock(stock));
            }
        }
        "cache_store" => {
            let apps = y_core::apps_folder::store_apps();
            match apps.first() {
                Some(app) => add(
                    app.app_id.clone(),
                    IconCache::with_size(size).for_store_app(&app.app_id),
                ),
                None => println!("  (no Store app installed)"),
            }
        }
        "lean_extractex" => {
            for file in programs {
                add(short(file), extract_ex(file, size));
            }
        }
        "lean_extract" => {
            for file in programs {
                add(short(file), Icon::extract(file, 0, size));
            }
        }
        "lean_extract48" => {
            for file in programs {
                add(short(file), Icon::extract(file, 0, 48));
            }
        }
        "lean_type" => {
            for extension in [".txt", ".png", ".zip", ".pdf"] {
                add(
                    extension.into(),
                    type_location(extension)
                        .ok()
                        .and_then(|(file, index)| Icon::extract(&file, index, size)),
                );
            }
        }
        "lean_folder" => add("folder".into(), from_stock(SIID_FOLDER, size)),
        "lean_stock" => {
            for (label, id) in [
                ("Info", SIID_INFO),
                ("Delete", SIID_DELETE),
                ("Settings", SIID_SETTINGS),
            ] {
                add(label.into(), from_stock(id, size));
            }
        }
        "lean_doc" => add("document".into(), from_stock(SIID_DOCNOASSOC, size)),
        "lean_link" => {
            for file in [&files.link_program, &files.link_icon] {
                add(short(file), from_link(file, size));
            }
        }
        other => println!("  unknown case {other}"),
    }
    found
}

fn short(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_owned()
}

// ---- the threads -----------------------------------------------------------

fn run_threads_process(name: &str, list: &Path) {
    let files = read_files(list);
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let modules_before = modules();
    let memory_before = private_bytes();
    let (mut asked, mut failed) = (0, 0);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    com();
                    let (mut asked, mut failed) = (0, 0);
                    for _ in 0..ROUNDS {
                        for (_, icon) in run_case(name, &files, size) {
                            asked += 1;
                            failed += usize::from(icon.is_none());
                        }
                    }
                    (asked, failed)
                })
            })
            .collect();
        for worker in workers {
            let (a, f) = worker.join().unwrap_or((0, 0));
            asked += a;
            failed += f;
        }
    });
    println!(
        "  {name:<14} {failed:>4} of {asked:>4} without an icon; private bytes {:+} KB; {} modules",
        (private_bytes() as i64 - memory_before as i64) / 1024,
        modules().difference(&modules_before).count()
    );
}

// ---- the lean prototypes ---------------------------------------------------

/// Where the icon of the type `extension` (`.txt`) is: a file and an index, or
/// why there is none.
fn type_location(extension: &str) -> Result<(String, i32), String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: a NUL-terminated extension, a buffer of the length given.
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
        return Err(format!("no DefaultIcon ({found:?})"));
    }
    let written = text(&buffer[..(length as usize).saturating_sub(1).min(buffer.len())]);
    let (file, index) = parse_icon_location(&written).ok_or(format!("names no file: {written}"))?;
    let file = expand(&file);
    if Path::new(&file).is_file() {
        Ok((file, index))
    } else {
        Err(format!("the file is not there: {file}"))
    }
}

fn parse_icon_location(written: &str) -> Option<(String, i32)> {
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

/// `%VAR%` replaced, as the shell writes its locations.
fn expand(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%') {
            Some((name, tail)) => {
                match std::env::var(name) {
                    Ok(value) => out.push_str(&value),
                    Err(_) => out.push_str(&format!("%{name}%")),
                }
                rest = tail;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A stock icon's place, read without loading the icon.
fn stock_location(id: SHSTOCKICONID) -> Option<(String, i32)> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given.
    unsafe { SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let file = expand(&text(&info.szPath));
    (!file.is_empty()).then_some((file, info.iIcon))
}

fn from_stock(id: SHSTOCKICONID, size: i32) -> Option<Icon> {
    let (file, index) = stock_location(id)?;
    Icon::extract(&file, index, size)
}

/// A `.lnk`'s icon (its own, else its target's if that is a program).
fn from_link(file: &str, size: i32) -> Option<Icon> {
    let mut icon = [0u16; 1024];
    let mut target = [0u16; 1024];
    let mut index = 0;
    // SAFETY: COM is initialised; the buffers outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(file), STGM_READ)
            .ok()?;
        link.GetIconLocation(&mut icon, &mut index).ok()?;
        let mut data = WIN32_FIND_DATAW::default();
        let _ = link.GetPath(&mut target, &mut data, 4);
    }
    let (icon, target) = (expand(&text(&icon)), expand(&text(&target)));
    if !icon.is_empty() {
        Icon::extract(&icon, index, size)
    } else {
        Icon::extract(&target, 0, size)
    }
}

fn extract_ex(file: &str, size: i32) -> Option<Icon> {
    let wide = HSTRING::from(file);
    let mut icon = HICON::default();
    let (large, small) = if size > 16 {
        (Some(&mut icon as *mut HICON), None)
    } else {
        (None, Some(&mut icon as *mut HICON))
    };
    // SAFETY: one slot, one icon asked for.
    let got = unsafe { ExtractIconExW(&wide, 0, large, small, 1) };
    // SAFETY: the handle is ours to destroy.
    (got > 0 && !icon.is_invalid()).then(|| unsafe { Icon::from_raw(icon.0 as isize) })
}

// ---- types -----------------------------------------------------------------

fn types(extra: &[String]) {
    com();
    let common = "txt log md ini cfg json xml csv html htm css js ts rs toml yaml yml c cpp h cs py \
        java go sh bat cmd ps1 doc docx xls xlsx ppt pptx pdf rtf odt png jpg jpeg gif bmp ico svg webp \
        tif mp3 wav flac ogg m4a mp4 mkv avi mov webm zip 7z rar tar gz iso dll sys msi lnk url exe";
    let mut list: BTreeSet<String> = common.split_whitespace().map(|e| format!(".{e}")).collect();
    list.extend(
        extra
            .iter()
            .map(|e| format!(".{}", e.trim_start_matches('.'))),
    );
    let (mut with, mut without) = (0, 0);
    for extension in &list {
        match type_location(extension) {
            Ok((file, index)) => {
                with += 1;
                println!("  {extension:<7} {file},{index}");
            }
            Err(why) => {
                without += 1;
                println!("  {extension:<7} NONE: {why}");
            }
        }
    }
    println!("{with} types with an icon file, {without} without (they fall back)");
}

// ---- compare ---------------------------------------------------------------

fn compare_all() {
    com();
    let windows = std::env::var("SystemRoot").expect("SystemRoot");
    let explorer = format!(r"{windows}\explorer.exe");
    let folder = std::env::temp_dir().join(format!("y-core-s16c-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temporary folder");
    let text_file = folder.join("notes.txt");
    std::fs::write(&text_file, "x").expect("a text file");
    let text_file = text_file.display().to_string();

    println!("  lean against today's IconCache; max = the largest channel difference,");
    println!("  apart = pixels differing by more than 8 of 255");
    for size in [16, 20, 24, 32, 48] {
        println!("== {size} px");
        let mut cache = IconCache::with_size(size);
        let rows: [(&str, Option<Icon>, Option<Icon>); 6] = [
            (
                "program",
                Icon::extract(&explorer, 0, size),
                cache.for_file(&explorer, None),
            ),
            (
                "type .txt",
                type_location(".txt")
                    .ok()
                    .and_then(|(f, i)| Icon::extract(&f, i, size)),
                cache.for_file(&text_file, None),
            ),
            (
                "folder",
                from_stock(SIID_FOLDER, size),
                cache.for_directory(),
            ),
            (
                "stock Info",
                from_stock(SIID_INFO, size),
                cache.for_stock(StockIcon::Info),
            ),
            (
                "stock Delete",
                from_stock(SIID_DELETE, size),
                cache.for_stock(StockIcon::Delete),
            ),
            (
                "fallback doc vs .txt",
                from_stock(SIID_DOCNOASSOC, size),
                cache.for_file(&text_file, None),
            ),
        ];
        for (label, lean, today) in rows {
            let look = match (
                lean.and_then(|i| i.to_pixels(size)),
                today.and_then(|i| i.to_pixels(size)),
            ) {
                (Some(a), Some(b)) => difference(&a, &b),
                (None, _) => "lean: NO ICON".into(),
                (_, None) => "today: NO ICON".into(),
            };
            println!("  {label:<22} {look}");
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}

fn difference(a: &[u32], b: &[u32]) -> String {
    let (mut max, mut apart) = (0u8, 0);
    for (x, y) in a.iter().zip(b) {
        let d = x
            .to_le_bytes()
            .iter()
            .zip(y.to_le_bytes())
            .map(|(p, q)| p.abs_diff(q))
            .max()
            .unwrap_or(0);
        max = max.max(d);
        apart += usize::from(d > 8);
    }
    format!("max {max:>3}, apart {apart:>4} of {}", a.len())
}

// ---- process figures -------------------------------------------------------

fn com() {
    // SAFETY: once per thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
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

// ---- sheet -----------------------------------------------------------------

/// One PNG per size in the temporary folder: for each icon, today's `IconCache`
/// on the left and the lean call on the right, enlarged without smoothing, on a
/// light and a dark ground. To look at: numbers do not say which is sharper.
fn sheet() {
    com();
    let windows = std::env::var("SystemRoot").expect("SystemRoot");
    let explorer = format!(r"{windows}\explorer.exe");
    let folder = std::env::temp_dir().join("y-core-s21-sheets");
    std::fs::create_dir_all(&folder).expect("a folder for the sheets");
    let png_type = type_location(".png").ok();
    const ZOOM: usize = 6;
    for size in [16usize, 20, 24, 32, 48] {
        let px = size as i32;
        let mut cache = IconCache::with_size(px);
        let rows: [(Option<Icon>, Option<Icon>); 4] = [
            (
                cache.for_file(&explorer, None),
                Icon::extract(&explorer, 0, px),
            ),
            (
                png_type
                    .as_ref()
                    .and_then(|(f, _)| cache.for_file(f, Some(0))),
                png_type
                    .as_ref()
                    .and_then(|(f, i)| Icon::extract(f, *i, px)),
            ),
            (cache.for_directory(), from_stock(SIID_FOLDER, px)),
            (cache.for_stock(StockIcon::Info), from_stock(SIID_INFO, px)),
        ];
        let cell = size * ZOOM + 12;
        // Columns: today light, lean light, today dark, lean dark.
        let side = (4 * cell).max(rows.len() * cell);
        let mut canvas = vec![0xFF80_8080u32; side * side];
        for (row, (today, lean)) in rows.iter().enumerate() {
            for (column, icon) in [today, lean, today, lean].into_iter().enumerate() {
                let ground: [u8; 3] = if column < 2 { [0xF2; 3] } else { [0x20; 3] };
                let origin = (column * cell, row * cell);
                for y in 0..cell {
                    for x in 0..cell {
                        canvas[(origin.1 + y) * side + origin.0 + x] = opaque(ground, 0, 0);
                    }
                }
                let Some(pixels) = icon.as_ref().and_then(|i| i.to_straight_pixels(px)) else {
                    continue;
                };
                for y in 0..size * ZOOM {
                    for x in 0..size * ZOOM {
                        let p = pixels[(y / ZOOM) * size + x / ZOOM];
                        canvas[(origin.1 + 6 + y) * side + origin.0 + 6 + x] = opaque(ground, p, 1);
                    }
                }
            }
        }
        let path = folder.join(format!("sheet-{size}px.png"));
        let png = Icon::from_pixels(side as i32, &canvas).and_then(|i| i.to_png(side as i32));
        match png {
            Some(bytes) if std::fs::write(&path, &bytes).is_ok() => {
                println!("  {}", path.display())
            }
            _ => println!("  could not write {}", path.display()),
        }
    }
    println!(
        "rows: program, a .png file, folder, stock Info; columns: today, lean (light), today, lean (dark)"
    );
}

/// `pixel` (straight 0xAARRGGBB) over `ground`, as an opaque word; with `blend`
/// 0 just the ground.
fn opaque(ground: [u8; 3], pixel: u32, blend: u32) -> u32 {
    let alpha = if blend == 0 { 0 } else { (pixel >> 24) & 0xFF };
    let channel = |shift: u32, under: u8| {
        let over = (pixel >> shift) & 0xFF;
        (over * alpha + u32::from(under) * (255 - alpha)) / 255
    };
    0xFF00_0000 | channel(16, ground[0]) << 16 | channel(8, ground[1]) << 8 | channel(0, ground[2])
}
