//! `y-plore.xml` and `y-plore-folders.xml` read again when either changes on
//! disk (phase 4, slice 6): a favourite added from the app or the settings
//! app, or a file edited by hand, reaches every window without a restart.
//!
//! A thread waits on the files' folder (`FindFirstChangeNotificationW`; the
//! two are next to each other), reads them when something there changes,
//! and, if their bytes are not the ones read last, parses them and posts the result to the receiving
//! window ([`WM_SETTINGS_READ`]), which hands it to every window
//! ([`WM_SETTINGS_APPLY`], see `toplevel::settings_read`). The receiver is
//! the most recently active window, kept in an atomic the thread can read
//! (a thread message would be lost while a menu or a drag runs its own
//! loop). A folder that does not exist yet (`%APPDATA%\Ypo-Lite` before the
//! first favourite) is looked for again every few seconds.

use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::PCWSTR;
use y_core::window::post_box;

pub use y_explorer::process_window::{receiver, set_receiver};
use y_plore::places::Listed;
use y_plore::settings::favourites::{self, Favourite};
use y_plore::settings::{Loaded, Settings};
use y_plore::worker;

use crate::ui::navbar::{set_favourite_keys, set_key_table};
use crate::ui::sidebar;

pub use y_plore::msgs::{WM_SETTINGS_APPLY, WM_SETTINGS_READ};

/// An editor saves in steps (truncate, write): read after it settles.
const SETTLE: Duration = Duration::from_millis(200);
/// How often a folder that does not exist yet is looked for.
const LOOK_AGAIN: Duration = Duration::from_secs(5);

/// The favourites as the sidebar lists them, their keys from their order.
fn listed(favourites: &[Favourite]) -> Vec<Listed> {
    favourites
        .iter()
        .zip(favourites::keys(favourites))
        .map(|(f, key)| Listed {
            name: f.name.clone(),
            path: f.path.clone(),
            key: key.map(|k| k.label()).unwrap_or_default(),
        })
        .collect()
}

/// What the settings set for the whole process rather than one window: the
/// favourites the sidebar lists and their keys, and what the state file
/// keeps. What is wrong with the keys joins the warnings.
pub fn apply_process_wide(loaded: &mut Loaded) {
    crate::ui::toplevel::set_keep_trees(loaded.settings.session_tree);
    sidebar::set_favourites(listed(&loaded.settings.favourites));
    sidebar::set_arrangement(loaded.settings.places);
    crate::ui::toplevel::set_favourite_looks(&loaded.settings.favourites);
    crate::ui::toplevel::set_folder_looks(&loaded.settings.looks);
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
    set_key_table(&loaded.settings.keys);
    let warnings = set_favourite_keys(&loaded.settings.favourites);
    loaded.warnings.extend(warnings);
}

/// The two files watched: the settings, and the folders' file next to it.
struct Files {
    settings: PathBuf,
    folders: PathBuf,
}

/// Starts watching `settings` and `folders` (in the same folder).
pub fn start(settings: PathBuf, folders: PathBuf) {
    let files = Files { settings, folders };
    worker::spawn("settings-watch", move || watch(&files));
}

/// Both files' bytes (`None`: not there).
type Bytes = (Option<Vec<u8>>, Option<Vec<u8>>);

fn read(files: &Files) -> Bytes {
    (
        std::fs::read(&files.settings).ok(),
        std::fs::read(&files.folders).ok(),
    )
}

fn watch(files: &Files) {
    let folder = match files.settings.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut last = read(files);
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
            check(files, &mut last);
            continue;
        };
        loop {
            // SAFETY: our own change handle.
            if unsafe { WaitForSingleObject(handle, INFINITE) } != WAIT_OBJECT_0 {
                break;
            }
            std::thread::sleep(SETTLE);
            check(files, &mut last);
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

/// Reads the files; if they are not what was read last, parses them and
/// posts the result.
fn check(files: &Files, last: &mut Bytes) {
    let now = read(files);
    if now == *last {
        return;
    }
    let text = |bytes: &Option<Vec<u8>>| {
        bytes
            .as_ref()
            .map(|b| String::from_utf8_lossy(b).into_owned())
    };
    let (settings, folders) = (text(&now.0), text(&now.1));
    let loaded = Settings::parse_both(settings.as_deref(), folders.as_deref());
    *last = now;
    // A window closing just now: the next one becomes the receiver. Not
    // delivered after that, the settings are dropped.
    let mut loaded = loaded;
    for _ in 0..10 {
        let window = receiver();
        if !window.is_invalid() {
            match post_box(window, WM_SETTINGS_READ, WPARAM(0), loaded) {
                Ok(()) => return,
                Err(back) => loaded = back,
            }
        }
        std::thread::sleep(SETTLE);
    }
}
