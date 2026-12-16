//! The settings file in the running app: reading it, applying it, and opening
//! it or its settings app.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::HWND;
use y_core::{shell, window};
use y_textedit::Options;

use super::{App, Document};
use crate::config::{self, Config};
use crate::identity::names;
use crate::preview::{Page, Preview};

/// The smallest and largest text, as the settings file allows.
const SIZES: (f32, f32) = (6.0, 72.0);

fn zoomed(size: f32, zoom: f32) -> f32 {
    (size * zoom).clamp(SIZES.0, SIZES.1)
}

/// Whether two paths name the same file.
pub(super) fn same_file(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).ok();
    full(a).is_some_and(|a| full(b) == Some(a))
}

impl App {
    /// Reads the file, if there is one, and applies it. What is wrong is said
    /// in the status bar; a file that cannot be read leaves the settings as
    /// they are.
    pub(super) fn load_config(&mut self) {
        let path = config::path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(error) => {
                self.notice = Some(format!("{}: {error}", names::get().settings_file));
                return;
            }
        };
        match Config::parse(&text) {
            Ok((mut config, mut warnings)) => {
                if let Some(folder) = path.parent() {
                    warnings.extend(config.load_themes(folder));
                }
                self.notice = warnings.first().map(|first| {
                    let more = match warnings.len() - 1 {
                        0 => String::new(),
                        n => format!(" (and {n} more)"),
                    };
                    format!("{}: {first}{more}", names::get().settings_file)
                });
                self.apply_config(config);
            }
            Err(error) => {
                self.notice = Some(format!("{} not read: {error}", names::get().settings_file))
            }
        }
    }

    /// The file or a theme may have changed: reads them again.
    pub(super) fn reload_config(&mut self, hwnd: HWND) {
        // What was wrong before may no longer be.
        self.notice = None;
        self.load_config();
        self.start_counting_timer(hwnd);
        let sections = self.config.host.clone();
        self.with_host(hwnd, |host, cx| host.settings(cx, &sections));
        self.changed(hwnd);
        window::invalidate(hwnd, None);
    }

    fn apply_config(&mut self, config: Config) {
        self.frame.set_pinned_style(config.pinned);
        let new_renderer = config.renderer != self.config.renderer;
        if new_renderer {
            self.preview_pane.preview = Preview::new(config.renderer);
        }
        if new_renderer {
            // Its layout was measured by the former renderer.
            for text in self.documents.iter_mut().filter_map(Document::text_mut) {
                text.page = Page::default();
            }
        }
        let clipboard_changed = config.clipboard != self.config.clipboard;
        self.config = config;
        if self.config.recent_files == 0 {
            // None is wanted: none is left on disk.
            self.save_recent(&[]);
        }
        if clipboard_changed {
            self.keep_clipboard();
        }
        self.apply_options();
    }

    /// The editor's settings, the zoom over them.
    pub(super) fn options(&self) -> Options {
        let mut options = self.config.editor.clone();
        let zoom = self.zoom.percent as f32 / 100.0;
        options.face.size = zoomed(options.face.size, zoom);
        for own in &mut options.fonts {
            own.size = own.size.map(|size| zoomed(size, zoom));
        }
        options
    }

    pub(super) fn apply_options(&mut self) {
        let options = self.options();
        for text in self.documents.iter_mut().filter_map(Document::text_mut) {
            text.view.set_options(&options);
        }
    }

    /// Starts the settings app, which brings itself forward if it is open;
    /// without one next to the application, opens the file and says why.
    pub(super) fn open_settings(&mut self, hwnd: HWND) {
        let app = std::env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name(names::get().config_exe))
            .filter(|app| app.is_file());
        match app {
            Some(app) => shell::open(&app),
            None => {
                self.open_settings_file(hwnd);
                self.notice.get_or_insert_with(|| {
                    let ours = names::get();
                    format!(
                        "{} is not next to {}: this is the settings file",
                        ours.config_exe, ours.title
                    )
                });
            }
        }
    }

    /// Opens the settings file in a tab, writing it first, with the defaults,
    /// if there is none.
    pub(super) fn open_settings_file(&mut self, hwnd: HWND) {
        let path = config::path();
        if !path.is_file() {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, names::get().default_settings));
            if let Err(error) = written {
                self.notice = Some(format!("Cannot write {}: {error}", path.display()));
                return;
            }
        }
        self.show_file(hwnd, &path);
    }
}
