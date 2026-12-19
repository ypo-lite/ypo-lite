//! The start page (y-plore's, phase 4, slice 14, D14; y-view shows it too):
//! what it shows and where, unit tested here with no window and no disk; the
//! window is `window`.
//!
//! It shows the sidebar's sections (the same places, read by the same worker)
//! then the recent folders, if the application has any, each place as a
//! **tile**: its icon, its name, and a second line, the folder's path, or for
//! a drive its space (a bar and "120 GB free of 476 GB"). The tiles fill rows
//! as wide as the page; a section's heading starts a new row.

use crate::sidebar::places::drives::Drive;
use crate::sidebar::places::{Kind, Section, space_text};
use crate::tab::default_name;

mod window;

pub use window::{StartPage, TileMenu, current_groups};

/// How many recent folders the page shows.
pub const RECENT_MAX: usize = 8;

/// One place on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub name: String,
    /// The folder it opens.
    pub path: String,
    pub kind: Kind,
    /// The second line: the path, a drive's space, a distribution's version.
    pub detail: String,
    /// A drive's (free, total) bytes: a bar is drawn.
    pub space: Option<(u64, u64)>,
    /// It did not answer: shown greyed, and still opened if clicked.
    pub greyed: bool,
    /// One of the recent folders: its menu can remove it.
    pub recent: bool,
}

/// A section: its heading and its tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: &'static str,
    pub tiles: Vec<Tile>,
}

/// The page, from the sidebar's sections, the drives they were made of (for
/// their space), and the recent folders (the latest first).
pub fn groups(sections: &[Section], drives: &[Drive], recent: &[String]) -> Vec<Group> {
    let mut out: Vec<Group> = sections
        .iter()
        .map(|section| Group {
            title: section.title,
            tiles: section
                .places
                .iter()
                // The sidebar's way to this page is no tile of it.
                .filter(|place| place.kind != Kind::Start)
                .map(|place| {
                    let drive = match place.kind {
                        Kind::Drive(_) => drives.iter().find(|d| d.root == place.path),
                        _ => None,
                    };
                    let space = drive.and_then(|d| d.free.zip(d.total));
                    let detail = match (place.kind, drive) {
                        (_, Some(d)) if !d.ready => "not ready".to_string(),
                        (_, Some(_)) => space
                            .map(|(free, total)| space_text(free, total))
                            .unwrap_or_default(),
                        (Kind::Wsl, _) => place.detail.clone(),
                        // A favourite's key, then its folder.
                        (Kind::Favourite, _) if !place.detail.is_empty() => {
                            format!("{} · {}", place.detail, place.path)
                        }
                        _ => place.path.clone(),
                    };
                    Tile {
                        name: place.name.clone(),
                        path: place.path.clone(),
                        kind: place.kind,
                        detail,
                        space,
                        greyed: place.greyed,
                        recent: false,
                    }
                })
                .collect(),
        })
        .collect();
    let recent: Vec<Tile> = recent
        .iter()
        .take(RECENT_MAX)
        .map(|path| Tile {
            name: default_name(path),
            path: path.clone(),
            kind: Kind::Folder,
            detail: path.clone(),
            space: None,
            greyed: false,
            recent: true,
        })
        .collect();
    if !recent.is_empty() {
        out.push(Group {
            title: "Recent",
            tiles: recent,
        });
    }
    out.retain(|group| !group.tiles.is_empty());
    out
}

/// The sizes the page is laid out with, in pixels (already scaled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    /// Around the page.
    pub margin: i32,
    /// A section's heading row.
    pub heading: i32,
    pub tile_w: i32,
    pub tile_h: i32,
    /// Between tiles, both ways.
    pub gap: i32,
}

impl Metrics {
    /// At `scale` (1.0 at 96 DPI).
    pub fn at(scale: f32) -> Metrics {
        let s = |v: f32| (v * scale).round() as i32;
        Metrics {
            margin: s(24.0),
            heading: s(36.0),
            tile_w: s(260.0),
            tile_h: s(64.0),
            gap: s(8.0),
        }
    }
}

/// Where everything is, for a page `width` pixels wide; `y` from the top of
/// the page (not scrolled).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// Each heading's top, by group.
    pub headings: Vec<i32>,
    /// Each tile's top-left corner, in the order of the groups.
    pub tiles: Vec<(i32, i32)>,
    /// Each tile's row and column (rows counted over the whole page).
    places: Vec<(usize, usize)>,
    /// Each tile's group, and the page row its group starts on.
    groups: Vec<(usize, usize)>,
    pub tile_w: i32,
    pub tile_h: i32,
    /// The whole page's height, margins included.
    pub height: i32,
}

/// Which way an arrow key moves the mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
}

