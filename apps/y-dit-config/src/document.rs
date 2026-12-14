//! `y-dit.xml` as the editor holds it: the file to be written back, and what
//! y-dit would say is wrong with it and with the themes it names.

use std::io;
use std::path::Path;

use y_editor::config::{Config, SettingsFile};
use y_editor::identity::names;

pub struct Loaded {
    /// `Err` only for a file that can't be read at all or isn't XML; a missing
    /// file is the shipped default, which Save will create.
    pub file: Result<SettingsFile, String>,
    pub warnings: Vec<String>,
    /// The file didn't exist.
    pub missing: bool,
}

pub fn load(path: &Path) -> Loaded {
    let (text, missing) = match std::fs::read_to_string(path) {
        Ok(text) => (text, false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            (names::get().default_settings.to_owned(), true)
        }
        Err(error) => return failed(error.to_string()),
    };
    match SettingsFile::parse(&text) {
        Ok((file, mut warnings)) => {
            if let Some(folder) = path.parent() {
                warnings.extend(Config::from(file.settings.clone()).load_themes(folder));
            }
            Loaded {
                file: Ok(file),
                warnings,
                missing,
            }
        }
        Err(error) => failed(error.to_string()),
    }
}

fn failed(why: String) -> Loaded {
    Loaded {
        file: Err(why),
        warnings: Vec::new(),
        missing: false,
    }
}
