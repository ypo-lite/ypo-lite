//! y-plore, the light file explorer of the suite. Phase 1 (see
//! `docs/design/skeleton.md`): a window with its own frame (a title-bar
//! strip with the one tab and the caption buttons), the navigation bar (back,
//! forward, up, the breadcrumb and the go-to box with completion), the
//! virtual list of the folder, and our own status bar. `--stats` puts the
//! memory in the status line and writes timings to `y-plore.log` next to the
//! executable (see `stats.rs`); F9 then trims the working set.
//!
//! ```text
//! y-plore [folder | --select <path>] [--stats] [--config <y-plore.xml>]
//! ```
//!
//! Without a folder, the last session's windows come back (phase 4, see
//! `y_plore::state` and `<session restore>`); with one, a window on it.
//! Ctrl+Shift+Q (or *Exit y-plore* in the system menu) closes every window
//! and keeps them all in the session.
//!
//! Keys: Ctrl+L, Alt+D or F4 open the go-to box (so does a click on the empty
//! part of the bar, or on a breadcrumb's chevron); Alt+←, Alt+→ and Alt+↑ go
//! back, forward and up; in the list Enter or a double-click opens, Backspace
//! goes up, F5 reads again, Ctrl+H shows or hides the hidden files, letters
//! jump to a name.

#![windows_subsystem = "windows"]

mod ui;

use std::time::Instant;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GA_ROOT, GetAncestor, GetMessageW, MSG, TranslateMessage,
};
use windows::core::Result;
use y_plore::folders;
use y_plore::model::Tab;
use y_plore::model::history::TabSet;
use y_plore::settings::{Loaded, Settings};
use y_plore::state::{self, store};

use crate::ui::navbar::{FAVOURITE_BASE, WM_NAV_SHORTCUT, favourite_for, shortcut_for};
use crate::ui::stats::Stats;
use crate::ui::{instance, settings_watch, toplevel};

/// What the command line asks to be shown: a folder, or with `--select
/// <path>` the folder of `path` and the name to select there.
struct Asked {
    folder: String,
    select: Option<String>,
}

/// The folder given on the command line, if any (not a switch, nor the path
/// after `--config`).
fn folder_argument() -> Option<Asked> {
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument.eq_ignore_ascii_case("--config") {
            arguments.next();
        } else if argument.eq_ignore_ascii_case("--select") {
            return arguments.next().map(selected);
        } else if !argument.starts_with("--") {
            return Some(Asked {
                folder: absolute(argument),
                select: None,
            });
        }
    }
    None
}

/// The folder `path` is in, and its name; a root is only opened.
fn selected(path: String) -> Asked {
    let path = absolute(path);
    let parts = std::path::Path::new(&path);
    match (parts.parent(), parts.file_name()) {
        (Some(folder), Some(name)) => Asked {
            folder: folder.display().to_string(),
            select: Some(name.to_string_lossy().into_owned()),
        },
        _ => Asked {
            folder: path,
            select: None,
        },
    }
}

/// What is handed to a running y-plore: the folder, then the name to select
/// after a `|`, which no name has.
fn handed(asked: Asked) -> String {
    match asked.select {
        Some(name) => format!("{}|{name}", asked.folder),
        None => asked.folder,
    }
}

/// `folder` made absolute against this process's current directory (which
/// the running process, if it gets it, does not share).
fn absolute(folder: String) -> String {
    std::path::absolute(&folder).map_or(folder, |p| p.display().to_string())
}

/// The folder to open: the one given, else the user's profile.
fn start_folder(given: Option<String>) -> String {
    given
        .unwrap_or_else(|| absolute(std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into())))
}

