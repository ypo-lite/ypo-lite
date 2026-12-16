//! The GDI painter of the custom parts (the frame's strip, later the status
//! bar and the navigation bar), chosen by spike S2 as the fastest and lightest
//! renderer. Coordinates are physical pixels; colours are straight RGBA.
//!
//! Opaque rectangles and ClearType text are plain GDI calls into a back buffer
//! blitted to the window. The back buffer is a DIB section (same memory as a
//! compatible bitmap), so the few pixels GDI draws badly are done by hand: the
//! anti-aliased corners of rounded shapes, and translucent fills (hover),
//! blended over what is really underneath. No alpha reaches the screen.

use std::collections::HashMap;
use std::ffi::c_void;

use crate::gdi::{MemoryDc, Owned};
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW,
    FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FillRect, GdiFlush,
    GetTextExtentPoint32W, HBITMAP, HDC, HFONT, HGDIOBJ, SRCCOPY, SelectObject, SetBkMode,
    SetTextCharacterExtra, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON};
use windows::core::PCWSTR;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const fn rgb(value: u32) -> Rgba {
        Rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, 255)
    }

    /// `0x00RRGGBB`, the alpha left out.
    pub const fn packed(self) -> u32 {
        u32::from_be_bytes([0, self.0, self.1, self.2])
    }

    pub const fn with_alpha(self, alpha: u8) -> Rgba {
        Rgba(self.0, self.1, self.2, alpha)
    }

    /// `self` drawn over the opaque `base`: what text with a translucent
    /// colour shows, since GDI text has no alpha.
    pub fn over(self, base: Rgba) -> Rgba {
        let a = self.3 as u32;
        let mix = |top: u8, bottom: u8| ((top as u32 * a + bottom as u32 * (255 - a)) / 255) as u8;
        Rgba(
            mix(self.0, base.0),
            mix(self.1, base.1),
            mix(self.2, base.2),
            255,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    /// The UI face (Segoe UI).
    Ui,
    /// The icon face: Segoe Fluent Icons (Windows 11) or Segoe MDL2 Assets.
    Icon,
    /// A fixed-width face (Consolas), for text that lines up: an editor's.
    Mono,
    /// The UI face, bold, italic, or both: running text with emphasis.
    UiBold,
    UiItalic,
    UiBoldItalic,
    /// [`Font::Mono`] in another weight (100 to 900), or slanted.
    MonoStyled {
        weight: u16,
        italic: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// The face of [`Font::Mono`] unless [`Gdi::set_mono_face`] chose another.
const MONO_FACE: &str = "Consolas";

/// The icon font face installed here.
pub fn icon_face() -> &'static str {
    use std::sync::OnceLock;
    static FACE: OnceLock<&'static str> = OnceLock::new();
    FACE.get_or_init(|| {
        use windows::Win32::Graphics::Gdi::{FONT_QUALITY, GetDC, GetTextFaceW, ReleaseDC};
        let candidate = "Segoe Fluent Icons";
        let wide: Vec<u16> = candidate.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a screen DC, a font created, selected, queried and freed.
        let found = unsafe {
            let font = CreateFontW(
                -16,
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
                FONT_QUALITY(0),
                0,
                PCWSTR(wide.as_ptr()),
            );
            let dc = GetDC(None);
            let old = SelectObject(dc, font.into());
            let mut face = [0u16; 64];
            let len = GetTextFaceW(dc, Some(&mut face));
            SelectObject(dc, old);
            ReleaseDC(None, dc);
            let _ = DeleteObject(font.into());
            String::from_utf16_lossy(&face[..(len.max(1) - 1) as usize])
        };
        if found.eq_ignore_ascii_case(candidate) {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        }
    })
}

/// The glyphs used, from the icon font.
pub mod glyph {
    pub const MINIMIZE: &str = "\u{E921}";
    pub const MAXIMIZE: &str = "\u{E922}";
    pub const RESTORE: &str = "\u{E923}";
    pub const CLOSE: &str = "\u{E8BB}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const ADD: &str = "\u{E710}";
    pub const SEARCH: &str = "\u{E721}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const CHEVRON_LEFT: &str = "\u{E76B}";
    pub const CHEVRON_RIGHT: &str = "\u{E76C}";
    /// The list layout ("List").
    pub const VIEW_LIST: &str = "\u{E14C}";
    /// The content layout ("AlignLeft", lines of text).
    pub const VIEW_CONTENT: &str = "\u{E8E4}";
    /// The grid layout ("ViewAll", four squares).
    pub const VIEW_GRID: &str = "\u{E8A9}";
    /// The details layout: the View button, the view menu.
    pub const VIEW_DETAILS: &str = "\u{E8FD}";
    pub const CHECKBOX: &str = "\u{E739}";
    pub const CHECKBOX_ON: &str = "\u{E73A}";
    pub const ARROW_UP: &str = "\u{E74A}";
    pub const ARROW_DOWN: &str = "\u{E74B}";
}

/// Fills `[left, right) × [top, bottom)` of `hdc` with an opaque colour.
pub fn fill_dc(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32, color: Rgba) {
    if right <= left || bottom <= top {
        return;
    }
    let rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    // SAFETY: a brush of ours, deleted on drop, on a DC the caller gave us.
    unsafe {
        let brush = Owned::new(CreateSolidBrush(colorref(color)));
        FillRect(hdc, &rect, *brush);
    }
}

pub struct Gdi {
    dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    bits: *mut u32,
    size: (i32, i32),
    /// The colour translucent text is blended over.
    base: Rgba,
    fonts: HashMap<(Font, i32), HFONT>,
    /// The face chosen for [`Font::Mono`], if not the usual one.
    mono: Option<String>,
    /// Pixels added after each character of the text drawn.
    spacing: i32,
    /// A DC of its own to measure text with, made when first needed.
    measure: Option<MemoryDc>,
}

/// `c` as GDI takes a colour (its alpha dropped).
pub fn colorref(c: Rgba) -> COLORREF {
    COLORREF(c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16)
}

impl Default for Gdi {
    fn default() -> Self {
        Self::new()
    }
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
            mono: None,
            spacing: 0,
            measure: None,
        }
    }

    /// The face [`Font::Mono`] is drawn with, in place of Consolas (an
    /// editor's setting). A face that is not installed is replaced by GDI.
    pub fn set_mono_face(&mut self, face: &str) {
        if self.mono.as_deref().unwrap_or(MONO_FACE) == face {
            return;
        }
        self.mono = Some(face.to_string());
        self.fonts.retain(|&(font, _), handle| {
            let keep = !matches!(font, Font::Mono | Font::MonoStyled { .. });
            if !keep {
                // SAFETY: a font of ours, selected only while text is drawn.
                let _ = unsafe { DeleteObject((*handle).into()) };
            }
            keep
        });
    }

    /// Pixels added after each character of the text drawn from now on, 0 to
    /// stop: it holds a font to a grid of cells. Not counted by
    /// [`Gdi::text_width`].
    pub fn set_spacing(&mut self, pixels: i32) {
        self.spacing = pixels;
    }

    /// The width of `text` in `font` at `size`, in pixels.
    pub fn text_width(&mut self, text: &str, font: Font, size: f32) -> f32 {
        let font = self.font(font, size);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut extent = SIZE::default();
        if self.measure.is_none() {
            self.measure = MemoryDc::new(None);
        }
        if let Some(measure) = &self.measure {
            let _font = measure.select(font);
            // SAFETY: a memory DC of ours with a font of ours selected.
            let _ = unsafe { GetTextExtentPoint32W(measure.handle(), &wide, &mut extent) };
        }
        extent.cx as f32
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
        let mono = self.mono.as_deref().unwrap_or(MONO_FACE);
        *self.fonts.entry(key).or_insert_with(|| {
            let face = match font {
                Font::Ui | Font::UiBold | Font::UiItalic | Font::UiBoldItalic => "Segoe UI",
                Font::Icon => icon_face(),
                Font::Mono | Font::MonoStyled { .. } => mono,
            };
            let (weight, italic) = match font {
                Font::UiBold => (700, false),
                Font::UiItalic => (400, true),
                Font::UiBoldItalic => (700, true),
                Font::MonoStyled { weight, italic } => (i32::from(weight), italic),
                Font::Ui | Font::Icon | Font::Mono => (400, false),
            };
            let italic = u32::from(italic);
            let face: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
            // SAFETY: a NUL-terminated face name.
            unsafe {
                CreateFontW(
                    -key.1,
                    0,
                    0,
                    0,
                    weight,
                    italic,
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
            let brush = Owned::new(CreateSolidBrush(colorref(color)));
            FillRect(self.dc, &rect, *brush);
        }
    }

    /// Draws the upper edge of a rounded rectangle, `thickness` wide: its top
    /// side and its two top corners, down to where they meet the sides.
    pub fn top_edge(&mut self, rect: Rect, radius: f32, thickness: f32, color: Rgba) {
        if self.bits.is_null() || color.3 == 0 {
            return;
        }
        // The shape on whole pixels, as `fill` has it.
        let shape = Rect::new(
            rect.x.round(),
            rect.y.round(),
            (rect.x + rect.w).round() - rect.x.round(),
            (rect.y + rect.h).round() - rect.y.round(),
        );
        let hole = Rect::new(
            shape.x + thickness,
            shape.y + thickness,
            shape.w - 2.0 * thickness,
            shape.h - 2.0 * thickness,
        );
        let (w, h) = self.size;
        let (l, r) = (shape.x as i32, (shape.x + shape.w) as i32);
        let (t, b) = (
            shape.y as i32,
            (shape.y + radius.max(thickness).ceil()) as i32,
        );
        // GDI may still be drawing into the buffer.
        // SAFETY: no arguments.
        let _ = unsafe { GdiFlush() };
        // SAFETY: the DIB section holds width × height pixels.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, (w * h) as usize) };
        let alpha = color.3 as f32 / 255.0;
        for y in t.max(0)..b.min(h) {
            for x in l.max(0)..r.min(w) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let ring =
                    coverage(shape, radius, px, py) - coverage(hole, radius - thickness, px, py);
                if ring > 0.0 {
                    let i = (y * w + x) as usize;
                    pixels[i] = mixed(pixels[i], color, ring * alpha);
                }
            }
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
        let alpha = color.3 as f32 / 255.0;
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let a = coverage(shape, radius, px, py) * alpha;
                if a <= 0.0 {
                    continue;
                }
                let i = (y * width + x) as usize;
                pixels[i] = mixed(pixels[i], color, a);
            }
        }
    }

    /// Starts a frame of `width` × `height`; `base` is the colour translucent
    /// text is blended over. The buffer is kept when the
    /// size is the same as last time, **with what was drawn in it**: call
    /// [`Gdi::clear`] (or fill it all) before drawing a new frame.
    pub fn begin(&mut self, width: i32, height: i32, base: Rgba) {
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

    /// Frees the frame's pixels and keeps the fonts, for what is seldom
    /// painted again: the next [`Gdi::begin`] makes them anew.
    pub fn discard(&mut self) {
        self.release();
    }

    /// Sets every pixel.
    pub fn clear(&mut self, color: Rgba) {
        self.fill_rect(0, 0, self.size.0, self.size.1, color);
    }

    /// Blends a rectangle with rounded corners (`radius` 0: square).
    pub fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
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
        if r <= l || b <= t {
            return;
        }
        let k = if radius > 0.0 {
            (radius.min(shape.w / 2.0).min(shape.h / 2.0).ceil() as i32).max(0)
        } else {
            0
        };
        // The strips and corners come from the rectangle's own edges, not
        // from the clamped ones: a rectangle just outside the frame must
        // not leave a strip on its border. GDI clips what it is given.
        let (sl, st) = (shape.x as i32, shape.y as i32);
        let (sr, sb) = ((shape.x + shape.w) as i32, (shape.y + shape.h) as i32);
        self.fill_rect(sl, st + k, sr, sb - k, color);
        if k == 0 {
            return;
        }
        self.fill_rect(sl + k, st, sr - k, st + k, color);
        self.fill_rect(sl + k, sb - k, sr - k, sb, color);
        for (x0, y0) in [(sl, st), (sr - k, st), (sl, sb - k), (sr - k, sb - k)] {
            self.blend(
                (x0.max(l), y0.max(t), (x0 + k).min(r), (y0 + k).min(b)),
                shape,
                radius,
                color,
            );
        }
    }

    /// One line of text, vertically centred, ellipsis when too long.
    pub fn text(
        &mut self,
        rect: Rect,
        text: &str,
        font: Font,
        size: f32,
        color: Rgba,
        align: Align,
    ) {
        // Not only nothing to draw: an empty `Vec` points nowhere, and
        // `DrawTextW` reads there to add its ellipsis, which crashes.
        if text.is_empty() {
            return;
        }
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
            | match align {
                Align::Left => DT_LEFT,
                Align::Center => DT_CENTER,
                Align::Right => DT_RIGHT,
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
            SetTextCharacterExtra(self.dc, self.spacing);
            DrawTextW(self.dc, &mut wide, &mut area, flags);
            SelectObject(self.dc, old);
        }
    }

    /// `icon` drawn `size` pixels wide and high, centred in `area`.
    pub fn icon(&mut self, area: Rect, icon: HICON, size: i32) {
        let x = (area.x + (area.w - size as f32) / 2.0).round() as i32;
        let y = (area.y + (area.h - size as f32) / 2.0).round() as i32;
        // SAFETY: our own memory DC and an icon the caller keeps alive. One
        // that cannot be drawn leaves the frame as it was.
        let _ = unsafe { DrawIconEx(self.dc, x, y, icon, size, size, 0, None, DI_NORMAL) };
    }

    /// The memory DC the frame is drawn in, for another renderer to draw
    /// into before [`Gdi::end`] puts the frame on the window (so that the
    /// two never show apart). Invalid before the first [`Gdi::begin`].
    pub fn dc(&self) -> HDC {
        self.dc
    }

    /// Puts the frame on the window at its top-left (`hdc` from `BeginPaint`).
    pub fn end(&mut self, hdc: HDC) {
        self.end_at(hdc, 0, 0);
    }

    /// Puts the frame on the window at (`x`, `y`).
    pub fn end_at(&mut self, hdc: HDC, x: i32, y: i32) {
        // SAFETY: both DCs are valid for the duration of the paint.
        let _ = unsafe {
            BitBlt(
                hdc,
                x,
                y,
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

impl Drop for Gdi {
    fn drop(&mut self) {
        self.release();
        for (_, font) in self.fonts.drain() {
            // SAFETY: fonts created by us, no longer selected.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

/// How much of the pixel centred at (`px`, `py`) the rounded rectangle
/// `shape` covers, from 0 to 1.
fn coverage(shape: Rect, radius: f32, px: f32, py: f32) -> f32 {
    let (cx, cy) = (shape.x + shape.w / 2.0, shape.y + shape.h / 2.0);
    let (hx, hy) = (shape.w / 2.0, shape.h / 2.0);
    let r = radius.min(hx).min(hy).max(0.0);
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let distance = outside + qx.max(qy).min(0.0) - r;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// The pixel `under` with `color` over it, as far as `a` (0 to 1) says.
fn mixed(under: u32, color: Rgba, a: f32) -> u32 {
    let mix = |src: u8, shift: u32| -> u32 {
        let d = ((under >> shift) & 0xFF) as f32;
        ((src as f32 * a + d * (1.0 - a)).round() as u32) << shift
    };
    mix(color.0, 16) | mix(color.1, 8) | mix(color.2, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty `Vec` points nowhere (address 2, for `u16`), and `DrawTextW`
    /// reads there when it is to add an ellipsis: this crashed the app, with
    /// the git panel's second line empty.
    #[test]
    fn an_empty_text_draws_nothing_and_crashes_nothing() {
        let mut painter = Gdi::new();
        let area = Rect::new(0.0, 0.0, 200.0, 30.0);
        let white = Rgba::rgb(0xFF_FFFF);
        painter.begin(200, 30, Rgba::rgb(0));
        for align in [Align::Left, Align::Center, Align::Right] {
            painter.text(area, "", Font::Ui, 12.0, white, align);
        }
        // No room at all, too.
        let none = Rect::new(0.0, 0.0, 0.0, 30.0);
        painter.text(none, "text", Font::Ui, 12.0, white, Align::Left);
    }

    /// The pixels of row `y` of the frame.
    fn row(painter: &Gdi, y: i32) -> Vec<u32> {
        // SAFETY: GDI is done, and the section holds size.0 × size.1 pixels.
        unsafe {
            let _ = GdiFlush();
            (0..painter.size.0)
                .map(|x| *painter.bits.add((y * painter.size.0 + x) as usize) & 0xFF_FFFF)
                .collect()
        }
    }

    fn frame_with(rect: Rect, radius: f32) -> Gdi {
        let mut painter = Gdi::new();
        painter.begin(30, 20, Rgba::rgb(0xFF_FFFF));
        painter.clear(Rgba::rgb(0xFF_FFFF));
        painter.fill(rect, radius, Rgba::rgb(0));
        painter
    }

    /// A rounded rectangle cut by the edge of the frame shows what the part
    /// of the same rectangle that is inside shows: the page painted in bands
    /// (y-dit's preview) has rectangles cut by every band's edge.
    #[test]
    fn a_rounded_rectangle_cut_by_the_top_edge_matches_the_whole_one() {
        let cut = frame_with(Rect::new(5.0, -3.0, 14.0, 14.0), 3.0);
        let whole = frame_with(Rect::new(5.0, 0.0, 14.0, 14.0), 3.0);
        for y in 0..11 {
            assert_eq!(row(&cut, y), row(&whole, y + 3), "row {y}");
        }
    }

    #[test]
    fn a_rounded_rectangle_cut_by_the_bottom_edge_matches_the_whole_one() {
        let cut = frame_with(Rect::new(5.0, 12.0, 14.0, 14.0), 3.0);
        let whole = frame_with(Rect::new(5.0, 6.0, 14.0, 14.0), 3.0);
        for y in 12..20 {
            assert_eq!(row(&cut, y), row(&whole, y - 6), "row {y}");
        }
    }

    /// Nothing of a rectangle entirely outside the frame reaches its border:
    /// the strips of a rounded rectangle were once taken from the clamped
    /// edges, which drew a ghost in the first or last rows of every band.
    #[test]
    fn a_rectangle_outside_the_frame_draws_nothing() {
        let blank = frame_with(Rect::new(0.0, 0.0, 0.0, 0.0), 0.0);
        for y in [-30.0, 21.0, 40.0] {
            let outside = frame_with(Rect::new(5.0, y, 14.0, 14.0), 3.0);
            for row_y in 0..20 {
                assert_eq!(
                    row(&outside, row_y),
                    row(&blank, row_y),
                    "y {y} row {row_y}"
                );
            }
        }
    }

    /// Only the rows a rectangle covers are drawn, even when it is cut.
    #[test]
    fn a_rectangle_with_one_row_inside_draws_one_row() {
        let cut = frame_with(Rect::new(5.0, 19.0, 14.0, 14.0), 3.0);
        let blank = frame_with(Rect::new(0.0, 0.0, 0.0, 0.0), 0.0);
        for y in 0..19 {
            assert_eq!(row(&cut, y), row(&blank, y), "row {y}");
        }
    }

    #[test]
    fn a_top_edge_follows_the_corners_and_leaves_the_rest() {
        let mut painter = frame_with(Rect::new(0.0, 0.0, 0.0, 0.0), 0.0);
        painter.top_edge(Rect::new(5.0, 2.0, 20.0, 16.0), 6.0, 2.0, Rgba::rgb(0));
        let white = 0xFF_FFFF;
        assert_eq!(row(&painter, 1)[15], white, "above");
        assert_eq!(row(&painter, 2)[15], 0, "the top side");
        assert_eq!(row(&painter, 3)[15], 0);
        assert_eq!(row(&painter, 4)[15], white, "thin");
        assert_eq!(row(&painter, 2)[5], white, "outside the corner");
        assert_ne!(row(&painter, 7)[5], white, "the corner's end");
        assert_eq!(row(&painter, 8)[5], white, "not down the side");
    }
}
