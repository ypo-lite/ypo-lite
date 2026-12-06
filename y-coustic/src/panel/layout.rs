//! Where the panel's rows are, and what a point on it means. Pure: sizes come
//! in as [`Metrics`], so the arithmetic is tested without a window.
//!
//! The list is `count` rows in one column, the master and the microphone first.
//! A separator sits between row 1 (the microphone) and row 2 (the first
//! application) whenever there is a row 2. At most `max_rows` rows are shown;
//! beyond that the list scrolls and `scroll` is the first row shown.

use windows::Win32::Foundation::RECT;

/// The sizes of one panel, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub width: i32,
    /// Around the list, and left and right of a row.
    pub pad: i32,
    pub row_height: i32,
    /// The extra height of the separator.
    pub separator: i32,
    /// The icon or glyph, a square.
    pub icon: i32,
    pub gap: i32,
    /// The room for a row's name.
    pub name_width: i32,
    /// The room for the percentage.
    pub percent_width: i32,
    /// The gutter of the scrollbar, at the right of the rows, taken only while
    /// the list scrolls.
    pub scrollbar: i32,
}

/// What a point on the panel is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// The icon: mutes.
    Icon,
    /// The bar, with the level the point stands for, 0.0 to 1.0.
    Bar(f32),
    /// Anything else of the row: selects it.
    Row,
}

/// A hit: which row (an index into the list, not into the visible part) and
/// on what.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub row: usize,
    pub part: Part,
}

/// What a point on the scrollbar is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollHit {
    /// The thumb: dragging it scrolls.
    Thumb,
    /// The track above the thumb: a page up.
    Above,
    /// The track below the thumb: a page down.
    Below,
}

#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub metrics: Metrics,
    pub count: usize,
    pub max_rows: usize,
    pub scroll: usize,
}

impl Layout {
    pub fn new(metrics: Metrics, count: usize, max_rows: usize, scroll: usize) -> Self {
        let max_rows = max_rows.max(1);
        Self {
            metrics,
            count,
            max_rows,
            scroll: scroll.min(count.saturating_sub(max_rows)),
        }
    }

    /// Whether there are more rows than are shown, which is when the scrollbar
    /// exists and takes its gutter.
    pub fn scrollable(&self) -> bool {
        self.count > self.max_rows
    }

    /// The right edge of what a row draws: the gutter, when there is one,
    /// stays to its right.
    fn content_right(&self) -> i32 {
        let gutter = if self.scrollable() {
            self.metrics.scrollbar
        } else {
            0
        };
        self.metrics.width - self.metrics.pad - gutter
    }

    /// The first column of the gutter: whatever is to its right belongs to the
    /// scrollbar, not to a row.
    fn gutter_left(&self) -> i32 {
        self.content_right()
    }

    /// How far the list can scroll.
    fn max_scroll(&self) -> usize {
        self.count.saturating_sub(self.max_rows)
    }

    /// The track of the scrollbar, as a rectangle, while the list scrolls: as
    /// high as the rows, in the middle of the gutter.
    pub fn track_rect(&self) -> Option<RECT> {
        if !self.scrollable() {
            return None;
        }
        let inset = self.metrics.scrollbar / 4;
        Some(RECT {
            left: self.gutter_left() + inset,
            top: self.metrics.pad,
            right: self.metrics.width - self.metrics.pad - inset,
            bottom: self.size().1 - self.metrics.pad,
        })
    }

    /// The thumb's top and bottom: as long as the shown part is of the list
    /// (never shorter than a handle), as far down as the list is scrolled.
    pub fn thumb(&self) -> Option<(i32, i32)> {
        let track = self.track_rect()?;
        let height = track.bottom - track.top;
        let length = (height * self.max_rows as i32 / self.count as i32)
            .max(self.metrics.scrollbar * 2)
            .min(height);
        let travel = height - length;
        let top = track.top + travel * self.scroll as i32 / self.max_scroll().max(1) as i32;
        Some((top, top + length))
    }

    /// What is at (`x`, `y`) of the scrollbar, `None` away from it. The whole
    /// gutter counts, out to the window's edge: a thin target is hard to hit.
    pub fn scrollbar_hit(&self, x: i32, y: i32) -> Option<ScrollHit> {
        let track = self.track_rect()?;
        if x < self.gutter_left() || x >= self.metrics.width {
            return None;
        }
        if !(track.top..track.bottom).contains(&y) {
            return None;
        }
        let (top, bottom) = self.thumb()?;
        Some(if y < top {
            ScrollHit::Above
        } else if y >= bottom {
            ScrollHit::Below
        } else {
            ScrollHit::Thumb
        })
    }

    /// The scroll position of a thumb dragged to `y`, which it was taken
    /// `grab` pixels below its top.
    pub fn scroll_for_thumb(&self, y: i32, grab: i32) -> usize {
        let (Some(track), Some((top, bottom))) = (self.track_rect(), self.thumb()) else {
            return 0;
        };
        let travel = (track.bottom - track.top) - (bottom - top);
        if travel <= 0 {
            return 0;
        }
        let ratio = ((y - grab - track.top) as f32 / travel as f32).clamp(0.0, 1.0);
        (ratio * self.max_scroll() as f32).round() as usize
    }

    /// `scroll` kept within what the list can scroll.    pub fn paged_to(&self, scroll: usize) -> usize {        scroll.min(self.max_scroll())    }
    /// `scroll` kept within what the list can scroll.
    pub fn paged_to(&self, scroll: usize) -> usize {
        scroll.min(self.max_scroll())
    }

