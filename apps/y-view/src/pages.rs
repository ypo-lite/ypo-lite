//! The tabs, as records: where each one is and how it looks at it. No tab
//! holds a picture or a listing: both are read again when it is shown.

use std::path::{Path, PathBuf};

use crate::current::CurrentTab;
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
    /// A pasted picture that is not saved, in its temporary file: it has no
    /// folder to walk. `name` is what it is shown as and proposed to be saved
    /// as; the file's own name means nothing.
    Unsaved {
        file: PathBuf,
        name: String,
    },
}

/// One tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub place: Place,
    pub view: View,
    pub turn: Orientation,
    /// It shows the grid of its folder.
    pub browsing: bool,
    /// Kept first, and not closed until it is unpinned.
    pub pinned: bool,
    /// When it was last shown, as [`Pages`] counts.
    pub seen: u64,
    /// Not handed to another window.
    pub trail: Tab,
    /// Names the tab in its window whatever its place in the strip, as
    /// [`Pages`] gives it.
    pub id: u64,
}

/// What is being closed, which may have unsaved pictures to ask about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// The tab of this [`Page::id`].
    Tab(u64),
    /// The tabs that are not pinned, but the one of this id.
    Others(u64),
    /// The window, with all its tabs.
    Window,
}

impl Page {
    pub fn of(file: PathBuf) -> Page {
        Page {
            place: Place::File(file),
            ..Page::default()
        }
    }

    /// It is a browser: on the grid, or on no folder yet.
    pub fn is_browser(&self) -> bool {
        self.browsing || self.place == Place::Nowhere
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.place {
            Place::Nowhere => None,
            Place::File(path) | Place::Folder(path) => Some(path),
            Place::Unsaved { file, .. } => Some(file),
        }
    }

    /// The file of a pasted picture not saved.
    pub fn unsaved(&self) -> Option<&Path> {
        match &self.place {
            Place::Unsaved { file, .. } => Some(file),
            _ => None,
        }
    }

    /// What the tab is called: the file, or the folder browsed.
    pub fn title(&self) -> String {
        if let Place::Unsaved { name, .. } = &self.place {
            return name.clone();
        }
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
            Mode::Whole => ("whole", 0.0),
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
            Place::Unsaved { file, .. } => ("unsaved", Some(file)),
        };
        let path = path.map_or_else(Default::default, |p| p.to_string_lossy());
        let text = format!(
            "{}\t{}\t{mode}\t{zoom}\t{x}\t{y}\t{}\t{quarters}\t{kind}\t{path}",
            u8::from(self.browsing),
            u8::from(self.pinned),
            u8::from(mirrored),
        );
        match &self.place {
            Place::Unsaved { name, .. } => format!("{text}\t{name}"),
            _ => text,
        }
    }

    /// The tab a text of [`Page::encode`] holds.
    pub fn decode(text: &str) -> Option<Page> {
        let mut fields = text.split('\t');
        let mut next = || fields.next();
        let browsing = next()? == "1";
        let pinned = next()? == "1";
        let mode = next()?;
        let zoom: f64 = next()?.parse().ok()?;
        let mode = match mode {
            "fit" => Mode::Fit,
            "whole" => Mode::Whole,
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
            "unsaved" => Place::Unsaved {
                file: path,
                name: next()?.to_string(),
            },
            _ => return None,
        };
        Some(Page {
            place,
            view: View::at(mode, (x, y)),
            turn,
            browsing,
            pinned,
            seen: 0,
            trail: Tab::default(),
            id: 0,
        })
    }
}

impl Page {
    /// Gives a tab not shown the picture of `file`, to be looked at afresh:
    /// upright, and fitted unless the zoom is kept.
    pub fn show_file(&mut self, file: PathBuf, keep_zoom: bool) {
        self.view = if keep_zoom {
            View::with(self.view.mode)
        } else {
            View::default()
        };
        self.turn = Orientation::default();
        self.place = Place::File(file);
    }
}

/// The tabs of a window, and the one shown. The window works on a
/// [`CurrentTab`] of that one, and [`Pages::keep`]s it here before anything
/// moves.
#[derive(Debug)]
pub struct Pages {
    list: Vec<Page>,
    active: usize,
    /// Counts the tabs shown, for [`Page::seen`].
    clock: u64,
    /// The last [`Page::id`] given.
    last_id: u64,
}

impl Default for Pages {
    fn default() -> Self {
        Pages {
            list: vec![Page::default()],
            active: 0,
            clock: 0,
            last_id: 0,
        }
    }
}

