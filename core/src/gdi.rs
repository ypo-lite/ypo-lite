//! GDI resources that free themselves.
//!
//! Drawing into memory takes the same three handles every time: a bitmap to
//! draw into, a memory DC to draw with, and the selection of one into the
//! other. Each must be undone, in the right order, on every way out of the
//! function: put the DC's previous object back, delete the DC, delete the
//! bitmap. Written by hand, that is one cleanup path per early return. Here
//! each handle is a value that undoes itself when it goes out of scope, and
//! the borrow checker keeps the order right:
//!
//! ```no_run
//! use y_core::gdi::{Dib, MemoryDc, Rows};
//!
//! # fn draw() -> Option<()> {
//! let mut image = Dib::new(32, 32, Rows::TopDown)?;
//! let dc = MemoryDc::new(None)?;
//! {
//!     let _selected = dc.select(image.handle());
//!     // ... draw on dc.handle() ...
//! } // the previous object is back in the DC
//! let pixels = image.bytes_mut();
//! # let _ = pixels;
//! # Some(())
//! # } // the DC, then the bitmap, are deleted
//! ```
//!
//! Plain GDI objects (a brush, a region, a bitmap that is not a DIB section)
//! use the `windows` crate's own [`Owned`], which deletes them on drop:
//! `unsafe { Owned::new(CreateSolidBrush(colour)) }`.

use std::ffi::c_void;

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, HBITMAP, HDC, HGDIOBJ, SelectObject,
};

pub use windows::core::Owned;

/// A memory device context, deleted on drop.
pub struct MemoryDc(HDC);

impl MemoryDc {
    /// A memory DC compatible with `with`, or with the screen for `None`.
    /// `None` if Windows refuses one.
    pub fn new(with: Option<HDC>) -> Option<Self> {
        // SAFETY: `with` is a DC the caller holds for the duration of the call.
        let dc = unsafe { CreateCompatibleDC(with) };
        (!dc.is_invalid()).then_some(Self(dc))
    }

    pub fn handle(&self) -> HDC {
        self.0
    }

    /// Selects `object` into this DC until the returned guard is dropped,
    /// which puts back what was selected before. `object` must outlive the
    /// guard: declare it before the DC.
    pub fn select(&self, object: impl Into<HGDIOBJ>) -> Selected<'_> {
        // SAFETY: both handles are valid; the guard restores the previous one.
        let previous = unsafe { SelectObject(self.0, object.into()) };
        Selected { dc: self, previous }
    }
}

impl Drop for MemoryDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// An object selected into a [`MemoryDc`]; dropping it selects the previous
/// one back, so the object can be deleted.
#[must_use = "the selection ends as soon as this guard is dropped"]
pub struct Selected<'a> {
    dc: &'a MemoryDc,
    previous: HGDIOBJ,
}

impl Drop for Selected<'_> {
    fn drop(&mut self) {
        unsafe { SelectObject(self.dc.0, self.previous) };
    }
}

/// The order of a [`Dib`]'s rows in memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rows {
    /// Row 0 is the top one: the order anyone indexing pixels expects.
    TopDown,
    /// Row 0 is the bottom one: GDI's conventional order, the one
    /// `DrawIconEx` and menu bitmaps have always been given.
    BottomUp,
}

/// A 32-bit DIB section: a bitmap GDI can draw into, whose pixels (BGRA,
/// 4 bytes each) are also readable and writable here. Deleted on drop.
pub struct Dib {
    bitmap: Owned<HBITMAP>,
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl Dib {
    /// A `width`×`height` DIB section, every byte 0 (transparent black).
    /// `None` for a size that is not positive or if Windows refuses one.
    pub fn new(width: i32, height: i32, rows: Rows) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: top-down.
                biHeight: match rows {
                    Rows::TopDown => -height,
                    Rows::BottomUp => height,
                },
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: `info` describes a plain 32-bit DIB; `bits` receives the
        // address of its pixels. No DC is needed for `DIB_RGB_COLORS`.
        let bitmap =
            unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        // SAFETY: just created, owned by nothing else.
        let bitmap = unsafe { Owned::new(bitmap) };
        if bits.is_null() {
            return None;
        }
        let mut dib = Self {
            bitmap,
            bits: bits.cast(),
            width,
            height,
        };
        // `CreateDIBSection` gives whatever memory it had: start from zero.
        dib.bytes_mut().fill(0);
        Some(dib)
    }

    pub fn handle(&self) -> HBITMAP {
        *self.bitmap
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    /// The pixels, BGRA, in the row order the DIB was made with.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the DIB's own buffer, `width * height * 4` bytes, alive as
        // long as `self.bitmap` is, and borrowed through `self`.
        unsafe { std::slice::from_raw_parts(self.bits, self.byte_count()) }
    }

    /// The pixels, writable. GDI may also write them while the DIB is
    /// selected into a DC; this borrow is the only Rust view of them.
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `bytes`, borrowed mutably through `self`.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.byte_count()) }
    }

    /// The bitmap handle, given up: the caller deletes it.
    pub fn into_raw(self) -> HBITMAP {
        let handle = *self.bitmap;
        std::mem::forget(self);
        handle
    }

    fn byte_count(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}