/// Opens the start's windows: the last session's (see `state::at_start`),
/// or one on the folder given (or the profile). The first window says what
/// was wrong in the configuration and the state files.
fn open_windows(stats: Option<Stats>) -> Result<()> {
    let path = store::path();
    let (state, notice) = store::load(&path);
    let (settings_file, folders_file) = (y_plore::settings::path(), folders::path());
    let mut loaded = Settings::load_from(&settings_file, &folders_file);
    // The favourites (sidebar, keys), and the files watched from now on.
    settings_watch::apply_process_wide(&mut loaded);
    settings_watch::start(settings_file, folders_file);
    loaded.warnings.extend(notice);
    let asked = folder_argument();
    let select = asked.as_ref().and_then(|asked| asked.select.clone());
    let given = asked.map(|asked| asked.folder);
    let (session, state) = state::at_start(state, loaded.settings.restore, given.is_some());
    let writer = store::Writer::start(path, toplevel::state_failed);
    if !writer.running() {
        let why = "The session will not be saved: Windows could not start a thread";
        loaded.warnings.push(why.to_string());
    }
    toplevel::begin_session(state, loaded.settings.recent_keep, writer);
    let settings = loaded.settings.clone();
    let mut warnings = Some(loaded.warnings);
    let mut next_loaded = || Loaded {
        settings: settings.clone(),
        warnings: warnings.take().unwrap_or_default(),
        malformed: false,
        kept: Default::default(),
    };
    let mut opened = false;
    // The most recently active last: it comes out on top.
    for window in session.windows {
        if let Some(tabs) = TabSet::restored(window.tabs, window.active) {
            opened |=
                toplevel::open_restored(tabs, window.place, stats, next_loaded(), window.pane)
                    .is_ok();
        }
    }
    if !opened {
        let first = Tab::new(&start_folder(given))
            .with_display(settings.new_tab_display)
            .with_folders_first(settings.folders_first);
        let tabs = TabSet::new(first);
        toplevel::open(tabs, None, stats, next_loaded(), Default::default())?;
    }
    if let Some(name) = select
        && let Some(window) = toplevel::most_recent()
    {
        toplevel::select_name(window, name);
    }
    Ok(())
}

fn main() -> Result<()> {
    // The shell menu's helper process is this executable (see menuhost.rs).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--host") {
        return y_plore::shell::menuhost::run_host(&args[1..]);
    }
    // So is the one that opens files (openhost.rs).
    if args.first().map(String::as_str) == Some(y_plore::shell::openhost::ARG) {
        std::process::exit(y_plore::shell::openhost::run(&args[1..]));
    }
    ui::frameid::init();
    let started = Instant::now();
    // One process: a y-plore already running takes the folder (see
    // instance.rs), and this one has nothing left to do.
    if !instance::own_process() && instance::hand_over(folder_argument().map(handed).as_deref()) {
        return Ok(());
    }
    // `--stats`: memory in the status line and a log of timings (stats.rs).
    let stats = std::env::args()
        .any(|a| a == "--stats")
        .then(|| Stats::start(started));
    // OLE (COM, single-threaded apartment, plus drag and drop and the
    // clipboard) on the UI thread, once, before any window: opening a file
    // through the shell wants COM, the list's drop target wants OLE.
    // `--no-com` skips it, to measure what it costs (see docs/development.md).
    // SAFETY: balanced by OleUninitialize at the end.
    let com = !std::env::args().any(|a| a == "--no-com") && unsafe { OleInitialize(None) }.is_ok();
    if let Some(stats) = &stats {
        stats.log(format!(
            "startup: COM on the UI thread: {}",
            if com { "yes" } else { "no (--no-com)" }
        ));
    }
    open_windows(stats)?;
    if let Some(stats) = &stats {
        stats.log(format!(
            "startup: window shown {:.1} ms after main began",
            stats.since_start().as_secs_f64() * 1000.0
        ));
    }

    // Our own loop, so the window-wide shortcuts work whichever child has the
    // focus (y_core's loop has no hook for that), in whichever of our
    // windows; the loop ends with the last window (see `toplevel`).
    let mut msg = MSG::default();
    // SAFETY: the standard message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            // Ours first, then the favourites' keys.
            let value = shortcut_for(&msg)
                .map(|shortcut| shortcut as usize)
                .or_else(|| favourite_for(&msg).map(|index| FAVOURITE_BASE + index));
            let root = value.map(|_| GetAncestor(msg.hwnd, GA_ROOT));
            if let (Some(value), Some(root)) = (value, root)
                && toplevel::is_ours(root)
            {
                y_core::window::post(root, WM_NAV_SHORTCUT, WPARAM(value), LPARAM(0));
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // The last session is on disk before the process ends.
        toplevel::end_session();
        if com {
            OleUninitialize();
        }
    }
    Ok(())
}
