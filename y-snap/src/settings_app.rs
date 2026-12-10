//! Opening the settings app, or the configuration file itself.

use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
use windows::core::HSTRING;
use y_core::tray::Notify;

use crate::{YSnap, config, ipc};

impl YSnap {
    /// `y-snap-config.exe`, expected next to this executable — the two ship
    /// together. `None` when it is not there.
    pub(crate) fn settings_app(&self) -> Option<std::path::PathBuf> {
        std::env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name(ipc::CONFIG_EXE))
            .filter(|app| app.is_file())
    }

    /// Opens the settings app. Without it, falls back to the
    /// file itself, saying why, so "Settings…" never silently does nothing.
    /// The settings app is single-instance: a second click brings the open
    /// window forward rather than opening another.
    pub(crate) fn open_settings(&mut self) {
        let Some(app) = self.settings_app() else {
            let message = format!(
                "{} isn't installed next to y-snap — opening the file instead.",
                ipc::CONFIG_EXE
            );
            self.notify("Settings", &message, Notify::Info);
            self.open_config();
            return;
        };
        shell_open(&app);
    }

    /// Opens `y-snap.xml` in whatever edits `.xml` files.
    pub(crate) fn open_config(&mut self) {
        let path = self
            .settings()
            .map_or_else(config::path, |settings| settings.path.clone());

        if !path.is_file() {
            let message = format!("There is no file at {}", path.display());
            self.notify("Configuration", &message, Notify::Error);
            return;
        }

        shell_open(&path);
    }
}

/// `ShellExecute`'s "open" on `path` — runs an executable, or opens a file
/// with its associated application.
fn shell_open(path: &std::path::Path) {
    let file = HSTRING::from(path.as_os_str());
    unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &file,
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
}
