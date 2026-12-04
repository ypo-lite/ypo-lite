//! How a tab shows its folder (`docs/design/display-plan.md`): the layout, the
//! size of the pictures (each layout remembers its own) and the room between
//! the items. One value per tab, kept with it (state file,
//! a tab carried to another window), given to a tab opened from it; a new
//! tab starts with `<list layout spacing>` of `y-plore.xml`. No window, tested.
//!
//! Only what is built is here: each layout is added as it is built (the
//! plan's steps 4 to 6).

/// Where the items go and what each shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// A row per item: picture, name, columns.
    #[default]
    Details,
    /// Small pictures and names, down then across, scrolling sideways.
    List,
    /// A full-width row per item: the name large, its type under it, the date
    /// and the size labelled at the same place in every row.
    Content,
    /// Pictures with their names under them, across then down.
    Grid,
}

impl Layout {
    /// Every layout, in the menu's order.
    pub const ALL: [Layout; 4] = [Layout::Details, Layout::List, Layout::Content, Layout::Grid];

    /// Whether it is a list of rows with columns under a header.
    pub fn has_columns(self) -> bool {
        self == Layout::Details
    }

    /// As the state file and `y-plore.xml` write it.
    pub fn word(self) -> &'static str {
        match self {
            Layout::Details => "details",
            Layout::List => "list",
            Layout::Content => "content",
            Layout::Grid => "grid",
        }
    }

    pub fn parse(word: &str) -> Option<Layout> {
        Layout::ALL.into_iter().find(|l| l.word() == word.trim())
    }

    /// As the menu and the status bar say it.
    pub fn title(self) -> &'static str {
        match self {
            Layout::Details => "Details",
            Layout::List => "List",
            Layout::Content => "Content",
            Layout::Grid => "Grid",
        }
    }

    /// The sizes of its pictures, at 100 %, smallest first; the first is a
    /// new tab's.
    pub fn sizes(self) -> &'static [i32] {
        match self {
            Layout::Details => &[16, 20, 24, 32, 48],
            Layout::List => &[16, 20, 24, 32],
            Layout::Content => &[32, 48, 64],
            Layout::Grid => &[48, 64, 96, 128, 256],
        }
    }

    /// The allowed size nearest to `wanted` (the smaller of two as near).
    pub fn nearest_size(self, wanted: i32) -> i32 {
        let sizes = self.sizes();
        *sizes
            .iter()
            .min_by_key(|&&size| ((size - wanted).abs(), size))
            .unwrap_or(&sizes[0])
    }
}

/// The room around and between the items (Explorer's "compact" or not). It
/// changes no size, no content and no behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    /// As y-plore always was: the light display.
    #[default]
    Compact,
    Normal,
}

impl Spacing {
    pub const ALL: [Spacing; 2] = [Spacing::Compact, Spacing::Normal];

    pub fn word(self) -> &'static str {
        match self {
            Spacing::Compact => "compact",
            Spacing::Normal => "normal",
        }
    }

    pub fn parse(word: &str) -> Option<Spacing> {
        Spacing::ALL.into_iter().find(|s| s.word() == word.trim())
    }

    pub fn title(self) -> &'static str {
        match self {
            Spacing::Compact => "Compact",
            Spacing::Normal => "Normal",
        }
    }
}

/// A tab's display. The default is the light display: compact details at
/// the smallest size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub layout: Layout,
    pub spacing: Spacing,
    /// Each layout's size, by [`Layout::ALL`]'s order: going to another
    /// layout and back finds it again.
    sizes: [i32; Layout::ALL.len()],
}

impl Default for Display {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            spacing: Spacing::default(),
            sizes: Layout::ALL.map(|layout| layout.sizes()[0]),
        }
    }
}

