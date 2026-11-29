//! What the spike shows now: layout, size, density, grouping and the way the
//! groups are made. No window.

use crate::groups::Key;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Details,
    /// Full-width rows without columns, painted by us.
    Content,
    List,
    /// The control's icon view.
    Grid,
    Tiles,
}

impl Layout {
    pub const ALL: [Layout; 5] = [
        Layout::Details,
        Layout::Content,
        Layout::List,
        Layout::Grid,
        Layout::Tiles,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Layout::Details => "Details",
            Layout::Content => "Content",
            Layout::List => "List",
            Layout::Grid => "Grid",
            Layout::Tiles => "Tiles",
        }
    }

    pub fn at(self) -> usize {
        Self::ALL.iter().position(|&l| l == self).unwrap_or(0)
    }

    /// The sizes at 100 % (`docs/design/display-modes.md`, "The layouts").
    pub fn sizes(self) -> &'static [i32] {
        match self {
            Layout::Details => &[16, 20, 24, 32, 48],
            Layout::Content => &[32, 48, 64, 96],
            Layout::List => &[16, 20, 24, 32],
            Layout::Grid => &[48, 64, 96, 128, 192, 256],
            Layout::Tiles => &[32, 48, 64],
        }
    }
}

/// How sections are made (the design's table of ways).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// The control's groups on the virtual list, through the undocumented
    /// `IOwnerDataCallback`.
    A,
    /// A list that is not virtual, with the control's groups as documented.
    B,
    /// Headings as rows of our own in the virtual list.
    C,
}

impl Way {
    pub const ALL: [Way; 3] = [Way::A, Way::B, Way::C];

    pub fn name(self) -> &'static str {
        match self {
            Way::A => "A: groups on the virtual list (undocumented)",
            Way::B => "B: not virtual, groups as documented",
            Way::C => "C: heading rows of our own",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub layout: Layout,
    /// Each layout remembers its size: an index into [`Layout::sizes`].
    sizes: [usize; 5],
    pub compact: bool,
    pub grouping: Key,
    pub way: Way,
    pub dark: bool,
    /// Made-up git badges and deleted rows.
    pub marks: bool,
    /// Grid: names on two lines, or one.
    pub two_lines: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            layout: Layout::Details,
            // 16, 48, 16, 96, 48.
            sizes: [0, 1, 0, 2, 1],
            compact: true,
            grouping: Key::None,
            way: Way::A,
            dark: false,
            marks: false,
            two_lines: true,
        }
    }
}

impl Options {
    /// The size of the current layout, at 100 %.
    pub fn size(&self) -> i32 {
        self.layout.sizes()[self.sizes[self.layout.at()]]
    }

    /// One size up or down, stopping at the ends.
    pub fn resize(&mut self, up: bool) {
        let at = self.layout.at();
        let last = self.layout.sizes().len() - 1;
        self.sizes[at] = if up {
            (self.sizes[at] + 1).min(last)
        } else {
            self.sizes[at].saturating_sub(1)
        };
    }

    /// Whether the list must be the one that stores its items.
    pub fn stored_items(&self) -> bool {
        self.grouping != Key::None && self.way == Way::B
    }

    /// The way used now, if the rows are grouped.
    pub fn grouped_by(&self) -> Option<Way> {
        (self.grouping != Key::None).then_some(self.way)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_layout_keeps_its_own_size_and_stops_at_the_ends() {
        let mut options = Options::default();
        assert_eq!(options.size(), 16);
        options.resize(false);
        assert_eq!(options.size(), 16);
        options.resize(true);
        options.layout = Layout::Grid;
        assert_eq!(options.size(), 96);
        for _ in 0..10 {
            options.resize(true);
        }
        assert_eq!(options.size(), 256);
        options.layout = Layout::Details;
        assert_eq!(options.size(), 20);
    }
}
