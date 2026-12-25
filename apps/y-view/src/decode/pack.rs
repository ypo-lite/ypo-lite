//! A decoded picture is kept with 3 bytes a pixel: what is transparent is
//! already mixed in, so the fourth says nothing and costs a quarter.

/// Bytes of a row of `width` pixels as Windows' bitmaps want it: a multiple
/// of 4.
fn stride(width: u32) -> usize {
    (width as usize * 3).next_multiple_of(4)
}

/// Turns BGRA rows into BGR rows, in place, and gives back what is left over.
pub(super) fn pack_bgr(pixels: &mut Vec<u8>, (width, height): (u32, u32)) {
    let (width, height) = (width as usize, height as usize);
    let stride = stride(width as u32);
    // A packed pixel is never past where it was, so nothing is overwritten
    // before it is read.
    for y in 0..height {
        for x in 0..width {
            let from = (y * width + x) * 4;
            pixels.copy_within(from..from + 3, y * stride + x * 3);
        }
    }
    pixels.truncate(stride * height);
    pixels.shrink_to_fit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fourth_byte_goes_and_rows_stay_aligned() {
        // 2 × 2: a row of 6 bytes is padded to 8.
        let mut pixels = (0..16).collect();
        pack_bgr(&mut pixels, (2, 2));
        assert_eq!(pixels.len(), 16);
        assert_eq!(pixels[..6], [0, 1, 2, 4, 5, 6]);
        assert_eq!(pixels[8..14], [8, 9, 10, 12, 13, 14]);
        let mut one = vec![7; 4 * 4];
        pack_bgr(&mut one, (4, 1));
        assert_eq!(one.len(), 12);
    }
}
