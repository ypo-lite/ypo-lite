//! The badge on a row's icon (`docs/design/git-plan.md`, G1 to G3): its look,
//! its pixels, and its number among the image list's overlays. No window, no
//! disk.

use super::marks::{Shape, coverage};
use super::status::State;

/// The ring or disc around a badge, so that it is not lost on the icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Edge {
    None,
    /// A ring in the list's background colour.
    #[default]
    Window,
    White,
    Black,
    /// A white disc behind the badge.
    Disc,
}

impl Edge {
    /// The value of `badge-edge`.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "none" => Self::None,
            "window" => Self::Window,
            "white" => Self::White,
            "black" => Self::Black,
            "disc" => Self::Disc,
            _ => return None,
        })
    }
}

/// How a folder's badge differs from a file's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FolderBadge {
    Same,
    /// Three quarters of the size.
    #[default]
    Smaller,
    /// Its outline only.
    Hollow,
}

impl FolderBadge {
    /// The value of `folder-badge`.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "same" => Self::Same,
            "smaller" => Self::Smaller,
            "hollow" => Self::Hollow,
            _ => return None,
        })
    }
}

/// How a deleted row's icon is faded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DeletedFade {
    /// As the list shows a cut file (`LVIS_CUT`).
    #[default]
    Windows,
    /// An image of ours, let through.
    Own,
    None,
}

impl DeletedFade {
    /// The value of `deleted-fade`.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "windows" => Self::Windows,
            "own" => Self::Own,
            "none" => Self::None,
            _ => return None,
        })
    }
}

/// The settings of a badge's look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadgeLook {
    /// Pixels on a 16 px icon, within [`BadgeLook::SIZES`].
    pub size: u8,
    pub edge: Edge,
    pub folder: FolderBadge,
}

impl BadgeLook {
    pub const SIZES: std::ops::RangeInclusive<u8> = 5..=14;

    /// The badge's side on an icon of `icon` pixels, before its edge. Past 48
    /// pixels (the grid's pictures) it grows a quarter as fast: a badge is a
    /// mark on the picture, not a picture of its own.
    pub fn side(&self, icon: i32, folder: bool) -> i32 {
        let icon = if icon > 48 {
            48 + (icon - 48) / 4
        } else {
            icon
        };
        let side = (i32::from(self.size) * icon + 8) / 16;
        if folder && self.folder == FolderBadge::Smaller {
            (side * 3 / 4).max(4)
        } else {
            side
        }
    }
}

impl Default for BadgeLook {
    fn default() -> Self {
        Self {
            size: 8,
            edge: Edge::default(),
            folder: FolderBadge::default(),
        }
    }
}

/// How many overlays the badges take: each state, on a file and on a folder.
/// An image list has 15.
pub const OVERLAYS: usize = 2 * State::ALL.len();
const _: () = assert!(OVERLAYS <= 15);

/// Every badge there is, in the order of their overlay numbers.
pub fn all() -> impl Iterator<Item = (State, bool)> {
    [false, true]
        .into_iter()
        .flat_map(|folder| State::ALL.into_iter().map(move |state| (state, folder)))
}

/// The overlay's number of a badge, 1 to [`OVERLAYS`] (0 is no overlay).
pub fn overlay_number(state: State, folder: bool) -> u32 {
    all()
        .position(|badge| badge == (state, folder))
        .map_or(0, |at| at as u32 + 1)
}

/// A square picture of straight-alpha `0xAARRGGBB` words, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Picture {
    side: i32,
    pixels: Vec<u32>,
}

impl Picture {
    fn painted(side: i32, coverage: &[u8], rgb: u32) -> Self {
        let pixels = coverage
            .iter()
            .map(|&alpha| u32::from(alpha) << 24 | rgb & 0xFF_FFFF)
            .collect();
        Self { side, pixels }
    }

    fn alpha(&self, x: i32, y: i32) -> u32 {
        if (0..self.side).contains(&x) && (0..self.side).contains(&y) {
            self.pixels[(y * self.side + x) as usize] >> 24
        } else {
            0
        }
    }

    /// Draws `over` with its top left corner at (`x`, `y`); what falls
    /// outside is left out.
    fn paste(&mut self, over: &Picture, x: i32, y: i32) {
        for row in 0..over.side {
            for column in 0..over.side {
                let (at_x, at_y) = (x + column, y + row);
                if (0..self.side).contains(&at_x) && (0..self.side).contains(&at_y) {
                    let at = (at_y * self.side + at_x) as usize;
                    let from = (row * over.side + column) as usize;
                    self.pixels[at] = blend(self.pixels[at], over.pixels[from]);
                }
            }
        }
    }

