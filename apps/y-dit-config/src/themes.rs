//! The themes as the app holds them: the shipped ones, which are read, and the
//! files of `themes\`, which are changed here and written at Save. Nothing on
//! disk is touched before that, so a deletion or a rename can be taken back.

use std::io;
use std::path::{Path, PathBuf};

use y_editor::config::theme::{self, ThemeFile, ThemeText};
use y_editor::config::{Config, Settings, SettingsFile, ThemeDocument};

use crate::colours::{self, Change, Scope};

/// The longest name a theme is given.
const NAME_MAX: usize = 64;

/// A theme of yours.
#[derive(Clone, Debug)]
pub struct Own {
    pub name: String,
    /// The name of its file on disk; `None`: not written yet.
    disk: Option<String>,
    pub document: ThemeDocument,
    changed: bool,
}

/// Where a theme comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Shipped,
    Own,
    /// Yours, taking the place of the shipped one of its name.
    Over,
    /// A file that is not XML.
    Broken,
}

#[derive(Clone, Debug, Default)]
pub struct Themes {
    own: Vec<Own>,
    /// Files to be put aside at Save: deleted or renamed.
    gone: Vec<String>,
    /// Files that cannot be read, left alone.
    broken: Vec<String>,
}

/// A change to the themes; a theme is said by its name.
#[derive(Clone, Debug, PartialEq)]
pub enum ThemeEdit {
    Base(String, bool),
    Colour(String, Scope, usize, Change),
    Clear(String, Scope),
    Duplicate(String),
    Rename(String, String),
    Delete(String),
}

/// Names as Windows compares those of files.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn file_of(folder: &Path, name: &str) -> PathBuf {
    folder.join("themes").join(format!("{name}.xml"))
}

/// What is wrong with `name` as that of a file.
fn not_a_file_name(name: &str) -> Option<&'static str> {
    let device = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let numbered = |kind: &str| {
        device
            .strip_prefix(kind)
            .is_some_and(|n| n.len() == 1 && n != "0" && n.bytes().all(|b| b.is_ascii_digit()))
    };
    if name.is_empty() {
        Some("A theme needs a name.")
    } else if name
        .chars()
        .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || name.contains("..")
    {
        Some("A name is a file's: without \\ / : * ? \" < > | or two dots.")
    } else if name != name.trim() || name.ends_with('.') {
        Some("A name does not start or end with a space, nor end with a dot.")
    } else if ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str())
        || numbered("COM")
        || numbered("LPT")
    {
        Some("Windows keeps that name for itself.")
    } else if name.chars().count() > NAME_MAX {
        Some("That name is too long.")
    } else {
        None
    }
}

