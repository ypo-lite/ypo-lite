//! Where the thumbnails go: square cells, in one row that scrolls sideways
//! (the strip) or in rows that scroll down (the grid). Cells are numbered as
//! the files are.

use std::ops::Range;

use y_core::scrollbar::Scroll;

#[derive(Clone, Copy, Debug)]
pub struct Tiles {
    /// Side of a cell.
    pub cell: i32,
    /// Where they are: left, top, width, height.
    pub area: (i32, i32, i32, i32),
    pub count: usize,
    /// One row, scrolled sideways.
    pub strip: bool,
}

impl Tiles {
    /// Cells in a row.
    pub fn columns(&self) -> usize {
        if self.strip {
            self.count.max(1)
        } else {
            (self.area.2 / self.cell.max(1)).max(1) as usize
        }
    }

    /// The length of all of them in the direction of the scroll.
    fn length(&self) -> i32 {
        let steps = if self.strip {
            self.count
        } else {
            self.count.div_ceil(self.columns())
        };
        steps as i32 * self.cell
    }

    /// The length of the area in that direction.
    fn view(&self) -> i32 {
        if self.strip { self.area.2 } else { self.area.3 }
    }

    /// The grid with a lane `bar` wide kept at its right, and that lane; no
    /// lane when everything is seen.
    pub fn beside_bar(self, bar: i32) -> (Tiles, Option<(i32, i32, i32, i32)>) {
        if self.strip || self.length() <= self.view() {
            return (self, None);
        }
        let (left, top, width, height) = self.area;
        let width = (width - bar).max(0);
        let narrowed = Tiles {
            area: (left, top, width, height),
            ..self
        };
        (narrowed, Some((left + width, top, bar, height)))
    }

    /// The scroll as a scroll bar counts it, in pixels.
    pub fn bar(&self, scroll: i32) -> Scroll {
        let pixels = |v: i32| v.max(0) as usize;
        Scroll {
            total: pixels(self.length()),
            visible: pixels(self.view()),
            first: pixels(self.clamp(scroll)),
        }
    }

    /// `scroll` held between the two ends.
    pub fn clamp(&self, scroll: i32) -> i32 {
        scroll.clamp(0, (self.length() - self.view()).max(0))
    }

    /// Where cell `index` starts, in the direction of the scroll.
    fn start(&self, index: usize) -> i32 {
        let step = if self.strip {
            index
        } else {
            index / self.columns()
        };
        step as i32 * self.cell
    }

    /// The room left beside the cells, shared by the two sides.
    fn margin(&self) -> i32 {
        let across = if self.strip {
            (self.area.2 - self.length()).max(0)
        } else {
            (self.area.2 - self.columns() as i32 * self.cell).max(0)
        };
        across / 2
    }

    /// Left and top of cell `index`.
    pub fn at(&self, index: usize, scroll: i32) -> (i32, i32) {
        let along = self.start(index) - scroll;
        if self.strip {
            (self.area.0 + self.margin() + along, self.area.1)
        } else {
            let column = (index % self.columns()) as i32;
            (
                self.area.0 + self.margin() + column * self.cell,
                self.area.1 + along,
            )
        }
    }

    /// The cells at least partly seen.
    pub fn visible(&self, scroll: i32) -> Range<usize> {
        let cell = self.cell.max(1);
        let first = (scroll / cell).max(0) as usize;
        let last = ((scroll + self.view() + cell - 1) / cell).max(0) as usize;
        let row = if self.strip { 1 } else { self.columns() };
        (first * row).min(self.count)..(last * row).min(self.count)
    }

    /// The cell under a point.
    pub fn hit(&self, x: i32, y: i32, scroll: i32) -> Option<usize> {
        let (left, top, width, height) = self.area;
        if x < left || y < top || x >= left + width || y >= top + height {
            return None;
        }
        self.visible(scroll).find(|&index| {
            let (cx, cy) = self.at(index, scroll);
            (cx..cx + self.cell).contains(&x) && (cy..cy + self.cell).contains(&y)
        })
    }

    /// The scroll that shows cell `index`, moved as little as can be.
    pub fn reveal(&self, index: usize, scroll: i32) -> i32 {
        let start = self.start(index);
        let most = (start + self.cell - self.view()).min(start);
        self.clamp(scroll.clamp(most, start))
    }

    /// The scroll that puts cell `index` in the middle.
    pub fn centre(&self, index: usize) -> i32 {
        self.clamp(self.start(index) - (self.view() - self.cell) / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Tiles = Tiles {
        cell: 100,
        area: (0, 0, 350, 250),
        count: 10,
        strip: false,
    };
    const STRIP: Tiles = Tiles {
        cell: 100,
        area: (0, 500, 350, 100),
        count: 10,
        strip: true,
    };

    #[test]
    fn a_grid_fills_rows_and_scrolls_down() {
        assert_eq!(GRID.columns(), 3);
        assert_eq!(GRID.at(4, 0), (125, 100));
        assert_eq!(GRID.visible(0), 0..9);
        assert_eq!(GRID.visible(150), 3..10);
        assert_eq!(GRID.hit(130, 110, 0), Some(4));
        assert_eq!(GRID.hit(10, 110, 0), None, "the margin");
        assert_eq!(GRID.clamp(1000), 150);
        assert_eq!(GRID.reveal(9, 0), 150);
        assert_eq!(GRID.reveal(0, 150), 0);
        assert_eq!(GRID.reveal(4, 50), 50);
    }

    #[test]
    fn a_grid_too_long_gives_room_to_a_bar() {
        let (narrowed, lane) = GRID.beside_bar(60);
        assert_eq!(lane, Some((290, 0, 60, 250)));
        assert_eq!(narrowed.columns(), 2);
        assert_eq!(narrowed.bar(1000).first, 250);
        let few = Tiles { count: 4, ..GRID };
        assert_eq!(few.beside_bar(60).1, None);
    }

    #[test]
    fn a_strip_keeps_its_cell_in_the_middle() {
        assert_eq!(STRIP.centre(0), 0);
        assert_eq!(STRIP.centre(5), 375);
        assert_eq!(STRIP.centre(9), 650);
        assert_eq!(STRIP.at(5, 375), (125, 500));
        assert_eq!(STRIP.hit(130, 550, 375), Some(5));
        assert_eq!(STRIP.hit(130, 400, 375), None);
        let few = Tiles { count: 2, ..STRIP };
        assert_eq!(few.at(0, 0), (75, 500));
    }
}
