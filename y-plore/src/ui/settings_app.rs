//! Opening the settings app, `y-plore-config.exe`, on one of its screens
//! (`y-plore-config/docs/design/plan.md`, D0.3 and D4). y-plore never writes
//! `y-plore.xml`: a setting the user asks to change from y-plore (*Stop
//! remembering folders*) is changed there.
//!
//! The app is looked for next to `y-plore.exe`. Without it, `y-plore.xml` is
//! opened (in the program Windows gives `.xml` files) with a note of what to
//! change; without that file either, its folder.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The settings app's executable, next to `y-plore.exe`.
pub const CONFIG_EXE: &str = "y-plore-config.exe";

/// A screen of the settings app, as its `--screen` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    General,
}

impl Screen {
    fn word(self) -> &'static str {
        match self {
            Screen::General => "general",
        }
    }
}

/// Opens the settings app on `screen` for the `y-plore.xml` in use. `hint`
/// says what to change there, as in the file (`<recent keep="0">`) for when
/// it is opened as a file. What to tell the user.
pub fn open(screen: Screen, hint: &str) -> String {
    let settings = y_plore::settings::path();
    if let Some(app) = beside_us(CONFIG_EXE) {
        let started = Command::new(&app)
            .arg("--config")
            .arg(&settings)
            .arg("--screen")
            .arg(screen.word())
            .spawn();
        match started {
            Ok(_) => return "The settings are open".to_string(),
            Err(error) => {
                return format!("Cannot start {}: {error}", app.display());
            }
        }
    }
    if settings.is_file() {
        y_core::shell::open(&settings);
        format!("{CONFIG_EXE} is not installed: y-plore.xml is open, set {hint} there")
    } else {
        if let Some(folder) = settings.parent().filter(|f| f.is_dir()) {
            y_core::shell::open(folder);
        }
        format!(
            "{CONFIG_EXE} is not installed and there is no {}: write {hint} in it (rsc\\y-plore.xml is an example)",
            settings.display()
        )
    }
}

/// `name` in the folder of our executable, if it is there.
fn beside_us(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent().unwrap_or(Path::new("")).join(name);
    path.is_file().then_some(path)
}
