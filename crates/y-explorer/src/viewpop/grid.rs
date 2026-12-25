//! The popup's geometry, in device-independent pixels: where each choice is and
//! where the keys go from it. No window.

use std::borrow::Cow;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_RIGHT, VK_UP,
};

use super::Row;

pub(super) const PAD: f32 = 10.0;
pub(super) const WIDTH: f32 = 330.0;
const TITLE_H: f32 = 22.0;
const TILE_W: f32 = 72.0;
const TILE_H: f32 = 54.0;
const ROW_H: f32 = 32.0;
const LABEL_W: f32 = 70.0;
const SEGMENT_H: f32 = 26.0;
const GAP: f32 = 9.0;
const DIRECTION_W: f32 = 30.0;
/// The side of a slider's knob.
pub(super) const KNOB: f32 = 12.0;

pub(super) type Area = (f32, f32, f32, f32);

/// How one choice looks.
#[derive(Clone)]
pub(super) enum Face {
    Tile(&'static str, &'static str),
    Word(String),
    Arrow(bool),
    Check(&'static str, String),
}

#[derive(Clone)]
pub(super) struct Item {
    pub(super) id: u32,
    pub(super) area: Area,
    pub(super) face: Face,
    pub(super) on: bool,
}

/// A slider's line: where it is, its knob and its marks.
pub(super) struct Track {
    pub(super) area: Area,
    pub(super) at: f32,
    pub(super) marks: Vec<f32>,
}

impl Track {
    pub(super) fn holds(&self, x: f32, y: f32) -> bool {
        let (ix, iy, w, h) = self.area;
        x >= ix && x < ix + w && y >= iy && y < iy + h
    }

    /// Where along the slider `x` is.
    pub(super) fn at(&self, x: f32) -> f32 {
        let (left, _, width, _) = self.area;
        ((x - left - KNOB / 2.0) / (width - KNOB)).clamp(0.0, 1.0)
    }
}

/// Where each choice is, what is written beside them, and the popup's size.
pub(super) struct Grid {
    pub(super) track: Option<Track>,
    pub(super) items: Vec<Item>,
    /// Titles and labels, dimmed, with their sizes of letters.
    pub(super) texts: Vec<(Cow<'static, str>, Area, f32)>,
    pub(super) lines: Vec<f32>,
    pub(super) size: (f32, f32),
}

impl Grid {
    pub(super) fn new(rows: Vec<Row>) -> Self {
        let mut items = Vec::new();
        let mut texts = Vec::new();
        let mut lines = Vec::new();
        let mut track = None;
        let mut y = PAD;
        for row in rows {
            match row {
                Row::Tiles(title, tiles) => {
                    texts.push((title.into(), (PAD, y, WIDTH - 2.0 * PAD, TITLE_H), 11.0));
                    y += TITLE_H;
                    for (n, tile) in tiles.into_iter().enumerate() {
                        let x = PAD + n as f32 * (TILE_W + 4.0);
                        items.push(Item {
                            id: tile.id,
                            area: (x, y, TILE_W, TILE_H),
                            face: Face::Tile(tile.picture, tile.word),
                            on: tile.on,
                        });
                    }
                    y += TILE_H;
                }
                Row::Segments {
                    label,
                    segments,
                    arrow,
                } => {
                    texts.push((label.into(), (PAD, y, LABEL_W, ROW_H), 12.0));
                    let top = y + (ROW_H - SEGMENT_H) / 2.0;
                    let taken = arrow.map_or(0.0, |_| DIRECTION_W + 6.0);
                    let w = (WIDTH - 2.0 * PAD - LABEL_W - taken) / segments.len().max(1) as f32;
                    for (n, segment) in segments.into_iter().enumerate() {
                        let x = PAD + LABEL_W + n as f32 * w;
                        items.push(Item {
                            id: segment.id,
                            area: (x, top, w, SEGMENT_H),
                            face: Face::Word(segment.word),
                            on: segment.on,
                        });
                    }
                    if let Some((id, down)) = arrow {
                        let x = WIDTH - PAD - DIRECTION_W;
                        items.push(Item {
                            id,
                            area: (x, top, DIRECTION_W, SEGMENT_H),
                            face: Face::Arrow(down),
                            on: false,
                        });
                    }
                    y += ROW_H;
                }
                Row::Check {
                    id,
                    label,
                    keys,
                    on,
                } => {
                    items.push(Item {
                        id,
                        area: (PAD, y, WIDTH - 2.0 * PAD, ROW_H),
                        face: Face::Check(label, keys),
                        on,
                    });
                    y += ROW_H;
                }
                Row::Slider {
                    value,
                    less,
                    more,
                    at,
                    marks,
                } => {
                    texts.push((value.into(), (PAD, y, WIDTH - 2.0 * PAD, TITLE_H), 12.0));
                    y += TITLE_H;
                    let top = y + (ROW_H - SEGMENT_H) / 2.0;
                    let ends = [
                        (less, PAD, "\u{2212}"),
                        (more, WIDTH - PAD - DIRECTION_W, "+"),
                    ];
                    for (end, x, sign) in ends {
                        items.push(Item {
                            id: end,
                            area: (x, top, DIRECTION_W, SEGMENT_H),
                            face: Face::Word(sign.to_string()),
                            on: false,
                        });
                    }
                    let left = PAD + DIRECTION_W + 4.0;
                    let area = (left, top, WIDTH - 2.0 * left, SEGMENT_H);
                    track = Some(Track { area, at, marks });
                    y += ROW_H;
                }
                Row::Line => lines.push(y - GAP / 2.0 - 2.0),
                Row::Gap => y += GAP,
            }
        }
        Self {
            track,
            items,
            texts,
            lines,
            size: (WIDTH, y + PAD),
        }
    }

