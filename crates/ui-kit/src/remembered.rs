//! The screen a settings app had open, kept for its next run in the app's own
//! `.ini` next to the settings file, never in that file: the application reads
//! it and a person may share it.

use std::path::Path;

use y_core::config::Config;

const SECTION: &str = "ui";
const KEY: &str = "screen";

/// The name of the screen last open, from `ini` next to `settings`. `None` if
/// nothing is remembered; a name may be of a screen that is gone.
pub fn screen(settings: &Path, ini: &str) -> Option<String> {
    let config = Config::load_from(settings.with_file_name(ini));
    config.get(SECTION, KEY).map(str::to_owned)
}

/// Keeps `name` as the screen open. Best effort: a read-only folder just means
/// it isn't kept.
pub fn keep_screen(settings: &Path, ini: &str, name: &str) {
    let mut config = Config::load_from(settings.with_file_name(ini));
    config.set(SECTION, KEY, name);
    let _ = config.save();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_is_read_back_from_beside_the_settings() {
        let folder = std::env::temp_dir().join(format!("ui-kit-screen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("temp folder");
        let settings = folder.join("app.xml");
        assert_eq!(screen(&settings, "app-config.ini"), None);
        keep_screen(&settings, "app-config.ini", "keys");
        assert_eq!(screen(&settings, "app-config.ini").as_deref(), Some("keys"));
        assert!(folder.join("app-config.ini").is_file());
        std::fs::remove_dir_all(&folder).expect("removed");
    }
}
