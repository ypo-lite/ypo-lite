//! A vertical or horizontal scroll bar's arithmetic, for the applications that
//! draw their own: where the thumb is, what a point of the track is on, and
//! where a dragged thumb scrolls to. No window and no drawing: painting and
//! mouse capture stay the application's.
//!
//! Positions are along the track, from its start, in whatever unit the caller
//! draws in. The thumb's start and length are whole numbers of that unit (when
//! the track is), so a thumb scrolled to the end ends exactly with the track.

/// A list of `total` rows of which `visible` are shown, from row `first`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    pub total: usize,
    pub visible: usize,
    pub first: usize,
}

/// Where the thumb is on its track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub start: f32,
    pub length: f32,
}

/// What a point of the track is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrackHit {
    /// Before the thumb: a page back.
    Before,
    /// The thumb, this far from its start: dragging it scrolls.
    Thumb(f32),
    /// After the thumb: a page on.
    After,
}

impl Scroll {
    /// Whether there are more rows than are shown: a scroll bar is needed.
    pub fn scrollable(&self) -> bool {
        self.visible > 0 && self.total > self.visible
    }

    /// The last row that can be the first shown.
    pub fn max_first(&self) -> usize {
        self.total.saturating_sub(self.visible)
    }

    /// The first row shown, `step` rows from the present one, within limits.
    pub fn stepped(&self, step: isize) -> usize {
        self.first.saturating_add_signed(step).min(self.max_first())
    }

    /// The thumb on a track `track` long, at least `min` long itself so that
    /// it can be seen and caught. `None` when everything is shown.
    pub fn thumb(&self, track: f32, min: f32) -> Option<Thumb> {
        if !self.scrollable() {
            return None;
        }
        let length = (track * self.visible as f32 / self.total as f32)
            .max(min)
            .min(track)
            .round();
        let done = (self.first as f32 / self.max_first() as f32).min(1.0);
        Some(Thumb {
            start: ((track - length) * done).round(),
            length,
        })
    }

    /// What `at` of the track is on. `None` when there is no thumb.
    pub fn hit(&self, at: f32, track: f32, min: f32) -> Option<TrackHit> {
        let thumb = self.thumb(track, min)?;
        Some(if at < thumb.start {
            TrackHit::Before
        } else if at >= thumb.start + thumb.length {
            TrackHit::After
        } else {
            TrackHit::Thumb(at - thumb.start)
        })
    }

    /// The first row shown with the thumb's start dragged to `start`.
    pub fn first_at(&self, start: f32, track: f32, min: f32) -> usize {
        let Some(thumb) = self.thumb(track, min) else {
            return 0;
        };
        let travel = track - thumb.length;
        if travel <= 0.0 {
            return 0;
        }
        ((start / travel).clamp(0.0, 1.0) * self.max_first() as f32).round() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll(total: usize, first: usize) -> Scroll {
        Scroll {
            total,
            visible: 10,
            first,
        }
    }

    #[test]
    fn there_is_no_thumb_when_everything_is_shown() {
        assert_eq!(scroll(10, 0).thumb(200.0, 20.0), None);
        assert_eq!(scroll(10, 0).hit(50.0, 200.0, 20.0), None);
        assert_eq!(scroll(10, 0).first_at(50.0, 200.0, 20.0), 0);
        let none = Scroll {
            visible: 0,
            ..scroll(10, 0)
        };
        assert_eq!(none.thumb(200.0, 20.0), None, "no room for a row");
    }

    #[test]
    fn the_thumb_says_how_much_is_shown_and_where() {
        let thumb = |first| scroll(20, first).thumb(200.0, 20.0).unwrap();
        assert_eq!((thumb(0).start, thumb(0).length), (0.0, 100.0));
        assert_eq!(thumb(5).start, 50.0);
        assert_eq!(thumb(10).start, 100.0);
        assert_eq!(thumb(99).start, 100.0, "never past the end");

        let small = scroll(1000, 990).thumb(200.0, 20.0).unwrap();
        assert_eq!((small.start, small.length), (180.0, 20.0));
        let odd = scroll(30, 20).thumb(100.0, 0.0).unwrap();
        assert_eq!(odd.start + odd.length, 100.0, "ends with the track");
    }

    #[test]
    fn the_track_is_the_thumb_or_a_page_either_way() {
        let s = scroll(20, 5);
        assert_eq!(s.hit(49.0, 200.0, 20.0), Some(TrackHit::Before));
        assert_eq!(s.hit(56.0, 200.0, 20.0), Some(TrackHit::Thumb(6.0)));
        assert_eq!(s.hit(150.0, 200.0, 20.0), Some(TrackHit::After));
        assert_eq!(s.stepped(-9), 0);
        assert_eq!(s.stepped(3), 8);
        assert_eq!(s.stepped(30), 10);
    }

    #[test]
    fn a_dragged_thumb_gives_the_first_row() {
        let s = scroll(20, 0);
        assert_eq!(s.first_at(-5.0, 200.0, 20.0), 0);
        assert_eq!(s.first_at(50.0, 200.0, 20.0), 5);
        assert_eq!(s.first_at(500.0, 200.0, 20.0), 10);
    }
}
