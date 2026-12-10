//! The tray icon's context menu and what its items do: the icon itself, the
//! settings and configuration files, the start-with-Windows toggle, About.

use super::*;

impl YCoustic {
    /// Puts on the tray icon what the `<tray icon>` rule decides from the
    /// devices (`appearance::decide`). With the default `fixed` rule nothing is
    /// read and the icon is never touched. Touches the icon only when the
    /// appearance changed. Outside changes (the Sound panel, a laptop key)
    /// arrive through the watchers.
    pub(super) fn refresh_tray_icon(&mut self) {
        let Some(rule) = self.settings.as_ref().map(|settings| settings.tray.icon) else {
            return;
        };
        let inputs = Inputs {
            microphone: if rule.reads_microphone() {
                Microphones::resolve()
                    .and_then(|microphones| microphones.state())
                    .ok()
            } else {
                None
            },
        };
        let appearance = appearance::decide(rule, &inputs);
        if appearance == self.appearance {
            return;
        }
        self.appearance = appearance;

        let (icon, tooltip) = match appearance {
            Appearance::Normal => (app_icon_or_stock(IconSize::Small), APP.name),
            Appearance::MicMuted => (muted_icon(), "Y-Coustic: microphone muted"),
        };
        if let Some(tray) = self.tray.as_mut() {
            // Cosmetic: a refusal leaves the previous icon and tooltip until the next change.
            let _ = tray.set_icon(icon);
            let _ = tray.set_tooltip(tooltip);
        }
    }

    pub(super) fn show_context_menu(&mut self, hwnd: HWND, position: POINT) {
        let Ok(mut menu) = PopupMenu::new() else {
            return;
        };
        // A failed `add_*` leaves that item out of this menu, and the next opening
        // tries again: there is nothing to do with the error.
        let _ = menu.add_disabled_item(APP.name);
        let _ = menu.add_disabled_item(&format!("{} hotkeys", self.bindings.len()));
        let _ = menu.add_separator();

        // The same submenu as in every Ypo-Lite app.
        if let Ok(configuration) = PopupMenu::new() {
            let _ = configuration.add_item(IDM_SETTINGS, "Settings…");
            let _ = configuration.add_item(IDM_OPEN_CONFIG, &format!("Edit {}", config::FILE_NAME));
            let _ = configuration.add_item(IDM_RELOAD, "Reload configuration");
            let _ = configuration.add_separator();
            // Only when the configuration has volume keys to take over.
            if let Some(settings) = self.settings.as_ref()
                && settings.has_media_group()
            {
                let _ = configuration.add_check_item(
                    IDM_REPLACE_VOLUME,
                    "Replace the Windows volume indicator",
                    settings.replaces_windows_volume(),
                );
            }
            let _ = configuration.add_check_item(
                IDM_STARTUP,
                "Start with Windows",
                startup::is_enabled(STARTUP_NAME),
            );
            let _ = menu.add_submenu("Configuration", configuration);
        }
        let _ = menu.add_separator();
        let _ = menu.add_item(IDM_ABOUT, "About");
        let _ = menu.add_item(IDM_EXIT, "Exit");

        match menu.track(hwnd, position) {
            Some(IDM_RELOAD) => self.load(hwnd),
            Some(IDM_SETTINGS) => self.open_settings(),
            Some(IDM_OPEN_CONFIG) => self.open_config(),
            Some(IDM_REPLACE_VOLUME) => self.toggle_replace_volume(hwnd),
            Some(IDM_STARTUP) => self.toggle_startup(),
            Some(IDM_ABOUT) => self.show_about(),
            Some(IDM_EXIT) => window::quit(0),
            _ => {}
        }
        trim_memory();
    }

    /// Flips `plain` on the media keys between `windows` and `replace`, saves
    /// the configuration and registers again. The file is regenerated, so its
    /// comments are lost, as for any save by a program (see the configuration
    /// reference).
    fn toggle_replace_volume(&mut self, hwnd: HWND) {
        let Some(mut settings) = self.settings.clone() else {
            return;
        };
        settings.set_replace_windows_volume(!settings.replaces_windows_volume());

        if let Err(error) = settings.save() {
            let message = format!("Could not save {}: {error}", settings.path.display());
            self.notify("Configuration", &message, Notify::Error);
            return;
        }
        // Through the file, so what is registered is what is saved.
        self.load(hwnd);
    }

    /// Opens the configuration file, creating it from the shipped default
    /// first when there is none: the file a user wants to edit is the one
    /// that already says what the app is doing.
    /// `y-coustic-config.exe`, expected next to this executable: the two ship
    /// together. `None` when it is not there.
    fn settings_app(&self) -> Option<std::path::PathBuf> {
        std::env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name(ipc::CONFIG_EXE))
            .filter(|app| app.is_file())
    }

    /// Opens the settings app, which is single-instance: a second click brings the
    /// open window forward. Without it, falls back to the file itself and says
    /// why, so *Settings…* never silently does nothing.
    fn open_settings(&mut self) {
        let Some(app) = self.settings_app() else {
            let message = format!(
                "{} is not next to y-coustic: opening the file instead.",
                ipc::CONFIG_EXE
            );
            self.notify("Settings", &message, Notify::Info);
            self.open_config();
            return;
        };
        shell::open(&app);
    }

    fn open_config(&mut self) {
        let path = self
            .settings
            .as_ref()
            .map_or_else(config::path, |settings| settings.path.clone());

        if !path.is_file() {
            let created = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, config::DEFAULT_XML));
            if let Err(error) = created {
                let message = format!("Cannot create {}: {error}", path.display());
                self.notify("Configuration", &message, Notify::Error);
                return;
            }
        }
        shell::open(&path);
    }

    /// Flips the `Run` registration, telling the user when it fails.
    fn toggle_startup(&mut self) {
        let enable = !startup::is_enabled(STARTUP_NAME);
        if let Err(error) = startup::set_enabled(STARTUP_NAME, enable) {
            let message = format!("Could not change Start with Windows: {error}");
            self.notify(APP.name, &message, Notify::Error);
        }
    }

    /// The *About* balloon: version, what is loaded, what it costs.
    fn show_about(&mut self) {
        let version = product_version().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        let title = format!("{} {version}", APP.name);
        let path = self
            .settings
            .as_ref()
            .map_or_else(config::path, |settings| settings.path.clone());
        let memory = memory::working_set_bytes().map_or_else(
            || "unknown".to_owned(),
            |bytes| format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0)),
        );
        let body = format!(
            "Volume control by hotkey, mouse and overlay
Memory: {memory}
Config: {}",
            path.display()
        );
        if let Some(tray) = self.tray.as_mut() {
            let icon = app_icon_or_stock(IconSize::Large);
            let about = Notification::new(&title, &body)
                .level(Notify::User(icon))
                .large_icon();
            // As in `notify`: a balloon that cannot be shown is a message lost.
            let _ = tray.notify(&about);
        }
    }
}