    /// `self`, `margin` larger on every side, over a ring that follows its
    /// outline.
    fn ringed(&self, margin: i32, rgb: u32) -> Self {
        let side = self.side + 2 * margin;
        let mut ring = Vec::with_capacity((side * side) as usize);
        for y in 0..side {
            for x in 0..side {
                let mut most = 0;
                for down in -margin..=margin {
                    for across in -margin..=margin {
                        if across * across + down * down <= margin * margin + margin / 2 {
                            most = most.max(self.alpha(x - margin + across, y - margin + down));
                        }
                    }
                }
                ring.push(most << 24 | rgb & 0xFF_FFFF);
            }
        }
        let mut out = Self { side, pixels: ring };
        out.paste(self, margin, margin);
        out
    }

    /// `self` on a disc `margin` larger on every side.
    fn on_disc(&self, margin: i32, rgb: u32) -> Self {
        let side = self.side + 2 * margin;
        // The dot's shape covers 0.8 of its square: drawn larger and cut.
        let larger = (side * 5 / 4).max(side);
        let dot = coverage(Shape::Dot, larger as usize);
        let off = (larger - side) / 2;
        let disc: Vec<u8> = (0..side * side)
            .map(|at| dot[((at / side + off) * larger + at % side + off) as usize])
            .collect();
        let mut out = Self::painted(side, &disc, rgb);
        out.paste(self, margin, margin);
        out
    }

    /// The outline only, `stroke` pixels wide.
    fn hollow(&self, stroke: i32) -> Self {
        let mut inner = self.clone();
        for _ in 0..stroke {
            let before = inner.clone();
            for y in 0..self.side {
                for x in 0..self.side {
                    let least = before
                        .alpha(x, y)
                        .min(before.alpha(x - 1, y))
                        .min(before.alpha(x + 1, y))
                        .min(before.alpha(x, y - 1))
                        .min(before.alpha(x, y + 1));
                    inner.pixels[(y * self.side + x) as usize] = least << 24;
                }
            }
        }
        let pixels = self
            .pixels
            .iter()
            .zip(inner.pixels)
            .map(|(&pixel, inside)| {
                (pixel >> 24).saturating_sub(inside >> 24) << 24 | pixel & 0xFF_FFFF
            })
            .collect();
        Self {
            side: self.side,
            pixels,
        }
    }
}

/// `over` on `under`, straight alpha.
fn blend(under: u32, over: u32) -> u32 {
    let top = over >> 24;
    // How much of each shows, in 255²ths.
    let bottom = (under >> 24) * (255 - top);
    let top = top * 255;
    let both = top + bottom;
    if both == 0 {
        return 0;
    }
    let channel = |shift: u32| {
        let sum = ((over >> shift) & 0xFF) * top + ((under >> shift) & 0xFF) * bottom;
        ((sum + both / 2) / both) << shift
    };
    ((both + 127) / 255) << 24 | channel(16) | channel(8) | channel(0)
}

/// The side of a badge's symbol on an icon of `icon` pixels, before its edge:
/// the size of the picture [`image`] takes.
pub fn symbol_side(look: &BadgeLook, icon: i32, folder: bool) -> i32 {
    look.side(icon, folder).clamp(1, icon.max(1))
}

