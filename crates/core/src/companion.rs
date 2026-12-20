//! The program that ships beside an application — its settings app
//! (`y-pop-config.exe` next to `y-pop.exe`) — started the same way by every
//! application, with a fallback (by default the settings file) when it is not there.
//!
//! The settings app is started with `std::process::Command` (`CreateProcess`),
//! not `ShellExecute`: `ShellExecute` loads about thirty shell DLLs into the
//! *resident* process and they stay; `Command` adds one (`sechost.dll`).
//! Measured by the `shell_dlls` example.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where `name` (`y-pop-config.exe`) is: in the folder of the running
/// executable. `None` when it is not there.
pub fn beside(name: &str) -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(name);
    path.is_file().then_some(path)
}

/// [`open_settings_with`] without arguments.
pub fn open_settings(exe: &str, file: &Path) -> Option<String> {
    open_settings_with(exe, std::iter::empty::<&str>(), file)
}

/// [`open_settings_or`] whose fallback is the settings `file` (or its folder
/// when the file does not exist yet), opened by what Windows has registered
/// for it (`shell::open`): the right one for an application with no editor of
/// its own.
pub fn open_settings_with(
    exe: &str,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    file: &Path,
) -> Option<String> {
    open_settings_or(exe, arguments, || {
        let shown = if file.is_file() {
            file
        } else {
            file.parent().filter(|folder| folder.is_dir())?
        };
        crate::shell::open(shown);
        Some(format!(
            "{exe} is not installed next to this program: {} is open",
            shown.display()
        ))
    })
}

/// Opens the settings app `exe` with `arguments`. When it is not installed
/// next to this program, runs `fallback` instead: an application that shows
/// its settings in its own interface (`y-dit`, `y-code`) opens them there.
/// `None` when all went well; otherwise what to tell the user (from the
/// fallback, or the reason the settings app didn't start).
///
/// The settings apps are single-instance: a second start hands its arguments
/// to the window already open.
pub fn open_settings_or(
    exe: &str,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    fallback: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let Some(program) = beside(exe) else {
        return fallback();
    };
    Command::new(program)
        .args(arguments)
        .spawn()
        .err()
        .map(|error| format!("{exe} didn't start: {error}"))
}
