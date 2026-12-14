//! The pieces of writing a settings or a theme file back: which spelling of an
//! attribute to write, the lists whose comments follow their entries, and the
//! safe save.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use y_core::xml::Writer;
use y_core::xml::kept::{self, Part};

use super::attributes::Attributes;

/// What is kept of one entry of a list: what goes with it (`part.extra` being
/// the attributes it had), and what it said. `None`: a new entry.
#[derive(Clone, Debug)]
pub(super) struct Was<T> {
    part: Part,
    read: Option<T>,
}

impl<T> Was<T> {
    pub(super) fn read(part: Part, entry: T) -> Self {
        Self {
            part,
            read: Some(entry),
        }
    }

    fn new() -> Self {
        Self {
            part: Part::default(),
            read: None,
        }
    }
}

/// A list of the settings being edited, with what is kept beside each entry.
pub struct List<'a, T> {
    items: &'a mut Vec<T>,
    was: &'a mut Vec<Was<T>>,
}

impl<'a, T> List<'a, T> {
    pub(super) fn new(items: &'a mut Vec<T>, was: &'a mut Vec<Was<T>>) -> Self {
        Self { items, was }
    }

    /// Adds an entry at the end.
    pub fn push(&mut self, item: T) {
        self.was.resize_with(self.items.len(), Was::new);
        self.items.push(item);
        self.was.push(Was::new());
    }

    /// Takes an entry out, its comments with it.
    pub fn remove(&mut self, at: usize) -> Option<T> {
        if at >= self.items.len() {
            return None;
        }
        if at < self.was.len() {
            self.was.remove(at);
        }
        Some(self.items.remove(at))
    }

    /// Swaps two entries, their comments with them; nothing if either is not
    /// there.
    pub fn swap(&mut self, a: usize, b: usize) {
        if a < self.items.len() && b < self.items.len() {
            self.was.resize_with(self.items.len(), Was::new);
            self.items.swap(a, b);
            self.was.swap(a, b);
        }
    }
}

/// The attributes to write: those the element had (`raw`), in their order,
/// as they were spelled where the value is the same, then what was changed or
/// is new. `was` is what was read (`None`: a new entry), `now` what is to be
/// said; a name of `raw` that is in neither is one nobody reads, and stays.
pub(super) fn merged(
    raw: &[(String, String)],
    was: Option<&Attributes>,
    now: &Attributes,
) -> Vec<(String, String)> {
    let said = |list: &Attributes, name: &str| {
        list.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    };
    let mut out = Vec::new();
    for (name, text) in raw {
        match said(now, name) {
            None => out.push((name.clone(), text.clone())),
            Some(value) if was.and_then(|w| said(w, name)).as_ref() == Some(&value) => {
                out.push((name.clone(), text.clone()));
            }
            Some(value) => out.extend(value.map(|v| (name.clone(), v))),
        }
    }
    for (name, value) in now {
        let had = raw.iter().any(|(n, _)| n == name);
        let changed = was.and_then(|w| said(w, name)).as_ref() != Some(value);
        if !had
            && changed
            && let Some(value) = value
        {
            out.push(((*name).to_string(), value.clone()));
        }
    }
    out
}

pub(super) fn write_attributes(w: &mut Writer, attributes: &[(String, String)]) {
    for (name, value) in attributes {
        w.attr(name, value);
    }
}

/// One entry of a list, with its comments.
pub(super) fn entry<T>(
    w: &mut Writer,
    tag: &str,
    now: &T,
    was: &Was<T>,
    attributes: fn(&T) -> Attributes,
) {
    kept::open_entry(w, tag, Some(&was.part));
    let read = was.read.as_ref().map(attributes);
    write_attributes(w, &merged(&was.part.extra, read.as_ref(), &attributes(now)));
    w.close();
}

/// Whether this run has kept the file as it was found.
static BACKED_UP: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Puts `text` in `path`, its folder made if need be: written beside it and
/// renamed over it, so that half a file is never where the whole one was. The
/// first save of a run keeps what was there as `<name>.bak`.
///
/// # Errors
///
/// A step fails; the file is then as it was.
pub fn save(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut backed = BACKED_UP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if path.is_file() && !backed.iter().any(|p| p == path) {
        std::fs::copy(path, beside(path, ".bak"))?;
        backed.push(path.to_path_buf());
    }
    let temporary = beside(path, ".tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        // The error to report is the rename's.
        let _ = std::fs::remove_file(&temporary);
    })
}