    pub(super) fn item_at(&self, x: f32, y: f32) -> Option<u32> {
        self.items
            .iter()
            .find(|item| {
                let (ix, iy, w, h) = item.area;
                x >= ix && x < ix + w && y >= iy && y < iy + h
            })
            .map(|item| item.id)
    }

    fn index(&self, id: u32) -> usize {
        self.items
            .iter()
            .position(|item| item.id == id)
            .unwrap_or(0)
    }

    /// Where the focus goes from `from` by an arrow: left and right to the
    /// item before or after on the same line, up and down to the nearest
    /// item of the line above or below.
    pub(super) fn step(&self, from: u32, key: u16) -> u32 {
        if self.items.is_empty() {
            return from;
        }
        let at = self.index(from);
        let (x, y, w, _) = self.items[at].area;
        let center = x + w / 2.0;
        let same_line = |item: &&Item| (item.area.1 - y).abs() < 1.0;
        match key {
            k if k == VK_LEFT.0 => {
                let before = at.checked_sub(1).map(|b| &self.items[b]);
                before.filter(same_line).map_or(from, |item| item.id)
            }
            k if k == VK_RIGHT.0 => {
                let after = self.items.get(at + 1);
                after.filter(same_line).map_or(from, |item| item.id)
            }
            k if k == VK_UP.0 || k == VK_DOWN.0 => {
                let down = k == VK_DOWN.0;
                // The next line's top, then its item nearest the column.
                let line = self
                    .items
                    .iter()
                    .map(|item| item.area.1)
                    .filter(|iy| if down { *iy > y + 1.0 } else { *iy < y - 1.0 })
                    .fold(None, |best: Option<f32>, iy| match best {
                        Some(b) if (down && b <= iy) || (!down && b >= iy) => Some(b),
                        _ => Some(iy),
                    });
                let Some(line) = line else { return from };
                let off = |item: &Item| (item.area.0 + item.area.2 / 2.0 - center).abs();
                self.items
                    .iter()
                    .filter(|item| (item.area.1 - line).abs() < 1.0)
                    .min_by(|a, b| off(a).total_cmp(&off(b)))
                    .map_or(from, |item| item.id)
            }
            k if k == VK_HOME.0 => self.items[0].id,
            k if k == VK_END.0 => self.items[self.items.len() - 1].id,
            _ => from,
        }
    }

    /// Tab and Shift+Tab: the next or the previous item, round.
    pub(super) fn cycle(&self, from: u32, back: bool) -> u32 {
        let n = self.items.len();
        if n == 0 {
            return from;
        }
        let at = self.index(from);
        self.items[if back { (at + n - 1) % n } else { (at + 1) % n }].id
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Segment, Tile};
    use super::*;

    fn rows() -> Vec<Row> {
        let tile = |id| Tile {
            id,
            picture: "",
            word: "",
            on: id == 1,
        };
        let segment = |id| Segment {
            id,
            word: String::new(),
            on: false,
        };
        let check = |id| Row::Check {
            id,
            label: "",
            keys: String::new(),
            on: false,
        };
        vec![
            Row::Tiles("Layout", vec![tile(1), tile(2), tile(3)]),
            Row::Gap,
            Row::Segments {
                label: "Sort by",
                segments: vec![segment(10), segment(11)],
                arrow: Some((12, false)),
            },
            Row::Line,
            Row::Gap,
            check(20),
            check(21),
        ]
    }

    #[test]
    fn every_choice_is_inside_the_popup_and_none_overlap() {
        let grid = Grid::new(rows());
        let (w, h) = grid.size;
        for (n, item) in grid.items.iter().enumerate() {
            let (x, y, iw, ih) = item.area;
            assert!(x >= 0.0 && y >= 0.0 && x + iw <= w && y + ih <= h);
            for other in &grid.items[n + 1..] {
                let (ox, oy, ow, oh) = other.area;
                let apart = x + iw <= ox || ox + ow <= x || y + ih <= oy || oy + oh <= y;
                assert!(apart, "{} and {}", item.id, other.id);
            }
            assert_eq!(grid.item_at(x + iw / 2.0, y + ih / 2.0), Some(item.id));
        }
    }

    #[test]
    fn the_arrows_move_by_lines_and_along_them() {
        let grid = Grid::new(rows());
        assert_eq!(grid.step(1, VK_DOWN.0), 10, "the nearest of the line below");
        assert_eq!(grid.step(10, VK_RIGHT.0), 11);
        assert_eq!(grid.step(11, VK_RIGHT.0), 12);
        assert_eq!(grid.step(1, VK_LEFT.0), 1, "first on its line");
        assert_eq!(grid.step(10, VK_DOWN.0), 20);
        assert_eq!(grid.step(20, VK_DOWN.0), 21);
        assert_eq!(grid.step(21, VK_DOWN.0), 21, "last line");
        assert_eq!(grid.cycle(21, false), 1, "Tab goes round");
        assert_eq!(grid.cycle(1, true), 21);
    }
}
