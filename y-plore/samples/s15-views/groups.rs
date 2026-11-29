//! The sections' model (the design's "The model"): from the rows, **one shown
//! order** and a **table of sections**. No window, no disk, no clock (today
//! is passed in): unit tested.
//!
//! As decided: folders stay in the sections of the files, first in each; by
//! size they have none, and go in *No size*.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    None,
    Name,
    Type,
    Modified,
    Size,
}

impl Key {
    pub const ALL: [Key; 5] = [Key::None, Key::Name, Key::Type, Key::Modified, Key::Size];

    pub fn name(self) -> &'static str {
        match self {
            Key::None => "No grouping",
            Key::Name => "Name",
            Key::Type => "Type",
            Key::Modified => "Modified",
            Key::Size => "Size",
        }
    }
}

/// What grouping needs of a row.
pub struct Facts<'a> {
    pub name: &'a str,
    /// Lower case; empty for none.
    pub extension: String,
    pub folder: bool,
    pub size: u64,
    /// The local day it was modified on, counted as [`When::today`] is.
    pub day: i64,
}

/// Today, as the date ranges need it. Days are counted from any Monday.
#[derive(Clone, Copy)]
pub struct When {
    pub today: i64,
    /// The first day of this month, of last month, and of this year.
    pub month: i64,
    pub last_month: i64,
    pub year: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    /// Its first item in [`Sections::order`].
    pub first: usize,
    pub count: usize,
}

#[derive(Debug, Default)]
pub struct Sections {
    /// Row numbers, section by section.
    pub order: Vec<usize>,
    pub list: Vec<Section>,
}

impl Sections {
    /// The section of the item at `at` in the order.
    pub fn of(&self, at: usize) -> Option<usize> {
        let after = self.list.partition_point(|s| s.first <= at);
        after.checked_sub(1)
    }
}

/// Where a section goes (the first number) and its title.
type Place = (i64, String);

fn by_name(facts: &Facts) -> Place {
    match facts.name.chars().next() {
        Some(c) if c.is_alphabetic() => {
            let upper: String = c.to_uppercase().collect();
            (1, upper)
        }
        _ => (0, "#".to_string()),
    }
}

fn by_type(facts: &Facts) -> Place {
    if facts.folder {
        (0, "Folder".to_string())
    } else if facts.extension.is_empty() {
        (1, "No extension".to_string())
    } else {
        (2, facts.extension.to_uppercase())
    }
}

/// The ranges, newest first. A week starts on Monday.
fn by_date(facts: &Facts, when: When) -> Place {
    let week = when.today - when.today.rem_euclid(7);
    let day = facts.day;
    let (rank, title) = if day >= when.today {
        (0, "Today")
    } else if day == when.today - 1 {
        (1, "Yesterday")
    } else if day >= week {
        (2, "Earlier this week")
    } else if day >= week - 7 {
        (3, "Last week")
    } else if day >= when.month {
        (4, "Earlier this month")
    } else if day >= when.last_month {
        (5, "Last month")
    } else if day >= when.year {
        (6, "Earlier this year")
    } else {
        (7, "Older")
    };
    (rank, title.to_string())
}

fn by_size(facts: &Facts) -> Place {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    if facts.folder {
        return (0, "No size".to_string());
    }
    let (rank, title) = match facts.size {
        0 => (1, "Empty"),
        s if s < 16 * KB => (2, "Tiny (under 16 KB)"),
        s if s < MB => (3, "Small (under 1 MB)"),
        s if s < 128 * MB => (4, "Medium (under 128 MB)"),
        s if s < 1024 * MB => (5, "Large (under 1 GB)"),
        _ => (6, "Huge"),
    };
    (rank, title.to_string())
}

