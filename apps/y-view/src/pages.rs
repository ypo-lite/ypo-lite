//! The tabs, as records: where each one is and how it looks at it. No tab
//! holds a picture or a listing: both are read again when it is shown.

use std::path::{Path, PathBuf};

use crate::orientation::Orientation;
use crate::view::{Mode, View};
use y_explorer::tab::Tab;

/// Where a tab is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// A tab with nothing opened in it.
    #[default]
    Nowhere,
    File(PathBuf),
    /// A folder none of whose pictures is chosen.
    Folder(PathBuf),
}

/// One tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub place: Place,
    pub view: View,
    pub turn: Orientation,
    /// It shows the grid of its folder.
    pub browsing: bool,
    /// Not handed to another window.
    pub trail: Tab,
}

impl Page {
    pub fn of(file: PathBuf) -> Page {
        Page {
            place: Place::File(file),
            ..Page::default()
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.place {
            Place::Nowhere => None,
            Place::File(path) | Place::Folder(path) => Some(path),
        }
    }

    /// What the tab is called: the file, or the folder browsed.
    pub fn title(&self) -> String {
        let shown = match (&self.place, self.browsing) {
            (Place::File(file), true) => file.parent(),
            _ => self.path(),
        };
        match shown {
            // A drive has no name of its own.
            Some(path) => path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            None => "New tab".to_string(),
        }
    }

    /// As text, to be given to another window. No path of Windows has a tab
    /// character, which separates the fields.
    pub fn encode(&self) -> String {
        let (mode, zoom) = match self.view.mode {
            Mode::Fit => ("fit", 0.0),
            Mode::Width => ("width", 0.0),
            Mode::Fill => ("fill", 0.0),
            Mode::Zoom(zoom) => ("zoom", zoom),
        };
        let (x, y) = self.view.centre();
        let (mirrored, quarters) = self.turn.code();
        let (kind, path) = match &self.place {
            Place::Nowhere => ("none", None),
            Place::File(path) => ("file", Some(path)),
            Place::Folder(path) => ("folder", Some(path)),
        };
        let path = path.map_or_else(Default::default, |p| p.to_string_lossy());
        format!(
            "{}\t{mode}\t{zoom}\t{x}\t{y}\t{}\t{quarters}\t{kind}\t{path}",
            u8::from(self.browsing),
            u8::from(mirrored),
        )
    }

    /// The tab a text of [`Page::encode`] holds.
    pub fn decode(text: &str) -> Option<Page> {
        let mut fields = text.split('\t');
        let mut next = || fields.next();
        let browsing = next()? == "1";
        let mode = next()?;
        let zoom: f64 = next()?.parse().ok()?;
        let mode = match mode {
            "fit" => Mode::Fit,
            "width" => Mode::Width,
            "fill" => Mode::Fill,
            "zoom" if zoom.is_finite() && zoom > 0.0 => Mode::Zoom(zoom),
            _ => return None,
        };
        let x = next()?.parse().ok()?;
        let y = next()?.parse().ok()?;
        let mirrored = next()? == "1";
        let turn = Orientation::from_code(mirrored, next()?.parse().ok()?);
        let kind = next()?;
        let path = PathBuf::from(next()?);
        let place = match kind {
            "none" => Place::Nowhere,
            "file" => Place::File(path),
            "folder" => Place::Folder(path),
            _ => return None,
        };
        Some(Page {
            place,
            view: View::at(mode, (x, y)),
            turn,
            browsing,
            trail: Tab::default(),
        })
    }
}

/// The tabs of a window, and the one shown. The window holds the state of
/// that one itself and [`Pages::put`]s it here before anything moves.
#[derive(Debug)]
pub struct Pages {
    list: Vec<Page>,
    active: usize,
}

impl Default for Pages {
    fn default() -> Self {
        Pages {
            list: vec![Page::default()],
            active: 0,
        }
    }
}

impl Pages {
    pub fn count(&self) -> usize {
        self.list.len()
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn get(&self, index: usize) -> Option<&Page> {
        self.list.get(index)
    }

    /// The tab to show.
    pub fn current(&self) -> Page {
        self.list[self.active].clone()
    }

    /// The state of the tab shown, as it is now.
    pub fn put(&mut self, page: Page) {
        self.list[self.active] = page;
    }

    pub fn activate(&mut self, index: usize) {
        self.active = index.min(self.list.len() - 1);
    }

    /// Adds a tab at `at`, without showing it.
    pub fn insert(&mut self, at: usize, page: Page) {
        let at = at.min(self.list.len());
        self.list.insert(at, page);
        if at <= self.active {
            self.active += 1;
        }
    }

    /// False for the last tab, which stays: the window is closed instead.
    pub fn close(&mut self, index: usize) -> bool {
        if self.list.len() < 2 || index >= self.list.len() {
            return false;
        }
        self.list.remove(index);
        if index < self.active || self.active == self.list.len() {
            self.active -= 1;
        }
        true
    }

    /// Keeps one tab only, and shows it.
    pub fn close_others(&mut self, index: usize) {
        if index < self.list.len() {
            self.list = vec![self.list.swap_remove(index)];
            self.active = 0;
        }
    }

    pub fn moved(&mut self, from: usize, to: usize) {
        if from >= self.list.len() || to >= self.list.len() {
            return;
        }
        let shown = self.active;
        let page = self.list.remove(from);
        self.list.insert(to, page);
        self.active = if shown == from {
            to
        } else if from < shown && shown <= to {
            shown - 1
        } else if to <= shown && shown < from {
            shown + 1
        } else {
            shown
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str) -> Page {
        Page::of(Path::new(r"C:\nowhere").join(name))
    }

    fn titles(pages: &Pages) -> Vec<String> {
        (0..pages.count())
            .map(|i| pages.get(i).map(Page::title).unwrap_or_default())
            .collect()
    }

    fn three() -> Pages {
        let mut pages = Pages::default();
        pages.put(page("a"));
        pages.insert(1, page("b"));
        pages.insert(2, page("c"));
        pages
    }

    #[test]
    fn the_shown_tab_follows_what_moves_around_it() {
        let mut pages = three();
        pages.activate(1);
        pages.moved(0, 2);
        assert_eq!((pages.active(), pages.current().title()), (0, "b".into()));
        assert_eq!(titles(&pages), ["b", "c", "a"]);
        pages.insert(0, page("d"));
        assert_eq!(pages.current().title(), "b");
        assert!(pages.close(0));
        assert_eq!(pages.current().title(), "b");
        pages.activate(9);
        assert!(pages.close(pages.active()));
        assert_eq!(pages.current().title(), "c");
        assert!(pages.close(0));
        assert!(!pages.close(0));
    }

    #[test]
    fn closing_the_others_shows_the_one_kept() {
        let mut pages = three();
        pages.close_others(2);
        assert_eq!(titles(&pages), ["c"]);
        assert_eq!(pages.active(), 0);
    }

    #[test]
    fn a_tab_given_away_comes_back_the_same() {
        let zoomed = Page {
            view: View::at(Mode::Zoom(2.5), (0.25, 0.75)),
            turn: Orientation::LEFT,
            browsing: true,
            ..page("a b.jpg")
        };
        for page in [zoomed, Page::default()] {
            assert_eq!(Page::decode(&page.encode()), Some(page));
        }
        assert_eq!(Page::decode("1\tzoom\t0"), None);
    }

    #[test]
    fn a_tab_browsing_is_called_by_its_folder() {
        let mut browsing = page("a.jpg");
        assert_eq!(browsing.title(), "a.jpg");
        browsing.browsing = true;
        assert_eq!(browsing.title(), "nowhere");
    }
}