impl Layout {
    pub fn new(groups: &[Group], width: i32, m: Metrics) -> Layout {
        let room = (width - 2 * m.margin).max(m.tile_w);
        let columns = ((room + m.gap) / (m.tile_w + m.gap)).max(1) as usize;
        let mut layout = Layout {
            tile_w: m.tile_w,
            tile_h: m.tile_h,
            ..Layout::default()
        };
        let mut y = m.margin;
        let mut row = 0;
        for (index, group) in groups.iter().enumerate() {
            layout.headings.push(y);
            y += m.heading;
            let first_row = row;
            for (at, _) in group.tiles.iter().enumerate() {
                let column = at % columns;
                if at > 0 && column == 0 {
                    y += m.tile_h + m.gap;
                    row += 1;
                }
                let x = m.margin + column as i32 * (m.tile_w + m.gap);
                layout.tiles.push((x, y));
                layout.places.push((row, column));
                layout.groups.push((index, first_row));
            }
            y += m.tile_h + m.gap;
            row += 1;
        }
        layout.height = y - m.gap + m.margin;
        layout
    }

    /// The tile at a point of the page (not scrolled), if any.
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.tiles.iter().position(|&(left, top)| {
            x >= left && x < left + self.tile_w && y >= top && y < top + self.tile_h
        })
    }

    /// Where the mark goes from `from` (none: the first tile).
    pub fn step(&self, from: Option<usize>, way: Move) -> Option<usize> {
        let last = self.tiles.len().checked_sub(1)?;
        let Some(from) = from.filter(|&f| f <= last) else {
            return Some(0);
        };
        let (row, column) = self.places[from];
        let in_row = |row: usize| -> Option<usize> {
            // The tile of `row` in the same column, else its last one.
            let mut found = None;
            for (index, &(r, c)) in self.places.iter().enumerate() {
                if r == row && c <= column {
                    found = Some(index);
                }
            }
            found
        };
        Some(match way {
            Move::Left => from.saturating_sub(1),
            Move::Right => (from + 1).min(last),
            Move::First => 0,
            Move::Last => last,
            Move::Up if row > 0 => in_row(row - 1).unwrap_or(from),
            Move::Down => in_row(row + 1).unwrap_or(from),
            Move::Up => from,
        })
    }

    /// The scroll (pixels from the top) that shows `tile` whole in a view
    /// `view` pixels high, moved as little as can be from `scroll`; in its
    /// section's first row, with the heading.
    pub fn scroll_to_show(&self, tile: usize, scroll: i32, view: i32, margin: i32) -> i32 {
        let Some(&(_, tile_top)) = self.tiles.get(tile) else {
            return scroll;
        };
        let bottom = tile_top + self.tile_h;
        let (group, first_row) = self.groups[tile];
        let top = if self.places[tile].0 == first_row {
            self.headings[group]
        } else {
            tile_top
        };
        let scroll = if top - margin < scroll {
            top - margin
        } else if bottom + margin > scroll + view {
            bottom + margin - view
        } else {
            scroll
        };
        self.clamp(scroll, view)
    }

    /// `scroll` kept between the top and the end of the page.
    pub fn clamp(&self, scroll: i32, view: i32) -> i32 {
        scroll.min(self.height - view).max(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::places::Place;
    use crate::sidebar::places::drives::DriveKind;

    fn place(name: &str, path: &str, kind: Kind, detail: &str) -> Place {
        Place {
            name: name.into(),
            path: path.into(),
            kind,
            detail: detail.into(),
            greyed: false,
        }
    }

    fn drive(root: &str, space: Option<(u64, u64)>, ready: bool) -> Drive {
        Drive {
            root: root.into(),
            kind: DriveKind::Fixed,
            label: String::new(),
            free: space.map(|s| s.0),
            total: space.map(|s| s.1),
            fs: "NTFS".into(),
            ready,
        }
    }

    fn sample() -> Vec<Group> {
        let sections = vec![
            Section {
                title: "Favourites",
                places: vec![
                    place("Dev", r"C:\Dev", Kind::Favourite, "Alt+1"),
                    place("Notes", r"D:\Notes", Kind::Favourite, ""),
                ],
            },
            Section {
                title: "This PC",
                places: vec![
                    place("Home", r"C:\Users\me", Kind::Home, ""),
                    place("Windows (C:)", r"C:\", Kind::Drive(DriveKind::Fixed), ""),
                    place("(E:)", r"E:\", Kind::Drive(DriveKind::Fixed), ""),
                ],
            },
            Section {
                title: "WSL",
                places: vec![place(
                    "Ubuntu",
                    r"\\wsl.localhost\Ubuntu",
                    Kind::Wsl,
                    "WSL 2",
                )],
            },
        ];
        let drives = vec![
            drive(r"C:\", Some((120 << 30, 476 << 30)), true),
            drive(r"E:\", None, false),
        ];
        groups(
            &sections,
            &drives,
            &[r"C:\Dev\ypo-lite".into(), r"D:\Photos".into()],
        )
    }

    #[test]
    fn the_page_has_the_sidebar_sections_then_the_recent_folders() {
        let page = sample();
        let titles: Vec<&str> = page.iter().map(|g| g.title).collect();
        assert_eq!(titles, ["Favourites", "This PC", "WSL", "Recent"]);
        let tile = |g: usize, t: usize| &page[g].tiles[t];
        assert_eq!(
            tile(0, 0).detail,
            r"Alt+1 · C:\Dev",
            "the key, then the folder"
        );
        assert_eq!(tile(0, 1).detail, r"D:\Notes");
        assert_eq!(tile(1, 0).detail, r"C:\Users\me");
        assert_eq!(tile(1, 1).space, Some((120 << 30, 476 << 30)));
        assert_eq!(tile(1, 1).detail, space_text(120 << 30, 476 << 30));
        assert_eq!(tile(1, 2).detail, "not ready");
        assert_eq!(tile(1, 2).space, None);
        assert_eq!(tile(2, 0).detail, "WSL 2");
        assert_eq!(tile(3, 0).name, "ypo-lite");
        assert!(tile(3, 0).recent && !tile(1, 0).recent);
        assert_eq!(tile(3, 1).detail, r"D:\Photos");
    }

    #[test]
    fn at_most_a_few_recent_folders_and_no_empty_section() {
        let recent: Vec<String> = (0..20).map(|i| format!(r"C:\r{i}")).collect();
        let page = groups(&[], &[], &recent);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].tiles.len(), RECENT_MAX);
        assert!(groups(&[], &[], &[]).is_empty());
    }

    const M: Metrics = Metrics {
        margin: 10,
        heading: 20,
        tile_w: 100,
        tile_h: 40,
        gap: 5,
    };

    #[test]
    fn the_tiles_fill_rows_and_a_heading_starts_a_new_one() {
        let page = sample();
        // Room for two tiles a row: 10 + 100 + 5 + 100 + 10.
        let layout = Layout::new(&page, 225, M);
        assert_eq!(layout.headings[0], 10);
        assert_eq!(layout.tiles[0], (10, 30));
        assert_eq!(layout.tiles[1], (115, 30));
        // This PC: its heading under the favourites' row, three tiles.
        assert_eq!(layout.headings[1], 30 + 40 + 5);
        assert_eq!(layout.tiles[2], (10, 95));
        assert_eq!(layout.tiles[3], (115, 95));
        assert_eq!(layout.tiles[4], (10, 140), "the second row");
        assert_eq!(layout.hit(15, 35), Some(0));
        assert_eq!(layout.hit(112, 35), None, "the gap");
        assert_eq!(layout.hit(120, 145), None, "no tile there");
        assert_eq!(
            layout.height,
            *layout.tiles.last().map(|(_, y)| y).unwrap() + 40 + 10
        );
        // A narrow page still has one column.
        let narrow = Layout::new(&page, 50, M);
        assert!(narrow.tiles.iter().all(|&(x, _)| x == 10));
    }

    #[test]
    fn the_arrows_move_along_and_across_the_rows() {
        let page = sample();
        let layout = Layout::new(&page, 225, M);
        let last = layout.tiles.len() - 1;
        assert_eq!(layout.step(None, Move::Down), Some(0), "none: the first");
        assert_eq!(layout.step(Some(0), Move::Left), Some(0));
        assert_eq!(layout.step(Some(0), Move::Right), Some(1));
        assert_eq!(
            layout.step(Some(1), Move::Right),
            Some(2),
            "on to the next row"
        );
        assert_eq!(layout.step(Some(1), Move::Down), Some(3), "same column");
        assert_eq!(layout.step(Some(3), Move::Down), Some(4), "its last one");
        assert_eq!(layout.step(Some(4), Move::Up), Some(2));
        assert_eq!(layout.step(Some(0), Move::Up), Some(0));
        assert_eq!(layout.step(Some(last), Move::Down), Some(last));
        assert_eq!(layout.step(Some(2), Move::Last), Some(last));
        assert_eq!(layout.step(Some(2), Move::First), Some(0));
        assert_eq!(Layout::new(&[], 225, M).step(None, Move::Down), None);
    }

    #[test]
    fn the_scroll_shows_the_marked_tile() {
        let page = sample();
        let layout = Layout::new(&page, 225, M);
        let last = layout.tiles.len() - 1;
        let view = 100;
        let down = layout.scroll_to_show(last, 0, view, 10);
        let (_, top) = layout.tiles[last];
        assert_eq!(down, top + 40 + 10 - view);
        assert_eq!(
            layout.scroll_to_show(0, down, view, 10),
            0,
            "with its heading"
        );
        assert_eq!(layout.scroll_to_show(0, 0, view, 10), 0);
        // The second row of This PC: no heading to show.
        assert_eq!(layout.scroll_to_show(4, down, view, 10), 140 - 10);
        assert_eq!(layout.clamp(-5, view), 0);
        assert_eq!(layout.clamp(10_000, view), layout.height - view);
    }
}
