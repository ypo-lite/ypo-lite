//! The `/` prefix (spec §2.7): the files inside browsed folders, the tray menus'
//! and the search-only ones.
//!
//! Nothing is listed until the first `/` of an opening, so opening search never
//! waits on a disk. Then a thread walks the folders with the same
//! [`crate::browse::list`] the tray menus use, so `filter`, `depth` and
//! `open-folder` mean the same thing here, and sends what it finds as it goes.
//! The window takes it with [`Files::take`], which appends to the [`Index`]:
//! existing entries keep their numbers, so the rows on screen stay valid.
//!
//! The walk is breadth-first over all the folders at once, so a deep folder does
//! not use up [`CAP`] before its neighbours are reached, and local folders go
//! before network ones, so a slow share holds nothing else up.
//!
//! Dropping [`Files`] (the window closes) ends the thread at its next send. A
//! thread stuck on an unresponsive share cannot be interrupted: it ends when the
//! system gives up, which is also why such a folder takes `index="true"`.
//! Only `\\…` paths count as network folders: a mapped drive is not told apart.

use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use y_core::icon::{Icon, IconCache};

use crate::browse;
use crate::model::{App, Browse, ConfigTree, EventMask, NodeId, NodeKind};

use super::index::{Entry, Facts, Index, Kind, Source, Target};
use super::matcher::plain;

/// How many files and folders one opening lists at most. Search stays quick
/// and the memory stays small; past this the row of the list says so.
pub const CAP: usize = 5000;

/// A browsed folder to list.
#[derive(Clone, Debug)]
struct Folder {
    /// The item's name in the menu: searched, so `/scripts dep` narrows.
    name: String,
    dir: String,
    browse: Browse,
    /// Inherited by its files, as in a tray menu.
    shell: Option<bool>,
    elevate: bool,
    /// See [`Facts::recorded`].
    recorded: Option<bool>,
    network: bool,
}

impl Folder {
    /// The browsed folder node `id` is, if it is one.
    fn of(tree: &ConfigTree, id: NodeId) -> Option<Self> {
        let history = tree.search.as_ref().is_some_and(|search| search.history);
        let node = tree.node(id);
        let NodeKind::App(app) = &node.kind else {
            return None;
        };
        let (dir, browse) = (app.exe.as_ref()?, app.browse.as_ref()?);
        Some(Self {
            name: plain(&node.name),
            dir: dir.to_string(),
            browse: browse.clone(),
            shell: app.shell,
            elevate: app.elevate,
            recorded: history.then_some(app.shell != Some(false)),
            network: is_network(dir),
        })
    }
}

/// One file or sub-folder found.
#[derive(Clone, Debug)]
pub struct File {
    /// As a tray menu shows it (`.exe` and `.lnk` hidden), in its own case.
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    /// A sub-folder [`crate::browse::list`] can go further into.
    browsable: bool,
    /// How far under its browsed folder the listing it came from was.
    level: u8,
    /// Whose it is: see [`Files::folder`].
    folder: u32,
}

/// How the listing is going, for the row at the end of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Progress {
    /// `/` has been typed in this opening.
    pub started: bool,
    /// The thread is still at work.
    pub listing: bool,
    /// How many browsed folders are being listed.
    pub folders: usize,
    /// Network folders left out, for want of `index="true"`.
    pub skipped: usize,
    /// How many were found so far.
    pub found: usize,
    /// [`CAP`] was reached: there may be more.
    pub capped: bool,
}

impl Progress {
    /// Whether there is anything to say about it.
    pub fn worth_a_row(&self) -> bool {
        self.started && (self.listing || self.capped || self.skipped > 0 || self.folders == 0)
    }
}

enum Found {
    Files(Vec<File>),
    Done { capped: bool },
}

/// The files of one opening.
#[derive(Default)]
pub struct Files {
    folders: Arc<[Folder]>,
    /// The folders columns went into, which `folders` need not hold: it skips
    /// network folders and a second item on the same folder.
    column_folders: Vec<Folder>,
    files: Vec<File>,
    progress: Progress,
    receiver: Option<Receiver<Found>>,
    /// True while a wake-up is on its way: see [`Files::start`].
    woken: Arc<AtomicBool>,
    /// The listing a column is waiting for, and the entry of its folder.
    column: Option<(u32, Receiver<Vec<File>>)>,
}

impl Files {
    /// What `/` would list: every browsed folder of `index`, in configuration
    /// order, each once. Lists nothing yet.
    pub fn of(tree: &ConfigTree, index: &Index) -> Self {
        let mut seen = HashSet::new();
        let mut skipped = 0;
        let mut folders = Vec::new();

        for entry in index.entries() {
            if entry.kind != Kind::Folder {
                continue;
            }
            let Some(folder) = entry.node().and_then(|id| Folder::of(tree, id)) else {
                continue;
            };
            if !seen.insert(folder.dir.to_lowercase()) {
                continue;
            }
            if folder.network && !folder.browse.index {
                skipped += 1;
                continue;
            }
            folders.push(folder);
        }

        Self {
            progress: Progress {
                folders: folders.len(),
                skipped,
                ..Progress::default()
            },
            folders: folders.into(),
            ..Self::default()
        }
    }

