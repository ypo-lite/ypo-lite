//! `y-plore-folders.xml`: what was said about **a given folder**. The
//! favourites, the looks given to other folders, and where git may run.
//! (`apps/y-plore-config/docs/design/architecture.md`, D0.)
//!
//! ```xml
//! <y-plore-folders>
//!   <favourites>
//!     <folder path="C:\Dev" name="Dev" key="Alt+1" icon="code" color="blue"/>
//!   </favourites>
//!   <looks>
//!     <folder path="D:\Photos" icon="photo" color="orange"/>
//!   </looks>
//!   <git-trust>
//!     <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
//!   </git-trust>
//!   <places order="shelf, favourites" hidden="wsl, desktop"/>
//! </y-plore-folders>
//! ```
//!
//! It sits next to `y-plore.xml`. **y-plore never writes `y-plore.xml`**:
//! that is the settings app's, or a person's. This file is written by both
//! programs, each change at once through [`update`], so neither ever holds
//! a copy that could overwrite the other's change. It is the program's
//! layout: written whole each time, comments a person adds are not kept.
//!
//! A favourite keeps its look on its own line; `<looks>` holds the others'.
//! A folder has one look: becoming a favourite takes its look from `<looks>`,
//! and ceasing to be one gives it back.
//!
//! No window (unit tested); [`update`] reads and writes the disk; [`check`]
//! says which folders are still there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use y_core::xml::{Document, Element, Writer};

use crate::arrange::Arrangement;
use crate::look::{Look, Looks};
use crate::settings::favourites::{self, Favourite, default_name, same_folder};
use crate::settings::git::{self, Change};
use crate::vcs::trust::TrustList;

pub const FILE_NAME: &str = "y-plore-folders.xml";
const ROOT: &str = "y-plore-folders";

/// Written at the top of the file.
const HEADER: &str = "\
Y-Plore's folders: the favourites, the looks given to folders, and where git
may run. The settings are in y-plore.xml, next to this file.

Y-Plore (Ctrl+D, Folder look..., the git dialog) and Y-Plore-config write this
file, each change at once, whole: comments added here are not kept. It can be
edited by hand; a file with a mistake in it is not changed by either program
until the mistake is fixed.";

/// What the file says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
    /// `<favourites>`, in their order.
    pub favourites: Vec<Favourite>,
    /// `<looks>`: the folders that are not favourites and have a look.
    pub looks: Looks,
    /// `<git-trust>`: where git may run.
    pub trust: TrustList,
    /// `<places>`: how the sidebar's Places are arranged.
    pub places: Arrangement,
}

/// What reading the file gave, and what to tell the user.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    pub folders: Folders,
    pub warnings: Vec<String>,
    /// The file could not be parsed: `folders` is empty (no favourite, no
    /// trust), and nothing writes it until it can be.
    pub malformed: bool,
}

/// Where the file is: next to the `y-plore.xml` in use.
pub fn path() -> PathBuf {
    crate::settings::path().with_file_name(FILE_NAME)
}

/// The file at `file`: no file is no folder, and nothing to say.
pub fn load_from(file: &Path) -> Loaded {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Loaded::default(),
        Err(error) => Loaded {
            warnings: vec![format!("Cannot read {}: {error}", file.display())],
            ..Default::default()
        },
    }
}

