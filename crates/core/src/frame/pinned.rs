//! How pinned tabs look, as the settings of each app say it.

use std::ops::RangeInclusive;

/// The percentages a [`PinnedWidth::Share`] may be.
pub const PINNED_SHARE: RangeInclusive<usize> = 30..=100;
/// The sizes a [`PinnedWidth::Pixels`] may be.
pub const PINNED_PIXELS: RangeInclusive<usize> = 44..=220;

/// How wide a pinned tab is. A second pane or a pin mark adds to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinnedWidth {
    /// This percentage of another tab's width, shrinking with it. A tab that
    /// shows its icon only keeps the icon's own size.
    Share(u16),
    /// This many device-independent pixels, however many tabs there are.
    Pixels(u16),
}

impl Default for PinnedWidth {
    fn default() -> Self {
        Self::Share(70)
    }
}

impl PinnedWidth {
    /// As a settings file writes it: `70%`, or `140` for pixels.
    pub fn name(self) -> String {
        match self {
            Self::Share(percent) => format!("{percent}%"),
            Self::Pixels(pixels) => pixels.to_string(),
        }
    }

    /// `None` if it is not a number, or out of its unit's range.
    pub fn from_name(name: &str) -> Option<Self> {
        let (number, range) = match name.strip_suffix('%') {
            Some(number) => (number, PINNED_SHARE),
            None => (name, PINNED_PIXELS),
        };
        let value: u16 = number.parse().ok()?;
        if !range.contains(&usize::from(value)) {
            return None;
        }
        Some(if name.ends_with('%') {
            Self::Share(value)
        } else {
            Self::Pixels(value)
        })
    }
}

/// What a pinned tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinnedShow {
    /// Its icon and name, narrower than the others.
    #[default]
    Name,
    /// Its icon only, as in web browsers.
    Icon,
}

impl PinnedShow {
    /// As a settings file writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Icon => "icon",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Name, Self::Icon]
            .into_iter()
            .find(|v| v.name() == name)
    }
}

/// What tells a pinned tab from the others, besides its place first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinnedMark {
    /// A thin border of the accent colour round its top edge, corners
    /// included, which takes no room.
    #[default]
    Line,
    /// A pin after the name. A tab that shows its icon only has no room for
    /// one.
    Pin,
    Both,
    None,
}

impl PinnedMark {
    /// As a settings file writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Pin => "pin",
            Self::Both => "both",
            Self::None => "none",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Line, Self::Pin, Self::Both, Self::None]
            .into_iter()
            .find(|v| v.name() == name)
    }

    pub fn has_line(self) -> bool {
        matches!(self, Self::Line | Self::Both)
    }

    pub fn has_pin(self) -> bool {
        matches!(self, Self::Pin | Self::Both)
    }
}

/// The look of the pinned tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinnedStyle {
    pub show: PinnedShow,
    pub mark: PinnedMark,
    /// A thin upright line between the pinned tabs and the others.
    pub divider: bool,
    pub width: PinnedWidth,
}

impl Default for PinnedStyle {
    fn default() -> Self {
        Self {
            show: PinnedShow::default(),
            mark: PinnedMark::default(),
            divider: true,
            width: PinnedWidth::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PinnedWidth;

    #[test]
    fn a_width_is_a_percentage_or_pixels_within_its_range() {
        for width in [PinnedWidth::Share(55), PinnedWidth::Pixels(140)] {
            assert_eq!(PinnedWidth::from_name(&width.name()), Some(width));
        }
        for wrong in ["", "%", "wide", "29%", "101%", "43", "221", "-60", "70000"] {
            assert_eq!(PinnedWidth::from_name(wrong), None, "{wrong}");
        }
    }
}
