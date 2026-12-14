//! What the app remembers about how the user likes to work: never part of
//! `y-dit.xml`, which y-dit reads and a person may share. The screen that was
//! open, in `y-dit-config.ini` next to it.

use std::path::{Path, PathBuf};

use y_core::config::Config;

use crate::screens::Screen;

pub const FILE_NAME: &str = "y-dit-config.ini";

const SECTION: &str = "ui";

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Prefs {
    pub last_screen: Screen,
}

/// The preferences file that goes with the settings file at `config`.
pub fn path_for(config: &Path) -> PathBuf {
    config.with_file_name(FILE_NAME)
}

impl Prefs {
    /// Missing or unreadable values are the defaults: a preference is never
    /// worth refusing to start over.
    pub fn load(path: &Path) -> Self {
        Self::from_config(&Config::load_from(path.to_owned()))
    }

    /// Best effort: a read-only folder just means the preference isn't kept.
    pub fn save(&self, path: &Path) {
        let mut config = Config::load_from(path.to_owned());
        config.set(SECTION, "screen", self.last_screen.tag());
        let _ = config.save();
    }

    fn from_config(config: &Config) -> Self {
        Self {
            last_screen: config
                .get(SECTION, "screen")
                .and_then(Screen::from_tag)
                .unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_round_trips_and_a_stale_one_is_general() {
        let never_written = std::env::temp_dir().join("y-dit-config-prefs-never-written.ini");
        let mut config = Config::load_from(never_written);
        assert_eq!(Prefs::from_config(&config).last_screen, Screen::General);
        config.set(SECTION, "screen", "keys");
        assert_eq!(Prefs::from_config(&config).last_screen, Screen::Keys);
        config.set(SECTION, "screen", "gone");
        assert_eq!(Prefs::from_config(&config).last_screen, Screen::General);
    }
}
