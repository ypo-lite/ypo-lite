//! Renderer 1, GDI: the lightest option and the baseline. Opaque rectangles
//! and ClearType text are plain GDI calls into a back buffer blitted to the
//! window. The back buffer is a DIB section rather than a compatible bitmap
//! (same memory), so the few pixels GDI draws badly are done by hand: the
//! anti-aliased corners of rounded shapes, and translucent fills (hover),
//! blended over what is really underneath. No alpha channel reaches the
//! screen, so the strip cannot let Mica through.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW,
    FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FillRect, GdiFlush, HBITMAP, HDC,
    HFONT, HGDIOBJ, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::core::PCWSTR;

use crate::painter::{Align, Font, Painter, Rect, Rgba, icon_face};

pub struct Gdi {
    dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    bits: *mut u32,
    size: (i32, i32),
    /// The strip colour: what translucent text is blended over.
    base: Rgba,
    fonts: HashMap<(Font, i32), HFONT>,
}

fn colorref(c: Rgba) -> COLORREF {
    COLORREF(c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16)
}

impl Gdi {
    pub fn new() -> Self {
        Self {
            dc: HDC::default(),
            bitmap: HBITMAP::default(),
            old_bitmap: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            size: (0, 0),
            base: Rgba::rgb(0),
            fonts: HashMap::new(),
        }
    }

