//! What is selected, focused and where a Shift+click starts: no window, no
//! disk, tested alone.
//!
//! **The selection is one bit for each entry of the listing**, by the entry's
//! own number, not by row: a row's number changes with a sort or a filter, an
//! entry's does not. The rows are mapped to entries by an [`Order`].

/// One bit for each entry.
#[derive(Default, Clone)]
pub struct Selection {
    bits: Vec<u64>,
    count: usize,
}

impl Selection {
    pub fn count(&self) -> usize {
        self.count
    }

    pub fn has(&self, entry: usize) -> bool {
        self.bits
            .get(entry / 64)
            .is_some_and(|word| word & (1 << (entry % 64)) != 0)
    }

    /// Selects or unselects `entry`; the bits grow as the listing does.
    pub fn set(&mut self, entry: usize, on: bool) {
        if self.has(entry) == on {
            return;
        }
        let word = entry / 64;
        if self.bits.len() <= word {
            self.bits.resize(word + 1, 0);
        }
        self.bits[word] ^= 1 << (entry % 64);
        if on {
            self.count += 1;
        } else {
            self.count -= 1;
        }
    }

    pub fn clear(&mut self) {
        self.bits.fill(0);
        self.count = 0;
    }
}

/// How the rows map to entries: there are `rows` of them, and `entry` says
/// which entry a row shows (`None`: none, which a row below `rows` always has).
pub struct Order<'a> {
    pub rows: usize,
    pub entry: &'a dyn Fn(usize) -> Option<usize>,
}

/// The keys held while the mouse or a key acts.
#[derive(Clone, Copy, Default)]
pub struct Keys {
    pub shift: bool,
    pub control: bool,
}

/// The selection, the focus, and the row a Shift+click or Shift+arrow extends
/// from (the anchor).
#[derive(Default)]
pub struct Picker {
    pub selection: Selection,
    pub focus: Option<usize>,
    pub anchor: Option<usize>,
}

impl Picker {
    pub fn is_selected(&self, row: usize, order: &Order) -> bool {
        (order.entry)(row).is_some_and(|entry| self.selection.has(entry))
    }

    pub fn set(&mut self, row: usize, on: bool, order: &Order) {
        if let Some(entry) = (order.entry)(row) {
            self.selection.set(entry, on);
        }
    }

    /// Nothing selected; the focus and the anchor stay.
    pub fn clear(&mut self) {
        self.selection.clear();
    }

    /// From the anchor to `row`, and nothing else unless `keep`.
    fn select_to(&mut self, row: usize, keep: bool, order: &Order) {
        if !keep {
            self.selection.clear();
        }
        let anchor = *self.anchor.get_or_insert(row);
        for each in anchor.min(row)..=anchor.max(row) {
            self.set(each, true, order);
        }
    }

    /// The focus on `row`, with what the keys say about the selection: Shift
    /// extends from the anchor (Ctrl keeps what was selected), Ctrl alone
    /// moves the focus only, neither selects `row` alone.
    pub fn go(&mut self, row: usize, keys: Keys, order: &Order) {
        self.focus = Some(row);
        if keys.shift {
            self.select_to(row, keys.control, order);
        } else if !keys.control {
            self.selection.clear();
            self.set(row, true, order);
            self.anchor = Some(row);
        }
    }

    /// A click on `row`.
    pub fn click(&mut self, row: usize, keys: Keys, order: &Order) {
        if keys.control && !keys.shift {
            let on = !self.is_selected(row, order);
            self.set(row, on, order);
            self.focus = Some(row);
            self.anchor = Some(row);
        } else {
            self.go(row, keys, order);
        }
    }

    /// Ctrl+Space: the focused row in or out of the selection.
    pub fn toggle_focused(&mut self, order: &Order) -> Option<usize> {
        let row = self.focus?;
        let on = !self.is_selected(row, order);
        self.set(row, on, order);
        self.anchor = Some(row);
        Some(row)
    }

    pub fn select_all(&mut self, order: &Order) {
        for row in 0..order.rows {
            self.set(row, true, order);
        }
    }

    /// The rows moved: exactly `selected` are selected now, with the focus
    /// and the anchor where said (`None`: no row, never another one).
    pub fn reset(
        &mut self,
        order: &Order,
        selected: &[usize],
        focus: Option<usize>,
        anchor: Option<usize>,
    ) {
        self.selection.clear();
        for &row in selected {
            self.set(row, true, order);
        }
        self.focus = focus.filter(|&row| row < order.rows);
        self.anchor = anchor.filter(|&row| row < order.rows);
    }

    /// The selection while a rectangle is drawn: what was selected before it
    /// (`base`, kept when Ctrl was held), and the `rows` it touches.
    pub fn rubber(
        &mut self,
        base: Option<&Selection>,
        rows: Option<std::ops::RangeInclusive<usize>>,
        order: &Order,
    ) {
        self.selection = base.cloned().unwrap_or_default();
        for row in rows.into_iter().flatten() {
            self.set(row, true, order);
        }
    }