    /// How far the listing has got.
    pub fn progress(&self) -> Progress {
        self.progress
    }

    /// Starts listing, the first time it is called. `wake` is called from the
    /// thread when there is something to [`take`](Self::take): at most once
    /// between two takes, however fast files turn up, so a walk through
    /// thousands of small folders does not flood the message queue.
    pub fn start(&mut self, wake: impl Fn() + Send + 'static) {
        if self.progress.started {
            return;
        }
        self.progress.started = true;
        if self.folders.is_empty() {
            return;
        }
        let (sender, receiver) = channel();
        let folders = Arc::clone(&self.folders);
        let woken = Arc::clone(&self.woken);
        let started = std::thread::Builder::new()
            .name("y-pop files".to_owned())
            .spawn(move || {
                let send = |found: Found| {
                    let sent = sender.send(found).is_ok();
                    if sent && !woken.swap(true, Ordering::AcqRel) {
                        wake();
                    }
                    sent
                };
                walk(&folders, send);
            });
        match started {
            Ok(_) => {
                self.receiver = Some(receiver);
                self.progress.listing = true;
            }
            Err(error) => y_core::log::line(format_args!("search: cannot list files: {error}")),
        }
    }

    /// Appends to `index` what the thread found since the last call. `true` if
    /// anything changed.
    pub fn take(&mut self, index: &mut Index) -> bool {
        self.woken.store(false, Ordering::Release);
        let Some(receiver) = &self.receiver else {
            return false;
        };
        let mut changed = false;
        let mut done = None;
        loop {
            match receiver.try_recv() {
                Ok(Found::Files(found)) => {
                    changed = true;
                    self.progress.found += found.len();
                    for file in found {
                        let number = self.files.len() as u32;
                        index.push(entry_of(&file, &self.folders[file.folder as usize], number));
                        self.files.push(file);
                    }
                }
                Ok(Found::Done { capped }) => done = Some(capped),
                Err(TryRecvError::Empty) => break,
                // The thread is gone without a word: it panicked.
                Err(TryRecvError::Disconnected) => {
                    done = done.or(Some(false));
                    break;
                }
            }
        }
        if let Some(capped) = done {
            self.progress.listing = false;
            self.progress.capped = capped;
            self.receiver = None;
            changed = true;
        }
        changed
    }

    /// Starts listing the folder `entry` stands for, on a thread, for a column
    /// to show. A later call replaces this one, whose result is then dropped.
    /// `wake` is called from the thread when [`take_column`](Self::take_column)
    /// has something. `false` if it cannot be listed: nothing will come.
    pub fn list_column(
        &mut self,
        tree: &ConfigTree,
        index: &Index,
        entry: u32,
        wake: impl FnOnce() + Send + 'static,
    ) -> bool {
        let (dir, browse, level, folder) = match index.entries()[entry as usize].target {
            Target::Node(id) => {
                let Some(folder) = Folder::of(tree, id) else {
                    return false;
                };
                let number = self.folders.len() + self.column_folders.len();
                let request = (folder.dir.clone(), folder.browse.clone(), 0, number as u32);
                self.column_folders.push(folder);
                request
            }
            Target::File(number) => {
                let file = self.get(number);
                let browse = self.folder(file.folder).browse.clone();
                (file.path.clone(), browse, file.level + 1, file.folder)
            }
            Target::History(_) => return false,
        };

        let (sender, receiver) = channel();
        let started = std::thread::Builder::new()
            .name("y-pop column".to_owned())
            .spawn(move || {
                let mut listed = browse::list(&dir, &browse, level);
                listed.truncate(CAP);
                let files = listed
                    .into_iter()
                    .map(|entry| File {
                        browsable: entry.is_dir && entry.browsable,
                        level,
                        folder,
                        name: entry.name,
                        path: entry.path,
                        is_dir: entry.is_dir,
                    })
                    .collect();
                if sender.send(files).is_ok() {
                    wake();
                }
            });
        match started {
            Ok(_) => {
                self.column = Some((entry, receiver));
                true
            }
            Err(error) => {
                y_core::log::line(format_args!("search: cannot list a folder: {error}"));
                false
            }
        }
    }

