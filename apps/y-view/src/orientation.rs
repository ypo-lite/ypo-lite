//! The EXIF orientation: how the pixels a camera stored are to be turned.
//! Applied to the reduced picture, which is small, rather than asked of the
//! codec, which would have to read a JPEG out of order.

use crate::view::Rect;

/// One of the eight ways a picture can lie: mirrored or not, left to right,
/// then turned by quarters, clockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation {
    mirrored: bool,
    quarters: u8,
}

/// The EXIF values 1 to 8 as (mirrored, quarters).
const EXIF: [(bool, u8); 8] = [
    (false, 0),
    (true, 0),
    (false, 2),
    (true, 2),
    (true, 3),
    (false, 1),
    (true, 1),
    (false, 3),
];

impl Orientation {
    pub const UPRIGHT: Orientation = Orientation {
        mirrored: false,
        quarters: 0,
    };
    pub const RIGHT: Orientation = Orientation {
        mirrored: false,
        quarters: 1,
    };
    pub const LEFT: Orientation = Orientation {
        mirrored: false,
        quarters: 3,
    };
    /// Left and right changed over.
    pub const MIRROR: Orientation = Orientation {
        mirrored: true,
        quarters: 0,
    };
    /// Top and bottom changed over.
    pub const FLIP: Orientation = Orientation {
        mirrored: true,
        quarters: 2,
    };

    /// Whether it is mirrored, and its quarter turns.
    pub fn code(self) -> (bool, u8) {
        (self.mirrored, self.quarters)
    }

    pub fn from_code(mirrored: bool, quarters: u8) -> Orientation {
        Orientation {
            mirrored,
            quarters: quarters % 4,
        }
    }

    /// The orientation of an EXIF value; upright for one that means nothing.
    pub fn from_exif(value: u16) -> Orientation {
        let at = usize::from(value).wrapping_sub(1);
        let (mirrored, quarters) = EXIF.get(at).copied().unwrap_or_default();
        Orientation { mirrored, quarters }
    }

    fn exif(self) -> u16 {
        let found = EXIF
            .iter()
            .position(|&e| e == (self.mirrored, self.quarters));
        found.map_or(1, |at| at as u16 + 1)
    }

    /// This one, then `next` applied to what it gives.
    pub fn then(self, next: Orientation) -> Orientation {
        // A mirror changes the sense of the turns made before it.
        let before = if next.mirrored {
            4 - self.quarters
        } else {
            self.quarters
        };
        Orientation {
            mirrored: self.mirrored != next.mirrored,
            quarters: (next.quarters + before) % 4,
        }
    }

    /// What undoes it.
    pub fn inverse(self) -> Orientation {
        let quarters = if self.mirrored {
            self.quarters
        } else {
            (4 - self.quarters) % 4
        };
        Orientation { quarters, ..self }
    }

    /// Whether width and height change places.
    pub fn swaps(self) -> bool {
        self.quarters % 2 == 1
    }

    /// `size` as it is seen once turned; also the way back.
    pub fn turned(self, size: (u32, u32)) -> (u32, u32) {
        if self.swaps() { (size.1, size.0) } else { size }
    }

    /// Where `rect` of a picture of `size` is once that picture is turned.
    pub fn rect(self, rect: Rect, size: (u32, u32)) -> Rect {
        let (mut rect, mut size) = (rect, size);
        if self.mirrored {
            rect.x = size.0 - rect.x - rect.w;
        }
        for _ in 0..self.quarters {
            rect = Rect {
                x: size.1 - rect.y - rect.h,
                y: rect.x,
                w: rect.h,
                h: rect.w,
            };
            size = (size.1, size.0);
        }
        rect
    }

    /// The pixels of a picture of `size`, `pixel` bytes each, turned upright.
    pub fn apply(self, pixels: Vec<u8>, size: (u32, u32), pixel: usize) -> Vec<u8> {
        if self == Orientation::default() {
            return pixels;
        }
        let (w, h) = (size.0 as usize, size.1 as usize);
        let (out_w, out_h) = self.turned(size);
        let mut out = vec![0; pixels.len()];
        let mut at = 0;
        for y in 0..out_h as usize {
            for x in 0..out_w as usize {
                // Where the upright pixel (x, y) is stored.
                let (from_x, from_y) = match self.exif() {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (y, h - 1 - x),
                    7 => (w - 1 - y, h - 1 - x),
                    _ => (w - 1 - y, x),
                };
                let from = (from_y * w + from_x) * pixel;
                out[at..at + pixel].copy_from_slice(&pixels[from..from + pixel]);
                at += pixel;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIXEL: usize = 4;

    /// A picture 3 wide and 2 high, each pixel its number:
    /// `0 1 2` over `3 4 5`.
    fn turned(value: u16) -> Vec<u8> {
        let stored = (0..6u8).flat_map(|n| [n; PIXEL]).collect();
        let out = Orientation::from_exif(value).apply(stored, (3, 2), PIXEL);
        out.chunks(PIXEL).map(|pixel| pixel[0]).collect()
    }

    #[test]
    fn each_of_the_eight_values_turns_as_exif_says() {
        assert_eq!(turned(1), [0, 1, 2, 3, 4, 5]);
        assert_eq!(turned(2), [2, 1, 0, 5, 4, 3]);
        assert_eq!(turned(3), [5, 4, 3, 2, 1, 0]);
        assert_eq!(turned(4), [3, 4, 5, 0, 1, 2]);
        assert_eq!(turned(5), [0, 3, 1, 4, 2, 5]);
        assert_eq!(turned(6), [3, 0, 4, 1, 5, 2]);
        assert_eq!(turned(7), [5, 2, 4, 1, 3, 0]);
        assert_eq!(turned(8), [2, 5, 1, 4, 0, 3]);
        assert_eq!(turned(0), turned(1));
        assert_eq!(turned(9), turned(1));
    }

    #[test]
    fn two_turns_make_one_and_the_inverse_undoes_it() {
        let stored: Vec<u8> = (0..6u8).flat_map(|n| [n; PIXEL]).collect();
        for a in 1..=8 {
            for b in 1..=8 {
                let (a, b) = (Orientation::from_exif(a), Orientation::from_exif(b));
                let one = a.then(b).apply(stored.clone(), (3, 2), PIXEL);
                let first = a.apply(stored.clone(), (3, 2), PIXEL);
                let two = b.apply(first, a.turned((3, 2)), PIXEL);
                assert_eq!(one, two, "{a:?} then {b:?}");
            }
            let a = Orientation::from_exif(a);
            assert_eq!(a.then(a.inverse()), Orientation::default());
        }
    }

    #[test]
    fn a_rectangle_follows_its_pixels() {
        let size = (3, 2);
        let pixel = Rect {
            x: 2,
            y: 0,
            w: 1,
            h: 1,
        };
        for value in 1..=8 {
            let turn = Orientation::from_exif(value);
            let stored = (0..6u8).flat_map(|n| [n; PIXEL]).collect();
            let out = turn.apply(stored, size, PIXEL);
            let moved = turn.rect(pixel, size);
            let width = turn.turned(size).0;
            let at = (moved.y * width + moved.x) as usize * PIXEL;
            assert_eq!(out[at], 2, "{value}");
        }
    }
}