impl Pages {
    /// The tabs of a session, `active` shown; one empty tab if there are none.
    pub fn of(tabs: Vec<Page>, active: usize) -> Pages {
        let mut pages = Pages::default();
        let mut shown = 0;
        for (at, mut page) in tabs.into_iter().enumerate() {
            pages.keep_name_free(&mut page);
            let put = pages.insert(pages.count(), page);
            if at == active {
                shown = pages.list[put].id;
            }
        }
        // The empty tab it started with gives way.
        if pages.count() > 1 {
            pages.list.retain(|page| page.id != 0);
        }
        pages.activate(pages.index_of(shown).unwrap_or(0));
        pages
    }

    pub fn count(&self) -> usize {
        self.list.len()
    }

    pub fn active(&self) -> usize {
        self.active
    }

    /// The tabs, in the strip's order.
    pub fn all(&self) -> &[Page] {
        &self.list
    }

    pub fn get(&self, index: usize) -> Option<&Page> {
        self.list.get(index)
    }

    /// The tab to show.
    pub fn current(&self) -> Page {
        self.list[self.active].clone()
    }

    /// Takes back what the tab shown has become. Its pin, its id and when it
    /// was shown are the list's own, and stay.
    pub fn keep(&mut self, tab: &CurrentTab) {
        let page = &mut self.list[self.active];
        page.place = tab.place();
        page.view = tab.view;
        page.turn = tab.turn;
        page.browsing = tab.browsing;
        page.trail = tab.trail.clone();
    }

    /// Gives the tab shown the contents of `page`; its pin, its id and when it
    /// was shown stay.
    pub fn put(&mut self, page: Page) {
        let old = &self.list[self.active];
        self.list[self.active] = Page {
            pinned: old.pinned,
            seen: old.seen,
            id: old.id,
            ..page
        };
    }

    pub fn activate(&mut self, index: usize) {
        self.active = index.min(self.list.len() - 1);
        self.clock += 1;
        self.list[self.active].seen = self.clock;
    }