impl Themes {
    /// The files of the `themes` of `folder`.
    pub fn load(folder: &Path) -> Self {
        let mut themes = Self::default();
        let files = std::fs::read_dir(folder.join("themes"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
            });
        for path in files {
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let read = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| ThemeDocument::parse(&text).ok());
            match read {
                Some((document, _)) => themes.own.push(Own {
                    name: name.to_owned(),
                    disk: Some(name.to_owned()),
                    document,
                    changed: false,
                }),
                None => themes.broken.push(name.to_owned()),
            }
        }
        themes
    }

    pub fn own(&self, name: &str) -> Option<&Own> {
        self.own.iter().find(|own| same(&own.name, name))
    }

    fn own_mut(&mut self, name: &str) -> Option<&mut Own> {
        self.own.iter_mut().find(|own| same(&own.name, name))
    }

    fn broken(&self, name: &str) -> bool {
        self.broken.iter().any(|broken| same(broken, name))
    }

    /// The themes there are, by name.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.own.iter().map(|own| own.name.clone()).collect();
        names.extend(self.broken.iter().cloned());
        for shipped in theme::shipped_names() {
            if !names.iter().any(|name| same(name, shipped)) {
                names.push(shipped.to_owned());
            }
        }
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    pub fn origin(&self, name: &str) -> Option<Origin> {
        let shipped = theme::shipped(name).is_some();
        match (self.own(name), shipped) {
            (Some(_), true) => Some(Origin::Over),
            (Some(_), false) => Some(Origin::Own),
            _ if self.broken(name) => Some(Origin::Broken),
            (None, true) => Some(Origin::Shipped),
            (None, false) => None,
        }
    }

    /// What the theme `name` says.
    pub fn text(&self, name: &str) -> Option<ThemeText> {
        if let Some(own) = self.own(name) {
            return Some(own.document.theme.clone());
        }
        if self.broken(name) {
            return None;
        }
        theme::read_theme(theme::shipped(name)?)
            .ok()
            .map(|(text, _)| text)
    }

    /// What `settings` paints each side with: the light one, the dark one.
    pub fn pair(&self, settings: &Settings) -> [Option<ThemeFile>; 2] {
        settings.theme_names.each_ref().map(|name| {
            let text = self.text(name.as_deref()?)?;
            Some(ThemeFile::from(&text))
        })
    }

    /// `settings` with their themes, as they are here.
    pub fn config(&self, settings: &Settings) -> Config {
        let mut config = Config::from(settings.clone());
        config.themes = self.pair(settings);
        config
    }

    /// Why `from` cannot be renamed `to`.
    pub fn refusal(&self, from: &str, to: &str) -> Option<&'static str> {
        let taken = !same(from, to) && (self.own(to).is_some() || self.broken(to));
        not_a_file_name(to).or(taken.then_some("There is already a theme of yours by that name."))
    }

    fn duplicate(&mut self, name: &str) -> Option<String> {
        let document = match self.own(name) {
            Some(own) => own.document.clone(),
            None if self.broken(name) => return None,
            None => ThemeDocument::parse(theme::shipped(name)?).ok()?.0,
        };
        let taken = self.names();
        let new = std::iter::once(format!("{name} copy"))
            .chain((2..).map(|n| format!("{name} copy {n}")))
            .find(|new| !taken.iter().any(|t| same(t, new)))?;
        self.own.push(Own {
            name: new.clone(),
            disk: None,
            document,
            changed: true,
        });
        Some(new)
    }

    /// The new name, which the settings take where they had the old one.
    fn rename(&mut self, file: &mut SettingsFile, from: &str, to: &str) -> Option<String> {
        if self.refusal(from, to).is_some() {
            return None;
        }
        let own = self.own_mut(from).filter(|own| own.name != to)?;
        own.name = to.to_owned();
        for named in file.settings.theme_names.iter_mut().flatten() {
            if same(named, from) {
                to.clone_into(named);
            }
        }
        Some(to.to_owned())
    }

    /// Takes a theme of yours away, and its name out of the settings unless a
    /// shipped one is left under it.
    fn delete(&mut self, file: &mut SettingsFile, name: &str) -> Option<String> {
        let at = self.own.iter().position(|own| same(&own.name, name))?;
        let own = self.own.remove(at);
        self.gone.extend(own.disk);
        if theme::shipped(name).is_none() {
            for side in &mut file.settings.theme_names {
                if side.as_deref().is_some_and(|named| same(named, name)) {
                    *side = None;
                }
            }
        }
        Some(own.name)
    }

    /// Changes the theme `name` with `change`; the name, if that changed it.
    fn change(&mut self, name: &str, change: impl FnOnce(&mut ThemeDocument)) -> Option<String> {
        let own = self.own_mut(name)?;
        let before = own.document.theme.clone();
        change(&mut own.document);
        if own.document.theme == before {
            return None;
        }
        own.changed = true;
        Some(own.name.clone())
    }

    /// Makes `edit`: the theme to show after it, or `None` if nothing changed.
    pub fn apply(&mut self, file: &mut SettingsFile, edit: ThemeEdit) -> Option<String> {
        match edit {
            ThemeEdit::Base(name, dark) => {
                self.change(&name, |document| document.theme.dark = dark)
            }
            ThemeEdit::Colour(name, scope, at, change) => self.change(&name, |document| {
                colours::change(document, scope, at, change)
            }),
            ThemeEdit::Clear(name, scope) => {
                self.change(&name, |document| colours::clear(document, scope))
            }
            ThemeEdit::Duplicate(name) => self.duplicate(&name),
            ThemeEdit::Rename(from, to) => self.rename(file, &from, &to),
            ThemeEdit::Delete(name) => self.delete(file, &name),
        }
    }

    /// Whether Save has something to do here.
    pub fn dirty(&self) -> bool {
        !self.gone.is_empty()
            || self
                .own
                .iter()
                .any(|own| own.changed || own.disk.as_deref() != Some(own.name.as_str()))
    }

    /// Writes what changed into `folder`'s `themes`. A file that is deleted or
    /// renamed is kept beside as `.bak`.
    ///
    /// # Errors
    ///
    /// A file cannot be written; what is not saved yet stays to be saved.
    pub fn save(&mut self, folder: &Path) -> io::Result<()> {
        // A new case only: the file is renamed, not put aside.
        for own in &mut self.own {
            if let Some(disk) = &own.disk
                && same(disk, &own.name)
                && *disk != own.name
            {
                std::fs::rename(file_of(folder, disk), file_of(folder, &own.name))?;
                own.disk = Some(own.name.clone());
            }
        }
        // All are written before any is put aside, so names may be swapped.
        let mut old = self.gone.clone();
        for own in &self.own {
            let moved = own.disk.as_deref() != Some(own.name.as_str());
            if own.changed || moved {
                own.document.save_to(&file_of(folder, &own.name))?;
            }
            if moved {
                old.extend(own.disk.clone());
            }
        }
        for name in old {
            let file = file_of(folder, &name);
            if self.own(&name).is_none() && file.is_file() {
                std::fs::rename(&file, file.with_extension("xml.bak"))?;
            }
        }
        self.gone.clear();
        for own in &mut self.own {
            own.disk = Some(own.name.clone());
            own.changed = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