/// The folders of the text of a file.
pub fn parse(text: &str) -> Loaded {
    let mut loaded = Loaded::default();
    let document = match Document::parse(text) {
        Ok(document) => document,
        Err(error) => {
            loaded.warnings.push(format!(
                "{FILE_NAME} is not valid (line {}): {}; no favourite, look or trust is read from it",
                error.line, error.message
            ));
            loaded.malformed = true;
            return loaded;
        }
    };
    let root = document.root();
    let warnings = &mut loaded.warnings;
    if root.name() != ROOT {
        warnings.push(format!(
            "{FILE_NAME}: its root is <{ROOT}>, not <{}>",
            root.name()
        ));
    }
    for (name, _) in root.attributes() {
        warnings.push(format!(
            "{FILE_NAME}: unknown setting \"{name}\" in <{}> (line {})",
            root.name(),
            root.line()
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    for element in root.children() {
        let name = element.name();
        if seen.contains(&name) {
            warnings.push(format!(
                "{FILE_NAME}: <{name}> is written twice; both are read (line {})",
                element.line()
            ));
        }
        seen.push(name);
        let folders = &mut loaded.folders;
        match name {
            "favourites" => favourites::read(element, FILE_NAME, &mut folders.favourites, warnings),
            "looks" => read_looks(element, &mut folders.looks, warnings),
            "git-trust" => git::read_trust(element, FILE_NAME, &mut folders.trust, warnings),
            "places" => folders.places = read_places(element, warnings),
            _ => warnings.push(format!(
                "{FILE_NAME}: <{name}> is not known; <favourites>, <looks>, <git-trust> and <places> are (line {})",
                element.line()
            )),
        }
    }
    loaded
}

/// `<places order hidden>`.
fn read_places(element: Element<'_>, warnings: &mut Vec<String>) -> Arrangement {
    let line = element.line();
    let (mut order, mut hidden) = ("", "");
    for (name, value) in element.attributes() {
        match name {
            "order" => order = value,
            "hidden" => hidden = value,
            _ => warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <places> (line {line})"
            )),
        }
    }
    let (arrangement, wrong) = Arrangement::parse(order, hidden);
    warnings.extend(wrong.iter().map(|name| {
        format!("{FILE_NAME}: \"{name}\" in <places> is not known, or written twice (line {line})")
    }));
    arrangement
}

/// `<looks>`: one `<folder path icon color>` each.
fn read_looks(element: Element<'_>, looks: &mut Looks, warnings: &mut Vec<String>) {
    for (name, _) in element.attributes() {
        warnings.push(format!(
            "{FILE_NAME}: unknown setting \"{name}\" in <looks> (line {})",
            element.line()
        ));
    }
    for folder in element.children() {
        let line = folder.line();
        if folder.name() != "folder" {
            warnings.push(format!(
                "{FILE_NAME}: <{}> is not expected in <looks>, <folder> is (line {line})",
                folder.name()
            ));
            continue;
        }
        let (mut path, mut icon, mut color) = ("", None, None);
        for (name, value) in folder.attributes() {
            match name {
                "path" => path = value.trim(),
                "icon" => icon = Some(value),
                "color" => color = Some(value),
                _ => warnings.push(format!(
                    "{FILE_NAME}: unknown setting \"{name}\" in <folder> of <looks> (line {line})"
                )),
            }
        }
        let look = Look::parse(icon, color);
        if path.is_empty() {
            warnings.push(format!(
                "{FILE_NAME}: a <folder> of <looks> needs a path (line {line})"
            ));
        } else if look.is_default() {
            warnings.push(format!(
                "{FILE_NAME}: the <folder> of <looks> for {path} gives no icon or color (line {line})"
            ));
        } else if looks.get(path).is_some() {
            warnings.push(format!(
                "{FILE_NAME}: {path} has two looks; the first one is kept (line {line})"
            ));
        } else {
            looks.set(path, look);
        }
    }
}

/// The text of the file.
pub fn to_xml(folders: &Folders) -> String {
    let mut out = Writer::new();
    out.declaration();
    out.comment(HEADER);
    out.open(ROOT);
    if !folders.favourites.is_empty() {
        out.open("favourites");
        for favourite in &folders.favourites {
            out.open("folder");
            out.attr("path", &favourite.path);
            if favourite.name != default_name(&favourite.path) {
                out.attr("name", &favourite.name);
            }
            if let Some(keys) = favourite.key {
                out.attr("key", &keys.text());
            }
            look_attributes(&mut out, &favourite.look);
            out.close();
        }
        out.close();
    }
    if !folders.looks.list.is_empty() {
        out.blank_line();
        out.open("looks");
        for (path, look) in &folders.looks.list {
            out.open("folder");
            out.attr("path", path);
            look_attributes(&mut out, look);
            out.close();
        }
        out.close();
    }
    if !folders.trust.0.is_empty() {
        out.blank_line();
        y_git::trustfile::write_trust(&mut out, &folders.trust);
    }
    if folders.places != Arrangement::new() {
        out.blank_line();
        out.open("places");
        if let Some(order) = folders.places.order_text() {
            out.attr("order", &order);
        }
        if let Some(hidden) = folders.places.hidden_text() {
            out.attr("hidden", &hidden);
        }
        out.close();
    }
    out.close();
    out.finish()
}

fn look_attributes(out: &mut Writer, look: &Look) {
    if let Some(icon) = look.icon_text() {
        out.attr("icon", icon);
    }
    if let Some(color) = look.color_text() {
        out.attr("color", color);
    }
}

// --- The edits ---------------------------------------------------------------

impl Folders {
    /// The favourite `folder`, if it is one.
    pub fn favourite(&self, folder: &str) -> Option<&Favourite> {
        self.favourites
            .iter()
            .find(|f| same_folder(&f.path, folder))
    }

    /// `folder` added as the last favourite, with the look it had.
    pub fn add_favourite(&mut self, folder: &str) -> Result<(), String> {
        if self.favourite(folder).is_some() {
            return Err(format!("{folder} is already a favourite"));
        }
        let mut favourite = Favourite::new(folder);
        if let Some(look) = self.looks.get(folder).cloned() {
            self.looks.set(folder, Look::default());
            favourite.look = look;
        }
        self.favourites.push(favourite);
        Ok(())
    }

    /// The favourite `folder` taken out; its look stays the folder's.
    pub fn remove_favourite(&mut self, folder: &str) -> Result<(), String> {
        let Some(at) = self
            .favourites
            .iter()
            .position(|f| same_folder(&f.path, folder))
        else {
            return Err(format!("{folder} is not a favourite"));
        };
        let favourite = self.favourites.remove(at);
        self.looks.set(&favourite.path, favourite.look);
        Ok(())
    }

    /// `folder` given `look` (the default one takes its look away): on its
    /// favourite's line if it is one, else in `<looks>`.
    pub fn set_look(&mut self, folder: &str, look: Look) {
        match self
            .favourites
            .iter_mut()
            .find(|f| same_folder(&f.path, folder))
        {
            Some(favourite) => favourite.look = look,
            None => {
                self.looks.set(folder, look);
            }
        }
    }

    /// Where git may run, changed: all of `changes`, or none.
    pub fn change_trust(&mut self, changes: &[Change]) -> Result<(), String> {
        let mut trust = self.trust.clone();
        for change in changes {
            git::apply(&mut trust, change)?;
        }
        self.trust = trust;
        Ok(())
    }
}

// --- On disk -------------------------------------------------------------------

/// How many times [`update`] starts again when the file changed under it.
const ATTEMPTS: usize = 5;

/// Changes the file at `file` with `change`, at once: read, parse, change,
/// written whole through a temporary file. Disk work: on a worker. The
/// error says why nothing changed.
///
/// * A file that does not parse, or has anything wrong in it, is **not
///   written**: rewriting it would drop what could not be read (and a wrong
///   git entry would lose its `<allow>`s). The error says what to fix.
/// * What would be written is read back first and must say exactly what
///   `change` made.
/// * If the file changed between the read and the write (the other program
///   wrote it), it starts again from the new file: a change is never lost.
///   `change` may so run more than once.
/// * No change, no write.
pub fn update<T>(
    file: &Path,
    mut change: impl FnMut(&mut Folders) -> Result<T, String>,
) -> Result<T, String> {
    // One change of this process at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for _ in 0..ATTEMPTS {
        let before = read_bytes(file)?;
        let mut folders = match &before {
            None => Folders::default(),
            Some(bytes) => {
                let text = std::str::from_utf8(bytes)
                    .map_err(|_| format!("{FILE_NAME} is not UTF-8 text; it is not changed"))?;
                let loaded = parse(text);
                if let Some(first) = loaded.warnings.first() {
                    return Err(format!(
                        "{first}; nothing is changed in {FILE_NAME} until that is fixed"
                    ));
                }
                loaded.folders
            }
        };
        let original = folders.clone();
        let result = change(&mut folders)?;
        if folders == original {
            return Ok(result);
        }
        let text = to_xml(&folders);
        let back = parse(&text);
        if !back.warnings.is_empty() || back.folders != folders {
            return Err(format!(
                "this change cannot be written safely in {FILE_NAME}; nothing is changed"
            ));
        }
        if read_bytes(file)? != before {
            continue;
        }
        crate::state::store::write_atomically(file, &text)
            .map_err(|error| format!("Cannot write {}: {error}", file.display()))?;
        return Ok(result);
    }
    Err(format!(
        "{FILE_NAME} kept changing while it was written; nothing is changed, try again"
    ))
}

fn read_bytes(file: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Cannot read {}: {error}", file.display())),
    }
}

pub mod check;

#[cfg(test)]
mod tests;
