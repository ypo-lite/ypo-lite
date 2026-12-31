//! The settings app, and reading `y-view.xml` again when it has saved.

use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use y_core::shell;
use y_core::window;
use y_view::{command, config, ipc};

use super::window::App;

impl App {
    /// Starts the settings app; without it, opens `y-view.xml` in whatever
    /// edits it, written first if absent.
    pub(super) fn open_settings(&mut self, hwnd: HWND) {
        if let Some(editor) = shell::beside_us(ipc::CONFIG_EXE) {
            shell::open(&editor);
            return;
        }
        let path = config::path();
        if !path.exists() {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, config::SAMPLE));
            if let Err(error) = written {
                self.warnings.push(format!("Settings not written: {error}"));
                window::invalidate(hwnd, None);
                return;
            }
        }
        shell::open(&path);
    }

    /// Reads the settings again and applies them to what is on screen; a file
    /// that cannot be read leaves those in use, and says why. Nothing is
    /// written.
    pub(super) fn reload_settings(&mut self, hwnd: HWND) {
        let (new, warnings) = match config::read(&config::path()) {
            Ok(read) => read,
            Err(error) => {
                self.warnings = vec![format!("Settings not applied: {error}")];
                window::invalidate(hwnd, None);
                return;
            }
        };
        let old = std::mem::replace(&mut self.config, new);
        self.warnings = warnings;
        self.keys = Rc::new(command::key_table(&self.config.keys).0);
        if self.config.background != old.background {
            self.follow_system_theme(hwnd);
        }
        if let Some(side) = &mut self.browser.side {
            if self.config.sidebar_width != old.sidebar_width {
                let scale = window::dpi_scale(hwnd);
                side.set_width_px(f32::from(self.config.sidebar_width) * scale, scale);
            }
            if self.config.sidebar_folders != old.sidebar_folders {
                side.set_view(self.config.sidebar_folders);
            }
        }
        if self.tab.walk.sort() != self.config.sort {
            self.tab.walk.resort(self.config.sort);
        }
        if self.config.show == old.show {
            // Lays out, and asks for what is now to be decoded.
            self.arrive(hwnd);
        } else {
            self.relist(hwnd);
        }
        window::invalidate(hwnd, None);
    }
}
