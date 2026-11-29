//! **Where a name is written**, in each layout. Painting and the rename box
//! both ask here, so the box's text lands on the name it replaces.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HFONT;
use y_plore::ui::scale;

use crate::settings::Layout;

use super::List;

/// The lines a grid's name shows.
const GRID_LINES: i32 = 2;

pub struct NameBox {
    /// The text itself: its top is the first line's top, and it is as high as
    /// the lines shown. In the window.
    pub area: RECT,
    pub font: HFONT,
    /// One line's height.
    pub line: i32,
    /// On several lines, centred (grid); or one line from the left.
    pub wraps: bool,
}

impl List {
    /// Content: where the column at the right starts.
    pub fn right_column(&self, area: RECT) -> i32 {
        let left = self.name_left(area);
        (area.right * 63 / 100).max(left + scale(120, self.dpi))
    }

    fn name_left(&self, area: RECT) -> i32 {
        let metrics = self.metrics();
        let beside = metrics.indent + metrics.picture;
        match self.settings.layout {
            Layout::Details => beside + scale(6, self.dpi),
            Layout::Content => beside + scale(8, self.dpi),
            Layout::List => area.left + beside + scale(6, self.dpi),
            Layout::Grid => area.left + scale(3, self.dpi),
        }
    }

    /// Grid: where the picture's top is, from the cell's.
    pub fn grid_picture_top(&self) -> i32 {
        scale(if self.settings.compact { 3 } else { 6 }, self.dpi)
    }

    /// The name of an item whose cell is `area`, in the window.
    pub fn name_box(&self, area: RECT) -> NameBox {
        let px = |value| scale(value, self.dpi);
        let large = self.settings.layout == Layout::Content;
        let (font, line) = if large {
            (self.fonts.large, self.fonts.large_height)
        } else {
            (self.fonts.plain, self.fonts.plain_height)
        };
        let left = self.name_left(area);
        let middle = (area.top + area.bottom) / 2;
        let centred = area.top + (area.bottom - area.top - line) / 2;
        let (right, top, lines) = match self.settings.layout {
            Layout::Details => (self.widths[0] - px(6), centred, 1),
            // The first of two lines of 17 around the middle.
            Layout::Content => {
                let top = middle - px(17) + (px(17) - line) / 2;
                (self.right_column(area) - px(8), top, 1)
            }
            Layout::List => (area.right - px(6), centred, 1),
            Layout::Grid => {
                let top = area.top + self.grid_picture_top() + self.metrics().picture + px(3);
                (area.right - px(3), top, GRID_LINES)
            }
        };
        NameBox {
            area: RECT {
                left,
                top,
                right,
                bottom: top + lines * line,
            },
            font,
            line,
            wraps: self.settings.layout == Layout::Grid,
        }
    }
}