    fn release(&mut self) {
        if self.dc.is_invalid() {
            return;
        }
        // SAFETY: created in `begin`, freed once.
        unsafe {
            SelectObject(self.dc, self.old_bitmap);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
        self.dc = HDC::default();
        self.bits = std::ptr::null_mut();
    }

    fn font(&mut self, font: Font, size: f32) -> HFONT {
        let key = (font, size.round() as i32);
        *self.fonts.entry(key).or_insert_with(|| {
            let face = match font {
                Font::Ui => "Segoe UI",
                Font::Icon => icon_face(),
            };
            let face: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
            // SAFETY: a NUL-terminated face name.
            unsafe {
                CreateFontW(
                    -key.1,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    FONT_CHARSET(1),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    CLEARTYPE_QUALITY,
                    0,
                    PCWSTR(face.as_ptr()),
                )
            }
        })
    }

    fn fill_rect(&self, left: i32, top: i32, right: i32, bottom: i32, color: Rgba) {
        if right <= left || bottom <= top {
            return;
        }
        let rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        // SAFETY: our own memory DC and a brush freed right after.
        unsafe {
            let brush = CreateSolidBrush(colorref(color));
            FillRect(self.dc, &rect, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    /// Blends `color` by hand over the pixels of `[x0, x1) × [y0, y1)`,
    /// weighted by how much of each pixel the rounded rectangle `shape`
    /// (radius `radius`) covers.
    fn blend(
        &mut self,
        (x0, y0, x1, y1): (i32, i32, i32, i32),
        shape: Rect,
        radius: f32,
        color: Rgba,
    ) {
        if self.bits.is_null() || x1 <= x0 || y1 <= y0 {
            return;
        }
        // GDI may still be drawing into the buffer.
        // SAFETY: no arguments.
        let _ = unsafe { GdiFlush() };
        let width = self.size.0;
        // SAFETY: the DIB section holds width × height pixels.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(self.bits, (self.size.0 * self.size.1) as usize)
        };
        let (cx, cy) = (shape.x + shape.w / 2.0, shape.y + shape.h / 2.0);
        let (hx, hy) = (shape.w / 2.0, shape.h / 2.0);
        let r = radius.min(hx).min(hy).max(0.0);
        let alpha = color.3 as f32 / 255.0;
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let qx = (px - cx).abs() - (hx - r);
                let qy = (py - cy).abs() - (hy - r);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                let distance = outside + qx.max(qy).min(0.0) - r;
                let a = (0.5 - distance).clamp(0.0, 1.0) * alpha;
                if a <= 0.0 {
                    continue;
                }
                let i = (y * width + x) as usize;
                let dst = pixels[i];
                let mix = |src: u8, shift: u32| -> u32 {
                    let d = ((dst >> shift) & 0xFF) as f32;
                    ((src as f32 * a + d * (1.0 - a)).round() as u32) << shift
                };
                pixels[i] = mix(color.0, 16) | mix(color.1, 8) | mix(color.2, 0);
            }
        }
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        self.release();
        for (_, font) in self.fonts.drain() {
            // SAFETY: fonts created by us, no longer selected.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

impl Painter for Gdi {
    fn name(&self) -> &'static str {
        "GDI"
    }

    fn has_alpha(&self) -> bool {
        false
    }

    fn begin(&mut self, _hwnd: HWND, width: i32, height: i32, base: Rgba) {
        self.base = base;
        let (width, height) = (width.max(1), height.max(1));
        if self.size == (width, height) && !self.dc.is_invalid() {
            return;
        }
        self.release();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: a DIB section and a DC for it; freed in `release`.
        unsafe {
            self.dc = CreateCompatibleDC(None);
            self.bitmap =
                CreateDIBSection(Some(self.dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                    .unwrap_or_default();
            self.old_bitmap = SelectObject(self.dc, self.bitmap.into());
            SetBkMode(self.dc, TRANSPARENT);
        }
        self.bits = bits as *mut u32;
        self.size = (width, height);
    }

    fn clear(&mut self, color: Rgba) {
        self.fill_rect(0, 0, self.size.0, self.size.1, color.with_alpha(255));
    }

    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if color.3 == 0 {
            return;
        }
        let (w, h) = self.size;
        let l = (rect.x.round() as i32).clamp(0, w);
        let t = (rect.y.round() as i32).clamp(0, h);
        let r = ((rect.x + rect.w).round() as i32).clamp(0, w);
        let b = ((rect.y + rect.h).round() as i32).clamp(0, h);
        // The shape on whole pixels, so GDI's part and ours meet exactly.
        let shape = Rect::new(
            rect.x.round(),
            rect.y.round(),
            (rect.x + rect.w).round() - rect.x.round(),
            (rect.y + rect.h).round() - rect.y.round(),
        );
        if color.3 < 255 {
            self.blend((l, t, r, b), shape, radius, color);
            return;
        }
        let k = if radius > 0.0 {
            (radius.min(shape.w / 2.0).min(shape.h / 2.0).ceil() as i32).max(0)
        } else {
            0
        };
        // GDI fills the cross; the four k × k corners are blended.
        self.fill_rect(l, t + k, r, b - k, color);
        if k == 0 {
            return;
        }
        self.fill_rect(l + k, t, r - k, t + k, color);
        self.fill_rect(l + k, b - k, r - k, b, color);
        for (x0, y0) in [(l, t), (r - k, t), (l, b - k), (r - k, b - k)] {
            self.blend(
                (x0.max(l), y0.max(t), (x0 + k).min(r), (y0 + k).min(b)),
                shape,
                radius,
                color,
            );
        }
    }

    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, color: Rgba, align: Align) {
        let font = self.font(font, size);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut area = RECT {
            left: rect.x.round() as i32,
            top: rect.y.round() as i32,
            right: (rect.x + rect.w).round() as i32,
            bottom: (rect.y + rect.h).round() as i32,
        };
        let flags = DT_SINGLELINE
            | DT_VCENTER
            | DT_NOPREFIX
            | DT_END_ELLIPSIS
            | if align == Align::Center {
                DT_CENTER
            } else {
                DT_LEFT
            };
        // GDI text has no alpha: a translucent colour (dimmed titles) is
        // blended over the strip colour.
        let color = if color.3 == 255 {
            color
        } else {
            color.over(self.base)
        };
        // SAFETY: our own memory DC; the font stays cached.
        unsafe {
            let old = SelectObject(self.dc, font.into());
            SetTextColor(self.dc, colorref(color));
            DrawTextW(self.dc, &mut wide, &mut area, flags);
            SelectObject(self.dc, old);
        }
    }

    fn end(&mut self, hdc: HDC) {
        // SAFETY: both DCs are valid for the duration of the paint.
        let _ = unsafe {
            BitBlt(
                hdc,
                0,
                0,
                self.size.0,
                self.size.1,
                Some(self.dc),
                0,
                0,
                SRCCOPY,
            )
        };
    }
}
