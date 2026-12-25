//! The session: the tabs kept in y-view's state folder so that they come back
//! at the next start, unsaved pictures with them.
//!
//! One window keeps it, the one holding its folder. Every other window keeps
//! only its unsaved pictures, in a folder of its own, which the keeper of the
//! session takes in at its start if that window is gone without closing. No
//! window here.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use y_core::file::replace;
use y_core::home::{self, Home};

use crate::config::{self, FileStart};
use crate::pages::{Page, Pages, Place};
use crate::pasted::{self, Held};

const FILE: &str = "session.txt";
/// The first line of the file: another version is not read.
const HEADER: &str = "y-view session 1";

/// Where y-view keeps what is to last.
#[derive(Clone, Debug)]
pub struct Folders {
    root: PathBuf,
}

impl Folders {
    pub fn ours() -> Folders {
        Folders::at(y_core::config::state_folder(&config::path(), "y-view"))
    }

    pub fn at(root: PathBuf) -> Folders {
        Folders { root }
    }

    /// The files of the pictures pasted and not saved.
    pub fn pictures(&self) -> PathBuf {
        self.root.join("pasted")
    }

    /// The folder of the session, held by the window that keeps it.
    fn session(&self) -> PathBuf {
        self.root.join("session")
    }

    /// The folders of the other windows.
    fn windows(&self) -> PathBuf {
        self.root.join("windows")
    }

    /// Removes the files of pasted pictures that no window has open and no
    /// session names.
    pub fn sweep(&self) {
        pasted::sweep(&self.pictures(), || self.named());
    }

