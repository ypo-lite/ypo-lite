//! The tab shown, as the window works on it. The other tabs are records of
//! [`Pages`](crate::pages::Pages), which gets this one back before anything
//! moves ([`Pages::keep`](crate::pages::Pages::keep)).

use y_explorer::tab::{self, Tab, same_folder};

use crate::folder::Sort;
use crate::orientation::Orientation;
use crate::pages::{Page, Place};
use crate::view::{Mode, Part, View};
use crate::walk::Walk;

pub struct CurrentTab {
    /// Where it is, and the listing of the folder.
    pub walk: Walk,
    /// How its picture is looked at.
    pub view: View,
    /// The turn asked for it.
    pub turn: Orientation,
    /// The part last asked of the picture, when it does not fit.
    pub part: Option<Part>,
    /// Where it has been.
    pub trail: Tab,
    /// It shows the grid of its folder.
    pub browsing: bool,
}

impl CurrentTab {
    /// A tab with nothing opened in it.
    pub fn new(sort: Sort) -> CurrentTab {
        CurrentTab {
            walk: Walk::new(sort),
            view: View::default(),
            turn: Orientation::default(),
            part: None,
            trail: Tab::default(),
            browsing: false,
        }
    }

    /// Takes up `page`. Its folder is still to be listed.
    pub fn show(&mut self, page: Page) {
        self.clear();
        match page.place {
            Place::File(file) => {
                self.walk.open(file);
            }
            Place::Folder(dir) => self.walk.open_dir(dir),
            Place::Unsaved { file, name } => self.walk.hold(file, name),
            Place::Nowhere => {}
        }
        self.trail = page.trail;
        // A tab made elsewhere has no history of its folder yet.
        let location = self.location();
        if !same_folder(self.trail.location(), &location) {
            self.trail = Tab::new(&location);
        }
        self.browsing = page.browsing && self.walk.dir().is_some();
        self.view = page.view;
        self.turn = page.turn;
        self.part = None;
    }

    /// Nothing is opened any more; how it was looked at is left.
    pub fn clear(&mut self) {
        self.walk = Walk::new(self.walk.sort());
    }

    /// Where it is, as its record says it.
    pub fn place(&self) -> Place {
        match (self.walk.picture(), self.walk.dir()) {
            (Some(file), _) if self.walk.unsaved_name().is_some() => Place::Unsaved {
                file: file.to_path_buf(),
                name: self.walk.name(),
            },
            (Some(file), _) => Place::File(file.to_path_buf()),
            (None, Some(dir)) => Place::Folder(dir.to_path_buf()),
            (None, None) => Place::Nowhere,
        }
    }

    /// The folder shown, or the start page's location.
    pub fn location(&self) -> String {
        let dir = self
            .walk
            .dir()
            .map(|dir| dir.to_string_lossy().into_owned());
        dir.unwrap_or_else(|| tab::START.to_string())
    }

    /// Notes where it is now; true if that is a step of its history.
    pub fn record(&mut self) -> bool {
        let here = self.location();
        self.trail.go_to(&here)
    }

    /// It is a browser: on the grid, or on no folder.
    pub fn on_browser(&self) -> bool {
        self.browsing || self.walk.dir().is_none()
    }

    /// Back to how a picture just opened is looked at.
    pub fn look_afresh(&mut self, keep_zoom: bool) {
        self.view = if keep_zoom {
            View::with(self.view.mode)
        } else {
            View::with(Mode::Fit)
        };
        self.turn = Orientation::default();
        self.part = None;
    }

    /// Turns the picture by `by` more.
    pub fn turn_by(&mut self, by: Orientation) {
        self.turn = self.turn.then(by);
        self.view = View::with(self.view.mode);
        self.part = None;
    }

    /// The part to decode of a picture of `natural` pixels in `room`.
    pub fn plan(&mut self, natural: Option<(u32, u32)>, room: (u32, u32)) -> Option<Part> {
        self.part = natural.and_then(|natural| self.view.layout(natural, room).part(self.part));
        self.part
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::pages::Pages;

    fn page(place: Place) -> Page {
        Page {
            place,
            view: View::at(Mode::Whole, (0.2, 0.3)),
            turn: Orientation::RIGHT,
            ..Page::default()
        }
    }

    #[test]
    fn a_tab_taken_up_is_put_back_the_same() {
        let dir = PathBuf::from(r"C:\nowhere");
        let places = [
            Place::Nowhere,
            Place::File(dir.join("a.jpg")),
            Place::Folder(dir.clone()),
            Place::Unsaved {
                file: dir.join("p.png"),
                name: "Pasted.png".to_string(),
            },
        ];
        for place in places {
            let mut pages = Pages::default();
            pages.put(Page {
                pinned: true,
                ..page(place.clone())
            });
            let mut tab = CurrentTab::new(Sort::default());
            tab.show(pages.current());
            assert_eq!(tab.place(), place);
            pages.keep(&tab);
            let kept = pages.current();
            assert_eq!(kept.place, place);
            assert_eq!(
                (kept.view, kept.turn),
                (page(place).view, Orientation::RIGHT)
            );
        }
    }

    #[test]
    fn a_tab_from_elsewhere_gets_a_history_of_its_folder() {
        let mut tab = CurrentTab::new(Sort::default());
        tab.show(Page {
            browsing: true,
            ..page(Place::Folder(PathBuf::from(r"C:\nowhere")))
        });
        assert!(tab.browsing && tab.on_browser());
        assert_eq!(tab.trail.location(), r"C:\nowhere");
        assert!(!tab.record(), "it has not moved");
    }

    #[test]
    fn a_tab_on_no_folder_has_no_grid() {
        let mut tab = CurrentTab::new(Sort::default());
        tab.show(Page {
            browsing: true,
            ..page(Place::Nowhere)
        });
        assert!(!tab.browsing);
        assert!(tab.on_browser());
    }

    #[test]
    fn a_turn_and_a_fresh_look() {
        let mut tab = CurrentTab::new(Sort::default());
        tab.view = View::at(Mode::Zoom(2.0), (0.1, 0.1));
        tab.turn_by(Orientation::RIGHT);
        assert_eq!(
            (tab.turn, tab.view.mode),
            (Orientation::RIGHT, Mode::Zoom(2.0))
        );
        tab.look_afresh(true);
        assert_eq!(
            (tab.turn, tab.view.mode),
            (Orientation::default(), Mode::Zoom(2.0))
        );
        tab.look_afresh(false);
        assert_eq!(tab.view, View::default());
    }
}