    /// The listing [`list_column`](Self::list_column) asked for, once it is
    /// there: appended to `index` for the column's rows to be results like any
    /// others, and given back as the folder's entry and the rows' entries.
    pub fn take_column(&mut self, index: &mut Index) -> Option<(u32, Vec<u32>)> {
        let (folder_entry, receiver) = self.column.as_ref()?;
        let folder_entry = *folder_entry;
        let listed = match receiver.try_recv() {
            Ok(listed) => listed,
            Err(TryRecvError::Empty) => return None,
            // The thread is gone without a word: it panicked.
            Err(TryRecvError::Disconnected) => Vec::new(),
        };
        self.column = None;
        let mut entries = Vec::with_capacity(listed.len());
        for file in listed {
            let number = self.files.len() as u32;
            entries.push(index.len() as u32);
            let mut entry = entry_of(&file, self.folder(file.folder), number);
            entry.source = Source::Column;
            index.push(entry);
            self.files.push(file);
        }
        Some((folder_entry, entries))
    }

    /// The file behind [`super::index::Target::File`].
    pub fn get(&self, number: u32) -> &File {
        &self.files[number as usize]
    }

    /// The browsed folder a [`File`] belongs to: one of `/`'s, or after them one
    /// a column went into.
    fn folder(&self, number: u32) -> &Folder {
        let number = number as usize;
        self.folders
            .get(number)
            .unwrap_or_else(|| &self.column_folders[number - self.folders.len()])
    }

    /// What opens file `number`: what the tray menu would run for it.
    pub fn app(&self, number: u32) -> App {
        let file = self.get(number);
        if file.is_dir {
            return App::open_folder(&file.path);
        }
        let folder = self.folder(file.folder);
        App {
            exe: Some(Arc::from(file.path.as_str())),
            app_id: None,
            param: None,
            path: None,
            shell: folder.shell,
            elevate: folder.elevate,
            events: EventMask::default(),
            browse: None,
        }
    }

    /// The second line of a row: the folder it is in.
    pub fn detail(&self, number: u32) -> String {
        let path = Path::new(&self.get(number).path);
        path.parent()
            .map_or_else(String::new, |folder| folder.display().to_string())
    }

    /// The icon of its row. None for a network folder: reading one blocks, and
    /// the window paints on the thread that reads the keyboard.
    pub fn icon(&self, number: u32, icons: &mut IconCache) -> Option<Icon> {
        let file = self.get(number);
        if file.is_dir {
            icons.for_directory()
        } else if self.folder(file.folder).network {
            None
        } else {
            icons.for_file(&file.path, None)
        }
    }
}

/// Whether `dir` is on a network share. The `\\?\` and `\\.\` forms of a local
/// path look like one and are not, unless `\\?\UNC\` says so.
fn is_network(dir: &str) -> bool {
    let long_unc = dir
        .get(..8)
        .is_some_and(|start| start.eq_ignore_ascii_case(r"\\?\UNC\"));
    let unc = dir.starts_with(r"\\") || dir.starts_with("//");
    long_unc || (unc && !dir.starts_with(r"\\?\") && !dir.starts_with(r"\\.\"))
}

/// The index entry of a file.
fn entry_of(file: &File, folder: &Folder, number: u32) -> Entry {
    let kind = if file.is_dir {
        Kind::Folder
    } else {
        Kind::File
    };
    let mut entry = Entry::from_file(number, kind, &file.name)
        .with_exe(&file.path)
        .with_path(&[&folder.name]);
    entry.facts = Facts {
        elevated: false,
        file: true,
        store: false,
        recorded: folder.recorded.filter(|_| !file.is_dir),
        browsable: file.browsable,
    };
    entry
}

/// Lists `folders`, local ones first, handing what it finds to `send` a folder
/// at a time, so a slow folder does not hold back what is already found. Stops
/// when `send` says nobody is listening any more.
fn walk(folders: &[Folder], send: impl Fn(Found) -> bool) {
    let mut seen = HashSet::new();
    let mut found = 0;
    for network in [false, true] {
        let mut queue: VecDeque<(u32, String, u8)> = folders
            .iter()
            .enumerate()
            .filter(|(_, folder)| folder.network == network)
            .map(|(number, folder)| (number as u32, folder.dir.clone(), 0))
            .collect();

        while let Some((number, dir, level)) = queue.pop_front() {
            // Two browsed folders can overlap.
            if !seen.insert(dir.to_lowercase()) {
                continue;
            }
            let browse = &folders[number as usize].browse;
            let mut batch = Vec::new();
            for entry in browse::list(&dir, browse, level) {
                if found == CAP {
                    send(Found::Files(batch));
                    send(Found::Done { capped: true });
                    return;
                }
                found += 1;
                let browsable = entry.is_dir && entry.browsable;
                if browsable {
                    queue.push_back((number, entry.path.clone(), level + 1));
                }
                batch.push(File {
                    name: entry.name,
                    path: entry.path,
                    is_dir: entry.is_dir,
                    browsable,
                    level,
                    folder: number,
                });
            }
            if !batch.is_empty() && !send(Found::Files(batch)) {
                return;
            }
        }
    }
    send(Found::Done { capped: false });
}

#[cfg(test)]
mod tests;
