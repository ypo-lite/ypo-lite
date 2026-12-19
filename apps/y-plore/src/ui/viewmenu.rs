//! The view menu (`docs/design/display-views.md`, step 1): what the status
//! bar's View button offers for the tab — its layout, the pictures' size,
//! compact or normal spacing, the sort, hidden files. The popup itself, how it
//! is drawn and used, is `y_explorer::viewpop`.
//!
//! The menu never offers what does nothing: a layout appears when it is built.

use windows::Win32::Foundation::{HWND, POINT, WPARAM};
use y_core::window::post_box;
use y_explorer::viewpop::{self, Choices, Row, Segment, Tile};
use y_plore::listing::SortKey;
use y_plore::model::display::{Display, Layout, Spacing};

use crate::ui::frame::Palette;
use y_plore::controls::paint::glyph;

pub use y_explorer::viewpop::just_closed;
pub use y_plore::msgs::{WM_VIEW_CHOSEN, WM_VIEW_MENU_CLOSED};

/// What the menu shows, and what it sends back when a choice is made (the
/// whole of it: the owner applies what differs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub display: Display,
    pub sort: (SortKey, bool),
    pub hidden_shown: bool,
    /// The folders are listed before the files.
    pub folders_first: bool,
    /// Whether git is shown in this repository (what `Ctrl+G` switches);
    /// `None` where it switches nothing (git is off, not a repository).
    pub git_shown: Option<bool>,
    /// The rows can be sorted by git state (there is a git column).
    pub git: bool,
}

/// One choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Layout(Layout),
    /// A size of the current layout, at 100 %.
    Size(i32),
    Spacing(Spacing),
    Sort(SortKey),
    /// The sort's direction, turned over.
    Direction,
    /// The folders listed before the files, or among them.
    FoldersFirst,
    Hidden,
    /// Git shown in this repository: `Ctrl+G`.
    Git,
}

/// The sort keys the menu offers, git's only where there is a git column.
fn sort_keys(git: bool) -> impl Iterator<Item = SortKey> {
    [
        SortKey::Name,
        SortKey::Modified,
        SortKey::Size,
        SortKey::Git,
    ]
    .into_iter()
    .filter(move |&key| git || key != SortKey::Git)
}

fn sort_title(key: SortKey) -> &'static str {
    match key {
        SortKey::Name => "Name",
        SortKey::Modified => "Modified",
        SortKey::Size => "Size",
        SortKey::Git => "Git",
    }
}

/// The direction a sort key starts with, as a click on its column: names and
/// git states ascending, dates and sizes newest and largest first.
fn natural_descending(key: SortKey) -> bool {
    !matches!(key, SortKey::Name | SortKey::Git)
}

fn layout_picture(layout: Layout) -> &'static str {
    match layout {
        Layout::Details => glyph::VIEW_DETAILS,
        Layout::List => glyph::VIEW_LIST,
        Layout::Content => glyph::VIEW_CONTENT,
        Layout::Grid => glyph::VIEW_GRID,
    }
}

/// The View button's picture and word for `layout`.
pub fn button_face(layout: Layout) -> (&'static str, &'static str) {
    (layout_picture(layout), layout.title())
}

/// The View button's tip: the size and spacing, and the sort, which a layout
/// without a header shows nowhere else (display-modes, V5). Details have
/// their header: the sort is left out there.
pub fn button_tip(display: Display, sort: (SortKey, bool)) -> String {
    let mut tip = format!(
        "{} px, {}",
        display.size(),
        display.spacing.title().to_lowercase()
    );
    if !display.layout.has_columns() {
        let (key, descending) = sort;
        let order = match (key, descending) {
            (SortKey::Name, false) => "A to Z",
            (SortKey::Name, true) => "Z to A",
            (SortKey::Modified, true) => "newest first",
            (SortKey::Modified, false) => "oldest first",
            (SortKey::Size, true) => "largest first",
            (SortKey::Size, false) => "smallest first",
            (SortKey::Git, false) => "ascending",
            (SortKey::Git, true) => "descending",
        };
        tip += &format!("\nSorted by {}, {order}", sort_title(key).to_lowercase());
    }
    tip
}

