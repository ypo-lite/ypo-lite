//! `y-plore.xml` read again when it changes on disk (phase 4, slice 6): a
//! favourite added from the app, or the file edited by hand, reaches every
//! window without a restart.
//!
//! A thread waits on the file's folder (`FindFirstChangeNotificationW`),
//! reads the file when something there changes, and, if its bytes are not
//! the ones read last, parses it and posts the result to the receiving
//! window ([`WM_SETTINGS_READ`]), which hands it to every window
//! ([`WM_SETTINGS_APPLY`], see `toplevel::settings_read`). The receiver is
//! the most recently active window, kept in an atomic the thread can read
//! (a thread message would be lost while a menu or a drag runs its own
//! loop). A folder that does not exist yet (`%APPDATA%\Ypo-Lite` before the
//! first favourite) is looked for again every few seconds.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::PCWSTR;
use y_core::window::post_box;

use y_plore::settings::{Loaded, Settings};

use crate::ui::navbar::set_favourite_keys;
use crate::ui::sidebar;

pub use y_plore::msgs::{WM_SETTINGS_APPLY, WM_SETTINGS_READ};

/// An editor saves in steps (truncate, write): read after it settles.
const SETTLE: Duration = Duration::from_millis(200);
/// How often a folder that does not exist yet is looked for.
const LOOK_AGAIN: Duration = Duration::from_secs(5);

static RECEIVER: AtomicIsize = AtomicIsize::new(0);

/// The window that gets what the thread reads (the most recently active).
pub fn set_receiver(hwnd: HWND) {
    RECEIVER.store(hwnd.0 as isize, Ordering::Release);
}

/// The window of [`set_receiver`] (null before the first one): where other
/// threads post what is for the whole process.
pub fn receiver() -> HWND {
    HWND(RECEIVER.load(Ordering::Acquire) as _)
}

/// What the settings set for the whole process rather than one window: the
/// favourites the sidebar lists and their keys, and what the state file
/// keeps. What is wrong with the keys joins the warnings.
pub fn apply_process_wide(loaded: &mut Loaded) {
    crate::ui::toplevel::set_keep_trees(loaded.settings.session_tree);
    sidebar::set_favourites(&loaded.settings.favourites);
    crate::ui::toplevel::set_favourite_looks(&loaded.settings.favourites);
    // `<recent keep>` now, not only at the next start: 0 forgets them at once.
    crate::ui::toplevel::set_recent_keep(loaded.settings.recent_keep);
    let start = &loaded.settings.start_page;
    crate::ui::toplevel::set_start_page(&start.title, &start.look);
    let file = y_plore::settings::path();
    let base = file.parent().unwrap_or(Path::new(""));
    let catalog = crate::ui::looks::set_catalog(&loaded.settings.catalog, base);
    let style = crate::ui::looks::set_list_style(&loaded.settings.list);
    let folder_style = crate::ui::looks::set_folder_icons(crate::ui::looks::FolderIcons {
        places: loaded.settings.places_icons,
        tree: loaded.settings.tree_icons,
        tabs: loaded.settings.tab_icons,
        jump: loaded.settings.jump_icons,
        path_bar: loaded.settings.path_bar_icons,
    });
    if style && !loaded.settings.list.program_icons {
        crate::ui::filecache::clear();
    }
    let git_style = crate::ui::gitstyle::set(&loaded.settings.git.style);
    let marks = crate::ui::clipmarks::set_style(&loaded.settings.marks);
    if catalog || style || folder_style || git_style || marks {
        crate::ui::toplevel::looks_changed();
    }
    let warnings = set_favourite_keys(&loaded.settings.favourites);
    loaded.warnings.extend(warnings);
}

/// Starts watching `file`.
pub fn start(file: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("settings-watch".into())
        .spawn(move || watch(&file));
}

fn read(file: &Path) -> Option<Vec<u8>> {
    std::fs::read(file).ok()
}

fn watch(file: &Path) {
    let folder = match file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut last = read(file);
    let wide: Vec<u16> = folder
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    loop {
        // SAFETY: a NUL-terminated path; the handle is closed below.
        let handle = unsafe {
            FindFirstChangeNotificationW(
                PCWSTR(wide.as_ptr()),
                false,
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
            )
        };
        let Ok(handle) = handle else {
            std::thread::sleep(LOOK_AGAIN);
            // The folder may have been made, and the file with it.
            check(file, &mut last);
            continue;
        };
        loop {
            // SAFETY: our own change handle.
            if unsafe { WaitForSingleObject(handle, INFINITE) } != WAIT_OBJECT_0 {
                break;
            }
            std::thread::sleep(SETTLE);
            check(file, &mut last);
            // SAFETY: our own change handle.
            if unsafe { FindNextChangeNotification(handle) }.is_err() {
                break;
            }
        }
        // SAFETY: our own change handle, not used after.
        let _ = unsafe { FindCloseChangeNotification(handle) };
        std::thread::sleep(LOOK_AGAIN);
    }
}

/// Reads the file; if it is not what was read last, parses it and posts it.
fn check(file: &Path, last: &mut Option<Vec<u8>>) {
    let now = read(file);
    if now == *last {
        return;
    }
    let loaded = match &now {
        Some(bytes) => Settings::parse(&String::from_utf8_lossy(bytes)),
        None => Loaded::default(),
    };
    *last = now;
    // A window closing just now: the next one becomes the receiver. Not
    // delivered after that, the settings are dropped.
    let mut loaded = loaded;
    for _ in 0..10 {
        let window = HWND(RECEIVER.load(Ordering::Acquire) as _);
        if !window.is_invalid() {
            match post_box(window, WM_SETTINGS_READ, WPARAM(0), loaded) {
                Ok(()) => return,
                Err(back) => loaded = back,
            }
        }
        std::thread::sleep(SETTLE);
    }
}
