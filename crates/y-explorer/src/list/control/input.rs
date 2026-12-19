//! What the mouse and the keyboard do in the list. The two small rules that
//! need no window, a double click and type-ahead, are here and tested.

use std::time::{Duration, Instant};

/// How long what was typed is kept for the next letter (as the list view).
pub const TYPE_AHEAD: Duration = Duration::from_millis(1000);

/// A second click on the same row, soon and close enough, is a double click.
/// The window class has no `CS_DBLCLKS` (the class is the core's), so it is
/// recognised here.
#[derive(Default)]
pub struct DoubleClick {
    last: Option<(usize, i32, i32, Instant)>,
}

impl DoubleClick {
    /// A click on `row` at (`x`, `y`): whether it completes a double click.
    /// `within` is how long and how far apart the two may be.
    pub fn click(
        &mut self,
        row: usize,
        x: i32,
        y: i32,
        now: Instant,
        within: (Duration, i32, i32),
    ) -> bool {
        let (time, across, down) = within;
        let double = self.last.is_some_and(|(before, bx, by, at)| {
            before == row
                && now.duration_since(at) <= time
                && (x - bx).abs() <= across
                && (y - by).abs() <= down
        });
        // A third click starts again.
        self.last = (!double).then_some((row, x, y, now));
        double
    }

    pub fn forget(&mut self) {
        self.last = None;
    }
}

/// The letters typed to jump to a name.
pub struct Typed {
    text: Vec<u16>,
    at: Instant,
}

impl Default for Typed {
    fn default() -> Self {
        Self {
            text: Vec::new(),
            at: Instant::now(),
        }
    }
}

impl Typed {
    /// Adds `character`; false if it is not taken (a space starts nothing).
    pub fn add(&mut self, character: char, now: Instant) -> bool {
        if now.duration_since(self.at) > TYPE_AHEAD {
            self.text.clear();
        }
        if self.text.is_empty() && character == ' ' {
            return false;
        }
        let mut units = [0u16; 2];
        self.text
            .extend_from_slice(character.encode_utf16(&mut units));
        self.at = now;
        true
    }

    /// Whether a word is being typed: a space then belongs to it.
    pub fn is_typing(&self, now: Instant) -> bool {
        !self.text.is_empty() && now.duration_since(self.at) <= TYPE_AHEAD
    }

    pub fn text(&self) -> &[u16] {
        &self.text
    }

    /// Whether this is the first letter: the search goes on from the row
    /// after the focus, rather than from it.
    pub fn is_first(&self) -> bool {
        self.text.len() == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WITHIN: (Duration, i32, i32) = (Duration::from_millis(500), 4, 4);

    #[test]
    fn two_quick_clicks_on_a_row_are_a_double_click_and_a_third_starts_again() {
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);
        let mut clicks = DoubleClick::default();
        assert!(!clicks.click(3, 10, 10, start, WITHIN));
        assert!(clicks.click(3, 12, 11, later(200), WITHIN));
        assert!(!clicks.click(3, 12, 11, later(300), WITHIN));
    }

    #[test]
    fn another_row_a_far_click_or_a_slow_one_is_not() {
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);
        let mut clicks = DoubleClick::default();
        clicks.click(3, 10, 10, start, WITHIN);
        assert!(!clicks.click(4, 10, 10, later(100), WITHIN), "another row");
        assert!(!clicks.click(4, 40, 10, later(150), WITHIN), "far");
        assert!(!clicks.click(4, 40, 10, later(900), WITHIN), "slow");
        clicks.forget();
        assert!(!clicks.click(4, 40, 10, later(950), WITHIN));
    }

    #[test]
    fn letters_typed_together_make_one_search_and_a_pause_starts_a_new_one() {
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);
        let mut typed = Typed::default();
        assert!(typed.add('r', later(0)));
        assert!(typed.is_first());
        assert!(typed.add('e', later(300)));
        assert_eq!(typed.text(), [u16::from(b'r'), u16::from(b'e')]);
        assert!(!typed.is_first());
        assert!(typed.add('x', later(2_000)));
        assert_eq!(typed.text(), [u16::from(b'x')]);
    }

    #[test]
    fn a_space_starts_nothing_but_goes_on_a_name() {
        let start = Instant::now();
        let mut typed = Typed::default();
        assert!(!typed.add(' ', start));
        assert!(typed.text().is_empty());
        assert!(typed.add('a', start));
        assert!(typed.add(' ', start));
        assert_eq!(typed.text().len(), 2);
    }
}