impl Shown {
    /// What choosing `item` changes.
    fn chosen(mut self, item: Item) -> Self {
        match item {
            Item::Layout(layout) => self.display.layout = layout,
            Item::Size(size) => self.display.set_size(size),
            Item::Spacing(spacing) => self.display.spacing = spacing,
            Item::Sort(key) if key != self.sort.0 => self.sort = (key, natural_descending(key)),
            Item::Sort(_) => {}
            Item::Direction => self.sort.1 = !self.sort.1,
            Item::FoldersFirst => self.folders_first = !self.folders_first,
            Item::Hidden => self.hidden_shown = !self.hidden_shown,
            Item::Git => self.git_shown = self.git_shown.map(|shown| !shown),
        }
        self
    }
}

impl Item {
    /// The number the popup knows it by.
    fn id(self) -> u32 {
        match self {
            Item::Layout(layout) => {
                100 + Layout::ALL.iter().position(|&l| l == layout).unwrap_or(0) as u32
            }
            Item::Size(size) => 1000 + size as u32,
            Item::Spacing(spacing) => {
                200 + Spacing::ALL.iter().position(|&s| s == spacing).unwrap_or(0) as u32
            }
            Item::Sort(SortKey::Name) => 300,
            Item::Sort(SortKey::Modified) => 301,
            Item::Sort(SortKey::Size) => 302,
            Item::Sort(SortKey::Git) => 303,
            Item::Direction => 1,
            Item::FoldersFirst => 2,
            Item::Hidden => 3,
            Item::Git => 4,
        }
    }

    fn of(id: u32) -> Option<Item> {
        match id {
            1 => Some(Item::Direction),
            2 => Some(Item::FoldersFirst),
            3 => Some(Item::Hidden),
            4 => Some(Item::Git),
            100..200 => Layout::ALL.get(id as usize - 100).map(|&l| Item::Layout(l)),
            200..300 => Spacing::ALL
                .get(id as usize - 200)
                .map(|&s| Item::Spacing(s)),
            300..1000 => sort_keys(true).nth(id as usize - 300).map(Item::Sort),
            _ => Some(Item::Size(id as i32 - 1000)),
        }
    }
}

impl Choices for Shown {
    fn rows(&self) -> Vec<Row> {
        let segment = |item: Item, word: String, on: bool| Segment {
            id: item.id(),
            word,
            on,
        };
        let check = |item: Item, label: &'static str, keys: String, on: bool| Row::Check {
            id: item.id(),
            label,
            keys,
            on,
        };
        let layouts = Layout::ALL.into_iter().map(|layout| {
            let (picture, word) = button_face(layout);
            Tile {
                id: Item::Layout(layout).id(),
                picture,
                word,
                on: self.display.layout == layout,
            }
        });
        let sizes = self.display.layout.sizes().iter().map(|&size| {
            let on = self.display.size() == size;
            segment(Item::Size(size), size.to_string(), on)
        });
        let spacings = Spacing::ALL.into_iter().map(|spacing| {
            let on = self.display.spacing == spacing;
            segment(Item::Spacing(spacing), spacing.title().to_string(), on)
        });
        let keys = sort_keys(self.git).map(|key| {
            let word = sort_title(key).to_string();
            segment(Item::Sort(key), word, self.sort.0 == key)
        });
        let mut rows = vec![
            Row::Tiles("Layout", layouts.collect()),
            Row::Gap,
            Row::Segments {
                label: "Size",
                segments: sizes.collect(),
                arrow: None,
            },
            Row::Segments {
                label: "Spacing",
                segments: spacings.collect(),
                arrow: None,
            },
            // Between the display and the rest.
            Row::Line,
            Row::Segments {
                label: "Sort by",
                segments: keys.collect(),
                arrow: Some((Item::Direction.id(), self.sort.1)),
            },
            Row::Gap,
            check(
                Item::FoldersFirst,
                "Folders first",
                String::new(),
                self.folders_first,
            ),
            // A key of the list's own, not in `<keys>`.
            check(
                Item::Hidden,
                "Show hidden files",
                "Ctrl+H".to_string(),
                self.hidden_shown,
            ),
        ];
        if let Some(shown) = self.git_shown {
            let key = crate::ui::navbar::key_text(crate::ui::navbar::Shortcut::Git);
            rows.push(check(Item::Git, "Show git here", key, shown));
        }
        rows
    }

    /// The owner is told what the tab should show now.
    fn choose(&mut self, owner: HWND, id: u32) {
        let Some(item) = Item::of(id) else {
            return;
        };
        let shown = self.chosen(item);
        if shown != *self {
            *self = shown;
            let _ = post_box(owner, WM_VIEW_CHOSEN, WPARAM(0), shown);
        }
    }

    fn shortcut(&self, key: u16) -> Option<u32> {
        match u8::try_from(key).ok()? {
            b'H' => Some(Item::Hidden.id()),
            b'G' => self.git_shown.map(|_| Item::Git.id()),
            _ => None,
        }
    }

    /// `Ctrl` + wheel, as in the list: the size.
    fn wheel(&self, up: bool) -> Option<u32> {
        let mut display = self.display;
        display.step_size(up);
        Some(Item::Size(display.size()).id())
    }
}

