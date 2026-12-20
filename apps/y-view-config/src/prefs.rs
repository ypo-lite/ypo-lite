//! What the app remembers about how it is used: the screen that was open, in
//! `y-view-config.ini` next to the XML, never in it.

use std::path::{Path, PathBuf};

use y_core::config::Config;

use crate::Screen;

const FILE_NAME: &str = "y-view-config.ini";

const SECTION: &str = "ui";

/// The preferences file that goes with the settings file at `settings`.
fn path_for(settings: &Path) -> PathBuf {
    settings.with_file_name(FILE_NAME)
}

/// The screen last open; General if none is remembered, or one that is gone.
pub fn last_screen(settings: &Path) -> Screen {
    Config::load_from(path_for(settings))
        .get(SECTION, "screen")
        .and_then(Screen::from_tag)
        .unwrap_or_default()
}

/// Best effort: a read-only folder just means it isn't kept.
pub fn remember_screen(settings: &Path, screen: Screen) {
    let mut config = Config::load_from(path_for(settings));
    config.set(SECTION, "screen", screen.tag());
    let _ = config.save();
}
