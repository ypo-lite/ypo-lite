//! A reusable copy of a screen region, for the shapes that read what is
//! behind them (negative, contrast, auto colour).
//!
//! Layered windows (ours) are not part of a plain `BitBlt` from the screen,
//! and the overlays also opt out of capture (`WDA_EXCLUDEFROMCAPTURE`), so what
//! comes back is what is *behind* the effect.

use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
use y_core::gdi::{Dib, MemoryDc, Rows};

pub struct Capturer {
    // The DIB is declared first so the DC is deleted before it: nothing is
    // selected between two grabs, but the order costs nothing.
    dib: Dib,
    dc: MemoryDc,
}

impl Capturer {
    /// A capturer for `w`x`h` pixels; `None` if Windows refuses the bitmap.
    pub fn new(w: i32, h: i32) -> Option<Self> {
        let dib = Dib::new(w, h, Rows::TopDown)?;
        let dc = MemoryDc::new(None)?;
        Some(Self { dib, dc })
    }

    /// The `w`x`h` region of the screen whose top left is `(x, y)`, top row
    /// first. When the copy fails the previous contents come back unchanged.
    pub fn grab(&mut self, x: i32, y: i32) -> &[u32] {
        let (w, h) = self.dib.size();
        {
            let _selected = self.dc.select(self.dib.handle());
            // SAFETY: the screen DC is released before returning; the memory
            // DC holds the DIB for the length of the copy.
            unsafe {
                let screen = GetDC(None);
                // A failed copy leaves the last frame in place, which is
                // the best thing to show.
                let _ = BitBlt(self.dc.handle(), 0, 0, w, h, Some(screen), x, y, SRCCOPY);
                ReleaseDC(None, screen);
            }
        }
        // SAFETY: every bit pattern is a valid `u32`; the DIB's memory is
        // 4-byte aligned and a whole number of pixels, so nothing is left
        // in the prefix or the suffix.
        let (prefix, pixels, suffix) = unsafe { self.dib.bytes().align_to::<u32>() };
        debug_assert!(prefix.is_empty() && suffix.is_empty());
        pixels
    }
}
