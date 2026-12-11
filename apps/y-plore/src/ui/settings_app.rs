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

use std::path::{Path, PathBuf};
use std::process::Command;

use y_plore::ipc::CONFIG_EXE;
pub use y_plore::ipc::Screen;

/// Opens the settings app on `screen` for the `y-plore.xml` in use. `hint`
/// says what to change, as in the file (`<recent keep="0">`), for when the
/// file is opened instead; empty: nothing in particular. What to tell the
/// user.
pub fn open(screen: Screen, hint: &str) -> String {
    let settings = y_plore::settings::path();
    if let Some(app) = beside_us(CONFIG_EXE) {
        let started = Command::new(&app)
            .arg("--config")
            .arg(&settings)
            .arg("--screen")
            .arg(screen.word())
            .spawn();
        return match started {
            Ok(_) => "The settings are open".to_string(),
            Err(error) => format!("Cannot start {}: {error}", app.display()),
        };
    }
    let file = if screen.is_folders() {
        settings.with_file_name(y_plore::folders::FILE_NAME)
    } else {
        settings
    };
    let name = file
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let what = if hint.is_empty() {
        String::new()
    } else {
        format!(", set {hint} there")
    };
    // On the UI thread: see the module's comment.
    if file.is_file() {
        y_core::shell::open(&file);
        format!("{CONFIG_EXE} is not installed: {name} is open{what}")
    } else {
        if let Some(folder) = file.parent().filter(|f| f.is_dir()) {
            y_core::shell::open(folder);
        }
        format!(
            "{CONFIG_EXE} is not installed and there is no {}{what} (rsc\\y-plore.xml is an example)",
            file.display()
        )
    }
}

/// `name` in the folder of our executable, if it is there.
fn beside_us(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent().unwrap_or(Path::new("")).join(name);
    // On the UI thread: see the module's comment.
    path.is_file().then_some(path)
}
