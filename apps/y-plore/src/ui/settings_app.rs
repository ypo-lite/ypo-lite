//! Opening the settings app, `y-plore-config.exe`, on one of its screens
//! (`apps/y-plore-config/docs/design/architecture.md`, D0.3 and D4): *Settings…* in the
//! window menu and `Ctrl+,`, *Manage favourites…* and *Manage folder looks…*
//! in the sidebar's menu, *Stop remembering folders…* on the start page.
//! y-plore never writes `y-plore.xml`: a setting the user asks to change from
//! y-plore is changed there.
//!
//! The app is looked for next to `y-plore.exe` and given the files in use
//! (`--config`) and the screen (`--screen`, see [`Screen`]). Without it, the
//! file the screen edits is opened (in the program Windows gives `.xml`
//! files), with a note of what to change; without that file either, its
//! folder.
//!
//! The checks that these are there (`is_file`, `is_dir`) read the disk on the
//! UI thread, the one exception to that rule: they look at our own folder and
//! the settings file's, both local, once, on a click of the user, who waits
//! for that window anyway. A worker would add more than it saves.

use std::ffi::OsStr;

use y_plore::ipc::CONFIG_EXE;
pub use y_plore::ipc::Screen;

/// Opens the settings app on `screen` for the `y-plore.xml` in use. `hint`
/// says what to change, as in the file (`<recent keep="0">`), for when the
/// file is opened instead; empty: nothing in particular. What to tell the
/// user.
pub fn open(screen: Screen, hint: &str) -> String {
    let settings = y_plore::settings::path();
    let file = if screen.is_folders() {
        settings.with_file_name(y_plore::folders::FILE_NAME)
    } else {
        settings.clone()
    };
    let arguments = [
        OsStr::new("--config"),
        settings.as_os_str(),
        OsStr::new("--screen"),
        OsStr::new(screen.word()),
    ];
    // On the UI thread: see the module's comment.
    match y_core::companion::open_settings_with(CONFIG_EXE, arguments, &file) {
        None => "The settings are open".to_string(),
        Some(message) if hint.is_empty() => message,
        Some(message) => format!("{message}, set {hint} there"),
    }
}
