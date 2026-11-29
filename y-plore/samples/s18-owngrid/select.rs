//! What is selected and what has the focus, with headings (the design's
//! "Headings with the keyboard"). No window: unit tested.
//!
//! * A heading takes the focus as an item does, and **selects all its items**
//!   while it has it.
//! * A folded heading selects nothing, and **no folded item is ever
//!   selected**, so that nothing acts on what is not seen.
//!
//! The selection is kept **by row** and the focus by what it is on, so both
//! live through folding, sorting and grouping.

use crate::lines::{Line, Lines};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Keys {
    pub shift: bool,
    pub control: bool,
}

#[derive(Clone, Default)]
pub struct Selection {
    chosen: Vec<bool>,
    count: usize,
    pub focus: Option<Line>,
    /// Where `Shift` selects from.
    anchor: Option<Line>,
}

impl Selection {
    pub fn new(rows: usize) -> Self {
        Self {
            chosen: vec![false; rows],
            ..Self::default()
        }
    }

    pub fn has(&self, row: usize) -> bool {
        self.chosen.get(row).copied().unwrap_or(false)
    }

    /// How many items are selected.
    pub fn count(&self) -> usize {
        self.count
    }

    fn set(&mut self, row: usize, on: bool) {
        if let Some(now) = self.chosen.get_mut(row)
            && *now != on
        {
            *now = on;
            if on {
                self.count += 1;
            } else {
                self.count -= 1;
            }
        }
    }

    pub fn clear(&mut self) {
        self.chosen.fill(false);
        self.count = 0;
    }

    /// Selects what a line stands for: its item, or the items of its heading's
    /// section if that is open.
    fn add(&mut self, lines: &Lines, what: Line, on: bool) {
        match what {
            Line::Item(row) => self.set(row, on),
            Line::Heading(section) if !lines.is_folded(section) => {
                for &row in lines.rows_of(section) {
                    self.set(row, on);
                }
            }
            Line::Heading(_) => {}
        }
    }

    /// The keyboard moving to `line`, or a click on it without `Control`.
    pub fn go(&mut self, lines: &Lines, line: usize, keys: Keys) {
        let Some(what) = lines.get(line) else { return };
        self.focus = Some(what);
        if keys.shift {
            let anchor = *self.anchor.get_or_insert(what);
            let from = lines.line_of(anchor).unwrap_or(line);
            if !keys.control {
                self.clear();
            }
            for at in from.min(line)..=from.max(line) {
                if let Some(Line::Item(row)) = lines.get(at) {
                    self.set(row, true);
                }
            }
            // A heading at either end stands for its whole section; one only
            // passed over adds nothing but what is between.
            for end in [anchor, what] {
                if matches!(end, Line::Heading(_)) {
                    self.add(lines, end, true);
                }
            }
        } else if !keys.control {
            self.anchor = Some(what);
            self.clear();
            self.add(lines, what, true);
        }
    }

    /// `Control` and a click, or `Control+Space`: the line's own on or off.
    pub fn toggle(&mut self, lines: &Lines, line: usize) {
        let Some(what) = lines.get(line) else { return };
        self.focus = Some(what);
        self.anchor = Some(what);
        let on = match what {
            Line::Item(row) => !self.has(row),
            Line::Heading(section) => !lines.rows_of(section).iter().all(|&r| self.has(r)),
        };
        self.add(lines, what, on);
    }

    pub fn click(&mut self, lines: &Lines, line: usize, keys: Keys) {
        if keys.control && !keys.shift {
            self.toggle(lines, line);
        } else {
            self.go(lines, line, keys);
        }
    }

    /// Every item of the open sections.
    pub fn select_all(&mut self, lines: &Lines) {
        self.chosen.fill(true);
        self.count = self.chosen.len();
        self.unselect_folded(lines);
    }

    fn unselect_folded(&mut self, lines: &Lines) {
        for section in 0..lines.sections().list.len() {
            if lines.is_folded(section) {
                for &row in lines.rows_of(section) {
                    self.set(row, false);
                }
            }
        }
    }