    /// Tab `index`, to be changed before it is shown.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut Page> {
        self.list.get_mut(index)
    }

    pub fn pinned_count(&self) -> usize {
        self.list.iter().take_while(|page| page.pinned).count()
    }

    /// The first browser tab.
    pub fn browser(&self) -> Option<usize> {
        self.list.iter().position(Page::is_browser)
    }

    /// The picture tab shown last among those that may be given another
    /// picture: neither a browser, nor pinned, nor holding an unsaved one.
    pub fn last_picture(&self) -> Option<usize> {
        self.latest(|page| !page.pinned && page.unsaved().is_none())
    }

    /// The picture tab shown last that is not pinned, to go back to.
    pub fn last_shown(&self) -> Option<usize> {
        self.latest(|page| !page.pinned)
    }

    fn latest(&self, wanted: impl Fn(&Page) -> bool) -> Option<usize> {
        (0..self.list.len())
            .filter(|&at| !self.list[at].is_browser() && wanted(&self.list[at]))
            .max_by_key(|&at| self.list[at].seen)
    }

    /// The tab holding the unsaved picture of `file`.
    pub fn holding(&self, file: &Path) -> Option<usize> {
        self.list
            .iter()
            .position(|page| page.unsaved() == Some(file))
    }

    /// Where the tab of `id` is.
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.list.iter().position(|page| page.id == id)
    }

    /// The next tab whose unsaved picture is to be asked about before
    /// `closing`, the tab shown first; `discarded` are the ids of those already
    /// answered "don't save".
    pub fn next_to_ask(&self, closing: Closing, discarded: &[u64]) -> Option<usize> {
        let asked = |&at: &usize| {
            let page = &self.list[at];
            let goes = match closing {
                Closing::Tab(id) => page.id == id,
                Closing::Others(kept) => page.id != kept && !page.pinned,
                Closing::Window => true,
            };
            goes && page.unsaved().is_some() && !discarded.contains(&page.id)
        };
        std::iter::once(self.active)
            .chain(0..self.list.len())
            .find(asked)
    }

    /// `stem.png`, or `stem (2).png` and so on if an unsaved picture of the
    /// window already has that name.
    pub fn free_name(&self, stem: &str) -> String {
        let mut name = format!("{stem}.png");
        let mut number = 1;
        while self.has_unsaved_named(&name) {
            number += 1;
            name = format!("{stem} ({number}).png");
        }
        name
    }

    /// Gives `page`, not yet one of these, another name if an unsaved picture
    /// of the window already has its own.
    pub fn keep_name_free(&self, page: &mut Page) {
        let Place::Unsaved { name, .. } = &mut page.place else {
            return;
        };
        if !self.has_unsaved_named(name) {
            return;
        }
        let stem = name.strip_suffix(".png").unwrap_or(name);
        // Not "Pasted (2) (2)": the number it has gives way to another.
        let numbered = stem.rsplit_once(" (").filter(|(_, end)| {
            end.strip_suffix(')')
                .is_some_and(|number| number.parse::<u32>().is_ok())
        });
        *name = self.free_name(numbered.map_or(stem, |(bare, _)| bare));
    }

    fn has_unsaved_named(&self, name: &str) -> bool {
        self.list
            .iter()
            .any(|page| matches!(&page.place, Place::Unsaved { name: used, .. } if used == name))
    }

    /// The files of the unsaved pictures, in the tabs' order.
    pub fn unsaved(&self) -> impl Iterator<Item = &Path> {
        self.list.iter().filter_map(Page::unsaved)
    }

    /// Pins tab `index`, after the pinned ones, or unpins it, before the
    /// others.
    pub fn toggle_pin(&mut self, index: usize) {
        let count = self.pinned_count();
        let Some(page) = self.list.get_mut(index) else {
            return;
        };
        page.pinned = !page.pinned;
        let to = if page.pinned { count } else { count - 1 };
        self.moved(index, to);
    }

    /// Adds a tab at `at`, or as near as its pin allows, without showing it;
    /// returns where it went.
    pub fn insert(&mut self, at: usize, page: Page) -> usize {
        let pinned = self.pinned_count();
        let at = if page.pinned {
            at.min(pinned)
        } else {
            at.clamp(pinned, self.list.len())
        };
        self.last_id += 1;
        let page = Page {
            id: self.last_id,
            ..page
        };
        self.list.insert(at, page);
        if at <= self.active {
            self.active += 1;
        }
        at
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

    /// Keeps tab `index` and the pinned ones; shows `index` if the tab shown
    /// goes.
    pub fn close_others(&mut self, index: usize) {
        if index >= self.list.len() {
            return;
        }
        let stays = |at: usize, page: &Page| at == index || page.pinned;
        let shown = if stays(self.active, &self.list[self.active]) {
            self.active
        } else {
            index
        };
        let kept = self.list.iter().enumerate().take(shown);
        let active = kept.filter(|&(at, page)| stays(at, page)).count();
        let mut at = 0;
        self.list.retain(|page| {
            at += 1;
            stays(at - 1, page)
        });
        self.active = active;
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
    fn a_session_gives_its_tabs_back_pinned_first() {
        let pinned = Page {
            pinned: true,
            ..page("p")
        };
        let pages = Pages::of(vec![page("a"), pinned, page("b")], 2);
        assert_eq!(titles(&pages), ["p", "a", "b"]);
        assert_eq!(pages.current().title(), "b");
        assert_eq!(Pages::of(Vec::new(), 0).count(), 1);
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
    fn pinned_tabs_stay_first_and_stay() {
        let mut pages = three();
        pages.activate(2);
        pages.toggle_pin(2);
        assert_eq!(titles(&pages), ["c", "a", "b"]);
        assert_eq!((pages.active(), pages.pinned_count()), (0, 1));
        assert_eq!(pages.insert(0, page("d")), 1);
        assert_eq!(titles(&pages), ["c", "d", "a", "b"]);
        pages.activate(2);
        pages.close_others(3);
        assert_eq!(titles(&pages), ["c", "b"]);
        assert_eq!(pages.active(), 1);
        pages.toggle_pin(0);
        assert_eq!(titles(&pages), ["c", "b"]);
        assert_eq!(pages.pinned_count(), 0);
    }

    #[test]
    fn the_picture_tab_shown_last_is_found() {
        let mut pages = three();
        pages.activate(2);
        pages.activate(0);
        pages.activate(1);
        let mut grid = pages.current();
        grid.browsing = true;
        pages.put(grid);
        assert_eq!(pages.browser(), Some(1));
        assert_eq!(pages.last_picture(), Some(0));
        pages.toggle_pin(0);
        assert_eq!(pages.last_picture(), Some(2));
    }

    #[test]
    fn a_tab_given_away_comes_back_the_same() {
        let zoomed = Page {
            view: View::at(Mode::Zoom(2.5), (0.25, 0.75)),
            turn: Orientation::LEFT,
            browsing: true,
            pinned: true,
            ..page("a b.jpg")
        };
        let unsaved = Page {
            place: Place::Unsaved {
                file: PathBuf::from(r"C:\nowhere\p.png"),
                name: "Pasted 1.png".to_string(),
            },
            ..Page::default()
        };
        for page in [zoomed, unsaved, Page::default()] {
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

    #[test]
    fn a_tab_given_a_saved_file_shows_it_upright() {
        let turned = Page {
            place: Place::Unsaved {
                file: PathBuf::from(r"C:\nowhere\p.png"),
                name: "Pasted 1.png".to_string(),
            },
            view: View::at(Mode::Whole, (0.2, 0.3)),
            turn: Orientation::RIGHT,
            ..Page::default()
        };
        let saved = PathBuf::from(r"C:\nowhere\saved.png");
        for (keep_zoom, view) in [(false, View::default()), (true, View::with(Mode::Whole))] {
            let mut page = turned.clone();
            page.show_file(saved.clone(), keep_zoom);
            assert_eq!(page.place, Place::File(saved.clone()));
            assert_eq!(page.turn, Orientation::default());
            assert_eq!(page.view, view);
        }
    }

    #[test]
    fn two_pictures_pasted_at_once_have_two_names() {
        let mut pages = Pages::default();
        for expected in ["Pasted.png", "Pasted (2).png", "Pasted (3).png"] {
            let name = pages.free_name("Pasted");
            assert_eq!(name, expected);
            let place = Place::Unsaved {
                file: PathBuf::from(&name),
                name,
            };
            pages.insert(
                pages.count(),
                Page {
                    place,
                    ..Page::default()
                },
            );
        }
    }

    #[test]
    fn a_picture_that_arrives_takes_a_name_nobody_has() {
        let unsaved = |name: &str| Page {
            place: Place::Unsaved {
                file: PathBuf::from(name),
                name: name.to_string(),
            },
            ..Page::default()
        };
        let mut pages = Pages::default();
        for name in ["Pasted.png", "Pasted (2).png"] {
            pages.insert(pages.count(), unsaved(name));
        }
        for (sent, kept) in [
            ("Other.png", "Other.png"),
            ("Pasted.png", "Pasted (3).png"),
            ("Pasted (2).png", "Pasted (3).png"),
        ] {
            let mut page = unsaved(sent);
            pages.keep_name_free(&mut page);
            assert_eq!(page.title(), kept, "{sent}");
        }
    }

    /// Tabs: a pinned unsaved picture, a saved one (shown), two unsaved ones.
    fn mixed() -> (Pages, Vec<u64>) {
        let unsaved = |name: &str| Page {
            place: Place::Unsaved {
                file: PathBuf::from(name),
                name: name.to_string(),
            },
            ..Page::default()
        };
        let mut pages = Pages::default();
        pages.put(page("a.jpg"));
        let pinned = Page {
            pinned: true,
            ..unsaved("pinned")
        };
        for (at, page) in [unsaved("one"), pinned, unsaved("two")]
            .into_iter()
            .enumerate()
        {
            pages.insert(at + 1, page);
        }
        let ids = (0..4).filter_map(|at| pages.get(at)).map(|page| page.id);
        let ids = ids.collect();
        (pages, ids)
    }

    #[test]
    fn each_unsaved_picture_that_goes_is_asked_about_once() {
        let (mut pages, ids) = mixed();
        assert_eq!(pages.next_to_ask(Closing::Tab(ids[1]), &[]), None);
        assert_eq!(pages.next_to_ask(Closing::Tab(ids[0]), &[]), Some(0));
        assert_eq!(pages.next_to_ask(Closing::Tab(ids[0]), &[ids[0]]), None);
        // The pinned one stays with the others, not with the window.
        let others = Closing::Others(ids[2]);
        assert_eq!(pages.next_to_ask(others, &[]), Some(3));
        assert_eq!(pages.next_to_ask(others, &[ids[3]]), None);
        assert_eq!(pages.next_to_ask(Closing::Window, &[]), Some(0));
        assert_eq!(
            pages.next_to_ask(Closing::Window, &[ids[0], ids[2]]),
            Some(3)
        );
        // The tab shown is asked about first.
        pages.activate(3);
        assert_eq!(pages.next_to_ask(Closing::Window, &[]), Some(3));
    }

    #[test]
    fn a_tab_keeps_its_id_when_it_changes_or_moves() {
        let (mut pages, ids) = mixed();
        let mut distinct = ids.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), 4);
        pages.put(page("b.jpg"));
        pages.moved(0, 3);
        assert_eq!(pages.index_of(ids[0]), Some(3));
    }

    #[test]
    fn an_unsaved_picture_is_found_by_its_file_and_can_be_gone_back_to() {
        let (mut pages, _) = mixed();
        assert_eq!(pages.holding(Path::new("two")), Some(3));
        assert_eq!(pages.holding(Path::new("none")), None);
        pages.activate(3);
        // It may be gone back to, but is not given another picture.
        assert_eq!(pages.last_shown(), Some(3));
        assert_eq!(pages.last_picture(), Some(1));
    }
}