    /// The names of the pictures' files the sessions on disk have. None if one
    /// of them cannot be read: nothing is then known to be unwanted.
    fn named(&self) -> Option<HashSet<OsString>> {
        let mut folders = vec![self.session()];
        match fs::read_dir(self.windows()) {
            Ok(entries) => {
                for entry in entries {
                    folders.push(entry.ok()?.path());
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        let mut names = HashSet::new();
        for folder in folders {
            let tabs = read(&folder).ok()?.tabs;
            let files = tabs.iter().filter_map(Page::unsaved);
            names.extend(
                files
                    .filter_map(Path::file_name)
                    .map(|name| name.to_owned()),
            );
        }
        Some(names)
    }
}

/// What a session file holds.
#[derive(Debug, Default, PartialEq)]
struct Session {
    tabs: Vec<Page>,
    active: usize,
}

/// The session of `folder`, empty if it has none.
fn read(folder: &Path) -> io::Result<Session> {
    let text = match fs::read_to_string(folder.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Session::default()),
        Err(error) => return Err(error),
    };
    parse(&text).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a session file"))
}

fn parse(text: &str) -> Option<Session> {
    let mut lines = text.lines();
    (lines.next()? == HEADER).then_some(())?;
    let active = lines.next()?.parse().ok()?;
    let tabs = lines.map(Page::decode).collect::<Option<Vec<_>>>()?;
    Some(Session { tabs, active })
}

/// Puts `session` in `folder`; an empty one leaves no file.
fn write(folder: &Path, session: &Session) -> io::Result<()> {
    let path = folder.join(FILE);
    if session.tabs.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let mut text = format!("{HEADER}\n{}\n", session.active);
    for page in &session.tabs {
        text.push_str(&page.encode());
        text.push('\n');
    }
    replace(&path, text)
}

/// What a window keeps on disk of its tabs.
pub struct Keeper {
    folders: Folders,
    /// The session's folder for its keeper; for another window its own, made
    /// when it first has an unsaved picture.
    home: Option<Home>,
    owns: bool,
    /// Tabs of the session this window does not show, written back with its
    /// own.
    away: Vec<Page>,
    /// What [`Keeper::note`] last wrote.
    noted: u64,
}

/// What a window starts with.
pub struct Restored {
    pub keeper: Keeper,
    /// The tabs to show, in order, each with its picture's file if unsaved.
    pub tabs: Vec<(Page, Option<Held>)>,
    /// Which of them was shown.
    pub active: usize,
    /// What could not be read.
    pub warning: Option<String>,
}

impl Restored {
    fn nothing(folders: Folders, warning: Option<String>) -> Restored {
        Restored {
            keeper: Keeper::other(folders),
            tabs: Vec::new(),
            active: 0,
            warning,
        }
    }
}

impl Keeper {
    /// Of a window that does not keep the session.
    pub fn other(folders: Folders) -> Keeper {
        Keeper {
            folders,
            home: None,
            owns: false,
            away: Vec::new(),
            noted: 0,
        }
    }

    /// For a window starting: takes the session if no window has it, and gives
    /// the tabs to show. `restore` is the `restore-session` setting; without
    /// it only unsaved pictures come back. `file` is set when the window is
    /// started with a file, and says what comes back beside it.
    pub fn start(folders: Folders, restore: bool, file: Option<FileStart>) -> Restored {
        // Such a window shows its file alone and leaves the session be.
        if file == Some(FileStart::File) {
            return Restored::nothing(folders, None);
        }
        let held = match Home::take(folders.session()) {
            Ok(Some(held)) => held,
            Ok(None) => return Restored::nothing(folders, None),
            Err(error) => {
                let why = format!("Session not kept: {error}");
                return Restored::nothing(folders, Some(why));
            }
        };
        // One that cannot be read is not to be written over.
        let saved = match read(held.folder()) {
            Ok(saved) => saved,
            Err(error) => {
                let why = format!("Session not read: {error}");
                return Restored::nothing(folders, Some(why));
            }
        };
        let (gone, rescued, warning) = rescue(&folders);
        let only_unsaved = !restore || file == Some(FileStart::Unsaved);
        let mut shown = Vec::new();
        let mut away = Vec::new();
        for (at, page) in saved.tabs.into_iter().enumerate() {
            if only_unsaved && page.unsaved().is_none() {
                // Without the setting they are forgotten.
                away.extend(restore.then_some(page));
            } else {
                shown.push((page, at == saved.active));
            }
        }
        shown.extend(rescued.into_iter().map(|page| (page, false)));
        let pictures = folders.pictures();
        let mut tabs = Vec::new();
        let mut active = 0;
        for (page, was_shown) in shown {
            let held = match page.unsaved() {
                // A picture whose file is gone has no tab.
                Some(file) => match Held::open(&pictures, file) {
                    Ok(held) => Some(held),
                    Err(_) => continue,
                },
                None => None,
            };
            if was_shown {
                active = tabs.len();
            }
            tabs.push((page, held));
        }
        let mut keeper = Keeper {
            home: Some(held),
            owns: true,
            away,
            ..Keeper::other(folders)
        };
        // Theirs are removed only once they are in the session.
        if !gone.is_empty() {
            let pages: Vec<Page> = tabs.iter().map(|(page, _)| page.clone()).collect();
            if keeper.write(&pages, active).is_ok() {
                gone.into_iter().for_each(Home::remove);
            }
        }
        Restored {
            keeper,
            tabs,
            active,
            warning,
        }
    }

    /// Whether this window keeps the session.
    pub fn owns(&self) -> bool {
        self.owns
    }

    /// Writes if a tab has been added, closed, moved, pinned or chosen, has
    /// been given its first file or folder, or an unsaved picture has come or
    /// gone, since it last did. Going from picture to picture writes nothing.
    ///
    /// # Errors
    ///
    /// The file cannot be written; it is not tried again until the next such
    /// change.
    pub fn note(&mut self, pages: &Pages) -> io::Result<()> {
        let mut seen = DefaultHasher::new();
        pages.active().hash(&mut seen);
        for page in pages.all() {
            let blank = page.place == Place::Nowhere;
            (page.id, page.pinned, blank, page.unsaved()).hash(&mut seen);
        }
        let seen = seen.finish();
        if seen == self.noted {
            return Ok(());
        }
        self.noted = seen;
        self.write(pages.all(), pages.active())
    }

    /// Writes what is kept of `pages`, tab `active` being shown.
    ///
    /// # Errors
    ///
    /// The file or its folder cannot be written.
    pub fn write(&mut self, pages: &[Page], active: usize) -> io::Result<()> {
        let session = self.kept(pages, active);
        if !self.owns {
            if session.tabs.is_empty() {
                if let Some(home) = self.home.take() {
                    home.remove();
                }
                return Ok(());
            }
            if self.home.is_none() {
                self.home = Some(Home::new(&self.folders.windows())?);
            }
        }
        match &self.home {
            Some(home) => write(home.folder(), &session),
            None => Ok(()),
        }
    }

    fn kept(&self, pages: &[Page], active: usize) -> Session {
        let mut session = Session {
            tabs: self.away.clone(),
            active: 0,
        };
        for (at, page) in pages.iter().enumerate() {
            let blank = page.place == Place::Nowhere && !page.pinned;
            if blank || (!self.owns && page.unsaved().is_none()) {
                continue;
            }
            if at == active {
                session.active = session.tabs.len();
            }
            session.tabs.push(page.clone());
        }
        session
    }

    /// Nothing is to come back from this window.
    ///
    /// # Errors
    ///
    /// The session's file cannot be removed.
    pub fn forget(&mut self) -> io::Result<()> {
        match self.home.take() {
            Some(home) if self.owns => {
                let done = write(home.folder(), &Session::default());
                self.home = Some(home);
                done
            }
            Some(home) => {
                home.remove();
                Ok(())
            }
            None => Ok(()),
        }
    }
}

/// The unsaved pictures of the windows gone without closing, their folders held
/// until the pictures are in the session, and what could not be read.
fn rescue(folders: &Folders) -> (Vec<Home>, Vec<Page>, Option<String>) {
    let (mut gone, mut pages, mut warning) = (Vec::new(), Vec::new(), None);
    for home in home::abandoned(&folders.windows()) {
        match read(home.folder()) {
            Ok(session) => {
                let unsaved = session.tabs.into_iter().filter(|p| p.unsaved().is_some());
                pages.extend(unsaved);
                gone.push(home);
            }
            // Left where it is, with what it names.
            Err(error) => warning = Some(format!("Another window's pictures: {error}")),
        }
    }
    (gone, pages, warning)
}

#[cfg(test)]
mod tests;