    /// Call after `section` was folded.
    pub fn folded(&mut self, lines: &Lines, section: usize) {
        for &row in lines.rows_of(section) {
            self.set(row, false);
        }
        let inside = |what: Option<Line>| matches!(what, Some(Line::Item(row)) if lines.section_of_row(row) == Some(section));
        if inside(self.focus) {
            self.focus = Some(Line::Heading(section));
        }
        if inside(self.anchor) {
            self.anchor = Some(Line::Heading(section));
        }
    }

    /// Call after `section` was unfolded: with the focus on its heading, it
    /// selects its items again.
    pub fn unfolded(&mut self, lines: &Lines, section: usize) {
        if self.focus == Some(Line::Heading(section)) {
            self.add(lines, Line::Heading(section), true);
        }
    }

    /// The rubber band: the items on `covered`, with what `before` had when
    /// `Control` keeps it (and then a covered item is turned over).
    pub fn band(
        &mut self,
        lines: &Lines,
        before: &Selection,
        covered: impl IntoIterator<Item = usize>,
        keep: bool,
    ) {
        if keep {
            self.chosen.clone_from(&before.chosen);
            self.count = before.count;
        } else {
            self.clear();
        }
        for line in covered {
            if let Some(Line::Item(row)) = lines.get(line) {
                let on = !keep || !before.has(row);
                self.set(row, on);
            }
        }
    }