/// Puts `rows` (already in the sort wanted, folders first) in sections. Each
/// section keeps that order, so folders stay first in it.
pub fn group(rows: &[Facts], key: Key, when: When) -> Sections {
    if key == Key::None {
        return Sections {
            order: (0..rows.len()).collect(),
            list: Vec::new(),
        };
    }
    let places: Vec<Place> = rows
        .iter()
        .map(|facts| match key {
            Key::None => unreachable!(),
            Key::Name => by_name(facts),
            Key::Type => by_type(facts),
            Key::Modified => by_date(facts, when),
            Key::Size => by_size(facts),
        })
        .collect();
    let mut order: Vec<usize> = (0..rows.len()).collect();
    // Stable: the sort given stays inside a section.
    order.sort_by(|&a, &b| places[a].cmp(&places[b]));
    let mut list: Vec<Section> = Vec::new();
    for (at, &row) in order.iter().enumerate() {
        let title = &places[row].1;
        match list.last_mut() {
            Some(section) if &section.title == title => section.count += 1,
            _ => list.push(Section {
                title: title.clone(),
                first: at,
                count: 1,
            }),
        }
    }
    Sections { order, list }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A Thursday (day 0 of the count is a Monday): the 18th of a month that
    // began on day 700 - 14.
    const WHEN: When = When {
        today: 703,
        month: 686,
        last_month: 656,
        year: 600,
    };

    fn facts(name: &str, folder: bool, size: u64, day: i64) -> Facts<'_> {
        let extension = match name.rfind('.') {
            Some(dot) if !folder => name[dot + 1..].to_string(),
            _ => String::new(),
        };
        Facts {
            name,
            extension,
            folder,
            size,
            day,
        }
    }

    fn titles(sections: &Sections) -> Vec<(&str, usize)> {
        sections
            .list
            .iter()
            .map(|s| (s.title.as_str(), s.count))
            .collect()
    }

    #[test]
    fn folders_share_the_sections_of_files_and_come_first_in_each() {
        let rows = [
            facts("beta", true, 0, 703),
            facts("alpha.rs", false, 1, 703),
            facts("bravo.rs", false, 1, 703),
            facts("2024", false, 1, 703),
        ];
        let sections = group(&rows, Key::Name, WHEN);
        assert_eq!(titles(&sections), [("#", 1), ("A", 1), ("B", 2)]);
        assert_eq!(sections.order, [3, 1, 0, 2]);
    }

    #[test]
    fn by_size_folders_have_no_size() {
        let rows = [
            facts("src", true, 0, 703),
            facts("a", false, 0, 703),
            facts("b", false, 5_000_000, 703),
        ];
        let sections = group(&rows, Key::Size, WHEN);
        assert_eq!(
            titles(&sections),
            [("No size", 1), ("Empty", 1), ("Medium (under 128 MB)", 1)]
        );
    }

    #[test]
    fn by_type_folders_are_one_type() {
        let rows = [
            facts("src", true, 0, 703),
            facts("a.rs", false, 1, 703),
            facts("LICENSE", false, 1, 703),
        ];
        let sections = group(&rows, Key::Type, WHEN);
        assert_eq!(
            titles(&sections),
            [("Folder", 1), ("No extension", 1), ("RS", 1)]
        );
    }

    #[test]
    fn dates_fall_in_ranges_newest_first() {
        let days = [500, 610, 660, 690, 698, 701, 702, 703];
        let rows: Vec<Facts> = days.iter().map(|&day| facts("a", false, 1, day)).collect();
        let sections = group(&rows, Key::Modified, WHEN);
        let found: Vec<&str> = sections.list.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            found,
            [
                "Today",
                "Yesterday",
                "Earlier this week",
                "Last week",
                "Earlier this month",
                "Last month",
                "Earlier this year",
                "Older"
            ]
        );
    }

    #[test]
    fn the_section_of_an_item_is_found_by_its_place() {
        let rows = [
            facts("a1", false, 1, 1),
            facts("a2", false, 1, 1),
            facts("b1", false, 1, 1),
        ];
        let sections = group(&rows, Key::Name, WHEN);
        assert_eq!(sections.of(0), Some(0));
        assert_eq!(sections.of(1), Some(0));
        assert_eq!(sections.of(2), Some(1));
        assert_eq!(group(&rows, Key::None, WHEN).of(1), None);
    }
}