impl Display {
    /// The same, with `layout` (at its own size).
    pub fn with_layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }

    /// The same, with `spacing`.
    pub fn with_spacing(mut self, spacing: Spacing) -> Self {
        self.spacing = spacing;
        self
    }

    /// The current layout's size, at 100 %.
    pub fn size(&self) -> i32 {
        self.size_of(self.layout)
    }

    pub fn size_of(&self, layout: Layout) -> i32 {
        self.sizes[layout as usize]
    }

    /// The current layout at `size`, or the nearest it has.
    pub fn set_size(&mut self, size: i32) {
        self.sizes[self.layout as usize] = self.layout.nearest_size(size);
    }

    /// The current layout's next size up (or down); the same at the end.
    pub fn step_size(&mut self, up: bool) {
        let sizes = self.layout.sizes();
        let at = sizes.iter().position(|&s| s == self.size()).unwrap_or(0);
        let next = if up {
            (at + 1).min(sizes.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.set_size(sizes[next]);
    }

    /// As a tab's `display` line writes it: `details compact details:16`,
    /// each layout with its size.
    pub fn words(self) -> String {
        let mut words = format!("{} {}", self.layout.word(), self.spacing.word());
        for layout in Layout::ALL {
            words += &format!(" {}:{}", layout.word(), self.size_of(layout));
        }
        words
    }

    /// [`Display::words`] read back. What is not known keeps the default: a
    /// state file of a later build (a layout this one lacks) still loads.
    pub fn from_words(text: &str) -> Display {
        let mut display = Display::default();
        for word in text.split_whitespace() {
            if let Some((name, size)) = word.split_once(':') {
                if let (Some(layout), Ok(size)) = (Layout::parse(name), size.parse()) {
                    display.sizes[layout as usize] = layout.nearest_size(size);
                }
            } else if let Some(layout) = Layout::parse(word) {
                display.layout = layout;
            } else if let Some(spacing) = Spacing::parse(word) {
                display.spacing = spacing;
            }
        }
        display
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_reads_back_what_it_writes() {
        for layout in Layout::ALL {
            for spacing in Spacing::ALL {
                for &size in layout.sizes() {
                    let mut display = Display::default()
                        .with_layout(layout)
                        .with_spacing(spacing);
                    display.set_size(size);
                    assert_eq!(Display::from_words(&display.words()), display);
                }
            }
        }
        assert_eq!(
            Display::from_words("details compact").size(),
            16,
            "written before sizes"
        );
    }

    #[test]
    fn sizes_step_within_the_layout_and_snap_to_its_own() {
        let mut display = Display::default();
        assert_eq!(display.size(), 16);
        display.step_size(false);
        assert_eq!(display.size(), 16, "the smallest already");
        display.step_size(true);
        assert_eq!(display.size(), 20);
        display.set_size(30);
        assert_eq!(display.size(), 32, "nearest");
        display.set_size(500);
        assert_eq!(display.size(), 48);
        display.step_size(true);
        assert_eq!(display.size(), 48, "the largest already");
        assert_eq!(Display::from_words("details:22").size(), 20, "a tie: the smaller");
    }

    #[test]
    fn each_layout_keeps_its_own_size() {
        let mut display = Display::default();
        display.set_size(32);
        display.layout = Layout::Grid;
        assert_eq!(display.size(), 48, "the grid's smallest");
        display.step_size(true);
        assert_eq!(display.size(), 64);
        display.layout = Layout::Details;
        assert_eq!(display.size(), 32, "found again");
        let read = Display::from_words(&display.words());
        assert_eq!(read.size_of(Layout::Grid), 64);
        assert_eq!(Display::from_words("grid normal").layout, Layout::Grid);
        let content = Display::default().with_layout(Layout::Content);
        assert_eq!(content.size(), 32);
        assert_eq!(
            Display::from_words("content details:24 grid:96").size_of(Layout::Content),
            32,
            "a state file written before content"
        );
    }

    #[test]
    fn unknown_words_keep_the_default() {
        let read = Display::from_words("columns normal 48");
        assert_eq!(read.layout, Layout::Details);
        assert_eq!(read.spacing, Spacing::Normal);
        assert_eq!(Display::from_words(""), Display::default());
    }
}