/// The image of one overlay, `icon` pixels a side, as
/// `y_core::icon::Icon::from_pixels` takes them: empty but for the badge in
/// its lower right corner. `symbol` is its picture, [`symbol_side`] a side
/// (straight alpha); `window` the list's background. A picture of another
/// size gives an empty image.
pub fn image(symbol: Vec<u32>, folder: bool, look: &BadgeLook, icon: i32, window: u32) -> Vec<u32> {
    let side = symbol_side(look, icon, folder);
    if symbol.len() != (side * side) as usize {
        return vec![0; (icon * icon) as usize];
    }
    let mut badge = Picture {
        side,
        pixels: symbol,
    };
    if folder && look.folder == FolderBadge::Hollow {
        badge = badge.hollow((side / 8).max(1));
    }
    let margin = (icon / 16).max(1);
    badge = match look.edge {
        Edge::None => badge,
        Edge::Window => badge.ringed(margin, window),
        Edge::White => badge.ringed(margin, 0xFF_FFFF),
        Edge::Black => badge.ringed(margin, 0),
        Edge::Disc => badge.on_disc((side / 6).max(1), 0xFF_FFFF),
    };
    let mut whole = Picture {
        side: icon,
        pixels: vec![0; (icon * icon) as usize],
    };
    let corner = icon - badge.side;
    whole.paste(&badge, corner, corner);
    whole.pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u32 = 0xC4_2B1C;
    const WINDOW: u32 = 0x20_2020;

    /// The columns and rows that something is drawn in.
    fn bounds(pixels: &[u32], side: i32) -> (i32, i32, i32, i32) {
        let mut found = (side, side, -1, -1);
        for (at, pixel) in pixels.iter().enumerate() {
            if pixel >> 24 > 0 {
                let (x, y) = (at as i32 % side, at as i32 / side);
                found = (
                    found.0.min(x),
                    found.1.min(y),
                    found.2.max(x),
                    found.3.max(y),
                );
            }
        }
        found
    }

    fn square(look: BadgeLook, folder: bool, icon: i32) -> Vec<u32> {
        let side = symbol_side(&look, icon, folder);
        let symbol = Picture::painted(side, &coverage(Shape::Square, side as usize), RED).pixels;
        image(symbol, folder, &look, icon, WINDOW)
    }

    #[test]
    fn the_badge_sits_in_the_lower_right_corner_and_scales_with_the_icon() {
        let bare = BadgeLook {
            edge: Edge::None,
            folder: FolderBadge::Same,
            ..BadgeLook::default()
        };
        for icon in [16, 20, 24, 32] {
            let (left, top, right, bottom) = bounds(&square(bare, false, icon), icon);
            let half = icon / 2;
            assert!(left >= half && top >= half, "{icon}: {left} {top}");
            // The square's shape leaves a little room around itself.
            assert!(right >= icon - 3 && bottom >= icon - 3, "{icon}");
        }
        assert_eq!(bare.side(16, false), 8);
        assert_eq!(bare.side(24, false), 12);
        assert_eq!(bare.side(32, false), 16);
    }

    #[test]
    fn a_folder_s_badge_is_smaller_or_hollow_or_the_same() {
        let with = |folder| BadgeLook {
            edge: Edge::None,
            folder,
            ..BadgeLook::default()
        };
        let same = with(FolderBadge::Same);
        assert_eq!(square(same, true, 32), square(same, false, 32));
        let smaller = with(FolderBadge::Smaller);
        assert_eq!((smaller.side(16, true), smaller.side(16, false)), (6, 8));
        let (whole, folder) = (square(smaller, false, 32), square(smaller, true, 32));
        assert!(bounds(&folder, 32).0 > bounds(&whole, 32).0);
        let hollow = square(with(FolderBadge::Hollow), true, 32);
        assert_eq!(bounds(&hollow, 32), bounds(&whole, 32));
        let covered = |pixels: &[u32]| pixels.iter().filter(|p| *p >> 24 > 128).count();
        assert!(covered(&hollow) < covered(&whole));
        // The middle of the badge (16 px, in the lower right) is empty.
        let (left, top, right, bottom) = bounds(&whole, 32);
        let middle = ((top + bottom) / 2 * 32 + (left + right) / 2) as usize;
        assert_eq!((whole[middle] >> 24, hollow[middle] >> 24), (255, 0));
    }

    #[test]
    fn the_edge_goes_around_the_badge_in_its_colour() {
        let with = |edge| {
            square(
                BadgeLook {
                    edge,
                    ..BadgeLook::default()
                },
                false,
                32,
            )
        };
        let bare = with(Edge::None);
        for (edge, colour) in [
            (Edge::Window, WINDOW),
            (Edge::White, 0xFF_FFFF),
            (Edge::Black, 0),
            (Edge::Disc, 0xFF_FFFF),
        ] {
            let edged = with(edge);
            assert!(bounds(&edged, 32).0 < bounds(&bare, 32).0, "{edge:?}");
            assert!(edged.contains(&(0xFF00_0000 | colour)), "{edge:?}");
            // The badge itself is still on top.
            assert!(edged.contains(&(0xFF00_0000 | RED)), "{edge:?}");
        }
    }

    #[test]
    fn each_badge_has_its_own_overlay_number() {
        let numbers: Vec<u32> = all().map(|(s, folder)| overlay_number(s, folder)).collect();
        assert_eq!(numbers, (1..=OVERLAYS as u32).collect::<Vec<_>>());
        assert_eq!(OVERLAYS, 14);
    }

    #[test]
    fn the_largest_badge_stays_in_the_image() {
        let large = BadgeLook {
            size: *BadgeLook::SIZES.end(),
            edge: Edge::Disc,
            folder: FolderBadge::Same,
        };
        for icon in [16, 32] {
            assert_eq!(square(large, false, icon).len(), (icon * icon) as usize);
        }
    }

    #[test]
    fn the_words_of_the_settings_are_read() {
        assert_eq!(Edge::parse("window"), Some(Edge::default()));
        assert_eq!(Edge::parse("disc"), Some(Edge::Disc));
        assert_eq!(Edge::parse("Disc"), None);
        assert_eq!(FolderBadge::parse("smaller"), Some(FolderBadge::default()));
        assert_eq!(FolderBadge::parse("tiny"), None);
    }
}
