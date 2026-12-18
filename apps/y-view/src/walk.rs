//! Where one is in a folder: the file shown, and the way to its neighbours.
//! The listing may come after the file, and again when the folder changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::folder::{self, Entry, Sort};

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
    /// Of `current` in `entries`; none before the listing.
    index: Option<usize>,
    backwards: bool,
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

    /// Which of how many, from 1.
    pub fn position(&self) -> Option<(usize, usize)> {
        self.index.map(|index| (index + 1, self.entries.len()))
    }

    /// Goes to a file, given with its full path. True if it is in another
    /// folder, which then has to be listed.
    pub fn open(&mut self, file: PathBuf) -> bool {
        let moved = self.dir() != file.parent();
        if moved {
            self.entries.clear();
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

    /// Takes the folder's pictures. Returns the files that are gone or were
    /// written since the last listing. If the current one is gone, the one
    /// that took its place becomes current.
    pub fn list(&mut self, mut entries: Vec<Entry>) -> Vec<PathBuf> {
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
            .filter(|old| now.get(old.name.as_os_str()) != Some(&(old.size, old.modified)))
            .map(|old| dir.join(&old.name))
            .collect();
        drop(now);
        // A file opened by hand is walked from, whatever its extension.
        let current = self.current.as_deref().and_then(Entry::of);
        if let Some(current) = current
            && folder::position(&entries, &current.name).is_none()
        {
            entries.push(current);
        }
        folder::sort(&mut entries, self.sort);
        let was = self.index;
        self.entries = entries;
        self.find();
        // Gone, or the folder had been emptied: the one now in its place.
        let was = was.or(self.current.is_none().then_some(0));
        if self.index.is_none()
            && let Some(was) = was
        {
            self.index = self.entries.len().checked_sub(1).map(|last| was.min(last));
            self.current = self.index.map(|at| dir.join(&self.entries[at].name));
        }
        changed
    }

    pub fn resort(&mut self, sort: Sort) {
        self.sort = sort;
        folder::sort(&mut self.entries, sort);
        self.find();
    }

    /// Takes a folder with no file of it chosen yet.
    pub fn open_dir(&mut self, dir: PathBuf) {
        self.entries.clear();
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

    /// Moves; false at an end of the folder, which does not wrap.
    pub fn step(&mut self, step: Step) -> bool {
        let Some(index) = self.index else {
            return false;
        };
        let last = self.entries.len() - 1;
        let to = match step {
            Step::Previous => index.saturating_sub(1),
            Step::Next => (index + 1).min(last),
            Step::First => 0,
            Step::Last => last,
        };
        if to == index {
            return false;
        }
        self.backwards = to < index;
        self.current = self.at(to);
        self.index = Some(to);
        true
    }

    /// The files worth reading ahead: the one in the direction of travel
    /// first.
    pub fn neighbours(&self) -> Vec<PathBuf> {
        let Some(index) = self.index else {
            return Vec::new();
        };
        let next = self.at(index + 1);
        let previous = index.checked_sub(1).and_then(|at| self.at(at));
        let both = if self.backwards {
            [previous, next]
        } else {
            [next, previous]
        };
        both.into_iter().flatten().collect()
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

    fn walk() -> Walk {
        let mut walk = Walk::new(Sort::default());
        assert!(walk.open(file("2.jpg")));
        walk.list(vec![
            entry("3.jpg", 1),
            entry("1.jpg", 1),
            entry("2.jpg", 1),
        ]);
        walk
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
        let changed = walk.list(vec![entry("1.jpg", 9), entry("3.jpg", 1)]);
        assert_eq!(changed, [file("1.jpg"), file("2.jpg")]);
        assert_eq!(walk.current(), Some(file("3.jpg").as_path()));
        walk.list(Vec::new());
        assert_eq!(walk.current(), None);
        assert_eq!(walk.position(), None);
        walk.list(vec![entry("4.jpg", 1)]);
        assert_eq!(walk.current(), Some(file("4.jpg").as_path()));
    }
}
