//! [`Color`]: one colour type for everything core draws, overlays and
//! owner-drawn menus alike.

use windows::Win32::Foundation::COLORREF;

/// A colour, straight (not premultiplied) — the way a human writes one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// With `alpha` in place of this colour's own.
    pub const fn with_alpha(self, alpha: u8) -> Self {
        Self { a: alpha, ..self }
    }

    /// Reads `#RGB`, `#RRGGBB` or `#RRGGBBAA`, as written in a settings file.
    /// The `#` is optional; anything else is `None`, which a caller should
    /// report rather than silently paint black.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.trim().strip_prefix('#').unwrap_or(text.trim());
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }

        let pair = |index: usize| u8::from_str_radix(&digits[index..index + 2], 16).ok();

        Some(match digits.len() {
            // #RGB is shorthand: each digit doubled, so #f0c == #ff00cc.
            3 => {
                let nibble = |index: usize| {
                    let value = u8::from_str_radix(&digits[index..index + 1], 16).ok()?;
                    Some(value << 4 | value)
                };
                Self::rgb(nibble(0)?, nibble(1)?, nibble(2)?)
            }
            6 => Self::rgb(pair(0)?, pair(2)?, pair(4)?),
            8 => Self::rgba(pair(0)?, pair(2)?, pair(4)?, pair(6)?),
            _ => return None,
        })
    }

    /// The BGRA word `UpdateLayeredWindow` expects: channels premultiplied by
    /// the alpha, because that is what `AC_SRC_ALPHA` blending assumes. A
    /// non-premultiplied buffer shows up as bright fringes around everything.
    pub(crate) fn premultiplied(self) -> u32 {
        let scale = |channel: u8| ((channel as u32 * self.a as u32) / 255) & 0xFF;
        (self.a as u32) << 24 | scale(self.r) << 16 | scale(self.g) << 8 | scale(self.b)
    }

    /// Exposed to `crate::menu` for owner-drawn menu theming — the only
    /// other place in `y-core` that talks to raw GDI colour values directly.
    pub(crate) fn colorref(self) -> COLORREF {
        COLORREF((self.b as u32) << 16 | (self.g as u32) << 8 | self.r as u32)
    }
}

/// `over` drawn on `under`, both `0xAARRGGBB` words with *straight* alpha (not
/// premultiplied): the Porter-Duff "over", rounded to the nearest channel
/// value. Nothing over nothing gives 0.
pub fn over(under: u32, over: u32) -> u32 {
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

#[cfg(test)]
mod tests {
    use super::over;

    #[test]
    fn a_pixel_covers_what_is_under_it_by_its_alpha() {
        assert_eq!(over(0xFF11_2233, 0), 0xFF11_2233);
        assert_eq!(over(0xFF11_2233, 0xFFAA_BBCC), 0xFFAA_BBCC);
        assert_eq!(over(0, 0x80FF_0000), 0x80FF_0000);
        assert_eq!(over(0xFF00_00FF, 0x80FF_0000), 0xFF80_007F);
        assert_eq!(over(0x0012_3456, 0), 0);
    }
}
