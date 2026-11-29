//! What the list shows, line by line: headings and items, folded sections left
//! out. Nothing is stored per line, so folding at 100 000 items is cheap. No
//! window: unit tested.

use std::rc::Rc;

use crate::groups::Sections;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    /// A section's heading, by the section's number.
    Heading(usize),
    /// An item, by its row.
    Item(usize),
}

pub struct Lines {
    /// `order` holds rows, section by section.
    sections: Rc<Sections>,
    folded: Vec<bool>,
    /// Every section shows, whatever is folded: the list layout, which cannot
    /// fold. What is folded is remembered.
    all_open: bool,
    /// The line of each section's heading.
    starts: Vec<usize>,
    count: usize,
    /// Where each row is in `sections.order`.
    places: Vec<usize>,
}

impl Lines {
    /// `sections.order` must hold every row once. No section: not grouped.
    pub fn new(sections: Rc<Sections>) -> Self {
        let mut places = vec![0; sections.order.len()];
        for (place, &row) in sections.order.iter().enumerate() {
            places[row] = place;
        }
        let mut lines = Self {
            folded: vec![false; sections.list.len()],
            all_open: false,
            starts: Vec::new(),
            count: 0,
            places,
            sections,
        };
        lines.count_again();
        lines
    }

    fn count_again(&mut self) {
        if !self.grouped() {
            self.count = self.sections.order.len();
            return;
        }
        self.starts.clear();
        let mut at = 0;
        for (section, folded) in self.sections.list.iter().zip(&self.folded) {
            self.starts.push(at);
            let hidden = *folded && !self.all_open;
            at += 1 + if hidden { 0 } else { section.count };
        }
        self.count = at;
    }

    pub fn grouped(&self) -> bool {
        !self.sections.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn sections(&self) -> &Sections {
        &self.sections
    }

    /// Whether a section's items are hidden **now**.
    pub fn is_folded(&self, section: usize) -> bool {
        !self.all_open && self.stays_folded(section)
    }

    /// Whether a section was folded, shown so or not.
    pub fn stays_folded(&self, section: usize) -> bool {
        self.folded.get(section).copied().unwrap_or(false)
    }

    pub fn set_all_open(&mut self, all_open: bool) {
        if self.all_open != all_open {
            self.all_open = all_open;
            self.count_again();
        }
    }

    pub fn folded_count(&self) -> usize {
        self.folded.iter().filter(|&&f| f).count()
    }

    /// Folds or unfolds; whether that changed something.
    pub fn set_folded(&mut self, section: usize, folded: bool) -> bool {
        match self.folded.get_mut(section) {
            Some(now) if *now != folded => {
                *now = folded;
                self.count_again();
                true
            }
            _ => false,
        }
    }

    /// The section a line is in.
    pub fn section_of_line(&self, line: usize) -> Option<usize> {
        if line >= self.count {
            return None;
        }
        self.starts
            .partition_point(|&start| start <= line)
            .checked_sub(1)
    }

    pub fn get(&self, line: usize) -> Option<Line> {
        if line >= self.count {
            return None;
        }
        let Some(section) = self.section_of_line(line) else {
            return Some(Line::Item(self.sections.order[line]));
        };
        Some(match line - self.starts[section] {
            0 => Line::Heading(section),
            at => Line::Item(self.sections.order[self.sections.list[section].first + at - 1]),
        })
    }

    /// The line something is on; `None` if it is in a folded section.
    pub fn line_of(&self, what: Line) -> Option<usize> {
        match what {
            Line::Heading(section) => self.starts.get(section).copied(),
            Line::Item(row) => {
                let place = *self.places.get(row)?;
                if !self.grouped() {
                    return Some(place);
                }
                let section = self.sections.of(place)?;
                (!self.is_folded(section))
                    .then(|| self.starts[section] + 1 + place - self.sections.list[section].first)
            }
        }
    }

    /// The rows of a section, folded or not.
    pub fn rows_of(&self, section: usize) -> &[usize] {
        self.sections
            .list
            .get(section)
            .map_or(&[], |s| &self.sections.order[s.first..s.first + s.count])
    }

    /// The section a row is in.
    pub fn section_of_row(&self, row: usize) -> Option<usize> {
        self.sections.of(*self.places.get(row)?)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::groups::Section;

    /// Sections of the given sizes over rows 0, 1, 2…
    pub fn lines_of(sizes: &[usize]) -> Lines {
        let total = sizes.iter().sum();
        let mut list = Vec::new();
        let mut first = 0;
        for (at, &count) in sizes.iter().enumerate() {
            list.push(Section {
                title: format!("s{at}"),
                first,
                count,
            });
            first += count;
        }
        Lines::new(Rc::new(Sections {
            order: (0..total).collect(),
            list,
        }))
    }

    fn all(lines: &Lines) -> Vec<Line> {
        (0..lines.len()).filter_map(|l| lines.get(l)).collect()
    }

    #[test]
    fn headings_come_before_their_items_and_folded_items_are_not_there() {
        use Line::{Heading, Item};
        let mut lines = lines_of(&[2, 1]);
        assert_eq!(
            all(&lines),
            [Heading(0), Item(0), Item(1), Heading(1), Item(2)]
        );
        assert!(lines.set_folded(0, true));
        assert!(!lines.set_folded(0, true));
        assert_eq!(all(&lines), [Heading(0), Heading(1), Item(2)]);
        assert_eq!(lines.line_of(Item(0)), None);
        assert_eq!(lines.line_of(Item(2)), Some(2));
        assert_eq!(lines.line_of(Heading(1)), Some(1));
    }

    #[test]
    fn all_open_shows_everything_and_forgets_nothing() {
        let mut lines = lines_of(&[2, 1]);
        lines.set_folded(0, true);
        lines.set_all_open(true);
        assert_eq!(lines.len(), 5);
        assert!(!lines.is_folded(0));
        assert!(lines.stays_folded(0));
        assert_eq!(lines.line_of(Line::Item(1)), Some(2));
        lines.set_all_open(false);
        assert_eq!(lines.len(), 3);
        assert!(lines.is_folded(0));
    }

    #[test]
    fn every_line_is_found_back() {
        let mut lines = lines_of(&[3, 5, 1, 4]);
        lines.set_folded(1, true);
        for line in 0..lines.len() {
            let what = lines.get(line).unwrap();
            assert_eq!(lines.line_of(what), Some(line), "{what:?}");
        }
        assert_eq!(lines.get(lines.len()), None);
    }

    #[test]
    fn not_grouped_a_line_is_a_place_in_the_order() {
        let lines = Lines::new(Rc::new(Sections {
            order: vec![2, 0, 1],
            list: Vec::new(),
        }));
        assert_eq!(all(&lines), [Line::Item(2), Line::Item(0), Line::Item(1)]);
        assert_eq!(lines.line_of(Line::Item(1)), Some(2));
        assert_eq!(lines.section_of_line(1), None);
    }
}
