//! What the three renderers have in common: four primitives, enough for a
//! tab strip, caption buttons and a status text. Coordinates are physical
//! pixels; colours are straight (not premultiplied) RGBA.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HDC;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba(0, 0, 0, 0);

    pub const fn rgb(value: u32) -> Rgba {
        Rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, 255)
    }

    pub const fn with_alpha(self, alpha: u8) -> Rgba {
        Rgba(self.0, self.1, self.2, alpha)
    }

    /// `self` drawn over the opaque `base`: what a renderer without alpha
    /// blending shows.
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
}

pub trait Painter {
    fn name(&self) -> &'static str;
    /// Whether transparent pixels reach the screen as transparent (needed to
    /// let Mica show through the strip).
    fn has_alpha(&self) -> bool;
    /// Starts a frame of `width` × `height`. `base` is the opaque colour a
    /// renderer without alpha blends translucent colours against.
    fn begin(&mut self, hwnd: HWND, width: i32, height: i32, base: Rgba);
    /// Sets every pixel (alpha included).
    fn clear(&mut self, color: Rgba);
    /// Blends a rectangle with rounded corners (`radius` 0: square).
    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba);
    /// One line of text, vertically centred, ellipsis when too long.
    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, color: Rgba, align: Align);
    /// Puts the frame on the window (`hdc` from `BeginPaint`).
    fn end(&mut self, hdc: HDC);
}

/// The icon font face installed here.
pub fn icon_face() -> &'static str {
    use std::sync::OnceLock;
    static FACE: OnceLock<&'static str> = OnceLock::new();
    FACE.get_or_init(|| {
        use windows::Win32::Graphics::Gdi::{
            CreateFontW, DeleteObject, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
            FONT_QUALITY, GetDC, GetTextFaceW, ReleaseDC, SelectObject,
        };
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
                windows::core::PCWSTR(wide.as_ptr()),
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
    pub const ADD: &str = "\u{E710}";
    pub const PIN: &str = "\u{E718}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const SEARCH: &str = "\u{E721}";
}
