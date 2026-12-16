//! What is kept from one run to the next: the tabs there were (`<last>`), the
//! named sessions, and the unsaved changes, all in the state folder. The
//! sessions are in `sessions.xml`; each document with unsaved changes has
//! `<key>.changes` in `backup`, and, for a file up to [`COPIED`],
//! a copy of the file the changes are over. No window.

pub(crate) mod home;
pub(crate) mod pack;
pub(crate) mod recent;
pub(crate) mod transfer;
pub(crate) mod workspace;
pub(crate) mod writer;

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use y_core::xml::{Document, Element, Writer};

/// The largest file a copy is kept of.
pub(crate) const COPIED: u64 = 16 * 1024 * 1024;

/// A tab as it is written down.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tab {
    pub path: Option<PathBuf>,
    pub title: String,
    pub pinned: bool,
    pub caret: u64,
    pub top: u64,
    /// The language chosen by hand, by its name.
    pub language: Option<String>,
    /// The encoding the file was read in, by its command's name.
    pub encoding: Option<String>,
    /// A binary file that was asked to be read in that encoding.
    pub as_text: bool,
    /// How a binary file is looked at, by name; none for the hex view.
    pub binary_view: Option<String>,
    /// Split or preview, by name; none for the text alone.
    pub mode: Option<String>,
    /// Its changes are in the backup of this key.
    pub backup: Option<u64>,
    /// Where the bookmarked lines start.
    pub marks: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Session {
    /// Empty for the last one.
    pub name: String,
    pub tabs: Vec<Tab>,
    pub active: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Store {
    pub last: Session,
    /// In the order they were first saved.
    pub named: Vec<Session>,
}

/// The sessions' file: the workspace's, if the window is for one.
pub(crate) fn path() -> PathBuf {
    workspace::get().map_or_else(
        || crate::config::state_path("sessions.xml"),
        |ours| ours.state.join("sessions.xml"),
    )
}

pub(crate) fn backup_folder() -> PathBuf {
    workspace::get().map_or_else(
        || crate::config::state_path("backup"),
        |ours| ours.state.join("backup"),
    )
}

fn read_tab(element: Element<'_>) -> Tab {
    let number = |name| element.attr(name).and_then(|v| v.parse().ok());
    let text = |name| element.attr(name).map(str::to_string);
    Tab {
        path: element.attr("path").map(PathBuf::from),
        title: text("title").unwrap_or_default(),
        pinned: element.attr("pinned") == Some("true"),
        caret: number("caret").unwrap_or(0),
        top: number("top").unwrap_or(0),
        language: text("language"),
        encoding: text("encoding"),
        as_text: element.attr("as-text") == Some("true"),
        binary_view: text("binary-view"),
        mode: text("mode"),
        backup: number("backup"),
        marks: element
            .attr("marks")
            .map(|v| v.split(',').filter_map(|m| m.parse().ok()).collect())
            .unwrap_or_default(),
    }
}

fn read_session(element: Element<'_>) -> Session {
    Session {
        name: element.attr("name").unwrap_or_default().to_string(),
        tabs: element
            .children()
            .filter(|c| c.name() == "tab")
            .map(read_tab)
            .collect(),
        active: element
            .attr("active")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
    }
}

fn write_session(writer: &mut Writer, element: &str, session: &Session) {
    writer.open(element);
    if !session.name.is_empty() {
        writer.attr("name", &session.name);
    }
    writer.attr("active", &session.active.to_string());
    for tab in &session.tabs {
        writer.open("tab");
        if let Some(path) = &tab.path {
            writer.attr("path", &path.to_string_lossy());
        }
        writer.attr("title", &tab.title);
        if tab.pinned {
            writer.attr("pinned", "true");
        }
        for (name, value) in [("caret", tab.caret), ("top", tab.top)] {
            if value > 0 {
                writer.attr(name, &value.to_string());
            }
        }
        if let Some(language) = &tab.language {
            writer.attr("language", language);
        }
        if let Some(encoding) = &tab.encoding {
            writer.attr("encoding", encoding);
        }
        if tab.as_text {
            writer.attr("as-text", "true");
        }
        if let Some(view) = &tab.binary_view {
            writer.attr("binary-view", view);
        }
        if let Some(mode) = &tab.mode {
            writer.attr("mode", mode);
        }
        if let Some(key) = tab.backup {
            writer.attr("backup", &key.to_string());
        }
        if !tab.marks.is_empty() {
            let marks: Vec<String> = tab.marks.iter().map(u64::to_string).collect();
            writer.attr("marks", &marks.join(","));
        }
        writer.close();
    }
    writer.close();
}

impl Store {
    /// `None` if `text` is not XML.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let document = Document::parse(text).ok()?;
        let mut store = Self::default();
        for element in document.root().children() {
            match element.name() {
                "last" => store.last = read_session(element),
                "session" => store.named.push(read_session(element)),
                _ => {}
            }
        }
        Some(store)
    }

    pub(crate) fn write(&self) -> String {
        let mut writer = Writer::new();
        writer.declaration();
        writer.open("sessions");
        write_session(&mut writer, "last", &self.last);
        for session in &self.named {
            write_session(&mut writer, "session", session);
        }
        writer.close();
        writer.finish()
    }

    /// What `file` holds; nothing if it is not there.
    ///
    /// # Errors
    ///
    /// It cannot be read, or is not XML: it is then put aside (`.bad`), not
    /// to be written over.
    pub(crate) fn load(file: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        Self::parse(&text).ok_or_else(|| {
            let aside = file.with_extension("bad");
            io::Error::other(match fs::rename(file, &aside) {
                Ok(()) => format!("not readable, kept as {}", aside.display()),
                Err(error) => format!("not readable, and cannot be set aside: {error}"),
            })
        })
    }

    /// # Errors
    ///
    /// The file cannot be written.
    pub(crate) fn save(&self, file: &Path) -> io::Result<()> {
        put(file, self.write().as_bytes())
    }
}

