//! What is seen through a transparent picture. It is mixed in once, after
//! decoding, so that painting is a plain copy.

/// The two greys of the checkerboard.
const CHECKER: [u8; 2] = [0xFF, 0xCC];

/// Behind the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Plain(u8),
    /// Squares of this side, in pixels.
    Checkerboard(u32),
    /// Nothing: the transparency stays, for a copy.
    Keep,
}

impl Backdrop {
    fn grey(self, x: u32, y: u32) -> u8 {
        match self {
            Backdrop::Plain(grey) => grey,
            Backdrop::Keep => 0,
            Backdrop::Checkerboard(side) => {
                let side = side.max(1);
                CHECKER[((x / side + y / side) % 2) as usize]
            }
        }
    }

    /// Puts it under premultiplied BGRA rows `width` wide.
    pub fn put_under(self, pixels: &mut [u8], width: u32) {
        if self == Backdrop::Keep {
            return;
        }
        for (at, pixel) in (0u32..).zip(pixels.as_chunks_mut::<4>().0) {
            let through = 255 - u32::from(pixel[3]);
            if through == 0 {
                continue;
            }
            let back = u32::from(self.grey(at % width, at / width));
            let added = ((back * through + 127) / 255) as u8;
            for channel in &mut pixel[..3] {
                *channel = channel.saturating_add(added);
            }
            pixel[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_transparent_shows_the_backdrop() {
        let mut pixels = vec![10, 20, 30, 255, 0, 0, 0, 0];
        Backdrop::Plain(100).put_under(&mut pixels, 2);
        assert_eq!(pixels, [10, 20, 30, 255, 100, 100, 100, 255]);
    }

    #[test]
    fn the_checkerboard_alternates() {
        let mut pixels = vec![0; 4 * 4];
        Backdrop::Checkerboard(1).put_under(&mut pixels, 2);
        let greys: Vec<u8> = pixels.chunks(4).map(|pixel| pixel[0]).collect();
        assert_eq!(greys, [CHECKER[0], CHECKER[1], CHECKER[1], CHECKER[0]]);
    }
}
