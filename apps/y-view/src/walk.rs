//! Where one is in a folder: the file shown, and the way to its neighbours.
//! The listing may come after the file, and again when the folder changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use y_explorer::list::read::{filter_matches, fold_unit};

use crate::folder::{self, Entry, Kind, Sort};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
    First,
    Last,
}

#[derive(Default)]
pub struct Walk {
    sort: Sort,
    /// The folder walked, kept when it is emptied.
    dir: Option<PathBuf>,
    /// The file asked for.
    current: Option<PathBuf>,
    entries: Vec<Entry>,
    /// What is typed to filter the names, as typed.
    filter: String,
    /// The entries whose names the filter leaves out.
    left_out: Vec<Entry>,
    /// The places in `entries` of the pictures, in order.
    pictures: Vec<usize>,
    /// Of `current` in `entries`; none before the listing.
    index: Option<usize>,
    backwards: bool,
    /// The name of an unsaved picture, if `current` is one: a file on its
    /// own, no folder is walked.
    unsaved: Option<String>,
}

impl Walk {
    pub fn new(sort: Sort) -> Walk {
        Walk {
            sort,
            ..Walk::default()
        }
    }

    pub fn current(&self) -> Option<&Path> {
        self.current.as_deref()
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// Takes a pasted picture's file, with no folder around it, shown as
    /// `name`.
    pub fn hold(&mut self, file: PathBuf, name: String) {
        self.forget_entries();
        self.dir = None;
        self.index = None;
        self.current = Some(file);
        self.unsaved = Some(name);
    }

    /// The unsaved picture's file, if that is what is shown.
    pub fn unsaved(&self) -> Option<&Path> {
        self.current().filter(|_| self.unsaved.is_some())
    }

    /// The name of the unsaved picture, if that is what is shown.
    pub fn unsaved_name(&self) -> Option<&str> {
        self.unsaved.as_deref()
    }

    /// The name the current file is shown as.
    pub fn name(&self) -> String {
        if let Some(name) = self.unsaved_name() {
            return name.to_string();
        }
        let file = self.current().and_then(Path::file_name);
        file.unwrap_or_default().to_string_lossy().into_owned()
    }

    /// Nothing is opened: no folder, and no picture of its own.
    pub fn is_blank(&self) -> bool {
        self.dir.is_none() && self.unsaved.is_none()
    }

    /// Which of how many pictures, from 1.
    pub fn position(&self) -> Option<(usize, usize)> {
        let at = self.pictures.binary_search(&self.index?).ok()?;
        Some((at + 1, self.pictures.len()))
    }

    /// The current file, unless it is known to be no picture.
    pub fn picture(&self) -> Option<&Path> {
        let other = self.kind().is_some_and(|kind| kind != Kind::Picture);
        self.current().filter(|_| !other)
    }

    /// What the current entry is, once listed.
    pub fn kind(&self) -> Option<Kind> {
        self.entry(self.index?).map(|entry| entry.kind)
    }

    /// What the listed entry of `file`'s name is.
    pub fn kind_of(&self, file: &Path) -> Option<Kind> {
        let at = folder::position(&self.entries, file.file_name()?)?;
        Some(self.entries[at].kind)
    }

    pub fn entry(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Walks only the entries whose names match `text` (y-plore's rule);
    /// empty, all of them. A current file that is left out gives its place.
    /// False if `text` is what it was.
    pub fn set_filter(&mut self, text: &str) -> bool {
        if text == self.filter {
            return false;
        }
        self.filter = text.to_string();
        let was = self.index;
        self.entries.append(&mut self.left_out);
        folder::sort(&mut self.entries, self.sort);
        self.apply_filter();
        self.find();
        if self.index.is_none()
            && let Some(to) = self.stand_in(was.unwrap_or_default())
        {
            self.index = Some(to);
            self.current = self.at(to);
        }
        true
    }

    /// Moves what the filter leaves out aside, and indexes the pictures.
    fn apply_filter(&mut self) {
        if !self.filter.is_empty() {
            let needle: Vec<u16> = self.filter.encode_utf16().map(fold_unit).collect();
            let matches = |entry: &Entry| {
                let name: Vec<u16> = entry.name.to_string_lossy().encode_utf16().collect();
                filter_matches(&name, &needle)
            };
            let (kept, out) = std::mem::take(&mut self.entries)
                .into_iter()
                .partition(matches);
            self.entries = kept;
            self.left_out = out;
        }
        self.index_pictures();
    }

    /// Whether an entry of that name is listed, case ignored.
    pub fn lists(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let all = self.entries.iter().chain(&self.left_out);
        let mut names = all.map(|e| e.name.to_string_lossy());
        names.any(|listed| listed.to_lowercase() == name)
    }

    /// The places of the pictures among the entries.
    pub fn pictures(&self) -> &[usize] {
        &self.pictures
    }

    /// Goes to a file, given with its full path. True if it is in another
    /// folder, which then has to be listed.
    pub fn open(&mut self, file: PathBuf) -> bool {
        self.unsaved = None;
        let moved = self.dir() != file.parent();
        if moved {
            self.forget_entries();
            self.dir = file.parent().map(Path::to_path_buf);
        }
        self.current = Some(file);
        self.find();
        moved
    }

    fn find(&mut self) {
        let name = self.current.as_deref().and_then(Path::file_name);
        self.index = name.and_then(|name| folder::position(&self.entries, name));
    }

    /// Takes the folder's pictures, and `asked`, the current file as the
    /// folder has it, shown or not. Returns the files that are gone or were
    /// written since the last listing. If the current one is gone, the one
    /// that took its place becomes current. The disk is not read.
    pub fn list(&mut self, mut entries: Vec<Entry>, asked: Option<Entry>) -> Vec<PathBuf> {
        let Some(dir) = self.dir().map(Path::to_path_buf) else {
            return Vec::new();
        };
        // By name, so that a folder of thousands is not compared with itself.
        let now: HashMap<_, _> = entries
            .iter()
            .map(|new| (new.name.as_os_str(), (new.size, new.modified)))
            .collect();
        let changed = self
            .entries
            .iter()
            .chain(&self.left_out)
            .filter(|old| now.get(old.name.as_os_str()) != Some(&(old.size, old.modified)))
            .map(|old| dir.join(&old.name))
            .collect();
        drop(now);
        // A file opened by hand is walked from, whatever its extension.
        let folder = asked.as_ref().is_some_and(|e| e.kind == Kind::Folder);
        if let Some(asked) = asked.filter(|_| !folder)
            && folder::position(&entries, &asked.name).is_none()
        {
            entries.push(asked);
        }
        folder::sort(&mut entries, self.sort);
        let was = self.index;
        self.entries = entries;
        self.left_out.clear();
        self.apply_filter();
        self.find();
        // Filtered out is not gone.
        let name = self.current.as_deref().and_then(Path::file_name);
        let aside = name.is_some_and(|name| folder::position(&self.left_out, name).is_some());
        if self.index.is_none() && !(aside && self.entries.is_empty()) {
            // Gone: the picture now in its place. With nothing chosen in a
            // folder just opened, its first entry.
            let unchosen = self.current.is_none() || folder;
            let to = match was {
                Some(was) => self.stand_in(was),
                None => (unchosen && !self.entries.is_empty()).then_some(0),
            };
            if let Some(to) = to {
                self.index = Some(to);
                self.current = self.at(to);
            } else if was.is_some() {
                self.current = None;
            }
        }
        changed
    }

    /// The picture at or after place `was`, else the last before; with no
    /// picture at all, the entry at that place.
    fn stand_in(&self, was: usize) -> Option<usize> {
        let after = self.pictures.iter().find(|&&at| at >= was);
        let picture = after.or(self.pictures.last()).copied();
        picture.or_else(|| self.entries.len().checked_sub(1).map(|last| was.min(last)))
    }

    fn index_pictures(&mut self) {
        self.pictures = (0..self.entries.len())
            .filter(|&at| self.entries[at].kind == Kind::Picture)
            .collect();
    }

    fn forget_entries(&mut self) {
        self.entries.clear();
        self.left_out.clear();
        self.filter.clear();
        self.pictures.clear();
    }

    pub fn resort(&mut self, sort: Sort) {
        self.sort = sort;
        folder::sort(&mut self.entries, sort);
        self.index_pictures();
        self.find();
    }

    /// Takes a folder with no file of it chosen yet.
    pub fn open_dir(&mut self, dir: PathBuf) {
        self.unsaved = None;
        self.forget_entries();
        self.dir = Some(dir);
        self.current = None;
        self.index = None;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Of the current file in the folder.
    pub fn index(&self) -> Option<usize> {
        self.index
    }

    /// Goes to a file of the folder; false if it is the current one already.
    pub fn go_to(&mut self, to: usize) -> bool {
        if self.index == Some(to) || to >= self.entries.len() {
            return false;
        }
        self.backwards = self.index.is_some_and(|index| to < index);
        self.current = self.at(to);
        self.index = Some(to);
        true
    }

    pub fn file(&self, index: usize) -> Option<PathBuf> {
        self.at(index)
    }

    fn at(&self, index: usize) -> Option<PathBuf> {
        Some(self.dir()?.join(&self.entries.get(index)?.name))
    }

    /// Moves to another picture; false at an end of the folder, which does
    /// not wrap.
    pub fn step(&mut self, step: Step) -> bool {
        let Some(index) = self.index else {
            return false;
        };
        let after = self.pictures.partition_point(|&at| at <= index);
        let before = self.pictures.partition_point(|&at| at < index);
        let to = match step {
            Step::Previous => before.checked_sub(1),
            Step::Next => Some(after),
            Step::First => Some(0),
            Step::Last => self.pictures.len().checked_sub(1),
        };
        to.and_then(|to| self.pictures.get(to).copied())
            .is_some_and(|to| self.go_to(to))
    }

    /// The pictures worth reading ahead: the one in the direction of travel
    /// first.
    pub fn neighbours(&self) -> Vec<PathBuf> {
        let Some(index) = self.index else {
            return Vec::new();
        };
        let after = self.pictures.partition_point(|&at| at <= index);
        let before = self.pictures.partition_point(|&at| at < index);
        let next = self.pictures.get(after);
        let previous = before.checked_sub(1).and_then(|at| self.pictures.get(at));
        let both = if self.backwards {
            [previous, next]
        } else {
            [next, previous]
        };
        both.into_iter()
            .flatten()
            .filter_map(|&at| self.at(at))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn entry(name: &str, size: u64) -> Entry {
        Entry::new(name.into(), size, SystemTime::UNIX_EPOCH)
    }

    fn file(name: &str) -> PathBuf {
        Path::new(r"C:\nowhere").join(name)
    }

    #[test]
    fn an_unsaved_picture_has_nothing_around_it() {
        let mut walk = walk();
        walk.hold(file("pasted.png"), "Pasted 1.png".to_string());
        assert_eq!(walk.name(), "Pasted 1.png");
        assert_eq!(walk.unsaved(), Some(file("pasted.png").as_path()));
        assert_eq!(walk.picture(), walk.unsaved());
        assert_eq!(
            (walk.dir(), walk.index(), walk.is_blank()),
            (None, None, false)
        );
        assert!(!walk.step(Step::Next));
        assert!(walk.neighbours().is_empty());
        walk.open(file("2.jpg"));
        assert_eq!(walk.unsaved(), None);
        assert_eq!(walk.name(), "2.jpg");
    }

    #[test]
    fn a_file_asked_for_is_walked_from_though_it_is_not_listed() {
        let mut walk = Walk::new(Sort::default());
        walk.open(file("notes.txt"));
        walk.list(vec![entry("1.jpg", 1)], Some(entry("notes.txt", 3)));
        assert_eq!(walk.current(), Some(file("notes.txt").as_path()));
        assert_eq!((walk.len(), walk.index().is_some()), (2, true));
    }

    fn walk() -> Walk {
        let mut walk = Walk::new(Sort::default());
        assert!(walk.open(file("2.jpg")));
        walk.list(
            vec![entry("3.jpg", 1), entry("1.jpg", 1), entry("2.jpg", 1)],
            None,
        );
        walk
    }

    #[test]
    fn only_pictures_are_stepped_to_and_counted() {
        let mut walk = Walk::new(Sort::default());
        walk.open_dir(r"C:\nowhere".into());
        let mut folder = entry("sub", 0);
        folder.kind = Kind::Folder;
        let mut text = entry("2.txt", 1);
        text.kind = Kind::Other;
        walk.list(
            vec![folder, entry("1.jpg", 1), text, entry("3.jpg", 1)],
            None,
        );
        assert_eq!(walk.current(), Some(file("sub").as_path()), "first entry");
        assert_eq!(walk.picture(), None);
        assert_eq!(walk.position(), None);
        assert!(walk.step(Step::Next));
        assert_eq!(walk.current(), Some(file("1.jpg").as_path()));
        assert_eq!(walk.position(), Some((1, 2)));
        assert!(walk.step(Step::Next), "over the other file");
        assert_eq!(walk.current(), Some(file("3.jpg").as_path()));
        assert!(!walk.step(Step::Next));
    }

    #[test]
    fn a_filter_leaves_names_out_until_it_is_emptied() {
        let mut walk = walk();
        assert!(walk.set_filter("3"));
        assert_eq!(walk.current(), Some(file("3.jpg").as_path()));
        assert_eq!(walk.position(), Some((1, 1)));
        assert!(walk.lists("1.jpg"), "left out, not gone");
        // A new listing is filtered too, and tells of what is gone.
        let changed = walk.list(vec![entry("3.jpg", 1), entry("2.jpg", 1)], None);
        assert_eq!(changed, [file("1.jpg")]);
        assert_eq!(walk.len(), 1);
        assert!(walk.set_filter("nothing"));
        assert!(walk.is_empty());
        assert!(walk.set_filter(""));
        assert_eq!(walk.len(), 2);
        assert_eq!(walk.current(), Some(file("3.jpg").as_path()), "kept");
    }

    #[test]
    fn steps_stop_at_the_ends() {
        let mut walk = walk();
        assert_eq!(walk.position(), Some((2, 3)));
        assert_eq!(walk.neighbours(), [file("3.jpg"), file("1.jpg")]);
        assert!(walk.step(Step::Previous));
        assert_eq!(walk.current(), Some(file("1.jpg").as_path()));
        assert!(!walk.step(Step::Previous));
        assert!(walk.step(Step::Last));
        assert!(!walk.step(Step::Next));
        assert_eq!(walk.neighbours(), [file("2.jpg")]);
        assert!(!walk.open(file("1.jpg")));
        assert_eq!(walk.position(), Some((1, 3)));
    }

    #[test]
    fn a_removed_file_gives_its_place_and_a_written_one_is_told() {
        let mut walk = walk();
        let changed = walk.list(vec![entry("1.jpg", 9), entry("3.jpg", 1)], None);
        assert_eq!(changed, [file("1.jpg"), file("2.jpg")]);
        assert_eq!(walk.current(), Some(file("3.jpg").as_path()));
        walk.list(Vec::new(), None);
        assert_eq!(walk.current(), None);
        assert_eq!(walk.position(), None);
        walk.list(vec![entry("4.jpg", 1)], None);
        assert_eq!(walk.current(), Some(file("4.jpg").as_path()));
    }
}