/// Writes `file` whole or not at all.
///
/// # Errors
///
/// It cannot be written.
pub(crate) fn put(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = file.with_extension("tmp");
    fs::write(&draft, bytes)?;
    fs::rename(&draft, file)
}

/// [`put`] for the backup's files, compressed (`pack`) if `compress`.
///
/// # Errors
///
/// It cannot be written.
pub(crate) fn put_backup(file: &Path, bytes: &[u8], compress: bool) -> io::Result<()> {
    put(file, &pack::pack(bytes, compress))
}

pub(crate) fn changes_file(folder: &Path, key: u64) -> PathBuf {
    folder.join(format!("{key}.changes"))
}

/// The copy of the file of the backup `key`, as it was at this size and time.
pub(crate) fn copy_file(folder: &Path, key: u64, (len, time): (u64, u64)) -> PathBuf {
    folder.join(format!("{key}-{len}-{time}.orig"))
}

/// Takes out of `folder` the backups that are not in `used`. What was put
/// aside (other names) stays.
pub(crate) fn clean(folder: &Path, used: &HashSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for file in entries.flatten().map(|e| e.path()) {
        let ours = file
            .extension()
            .is_some_and(|x| x == "changes" || x == "orig" || x == "tmp");
        if ours && !used.contains(&file) {
            // One that stays is tried again at the next cleaning.
            let _ = fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_survives_the_trip() {
        let store = Store {
            last: Session {
                tabs: vec![
                    Tab {
                        path: Some(r"C:\R&D\a <1>.txt".into()),
                        title: "a <1>.txt".into(),
                        pinned: true,
                        caret: 12,
                        top: 4,
                        language: Some("Rust".into()),
                        encoding: Some("reopen-ansi".into()),
                        as_text: true,
                        binary_view: Some("plain-view".into()),
                        mode: Some("split".into()),
                        backup: Some(7),
                        marks: vec![0, 9],
                    },
                    Tab {
                        title: "Untitled 2".into(),
                        ..Tab::default()
                    },
                ],
                active: 1,
                name: String::new(),
            },
            named: vec![Session {
                name: "web \"site\"".into(),
                ..Session::default()
            }],
        };
        assert_eq!(Store::parse(&store.write()), Some(store));
        assert_eq!(Store::parse("<sessions"), None);
    }

    #[test]
    fn only_unused_backups_are_cleaned() {
        let folder = std::env::temp_dir().join(format!("y-dit-clean-{}", std::process::id()));
        let used = changes_file(&folder, 1);
        let unused = copy_file(&folder, 2, (3, 4));
        let aside = folder.join("2.typed.txt");
        for file in [&used, &unused, &aside] {
            put(file, b"x").unwrap();
        }
        clean(&folder, &HashSet::from([used.clone()]));
        assert_eq!(
            (used.exists(), unused.exists(), aside.exists()),
            (true, false, true)
        );
        fs::remove_dir_all(folder).ok();
    }
}
