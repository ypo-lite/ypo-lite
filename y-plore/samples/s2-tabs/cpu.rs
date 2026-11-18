//! Renderer 2, CPU pixels: our own premultiplied BGRA buffer (a DIB
//! section), the same approach as `y_core::overlay::Canvas`. Anti-aliased
//! rounded rectangles from a signed distance, real alpha (so Mica can show
//! through the strip), no GPU device.
//!
//! Text: GDI draws it white on black into a scratch DIB with grayscale
//! anti-aliasing, and that grey level is used as coverage to blend the
//! wanted colour into the buffer. This keeps correct alpha over a
//! transparent strip, which plain GDI text cannot (it zeroes alpha). The
//! price: grayscale instead of ClearType. DirectWrite into the same buffer
//! (`IDWriteBitmapRenderTarget`) would be the next step if this text is not
//! good enough.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FONT_CHARSET,
    FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, GdiFlush, HBITMAP, HDC, HFONT, HGDIOBJ, SRCCOPY,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::core::PCWSTR;

use crate::painter::{Align, Font, Painter, Rect, Rgba, icon_face};

/// A 32-bit top-down DIB section selected into its own memory DC.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Surface {
    fn new(width: i32, height: i32) -> Surface {
        let (width, height) = (width.max(1), height.max(1));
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
        // SAFETY: a DIB section and a DC for it; freed in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .unwrap_or_default();
            let old = SelectObject(dc, bitmap.into());
            Surface {
                dc,
                bitmap,
                old,
                bits: bits as *mut u32,
                width,
                height,
            }
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the DIB section holds width × height pixels.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: created in `new`, freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Cpu {
    frame: Option<Surface>,
    scratch: Option<Surface>,
    fonts: HashMap<(Font, i32), HFONT>,
}

/// Premultiplied BGRA of `color` scaled by `coverage` (0..=1).
fn premultiply(color: Rgba, coverage: f32) -> u32 {
    let a = color.3 as f32 / 255.0 * coverage;
    let channel = |c: u8| (c as f32 * a + 0.5) as u32;
    (((a * 255.0 + 0.5) as u32) << 24)
        | channel(color.0) << 16
        | channel(color.1) << 8
        | channel(color.2)
}

/// `src` (premultiplied) over `dst` (premultiplied).
fn over(src: u32, dst: u32) -> u32 {
    let inverse = 255 - (src >> 24);
    let channel = |shift: u32| {
        let d = (dst >> shift) & 0xFF;
        ((src >> shift) & 0xFF) + (d * inverse + 127) / 255
    };
    channel(24) << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            frame: None,
            scratch: None,
            fonts: HashMap::new(),
        }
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
                    ANTIALIASED_QUALITY,
                    0,
                    PCWSTR(face.as_ptr()),
                )
            }
        })
    }
}

impl Painter for Cpu {
    fn name(&self) -> &'static str {
        "CPU pixels"
    }

    fn has_alpha(&self) -> bool {
        true
    }

    fn begin(&mut self, _hwnd: HWND, width: i32, height: i32, _base: Rgba) {
        if self
            .frame
            .as_ref()
            .is_none_or(|f| (f.width, f.height) != (width.max(1), height.max(1)))
        {
            self.frame = Some(Surface::new(width, height));
        }
    }

    fn clear(&mut self, color: Rgba) {
        let value = premultiply(color, 1.0);
        if let Some(frame) = &mut self.frame {
            frame.pixels().fill(value);
        }
    }

    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        let Some(frame) = &mut self.frame else { return };
        let (width, height) = (frame.width, frame.height);
        let x0 = (rect.x.floor() as i32).max(0);
        let y0 = (rect.y.floor() as i32).max(0);
        let x1 = ((rect.x + rect.w).ceil() as i32).min(width);
        let y1 = ((rect.y + rect.h).ceil() as i32).min(height);
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let (hx, hy) = (rect.w / 2.0, rect.h / 2.0);
        let r = radius.min(hx).min(hy).max(0.0);
        let solid = premultiply(color, 1.0);
        let pixels = frame.pixels();
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                // Signed distance to the rounded rectangle; coverage from it.
                let qx = (px - cx).abs() - (hx - r);
                let qy = (py - cy).abs() - (hy - r);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                let distance = outside + qx.max(qy).min(0.0) - r;
                let coverage = (0.5 - distance).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let src = if coverage >= 1.0 {
                    solid
                } else {
                    premultiply(color, coverage)
                };
                let i = (y * width + x) as usize;
                pixels[i] = over(src, pixels[i]);
            }
        }
    }

    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, color: Rgba, align: Align) {
        let font = self.font(font, size);
        let (w, h) = (rect.w.ceil() as i32, rect.h.ceil() as i32);
        if w <= 0 || h <= 0 {
            return;
        }
        if self
            .scratch
            .as_ref()
            .is_none_or(|s| s.width < w || s.height < h)
        {
            self.scratch = Some(Surface::new(w.max(256), h.max(64)));
        }
        let scratch = self.scratch.as_mut().unwrap();
        scratch.pixels().fill(0);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut area = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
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
        // SAFETY: the scratch DC; the font stays cached.
        unsafe {
            let old = SelectObject(scratch.dc, font.into());
            SetBkMode(scratch.dc, TRANSPARENT);
            SetTextColor(scratch.dc, COLORREF(0x00FF_FFFF));
            DrawTextW(scratch.dc, &mut wide, &mut area, flags);
            SelectObject(scratch.dc, old);
            let _ = GdiFlush();
        }
        let scratch_width = scratch.width;
        let coverage: Vec<u8> = {
            let pixels = scratch.pixels();
            (0..h)
                .flat_map(|y| (0..w).map(move |x| (y, x)))
                .map(|(y, x)| ((pixels[(y * scratch_width + x) as usize] >> 8) & 0xFF) as u8)
                .collect()
        };
        let Some(frame) = &mut self.frame else { return };
        let (fw, fh) = (frame.width, frame.height);
        let (ox, oy) = (rect.x.round() as i32, rect.y.round() as i32);
        let pixels = frame.pixels();
        for y in 0..h {
            let fy = oy + y;
            if fy < 0 || fy >= fh {
                continue;
            }
            for x in 0..w {
                let fx = ox + x;
                let c = coverage[(y * w + x) as usize];
                if c == 0 || fx < 0 || fx >= fw {
                    continue;
                }
                let i = (fy * fw + fx) as usize;
                pixels[i] = over(premultiply(color, c as f32 / 255.0), pixels[i]);
            }
        }
    }

    fn end(&mut self, hdc: HDC) {
        let Some(frame) = &self.frame else { return };
        // SAFETY: both DCs are valid for the duration of the paint. A 32-bit
        // copy keeps the alpha byte, which DWM uses over the extended frame.
        let _ = unsafe {
            BitBlt(
                hdc,
                0,
                0,
                frame.width,
                frame.height,
                Some(frame.dc),
                0,
                0,
                SRCCOPY,
            )
        };
    }
}
