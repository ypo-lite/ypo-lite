//! How the Places are arranged: the order of the groups, and what is not
//! shown of them. Pure; the application keeps it in its file (as two lists
//! of names) and gives it to the sidebar ([`super::set_arrangement`]).

/// A group of the Places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Favourites,
    ThisPc,
    Wsl,
    Shelf,
}

impl Group {
    /// Every group, in the order they have by default.
    pub const ALL: [Group; 4] = [Group::Favourites, Group::ThisPc, Group::Wsl, Group::Shelf];

    /// As the file writes it.
    pub fn name(self) -> &'static str {
        match self {
            Group::Favourites => "favourites",
            Group::ThisPc => "this-pc",
            Group::Wsl => "wsl",
            Group::Shelf => "shelf",
        }
    }

    /// Its heading.
    pub fn title(self) -> &'static str {
        match self {
            Group::Favourites => "Favourites",
            Group::ThisPc => "This PC",
            Group::Wsl => "WSL",
            Group::Shelf => "Shelf",
        }
    }

    pub fn from_name(name: &str) -> Option<Group> {
        Group::ALL
            .into_iter()
            .find(|g| g.name().eq_ignore_ascii_case(name))
    }
}

/// An entry of *This PC* that can be left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    StartPage,
    Home,
    Desktop,
    Documents,
    Downloads,
    /// All the drives.
    Drives,
}

impl Entry {
    pub const ALL: [Entry; 6] = [
        Entry::StartPage,
        Entry::Home,
        Entry::Desktop,
        Entry::Documents,
        Entry::Downloads,
        Entry::Drives,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Entry::StartPage => "start-page",
            Entry::Home => "home",
            Entry::Desktop => "desktop",
            Entry::Documents => "documents",
            Entry::Downloads => "downloads",
            Entry::Drives => "drives",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Entry::StartPage => "Start page",
            Entry::Home => "Home",
            Entry::Desktop => "Desktop",
            Entry::Documents => "Documents",
            Entry::Downloads => "Downloads",
            Entry::Drives => "Drives",
        }
    }

    pub fn from_name(name: &str) -> Option<Entry> {
        Entry::ALL
            .into_iter()
            .find(|e| e.name().eq_ignore_ascii_case(name))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrangement {
    /// Every group once.
    order: [Group; 4],
    /// By [`Group::ALL`]'s order.
    hidden_groups: [bool; 4],
    /// By [`Entry::ALL`]'s order.
    hidden_entries: [bool; 6],
}

impl Default for Arrangement {
    fn default() -> Self {
        Self::new()
    }
}

impl Arrangement {
    pub const fn new() -> Self {
        Self {
            order: Group::ALL,
            hidden_groups: [false; 4],
            hidden_entries: [false; 6],
        }
    }

    pub fn order(&self) -> [Group; 4] {
        self.order
    }

    pub fn shows_group(&self, group: Group) -> bool {
        !self.hidden_groups[group as usize]
    }

    pub fn show_group(&mut self, group: Group, shown: bool) {
        self.hidden_groups[group as usize] = !shown;
    }

    pub fn shows(&self, entry: Entry) -> bool {
        !self.hidden_entries[entry as usize]
    }

    pub fn show(&mut self, entry: Entry, shown: bool) {
        self.hidden_entries[entry as usize] = !shown;
    }

    /// `group` swapped with the nearest one above (`up`) or below that
    /// `present` says is on screen. False if there is none.
    pub fn move_group(&mut self, group: Group, up: bool, present: impl Fn(Group) -> bool) -> bool {
        let Some(at) = self.order.iter().position(|&g| g == group) else {
            return false;
        };
        let other = if up {
            (0..at).rev().find(|&i| present(self.order[i]))
        } else {
            (at + 1..self.order.len()).find(|&i| present(self.order[i]))
        };
        other.inspect(|&other| self.order.swap(at, other)).is_some()
    }

    /// The arrangement of the file's two lists, names separated by commas.
    /// A group `order` does not name follows those it does. With it, the
    /// names that mean nothing (or a group named twice).
    pub fn parse(order: &str, hidden: &str) -> (Arrangement, Vec<String>) {
        fn names(list: &str) -> impl Iterator<Item = &str> {
            list.split(',').map(str::trim).filter(|n| !n.is_empty())
        }
        let mut wrong = Vec::new();
        let mut first: Vec<Group> = Vec::new();
        for name in names(order) {
            match Group::from_name(name) {
                Some(group) if !first.contains(&group) => first.push(group),
                _ => wrong.push(name.to_string()),
            }
        }
        for group in Group::ALL {
            if !first.contains(&group) {
                first.push(group);
            }
        }
        let mut arrangement = Arrangement::new();
        arrangement.order.copy_from_slice(&first);
        for name in names(hidden) {
            if let Some(group) = Group::from_name(name) {
                arrangement.show_group(group, false);
            } else if let Some(entry) = Entry::from_name(name) {
                arrangement.show(entry, false);
            } else {
                wrong.push(name.to_string());
            }
        }
        (arrangement, wrong)
    }

    /// The order as the file writes it; `None` for the default one.
    pub fn order_text(&self) -> Option<String> {
        (self.order != Group::ALL).then(|| self.order.map(Group::name).join(", "))
    }

    /// What is hidden as the file writes it; `None` for nothing.
    pub fn hidden_text(&self) -> Option<String> {
        let hidden: Vec<&str> = Group::ALL
            .into_iter()
            .filter(|&g| !self.shows_group(g))
            .map(Group::name)
            .chain(
                Entry::ALL
                    .into_iter()
                    .filter(|&e| !self.shows(e))
                    .map(Entry::name),
            )
            .collect();
        (!hidden.is_empty()).then(|| hidden.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_lists_are_read_and_written_back() {
        assert_eq!(Arrangement::parse("", "").0, Arrangement::new());
        let (arrangement, wrong) = Arrangement::parse("shelf, this-pc", "wsl, desktop");
        assert!(wrong.is_empty());
        assert_eq!(
            arrangement.order(),
            [Group::Shelf, Group::ThisPc, Group::Favourites, Group::Wsl]
        );
        assert!(!arrangement.shows_group(Group::Wsl) && !arrangement.shows(Entry::Desktop));
        let back = Arrangement::parse(
            &arrangement.order_text().unwrap(),
            &arrangement.hidden_text().unwrap(),
        );
        assert_eq!(back.0, arrangement);
        assert_eq!(
            Arrangement::parse("shelf, shelf, x", "y").1,
            ["shelf", "x", "y"]
        );
    }

    #[test]
    fn a_group_moves_past_those_not_on_screen() {
        let mut arrangement = Arrangement::new();
        let present = |g| g != Group::Wsl;
        assert!(arrangement.move_group(Group::Shelf, true, present));
        assert_eq!(arrangement.order()[1], Group::Shelf);
        assert!(!arrangement.move_group(Group::Favourites, true, present));
    }
}