/// Shows the menu for `owner` over the View button (see `viewpop::show`).
pub fn show(owner: HWND, corner: POINT, shown: Shown, colors: Palette, keyboard: bool) {
    viewpop::show(owner, corner, shown, colors, keyboard, WM_VIEW_MENU_CLOSED);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(git: bool) -> Shown {
        Shown {
            display: Display::default(),
            sort: (SortKey::Name, false),
            hidden_shown: false,
            folders_first: true,
            git_shown: None,
            git,
        }
    }

    /// The words of the segments of the row labelled `wanted`.
    fn row(shown: &Shown, wanted: &str) -> Vec<String> {
        let found = shown.rows().into_iter().find_map(|row| match row {
            Row::Segments {
                label, segments, ..
            } if label == wanted => Some(segments),
            _ => None,
        });
        found.unwrap().into_iter().map(|s| s.word).collect()
    }

    #[test]
    fn every_item_comes_back_from_its_number() {
        let items = [
            Item::Layout(Layout::Grid),
            Item::Size(48),
            Item::Spacing(Spacing::Normal),
            Item::Sort(SortKey::Git),
            Item::Direction,
            Item::FoldersFirst,
            Item::Hidden,
            Item::Git,
        ];
        for item in items {
            assert_eq!(Item::of(item.id()), Some(item));
        }
    }

    #[test]
    fn the_git_sort_is_offered_only_with_a_git_column() {
        assert_eq!(row(&shown(false), "Sort by").len(), 3);
        assert_eq!(row(&shown(true), "Sort by").len(), 4);
    }

    #[test]
    fn another_layout_offers_its_own_sizes() {
        let details = shown(true);
        let words = |sizes: &[i32]| sizes.iter().map(i32::to_string).collect::<Vec<_>>();
        assert_eq!(row(&details, "Size"), words(Layout::Details.sizes()));
        let grid = details.chosen(Item::Layout(Layout::Grid));
        assert_eq!(row(&grid, "Size"), words(Layout::Grid.sizes()));
    }

    #[test]
    fn the_buttons_tip_says_the_sort_where_there_is_no_header() {
        use y_plore::model::display::Display;
        let details = Display::default();
        assert_eq!(
            button_tip(details, (SortKey::Name, false)),
            "16 px, compact"
        );
        let grid = Display::default().with_layout(Layout::Grid);
        assert_eq!(
            button_tip(grid, (SortKey::Modified, true)),
            format!(
                "{} px, compact\nSorted by modified, newest first",
                grid.size()
            )
        );
    }

    #[test]
    fn choosing_a_sort_key_starts_it_as_its_column_would() {
        let start = shown(true);
        let by_date = start.chosen(Item::Sort(SortKey::Modified));
        assert_eq!(by_date.sort, (SortKey::Modified, true), "newest first");
        assert_eq!(
            by_date.chosen(Item::Sort(SortKey::Modified)),
            by_date,
            "again: no change"
        );
        assert_eq!(
            by_date.chosen(Item::Direction).sort,
            (SortKey::Modified, false)
        );
        assert_eq!(start.chosen(Item::Size(32)).display.size(), 32);
        let normal = start.chosen(Item::Spacing(Spacing::Normal));
        assert_eq!(normal.display.spacing, Spacing::Normal);
        assert!(start.chosen(Item::Hidden).hidden_shown);
        assert!(!start.chosen(Item::FoldersFirst).folders_first);
        let in_repository = Shown {
            git_shown: Some(false),
            ..start
        };
        assert_eq!(in_repository.chosen(Item::Git).git_shown, Some(true));
        assert_eq!(start.chosen(Item::Git).git_shown, None, "nothing to switch");
        assert_eq!(
            start.rows().len() + 1,
            in_repository.rows().len(),
            "its row"
        );
    }
}
