//! Reading `y-pop.xml` into a [`ConfigTree`].
//!
//! Same severity split `y-snap`'s own config reader follows: a malformed
//! document (`Document::parse` itself failing) is fatal, reported with its
//! line number; anything recognized-but-wrong — an unknown element, a
//! hotkey that doesn't parse, an attribute nobody reads, a `<group>`
//! claiming an overlay presenter style that isn't implemented yet — is
//! collected as a warning and the rest of the file still loads. Losing every
//! menu entry because one of them has a typo would be the worse failure.
//!
//! Builtin variables (`%win%`, `%mydocs%`, …) are *not* computed here: this
//! module is pure Rust, no Win32. A caller passes in anything implementing
//! [`variables::Lookup`] — a plain `Vec<Variable>` in every test below, or
//! `y-pop`'s own lazy, `SHGetKnownFolderPath`-backed table in the real
//! application (see `docs/design/menu.md`'s phased roadmap) — and this
//! module never has to know or care which.
//!
//! This file is the loading pipeline (`load`/`load_from`/`load_str`) and
//! where the file itself is found ([`path`]/`argument_path`) — the actual
//! walk over one document's elements is [`reader::Reader`]'s job, in its own
//! file, and [`crate::theme`]'s (the `<skin>`/`theme=` attributes, in an
//! `impl Reader` block of their own).

use std::fmt;
use std::path::PathBuf;

use y_core::xml::{self, Document, Warn};

use crate::model::{ConfigTree, Defaults, PopupMode};
use crate::variables::Lookup;

mod reader;
pub(crate) use reader::Reader;

/// The file y-pop looks for.
pub const FILE_NAME: &str = "y-pop.xml";

#[derive(Debug)]
pub enum LoadError {
    Missing(PathBuf),
    Unreadable(PathBuf, std::io::Error),
    Malformed(PathBuf, xml::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(path) => write!(f, "No configuration file at {}", path.display()),
            Self::Unreadable(path, error) => {
                write!(f, "Cannot read {}: {error}", path.display())
            }
            Self::Malformed(path, error) => write!(f, "{}, {error}", path.display()),
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads the configuration from wherever [`path`] finds it.
///
/// # Errors
///
/// As [`load_from`].
pub fn load(builtins: &mut dyn Lookup) -> Result<ConfigTree, LoadError> {
    load_from(path(), builtins)
}

/// Reads the configuration at `path`.
///
/// # Errors
///
/// [`LoadError::Missing`] if there is no file, [`LoadError::Unreadable`] if it
/// cannot be read, [`LoadError::Malformed`] (with the line) if the XML is not
/// well-formed. Anything else wrong in it is a warning on the result.
pub fn load_from(path: PathBuf, builtins: &mut dyn Lookup) -> Result<ConfigTree, LoadError> {
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(LoadError::Missing(path));
        }
        Err(error) => return Err(LoadError::Unreadable(path, error)),
    };

    load_str(&text, builtins).map_err(|error| LoadError::Malformed(path, error))
}

/// Parses already-read text — the entry point unit tests use, since it
/// touches neither the filesystem nor Win32 (given a plain `Vec<Variable>`
/// for `builtins`, which every test does).
///
/// # Errors
///
/// The XML error, with its line number, if the text is not well-formed.
pub fn load_str(text: &str, builtins: &mut dyn Lookup) -> Result<ConfigTree, xml::Error> {
    let document = Document::parse(text)?;
    let root = document.root();

    let mut reader = Reader::new(builtins);

    if root.name() != "y-pop" {
        reader.warn(root, format!("expected <y-pop>, found <{}>", root.name()));
    }
    reader.check(
        root,
        &[
            "shell-execute",
            "show-shortcuts",
            "popup",
            "popup-style",
            "theme",
        ],
    );

    reader.read_variables(root);

    let defaults = Defaults {
        shell_execute: root.attr_bool("shell-execute").unwrap_or(false),
        show_shortcuts: root.attr_bool("show-shortcuts").unwrap_or(true),
        popup: reader
            .popup_mode(root, "popup", "popup-style")
            .unwrap_or(PopupMode::Native),
        theme: reader.theme(root).unwrap_or_default(),
        theme_overrides: reader.theme_overrides(root),
    };

    let roots = reader.read_roots(root);
    let search = reader.read_search(root);
    Ok(reader.finish(roots, defaults, search))
}

/// Where the configuration file lives, in the order the places are tried —
/// same order and reasoning as `y-snap`'s own `path()`: portable first, so
/// an executable carried around with its own `y-pop.xml` next to it is not
/// quietly steered to a file in the roaming profile instead.
pub fn path() -> PathBuf {
    if let Some(path) = argument_path() {
        return path;
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(directory) = exe.parent()
    {
        let portable = directory.join(FILE_NAME);
        if portable.is_file() {
            return portable;
        }
    }

    match std::env::var_os("APPDATA") {
        Some(appdata) => PathBuf::from(appdata).join("Ypo-Lite").join(FILE_NAME),
        None => PathBuf::from(FILE_NAME),
    }
}

fn argument_path() -> Option<PathBuf> {
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument.eq_ignore_ascii_case("-config") || argument.eq_ignore_ascii_case("--config") {
            return Some(PathBuf::from(arguments.next()?));
        }
    }
    None
}

#[cfg(test)]
mod tests;