    /// After the rows were grouped anew: headings are other ones.
    pub fn regrouped(&mut self) {
        for what in [&mut self.focus, &mut self.anchor] {
            if matches!(what, Some(Line::Heading(_))) {
                *what = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lines::tests::lines_of;

    const PLAIN: Keys = Keys {
        shift: false,
        control: false,
    };
    const SHIFT: Keys = Keys {
        shift: true,
        control: false,
    };
    const CONTROL: Keys = Keys {
        shift: false,
        control: true,
    };

    fn chosen(selection: &Selection, rows: usize) -> Vec<usize> {
        let found: Vec<usize> = (0..rows).filter(|&r| selection.has(r)).collect();
        assert_eq!(found.len(), selection.count());
        found
    }

    // Lines: 0 H0, 1 r0, 2 r1, 3 H1, 4 r2, 5 r3, 6 r4, 7 H2, 8 r5.
    fn sample() -> (Lines, Selection) {
        (lines_of(&[2, 3, 1]), Selection::new(6))
    }

    #[test]
    fn a_heading_with_the_focus_selects_its_items() {
        let (lines, mut s) = sample();
        s.go(&lines, 2, PLAIN);
        assert_eq!(chosen(&s, 6), [1]);
        s.go(&lines, 3, PLAIN);
        assert_eq!(s.focus, Some(Line::Heading(1)));
        assert_eq!(chosen(&s, 6), [2, 3, 4]);
        s.go(&lines, 4, PLAIN);
        assert_eq!(chosen(&s, 6), [2]);
    }

    #[test]
    fn folding_the_focused_heading_leaves_nothing_selected() {
        let (mut lines, mut s) = sample();
        s.go(&lines, 3, PLAIN);
        lines.set_folded(1, true);
        s.folded(&lines, 1);
        assert_eq!(chosen(&s, 6), [] as [usize; 0]);
        // Going back to it selects nothing while folded.
        s.go(&lines, 1, PLAIN);
        s.go(&lines, 3, PLAIN);
        assert_eq!(chosen(&s, 6), [] as [usize; 0]);
        lines.set_folded(1, false);
        s.unfolded(&lines, 1);
        assert_eq!(chosen(&s, 6), [2, 3, 4]);
    }

    #[test]
    fn folding_around_the_focused_item_moves_the_focus_to_the_heading() {
        let (mut lines, mut s) = sample();
        s.go(&lines, 5, PLAIN);
        lines.set_folded(1, true);
        s.folded(&lines, 1);
        assert_eq!(s.focus, Some(Line::Heading(1)));
        assert_eq!(chosen(&s, 6), [] as [usize; 0]);
    }

    #[test]
    fn folding_another_section_keeps_the_rest() {
        let (mut lines, mut s) = sample();
        s.go(&lines, 1, PLAIN);
        s.toggle(&lines, 8);
        lines.set_folded(1, true);
        s.folded(&lines, 1);
        assert_eq!(chosen(&s, 6), [0, 5]);
        lines.set_folded(1, false);
        s.unfolded(&lines, 1);
        assert_eq!(chosen(&s, 6), [0, 5]);
    }

    #[test]
    fn shift_across_a_heading_selects_what_is_between() {
        let (lines, mut s) = sample();
        s.go(&lines, 2, PLAIN);
        s.go(&lines, 4, SHIFT);
        assert_eq!(chosen(&s, 6), [1, 2]);
        // Ending on a heading takes its whole section.
        s.go(&lines, 3, SHIFT);
        assert_eq!(chosen(&s, 6), [1, 2, 3, 4]);
        // And back: the anchor has not moved.
        s.go(&lines, 1, SHIFT);
        assert_eq!(chosen(&s, 6), [0, 1]);
    }

    #[test]
    fn control_moves_without_selecting_and_toggles() {
        let (lines, mut s) = sample();
        s.go(&lines, 1, PLAIN);
        s.go(&lines, 3, CONTROL);
        assert_eq!(s.focus, Some(Line::Heading(1)));
        assert_eq!(chosen(&s, 6), [0]);
        s.toggle(&lines, 3);
        assert_eq!(chosen(&s, 6), [0, 2, 3, 4]);
        s.click(&lines, 5, CONTROL);
        assert_eq!(chosen(&s, 6), [0, 2, 4]);
        // A section partly selected is filled first.
        s.toggle(&lines, 3);
        assert_eq!(chosen(&s, 6), [0, 2, 3, 4]);
        s.toggle(&lines, 3);
        assert_eq!(chosen(&s, 6), [0]);
    }

    #[test]
    fn select_all_leaves_folded_items_out() {
        let (mut lines, mut s) = sample();
        lines.set_folded(1, true);
        s.select_all(&lines);
        assert_eq!(chosen(&s, 6), [0, 1, 5]);
    }

    #[test]
    fn the_band_takes_items_and_control_turns_them_over() {
        let (lines, mut s) = sample();
        s.go(&lines, 1, PLAIN);
        let before = s.clone();
        s.band(&lines, &before, 2..6, false);
        assert_eq!(chosen(&s, 6), [1, 2, 3]);
        s.band(&lines, &before, 1..5, true);
        assert_eq!(chosen(&s, 6), [1, 2]);
        s.band(&lines, &before, 0..0, true);
        assert_eq!(chosen(&s, 6), [0]);
    }

    #[test]
    fn no_folded_item_is_ever_selected_whatever_is_done() {
        let mut lines = lines_of(&[3, 1, 4, 2, 5]);
        let mut s = Selection::new(15);
        let mut seed = 12345u64;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % below.max(1)
        };
        for step in 0..5000 {
            let line = next(lines.len());
            let keys = Keys {
                shift: next(3) == 0,
                control: next(3) == 0,
            };
            match next(6) {
                0 => s.go(&lines, line, keys),
                1 => s.click(&lines, line, keys),
                2 => s.select_all(&lines),
                3 => {
                    let before = s.clone();
                    s.band(
                        &lines,
                        &before,
                        line..lines.len().min(line + 4),
                        keys.control,
                    );
                }
                _ => {
                    let section = next(5);
                    let fold = !lines.is_folded(section);
                    lines.set_folded(section, fold);
                    if fold {
                        s.folded(&lines, section);
                    } else {
                        s.unfolded(&lines, section);
                    }
                }
            }
            for row in 0..15 {
                let hidden = lines.line_of(Line::Item(row)).is_none();
                assert!(!(hidden && s.has(row)), "row {row} at step {step}");
            }
            if let Some(focus) = s.focus {
                assert!(lines.line_of(focus).is_some(), "focus at step {step}");
            }
            assert_eq!(s.count(), (0..15).filter(|&r| s.has(r)).count());
        }
    }
}
