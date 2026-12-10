//! A minimal PNG reader: what a packaged app's logo is made of.
//!
//! Reads non-interlaced images of 8 or 16 bits per channel (greyscale, RGB,
//! palette, with alpha or a `tRNS` colour key), which is what the Store's
//! assets are. Anything else (interlaced, 1 to 4 bits per sample) is refused:
//! the caller has the shell as its way out.

use super::inflate;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The largest side accepted: a logo is at most a few hundred pixels.
const MAX_SIDE: u32 = 4096;

/// A decoded image: `width * height * 4` bytes, top row first, straight alpha.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The pixels of a PNG file, or `None` if it is not one this reader handles.
pub fn decode_rgba(bytes: &[u8]) -> Option<Image> {
    let mut rest = bytes.strip_prefix(&SIGNATURE)?;
    let mut header = None;
    let mut palette: &[u8] = &[];
    let mut transparency: &[u8] = &[];
    let mut compressed = Vec::new();

    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
        let kind = &rest[4..8];
        let data = rest.get(8..8usize.checked_add(length)?)?;
        match kind {
            b"IHDR" => header = Some(Header::read(data)?),
            b"PLTE" => palette = data,
            b"tRNS" => transparency = data,
            b"IDAT" => compressed.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        rest = rest.get(12 + length..)?;
    }

    let header = header?;
    let row = header.row_bytes();
    let raw = inflate::zlib(&compressed, (row + 1) * header.height as usize)?;
    if raw.len() != (row + 1) * header.height as usize {
        return None;
    }
    let pixels = unfilter(&raw, row, header.pixel_bytes(), header.height as usize)?;
    header.to_rgba(&pixels, palette, transparency)
}

struct Header {
    width: u32,
    height: u32,
    depth: u8,
    kind: u8,
}

impl Header {
    fn read(data: &[u8]) -> Option<Header> {
        let data: &[u8; 13] = data.try_into().ok()?;
        let width = u32::from_be_bytes(data[..4].try_into().ok()?);
        let height = u32::from_be_bytes(data[4..8].try_into().ok()?);
        let (depth, kind, interlace) = (data[8], data[9], data[12]);
        let known = matches!(kind, 0 | 2 | 3 | 4 | 6);
        let depth_ok = if kind == 3 {
            depth == 8
        } else {
            depth == 8 || depth == 16
        };
        let sized = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
        (known && depth_ok && sized && interlace == 0 && data[10] == 0 && data[11] == 0).then_some(
            Header {
                width,
                height,
                depth,
                kind,
            },
        )
    }

    fn channels(&self) -> usize {
        match self.kind {
            0 | 3 => 1,
            4 => 2,
            2 => 3,
            _ => 4,
        }
    }

    /// Bytes of one pixel (the distance a filter looks back).
    fn pixel_bytes(&self) -> usize {
        self.channels() * usize::from(self.depth / 8)
    }

    fn row_bytes(&self) -> usize {
        self.pixel_bytes() * self.width as usize
    }

    fn to_rgba(&self, pixels: &[u8], palette: &[u8], transparency: &[u8]) -> Option<Image> {
        let step = usize::from(self.depth / 8);
        // One sample, its high byte if there are two.
        let sample = |pixel: &[u8], channel: usize| pixel[channel * step];
        // A colour key of `tRNS` is compared on the whole sample.
        let key = |pixel: &[u8], channels: usize| {
            transparency.len() == channels * 2
                && (0..channels).all(|c| {
                    let wanted = &transparency[c * 2..c * 2 + 2];
                    if step == 2 {
                        pixel[c * 2..c * 2 + 2] == *wanted
                    } else {
                        pixel[c] == wanted[1] && wanted[0] == 0
                    }
                })
        };

        let mut rgba = Vec::with_capacity(pixels.len() / self.channels() * 4);
        for pixel in pixels.chunks_exact(self.pixel_bytes()) {
            let out = match self.kind {
                0 => {
                    let grey = sample(pixel, 0);
                    [grey, grey, grey, if key(pixel, 1) { 0 } else { 255 }]
                }
                2 => [
                    sample(pixel, 0),
                    sample(pixel, 1),
                    sample(pixel, 2),
                    if key(pixel, 3) { 0 } else { 255 },
                ],
                3 => {
                    let at = usize::from(pixel[0]);
                    let colour = palette.get(at * 3..at * 3 + 3)?;
                    let alpha = transparency.get(at).copied().unwrap_or(255);
                    [colour[0], colour[1], colour[2], alpha]
                }
                4 => {
                    let grey = sample(pixel, 0);
                    [grey, grey, grey, sample(pixel, 1)]
                }
                _ => [
                    sample(pixel, 0),
                    sample(pixel, 1),
                    sample(pixel, 2),
                    sample(pixel, 3),
                ],
            };
            rgba.extend_from_slice(&out);
        }
        Some(Image {
            width: self.width,
            height: self.height,
            rgba,
        })
    }
}

/// Undoes the five scanline filters. `raw` is each row preceded by its filter
/// byte; the result is the rows without it.
fn unfilter(raw: &[u8], row: usize, bpp: usize, height: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; row * height];
    for y in 0..height {
        let filter = raw[y * (row + 1)];
        let line = &raw[y * (row + 1) + 1..(y + 1) * (row + 1)];
        let (before, current) = out.split_at_mut(y * row);
        let current = &mut current[..row];
        let above: &[u8] = if y == 0 {
            &[]
        } else {
            &before[(y - 1) * row..]
        };
        let up = |i: usize| above.get(i).copied().unwrap_or(0);
        for i in 0..row {
            let left = if i >= bpp { current[i - bpp] } else { 0 };
            let up_left = if i >= bpp { up(i - bpp) } else { 0 };
            let predicted = match filter {
                0 => 0,
                1 => left,
                2 => up(i),
                3 => ((u16::from(left) + u16::from(up(i))) / 2) as u8,
                4 => paeth(left, up(i), up_left),
                _ => return None,
            };
            current[i] = line[i].wrapping_add(predicted);
        }
    }
    Some(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (p, pa, pb, pc) = (
        i32::from(a) + i32::from(b) - i32::from(c),
        i32::from(a),
        i32::from(b),
        i32::from(c),
    );
    let (da, db, dc) = ((p - pa).abs(), (p - pb).abs(), (p - pc).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}
