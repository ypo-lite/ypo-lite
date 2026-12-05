//! [`Canvas`]: the pixel buffer an [`Overlay`](super::Overlay) shows, and
//! everything that draws into it (fills, strokes, text, icons, rounded
//! corners).

use std::ffi::c_void;

use windows::Win32::Foundation::{E_INVALIDARG, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, HBITMAP, HDC, HGDIOBJ, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::core::{Error, Result};

use super::TextAlign;
use super::corners::{
    corner_distance, coverage_at, for_each_corner_pixel, for_each_rect_corner_pixel,
};
use crate::color::Color;
use crate::font::Font;

/// The pixel buffer behind an [`Overlay`]: a 32-bit top-down DIB selected
/// into a memory DC.
///
/// Pixels are `0xAARRGGBB` **premultiplied**, which is what
/// `UpdateLayeredWindow` blends with. The fills below do the multiplication;
/// code writing [`Canvas::pixels_mut`] directly must do it itself.
pub struct Canvas {
    pub(super) dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u32,
    pub(super) size: (i32, i32),
}

impl Canvas {
    /// Allocates a surface of `size` physical pixels, fully transparent.
    pub fn new(size: (i32, i32)) -> Result<Self> {
        if size.0 <= 0 || size.1 <= 0 {
            return Err(Error::new(E_INVALIDARG, "an overlay needs a positive size"));
        }

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // Negative height: a top-down bitmap, so row 0 is the top one
                // and the buffer is indexed the way anyone would expect.
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return Err(Error::from_thread());
        }

        let mut pixels: *mut c_void = std::ptr::null_mut();
        let bitmap =
            unsafe { CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0) };

        let bitmap = match bitmap {
            Ok(bitmap) if !pixels.is_null() => bitmap,
            Ok(_) => {
                let _ = unsafe { DeleteDC(dc) };
                return Err(Error::new(
                    E_INVALIDARG,
                    "CreateDIBSection returned no bits",
                ));
            }
            Err(error) => {
                let _ = unsafe { DeleteDC(dc) };
                return Err(error);
            }
        };

        let previous = unsafe { SelectObject(dc, bitmap.into()) };

        Ok(Self {
            dc,
            bitmap,
            previous,
            pixels: pixels as *mut u32,
            size,
        })
    }

    pub fn size(&self) -> (i32, i32) {
        self.size
    }

    /// The raw surface, one `0xAARRGGBB` premultiplied word per pixel, top
    /// row first, `width` words per row.
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        let count = (self.size.0 * self.size.1) as usize;
        unsafe { std::slice::from_raw_parts_mut(self.pixels, count) }
    }

    /// Paints the whole surface. `Color::TRANSPARENT` erases it.
    pub fn clear(&mut self, color: Color) {
        let value = color.premultiplied();
        self.pixels_mut().fill(value);
    }

    /// Fills a rectangle, clipped to the surface. Replaces what was there —
    /// these are not blended: an overlay is drawn back to front in one pass.
    pub fn fill_rect(&mut self, rect: RECT, color: Color) {
        let value = color.premultiplied();
        let (width, height) = self.size;
        let left = rect.left.clamp(0, width);
        let right = rect.right.clamp(0, width);
        let top = rect.top.clamp(0, height);
        let bottom = rect.bottom.clamp(0, height);

        for y in top..bottom {
            let row = (y * width) as usize;
            self.pixels_mut()[row + left as usize..row + right as usize].fill(value);
        }
    }

    /// A one-pixel-per-side outline just inside `rect`.
    pub fn stroke_rect(&mut self, rect: RECT, color: Color) {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = rect;
        self.fill_rect(
            RECT {
                left,
                top,
                right,
                bottom: top + 1,
            },
            color,
        );
        self.fill_rect(
            RECT {
                left,
                top: bottom - 1,
                right,
                bottom,
            },
            color,
        );
        self.fill_rect(
            RECT {
                left,
                top,
                right: left + 1,
                bottom,
            },
            color,
        );
        self.fill_rect(
            RECT {
                left: right - 1,
                top,
                right,
                bottom,
            },
            color,
        );
    }

    /// Rounds the four corners of the whole surface by erasing what falls
    /// outside the radius, with an antialiased edge.
    ///
    /// Call it last: it works on the finished image, which is what lets the
    /// same routine round a filled panel, an image, or text-covered chrome.
    pub fn round_corners(&mut self, radius: i32) {
        let (width, height) = self.size;
        let radius = radius.min(width / 2).min(height / 2);
        if radius <= 0 {
            return;
        }

        for_each_corner_pixel(width, height, radius, |x, y, coverage| {
            self.blend_pixel(x, y, coverage, 0);
        });
    }

    /// Rounds one rectangle's corners in place, the same antialiased corner
    /// test [`Canvas::round_corners`] uses on the whole surface — but
    /// blending what falls outside the radius toward `background` instead of
    /// toward transparent. A tile sits on the popup's own opaque-ish
    /// background, not directly on the desktop, so its corners should read
    /// as "the panel showing through" rather than a punched-out hole in the
    /// layered window; pass the same colour [`Canvas::clear`] painted the
    /// panel with.
    ///
    /// Call this last, after any GDI text/icon drawing inside `rect` — same
    /// requirement as `round_corners`, and for the same reason: GDI can
    /// still touch pixels right up to `rect`'s edges, including the corner
    /// region a small radius carves out.
    pub fn round_rect_corners(&mut self, rect: RECT, radius: i32, background: Color) {
        let (width, height) = self.size;
        let radius = radius
            .min((rect.right - rect.left) / 2)
            .min((rect.bottom - rect.top) / 2);
        if radius <= 0 {
            return;
        }
        let target = background.premultiplied();

        for_each_rect_corner_pixel(rect, width, height, radius, |x, y, coverage| {
            self.blend_pixel(x, y, coverage, target);
        });
    }

    /// [`Canvas::round_corners`], plus a `border_width`-thick opaque outline
    /// traced along the rounded boundary in `border_color`.
    ///
    /// Not the same as drawing a plain [`Canvas::stroke_rect`] and rounding
    /// it afterwards — a straight rectangular stroke has no relationship to
    /// the corner cut `round_corners` makes, so near each corner the
    /// straight line just gets partially erased by an arc it was never drawn
    /// to trace, leaving a straight-edged gap instead of a border that
    /// curves with the panel. This tests the border against the *same*
    /// rounded boundary it is being cut from, the fix HulK's
    /// `PointInRoundedRect`/`FillRoundedRectWithBorder` uses for the
    /// identical bug. The straight (non-corner) edges of the border are
    /// unaffected by rounding at any radius, so draw those the ordinary way
    /// first — `stroke_rect(bounds, color)` before calling this — and let
    /// this method redo just the four corner boxes it touches, on top of
    /// that.
    ///
    /// Call it last, same requirement as `round_corners`.
    pub fn round_corners_with_border(
        &mut self,
        radius: i32,
        border_width: i32,
        border_color: Color,
    ) {
        let (width, height) = self.size;
        let whole = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        self.round_rect_corners_with_border(whole, radius, border_width, border_color);
    }

    /// [`Canvas::round_corners_with_border`] for the part of the surface in
    /// `rect` — the visible part of an overlay shown smaller than its canvas
    /// ([`Overlay::show_at_size`]). Corners fade to transparent, as for the
    /// whole surface; `rect` must lie inside it.
    pub fn round_rect_corners_with_border(
        &mut self,
        rect: RECT,
        radius: i32,
        border_width: i32,
        border_color: Color,
    ) {
        let radius = radius
            .min((rect.right - rect.left) / 2)
            .min((rect.bottom - rect.top) / 2);
        if radius <= 0 {
            return;
        }
        let inner_radius = (radius - border_width.max(0)).max(0);
        let border = border_color.premultiplied();

        for corner_y in 0..radius {
            for corner_x in 0..radius {
                // One distance, from the *outer* arc's own centre of
                // curvature — the inner arc is concentric with it (a border
                // band is a ring of uniform width, not two independently
                // inset corners), so it is measured against that same
                // distance too, just a smaller radius. Calling
                // `corner_coverage(corner_x, corner_y, inner_radius)` here
                // instead — computing a *second*, differently-centred
                // distance from `inner_radius` — was the bug this replaced:
                // it silently shifted the inner arc's centre inward along
                // with its radius, so it was never actually concentric with
                // the outer one.
                let distance = corner_distance(corner_x, corner_y, radius);
                let outer = coverage_at(distance, radius);

                // The border/interior cutover is a hard edge, not
                // antialiased — matching HulK's own boolean
                // `PointInRoundedRect`, and simpler: both sides are fully
                // opaque, so a one-pixel stair-step there is not visible the
                // way an unantialiased *outer* silhouette against the
                // desktop would be.
                let in_border_band = coverage_at(distance, inner_radius) < 1.0;

                if !in_border_band && outer >= 1.0 {
                    // Deep interior, outside the border band entirely —
                    // already correct from earlier drawing. Everything past
                    // this point either needs the border colour written in
                    // (`in_border_band`) or needs fading toward transparent
                    // at the true outer edge (`outer < 1.0`) — a pixel can be
                    // `in_border_band` and still have `outer == 1.0` (most of
                    // a several-pixel-wide band does, away from that outer
                    // edge itself), which is exactly what the earlier
                    // `outer >= 1.0` early-out here got wrong: it skipped
                    // nearly the whole curved border, leaving the corner box
                    // untouched and reading as a sharp square corner.
                    continue;
                }

                for (x, y) in [
                    (rect.left + corner_x, rect.top + corner_y),
                    (rect.right - 1 - corner_x, rect.top + corner_y),
                    (rect.left + corner_x, rect.bottom - 1 - corner_y),
                    (rect.right - 1 - corner_x, rect.bottom - 1 - corner_y),
                ] {
                    if in_border_band {
                        // Overwrite outright — this pixel is meant to be
                        // solid border colour regardless of whatever the
                        // earlier straight `stroke_rect` or the panel's own
                        // background left here.
                        self.set_pixel(x, y, border);
                    }
                    if outer < 1.0 {
                        // The true outer silhouette: fade toward transparent
                        // using whatever was just written above as `from`.
                        self.blend_pixel(x, y, outer, 0);
                    }
                }
            }
        }
    }

    /// Draws one line of text with GDI.
    ///
    /// GDI knows nothing about alpha and writes zero into that channel
    /// wherever it touches, which on a layered window means holes. The fix is
    /// the reason this method takes a rectangle: after drawing, the alpha of
    /// the whole rectangle is restored to `color`'s. So the area under the
    /// text must be uniformly opaque — fill the panel first, draw the text,
    /// round the corners last, which is the order the module example uses.
    pub fn draw_text(
        &mut self,
        text: &str,
        rect: RECT,
        font: &Font,
        color: Color,
        align: TextAlign,
    ) -> Result<()> {
        self.draw_text_with(text, rect, font, color, align, DRAW_TEXT_FORMAT(0))
    }

    /// [`Canvas::draw_text`] for text that may not fit `rect`: what does not
    /// is replaced by `…`. `&` is drawn as a letter, not as an underline
    /// prefix, since this is for names the user wrote (`Q&A`).
    pub fn draw_text_ellipsis(
        &mut self,
        text: &str,
        rect: RECT,
        font: &Font,
        color: Color,
        align: TextAlign,
    ) -> Result<()> {
        self.draw_text_with(
            text,
            rect,
            font,
            color,
            align,
            DT_END_ELLIPSIS | DT_NOPREFIX,
        )
    }

    fn draw_text_with(
        &mut self,
        text: &str,
        rect: RECT,
        font: &Font,
        color: Color,
        align: TextAlign,
        extra: DRAW_TEXT_FORMAT,
    ) -> Result<()> {
        // Nothing to draw, and `DrawTextW` must not be asked to: an empty `Vec`'s
        // pointer is dangling, and it reads through it.
        if text.is_empty() {
            return Ok(());
        }
        let mut rect = rect;
        let text: Vec<u16> = text.encode_utf16().collect();

        let alignment = match align {
            TextAlign::Left => DT_LEFT,
            TextAlign::Centre => DT_CENTER,
            TextAlign::Right => DT_RIGHT,
        };

        unsafe {
            let previous = SelectObject(self.dc, font.handle.into());
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, color.colorref());

            let mut buffer = text;
            let drawn = DrawTextW(
                self.dc,
                &mut buffer,
                &mut rect,
                alignment | DT_SINGLELINE | DT_VCENTER | extra,
            );

            SelectObject(self.dc, previous);

            if drawn == 0 {
                return Err(Error::from_thread());
            }
        }

        self.restore_alpha(rect, color.a);
        Ok(())
    }

    /// A text caret: a bar `thickness` pixels wide and `height` tall, its
    /// left edge at `x`. Draw it after the text (it needs no GDI, so it
    /// leaves alpha alone). A selection highlight is a [`Canvas::fill_rect`]
    /// drawn *before* the text, between the two offsets
    /// [`Font::caret_offsets`] gives for its ends.
    pub fn draw_caret(&mut self, x: i32, top: i32, height: i32, thickness: i32, color: Color) {
        self.fill_rect(
            RECT {
                left: x,
                top,
                right: x + thickness,
                bottom: top + height,
            },
            color,
        );
    }

    /// Composites `pixels` — `width`×`height` words, `0xAARRGGBB`
    /// premultiplied, top row first, as [`crate::icon::Icon::to_pixels`]
    /// makes — over the surface with its top left at `(x, y)`, clipped to
    /// the surface. Unlike the fills this one *blends*, so an icon's soft
    /// edge lands on whatever is underneath.
    ///
    /// Pure pixel work, no GDI: it can come before or after text and
    /// [`Canvas::restore_alpha`] without being disturbed by either. Like all
    /// drawing, it comes before the corner rounding.
    pub fn blit(&mut self, x: i32, y: i32, width: i32, height: i32, pixels: &[u32]) {
        if width <= 0 || height <= 0 || pixels.len() < (width * height) as usize {
            return;
        }
        let (surface_width, surface_height) = self.size;
        let left = x.max(0);
        let right = (x + width).min(surface_width);
        let top = y.max(0);
        let bottom = (y + height).min(surface_height);

        for row in top..bottom {
            let source = ((row - y) * width) as usize;
            let target = (row * surface_width) as usize;
            for column in left..right {
                let source = pixels[source + (column - x) as usize];
                let target = &mut self.pixels_mut()[target + column as usize];
                *target = over(source, *target);
            }
        }
    }

    /// Draws `icon` at `size`×`size` with its top left at `(x, y)`. Renders
    /// it every call (`Icon::to_pixels`); a caller that draws the same icon
    /// repeatedly keeps the pixels and uses [`Canvas::blit`]. Nothing is
    /// drawn if the icon cannot be rendered.
    pub fn draw_icon(&mut self, icon: &crate::icon::Icon, x: i32, y: i32, size: i32) {
        if let Some(pixels) = icon.to_pixels(size) {
            self.blit(x, y, size, size, &pixels);
        }
    }

    /// Sets the alpha channel of every pixel in `rect`, repairing what GDI
    /// zeroed. Exposed for code that draws with GDI directly.
    pub fn restore_alpha(&mut self, rect: RECT, alpha: u8) {
        let (width, height) = self.size;
        let left = rect.left.clamp(0, width);
        let right = rect.right.clamp(0, width);
        let top = rect.top.clamp(0, height);
        let bottom = rect.bottom.clamp(0, height);
        let alpha = (alpha as u32) << 24;

        let pixels = self.pixels_mut();
        for y in top..bottom {
            let row = (y * width) as usize;
            for x in left..right {
                let pixel = &mut pixels[row + x as usize];
                *pixel = (*pixel & 0x00FF_FFFF) | alpha;
            }
        }
    }

    /// Blends a pixel toward `target` (an already-premultiplied word) by
    /// `coverage` — `1.0` leaves the pixel as it is, `0.0` replaces it with
    /// `target` outright. [`Canvas::round_corners`] blends toward
    /// transparent (`target = 0`); [`Canvas::round_rect_corners`] toward a
    /// caller-supplied background colour.
    fn blend_pixel(&mut self, x: i32, y: i32, coverage: f32, target: u32) {
        let width = self.size.0;
        let index = (y * width + x) as usize;
        let pixel = self.pixels_mut()[index];

        let channel = |shift: u32| {
            let from = ((pixel >> shift) & 0xFF) as f32;
            let to = ((target >> shift) & 0xFF) as f32;
            ((to + (from - to) * coverage).round() as u32).min(255) << shift
        };

        self.pixels_mut()[index] = channel(24) | channel(16) | channel(8) | channel(0);
    }

    /// Overwrites a pixel outright with an already-premultiplied word — the
    /// unconditional counterpart to [`Canvas::blend_pixel`], for a border
    /// pixel that must be exactly `border_color` regardless of whatever was
    /// drawn underneath it.
    fn set_pixel(&mut self, x: i32, y: i32, value: u32) {
        let width = self.size.0;
        let index = (y * width + x) as usize;
        self.pixels_mut()[index] = value;
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// `source` laid over `destination`, both premultiplied: the source plus
/// what the destination keeps of itself, `destination * (1 - source alpha)`.
pub(super) fn over(source: u32, destination: u32) -> u32 {
    match source >> 24 {
        255 => source,
        0 => destination,
        alpha => {
            let keep = 255 - alpha;
            let channel = |shift: u32| {
                let from_source = (source >> shift) & 0xFF;
                let from_destination = (destination >> shift) & 0xFF;
                (from_source + (from_destination * keep + 127) / 255).min(255) << shift
            };
            channel(24) | channel(16) | channel(8) | channel(0)
        }
    }
}
