//! How the file list marks the files cut or copied (own list plan, N1b): the
//! values `<marks>` of `y-plore.xml` sets (y-plore reads it).

use std::sync::Arc;

/// The bar at the row's left edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    None,
    Solid,
    Dashed,
    Dotted,
}

/// A colour of a mark: the accent (the tabs'), or a name of `<colors>`, looked
/// up when drawn (an unknown one is the accent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkColor {
    Accent,
    Named(Arc<str>),
}

/// The file's icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkIcon {
    Normal,
    /// Faded as Windows fades a cut file.
    Faded,
    /// y-plore's own fading (as `<git deleted-fade="own">`).
    Own,
}

/// How one kind of mark is drawn. The parts add up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkStyle {
    pub bar: Bar,
    /// The bar's colour.
    pub color: MarkColor,
    /// A see-through fill over the row.
    pub background: Option<MarkColor>,
    /// The fill's opacity, 5 to 60 %.
    pub opacity: u8,
    /// The name's colour.
    pub text: Option<MarkColor>,
    pub icon: MarkIcon,
}

/// The ready-made styles, as `style` names them.
pub const STYLES: [&str; 5] = ["bar", "tint", "text", "explorer", "none"];

impl MarkStyle {
    /// The ready-made style `name`, for a cut (`cut`) or a copy.
    pub fn preset(name: &str, cut: bool) -> Option<MarkStyle> {
        let nothing = MarkStyle {
            bar: Bar::None,
            color: MarkColor::Accent,
            background: None,
            opacity: 20,
            text: None,
            icon: MarkIcon::Normal,
        };
        Some(match name {
            "bar" => MarkStyle {
                bar: if cut { Bar::Dashed } else { Bar::Solid },
                ..nothing
            },
            "tint" => MarkStyle {
                background: Some(MarkColor::Accent),
                ..nothing
            },
            "text" => MarkStyle {
                text: Some(MarkColor::Accent),
                ..nothing
            },
            // Explorer fades a cut file's icon, and shows nothing for a copy.
            "explorer" => MarkStyle {
                icon: if cut {
                    MarkIcon::Faded
                } else {
                    MarkIcon::Normal
                },
                ..nothing
            },
            "none" => nothing,
            _ => return None,
        })
    }

    /// Whether it draws nothing at all.
    pub fn is_nothing(&self) -> bool {
        self.bar == Bar::None
            && self.background.is_none()
            && self.text.is_none()
            && self.icon == MarkIcon::Normal
    }

    /// The names of `<colors>` it uses.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        [
            Some(&self.color),
            self.background.as_ref(),
            self.text.as_ref(),
        ]
        .into_iter()
        .flatten()
        .filter_map(|color| match color {
            MarkColor::Named(name) => Some(&**name),
            MarkColor::Accent => None,
        })
    }
}

/// The two marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkStyles {
    pub cut: MarkStyle,
    pub copied: MarkStyle,
}

impl Default for MarkStyles {
    fn default() -> Self {
        Self {
            cut: MarkStyle::preset("bar", true).expect("a style"),
            copied: MarkStyle::preset("bar", false).expect("a style"),
        }
    }
}