    /// The scroll position a page up or down gives.
    pub fn paged(&self, direction: isize) -> usize {
        self.scroll
            .saturating_add_signed(direction * self.max_rows as isize)
            .min(self.max_scroll())
    }

    /// How many rows are shown.
    pub fn visible(&self) -> usize {
        (self.count - self.scroll).min(self.max_rows)
    }

    /// Whether the separator is drawn at all: there is an application row and
    /// the shown part reaches it from above.
    fn has_separator(&self) -> bool {
        self.count > 2 && self.scroll <= 1 && self.scroll + self.visible() > 2
    }

    /// The window's size for the rows shown now. A list that scrolls keeps one
    /// height, the separator's room included whether it is in view or not: a
    /// window that changed height as the separator scrolled out would move the
    /// scrollbar's track under a thumb being dragged.
    pub fn size(&self) -> (i32, i32) {
        let m = &self.metrics;
        let separator = if self.has_separator() || self.scrollable() {
            m.separator
        } else {
            0
        };
        (
            m.width,
            m.pad * 2 + self.visible() as i32 * m.row_height + separator,
        )
    }

    /// The tallest the panel gets, for the surface made once: `max_rows` rows
    /// and the separator.
    pub fn max_size(metrics: Metrics, max_rows: usize) -> (i32, i32) {
        (
            metrics.width,
            metrics.pad * 2 + max_rows.max(1) as i32 * metrics.row_height + metrics.separator,
        )
    }

    /// The top of row `row`, if it is shown.
    fn top(&self, row: usize) -> Option<i32> {
        if row < self.scroll || row >= self.scroll + self.visible() {
            return None;
        }
        let separator = if row >= 2 && self.has_separator() {
            self.metrics.separator
        } else {
            0
        };
        Some(self.metrics.pad + (row - self.scroll) as i32 * self.metrics.row_height + separator)
    }

    /// Row `row` as a rectangle, across the whole width, if it is shown.
    pub fn row_rect(&self, row: usize) -> Option<RECT> {
        let top = self.top(row)?;
        Some(RECT {
            left: 0,
            top,
            right: self.metrics.width,
            bottom: top + self.metrics.row_height,
        })
    }

    /// The icon of a row.
    pub fn icon_rect(&self, row: usize) -> Option<RECT> {
        let rect = self.row_rect(row)?;
        let m = &self.metrics;
        let top = rect.top + (m.row_height - m.icon) / 2;
        Some(RECT {
            left: m.pad,
            top,
            right: m.pad + m.icon,
            bottom: top + m.icon,
        })
    }

    /// The room of a row's name, as a full-height rectangle.
    pub fn name_rect(&self, row: usize) -> Option<RECT> {
        let rect = self.row_rect(row)?;
        let m = &self.metrics;
        let left = m.pad + m.icon + m.gap;
        Some(RECT {
            left,
            right: left + m.name_width,
            ..rect
        })
    }

    /// The span of the bar, left and right edges, the same on every row.
    pub fn bar_span(&self) -> (i32, i32) {
        let m = &self.metrics;
        let left = m.pad + m.icon + m.gap + m.name_width + m.gap;
        let right = self.content_right() - m.percent_width - m.gap;
        (left, right.max(left + 1))
    }

    /// The room of the percentage, as a full-height rectangle.
    pub fn percent_rect(&self, row: usize) -> Option<RECT> {
        let rect = self.row_rect(row)?;
        let m = &self.metrics;
        Some(RECT {
            left: self.content_right() - m.percent_width,
            right: self.content_right(),
            ..rect
        })
    }

    /// What is at (`x`, `y`) of the window, `None` outside every row.
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let row = (self.scroll..self.scroll + self.visible()).find(|&row| {
            self.row_rect(row)
                .is_some_and(|rect| (rect.top..rect.bottom).contains(&y))
        })?;
        // The gutter belongs to the scrollbar, not to the row it lies beside.
        let right = if self.scrollable() {
            self.gutter_left()
        } else {
            self.metrics.width
        };
        if !(0..right).contains(&x) {
            return None;
        }

        let icon = self.icon_rect(row)?;
        let (bar_left, bar_right) = self.bar_span();
        let part = if (icon.left..icon.right).contains(&x) {
            Part::Icon
        } else if (bar_left..=bar_right).contains(&x) {
            Part::Bar(level_at(x, bar_left, bar_right))
        } else {
            Part::Row
        };
        Some(Hit { row, part })
    }

    /// The level a pointer at `x` stands for while a bar is dragged: the pointer
    /// may have left the bar, the level stays within 0 to 1.
    pub fn drag_level(&self, x: i32) -> f32 {
        let (left, right) = self.bar_span();
        level_at(x, left, right)
    }

    /// The scroll position that keeps `selected` shown, moving no more than it
    /// must.
    pub fn scroll_to_show(&self, selected: usize) -> usize {
        let selected = selected.min(self.count.saturating_sub(1));
        let scroll = if selected < self.scroll {
            selected
        } else if selected >= self.scroll + self.max_rows {
            selected + 1 - self.max_rows
        } else {
            self.scroll
        };
        scroll.min(self.count.saturating_sub(self.max_rows))
    }
}

fn level_at(x: i32, left: i32, right: i32) -> f32 {
    ((x - left) as f32 / (right - left) as f32).clamp(0.0, 1.0)
}

/// `selected` after moving `delta` rows, stopping at the ends (no wrap: a
/// held arrow reaching the end should stay there).
pub fn move_selection(selected: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    selected.saturating_add_signed(delta).min(count - 1)
}

#[cfg(test)]
mod tests;
