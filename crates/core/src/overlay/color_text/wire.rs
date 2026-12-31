//! The bytes a helper process sends back: every glyph it rendered.
//!
//! ```text
//! "YGL1"  count:u32  then per glyph:
//!   text (len:u32 + UTF-8)  family (len:u32 + UTF-8)  font height:i32  bold:u8
//!   colour r,g,b,a  align:u8  rectangle w,h:i32  left,top,width,height:i32
//!   width*height pixels, u32 each
//! ```
//!
//! All integers little-endian. [`decode`] trusts nothing: the bytes come from
//! another process and are checked down to the last field.

use super::{ColorFont, GLYPHS, Glyph};
use crate::overlay::{Color, TextAlign};

const MAGIC: &[u8; 4] = b"YGL1";
/// Longest text or family name accepted, in bytes.
const MOST_TEXT: usize = 4096;
/// Largest rectangle accepted, per side, in pixels.
const MOST_SIDE: i32 = 4096;

/// Every glyph in the cache, as bytes.
pub fn encode() -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    GLYPHS.with_borrow(|glyphs| {
        out.extend((glyphs.len() as u32).to_le_bytes());
        for glyph in glyphs {
            put_string(&mut out, &glyph.text);
            put_string(&mut out, &glyph.font.family);
            out.extend(glyph.font.height.to_le_bytes());
            out.push(u8::from(glyph.font.bold));
            out.extend([glyph.color.r, glyph.color.g, glyph.color.b, glyph.color.a]);
            out.push(align_to_byte(glyph.align));
            for number in [
                glyph.size.0,
                glyph.size.1,
                glyph.left,
                glyph.top,
                glyph.width,
                glyph.height,
            ] {
                out.extend(number.to_le_bytes());
            }
            for pixel in &glyph.pixels {
                out.extend(pixel.to_le_bytes());
            }
        }
    });
    out
}

/// Adds the glyphs in `bytes` to the cache, those it does not hold yet, and
/// says how many `bytes` carried. `None`, and nothing added, when `bytes` is
/// not exactly what [`encode`] writes, or holds a glyph [`Glyph::render`]
/// could not have made.
pub fn decode(bytes: &[u8]) -> Option<usize> {
    let mut reader = Reader(bytes);
    if reader.take(4)? != MAGIC {
        return None;
    }
    let count = reader.u32()? as usize;
    let mut found = Vec::new();
    for _ in 0..count {
        found.push(read_glyph(&mut reader)?);
    }
    if !reader.0.is_empty() {
        return None;
    }

    let total = found.len();
    GLYPHS.with_borrow_mut(|glyphs| {
        for glyph in found {
            let known = glyphs.iter().any(|known| {
                known.is(
                    &glyph.text,
                    &glyph.font,
                    glyph.color,
                    glyph.size,
                    glyph.align,
                )
            });
            if !known {
                glyphs.push(glyph);
            }
        }
    });
    Some(total)
}

fn read_glyph(reader: &mut Reader) -> Option<Glyph> {
    let text = reader.string()?;
    let family = reader.string()?;
    let font_height = reader.i32()?;
    let bold = reader.take(1)?[0] == 1;
    let [r, g, b, a] = <[u8; 4]>::try_from(reader.take(4)?).ok()?;
    let align = align_from_byte(reader.take(1)?[0])?;
    let size = (reader.i32()?, reader.i32()?);
    let (left, top) = (reader.i32()?, reader.i32()?);
    let (width, height) = (reader.i32()?, reader.i32()?);

    // What `Glyph::render` makes: a box inside a rectangle of a sane size.
    let sane = (1..=MOST_SIDE).contains(&size.0)
        && (1..=MOST_SIDE).contains(&size.1)
        && left >= 0
        && top >= 0
        && width >= 0
        && height >= 0
        && left.checked_add(width)? <= size.0
        && top.checked_add(height)? <= size.1;
    if !sane {
        return None;
    }

    let pixels = reader
        .take(width as usize * height as usize * 4)?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
        .collect();
    Some(Glyph {
        text,
        font: ColorFont {
            family,
            height: font_height,
            bold,
        },
        color: Color::rgba(r, g, b, a),
        size,
        align,
        left,
        top,
        width,
        height,
        pixels,
    })
}

fn put_string(out: &mut Vec<u8>, text: &str) {
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(text.as_bytes());
}

fn align_to_byte(align: TextAlign) -> u8 {
    match align {
        TextAlign::Left => 0,
        TextAlign::Centre => 1,
        TextAlign::Right => 2,
    }
}

fn align_from_byte(byte: u8) -> Option<TextAlign> {
    match byte {
        0 => Some(TextAlign::Left),
        1 => Some(TextAlign::Centre),
        2 => Some(TextAlign::Right),
        _ => None,
    }
}

/// A cursor over the bytes; every read says `None` rather than run past the end.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(count)?;
        self.0 = tail;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn i32(&mut self) -> Option<i32> {
        Some(self.u32()? as i32)
    }

    fn string(&mut self) -> Option<String> {
        let length = self.u32()? as usize;
        if length > MOST_TEXT {
            return None;
        }
        String::from_utf8(self.take(length)?.to_vec()).ok()
    }
}
