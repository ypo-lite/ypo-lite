//! Opening the settings app, or the configuration file itself.

use y_core::shell;
use y_core::tray::Notify;

use crate::{YSnap, config, ipc};

impl YSnap {
    /// `y-snap-config.exe`, expected next to this executable — the two ship
    /// together. `None` when it is not there.
    pub(crate) fn settings_app(&self) -> Option<std::path::PathBuf> {
        y_core::companion::beside(ipc::CONFIG_EXE)
    }

    /// Opens the settings app. Without it, falls back to the
    /// file itself, saying why, so "Settings…" never silently does nothing.
    /// The settings app is single-instance: a second click brings the open
    /// window forward rather than opening another.
    pub(crate) fn open_settings(&mut self) {
        let file = self
            .settings()
            .map_or_else(config::path, |settings| settings.path.clone());
        if let Some(message) = y_core::companion::open_settings(ipc::CONFIG_EXE, &file) {
            self.notify("Settings", &message, Notify::Info);
        }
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

        shell::open(&path);
    }
}