    /// The first selected row after `after` (`None`: from the first).
    pub fn next_selected(&self, after: Option<usize>, order: &Order) -> Option<usize> {
        if self.selection.count() == 0 {
            return None;
        }
        let start = after.map_or(0, |row| row + 1);
        (start..order.rows).find(|&row| self.is_selected(row, order))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Keys = Keys {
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

    fn selected(picker: &Picker, order: &Order) -> Vec<usize> {
        std::iter::successors(picker.next_selected(None, order), |&row| {
            picker.next_selected(Some(row), order)
        })
        .collect()
    }

    /// Row `n` shows entry `n`.
    fn same(rows: usize) -> impl Fn(usize) -> Option<usize> {
        move |row| (row < rows).then_some(row)
    }

    #[test]
    fn what_is_set_is_counted_once() {
        let mut selection = Selection::default();
        selection.set(0, true);
        selection.set(64, true);
        selection.set(129, true);
        selection.set(129, true);
        assert_eq!(selection.count(), 3);
        assert!(selection.has(64));
        assert!(!selection.has(65));
        selection.set(64, false);
        selection.set(64, false);
        assert_eq!(selection.count(), 2);
        selection.clear();
        assert_eq!(selection.count(), 0);
        assert!(!selection.has(0));
    }

    #[test]
    fn unselecting_what_was_never_there_changes_nothing() {
        let mut selection = Selection::default();
        selection.set(1_000, false);
        assert_eq!(selection.count(), 0);
        assert!(!selection.has(1_000));
    }

    #[test]
    fn a_click_selects_that_row_alone() {
        let entry = same(10);
        let order = Order {
            rows: 10,
            entry: &entry,
        };
        let mut picker = Picker::default();
        picker.click(3, ALL, &order);
        picker.click(5, ALL, &order);
        assert_eq!(selected(&picker, &order), [5]);
        assert_eq!(picker.focus, Some(5));
        assert_eq!(picker.anchor, Some(5));
    }

    #[test]
    fn control_adds_and_removes_and_shift_extends_from_the_anchor() {
        let entry = same(10);
        let order = Order {
            rows: 10,
            entry: &entry,
        };
        let mut picker = Picker::default();
        picker.click(2, ALL, &order);
        picker.click(6, CONTROL, &order);
        assert_eq!(selected(&picker, &order), [2, 6]);
        picker.click(2, CONTROL, &order);
        assert_eq!(selected(&picker, &order), [6]);
        // The anchor is the last row clicked: 2.
        picker.click(4, SHIFT, &order);
        assert_eq!(selected(&picker, &order), [2, 3, 4]);
        picker.click(0, SHIFT, &order);
        assert_eq!(selected(&picker, &order), [0, 1, 2]);
    }

    #[test]
    fn control_with_an_arrow_moves_the_focus_and_leaves_the_selection() {
        let entry = same(5);
        let order = Order {
            rows: 5,
            entry: &entry,
        };
        let mut picker = Picker::default();
        picker.go(1, ALL, &order);
        picker.go(3, CONTROL, &order);
        assert_eq!(selected(&picker, &order), [1]);
        assert_eq!(picker.focus, Some(3));
        assert_eq!(picker.toggle_focused(&order), Some(3));
        assert_eq!(selected(&picker, &order), [1, 3]);
    }

    #[test]
    fn the_selection_follows_the_entries_when_the_rows_are_in_another_order() {
        // Row 0 shows entry 2, row 1 entry 0, row 2 entry 1.
        let before = [2usize, 0, 1];
        let entry = |row: usize| before.get(row).copied();
        let order = Order {
            rows: 3,
            entry: &entry,
        };
        let mut picker = Picker::default();
        picker.click(0, ALL, &order);
        assert!(picker.selection.has(2));
        // Sorted the other way: row 0 shows entry 1, row 2 entry 2.
        let after = [1usize, 0, 2];
        let entry = |row: usize| after.get(row).copied();
        let order = Order {
            rows: 3,
            entry: &entry,
        };
        assert_eq!(
            selected(&picker, &order),
            [2],
            "the same file, on its new row"
        );
    }

    #[test]
    fn a_rectangle_selects_what_it_touches_and_keeps_the_base_only_with_control() {
        let entry = same(10);
        let order = Order {
            rows: 10,
            entry: &entry,
        };
        let mut picker = Picker::default();
        picker.click(8, ALL, &order);
        let base = picker.selection.clone();
        // Without Ctrl: what was selected goes.
        picker.rubber(None, Some(2..=4), &order);
        assert_eq!(selected(&picker, &order), [2, 3, 4]);
        // With Ctrl: it stays, and the rectangle is added to it.
        picker.rubber(Some(&base), Some(2..=3), &order);
        assert_eq!(selected(&picker, &order), [2, 3, 8]);
        // The rectangle shrinks: what it left is not selected.
        picker.rubber(Some(&base), Some(3..=3), &order);
        assert_eq!(selected(&picker, &order), [3, 8]);
        picker.rubber(Some(&base), None, &order);
        assert_eq!(selected(&picker, &order), [8]);
    }

    #[test]
    fn a_reset_puts_back_what_the_view_says_and_nothing_else() {
        let entry = same(6);
        let order = Order {
            rows: 6,
            entry: &entry,
        };
        let mut picker = Picker::default();
        picker.select_all(&order);
        assert_eq!(picker.selection.count(), 6);
        picker.reset(&order, &[1, 4], Some(4), None);
        assert_eq!(selected(&picker, &order), [1, 4]);
        assert_eq!(picker.focus, Some(4));
        assert_eq!(picker.anchor, None);
        // A row that is not there is no row.
        picker.reset(&order, &[], Some(9), Some(9));
        assert_eq!((picker.focus, picker.anchor), (None, None));
        assert_eq!(picker.next_selected(None, &order), None);
    }
}
