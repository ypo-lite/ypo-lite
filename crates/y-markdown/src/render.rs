//! Paints the visible part of a [`Doc`] onto a [`Surface`], in bands.
//! Shared by the window (`main.rs`) and the offscreen shot (`md-shot.rs`);
//! the surface is GDI (`GdiSurface`) or DirectWrite (`dw::Dw`).

use windows::Win32::Graphics::Gdi::{HDC, IntersectClipRect, RestoreDC, SaveDC};
use y_core::paint::{Align, Font, Gdi, Rect, Rgba};
use y_text::TextSource;

use crate::doc::Doc;
use crate::dw::Dw;
use crate::layout::{Item, Layout, Measure, TextRun};
use crate::select;
use crate::theme::Theme;

/// The text column's widest, and the scrollbar's width, at 100%.
pub const COLUMN: f32 = 980.0;
pub const BAR: f32 = 14.0;
pub const MARGIN: f32 = 32.0;
/// The height of a paint band.
const BAND: f32 = 64.0;

/// What a renderer does: measure text (for the layout) and draw a band of
/// the page. The layout's items are plain data, so a renderer is these.
pub trait Surface: Measure {
    /// Starts the band `band_h` high whose top is row `band_top` of `hdc`,
    /// filled with `background`.
    fn begin(&mut self, hdc: HDC, band: Band, background: Rgba);
    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, color: Rgba);
    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba);
    /// Puts the band on `hdc`, its left edge at `left`.
    fn end(&mut self, hdc: HDC, left: i32, band_top: i32);
    /// The DC the band is drawn in, for a picture to be blended into it
    /// before [`Surface::end`]; `None` if it must be drawn after, on the
    /// window's DC.
    fn band_dc(&self) -> Option<HDC>;
    /// Gives back what the renderer can while nothing is painted.
    fn idle(&mut self) {}
    /// After how many milliseconds without painting [`Surface::idle`] is
    /// worth calling, if ever.
    fn idle_after_ms(&self) -> Option<u32> {
        None
    }
    fn name(&self) -> String;
}

/// GDI: text through `DrawText`, one band-sized buffer.
pub struct GdiSurface(pub Gdi);

impl Measure for GdiSurface {
    fn text_width(&mut self, text: &str, font: Font, size: f32) -> f32 {
        self.0.text_width(text, font, size)
    }
}

impl Surface for GdiSurface {
    fn begin(&mut self, _hdc: HDC, band: Band, background: Rgba) {
        self.0.begin(band.w, band.h, background);
        self.0.clear(background);
    }

    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, color: Rgba) {
        self.0.text(rect, text, font, size, color, Align::Left);
    }

    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        self.0.fill(rect, radius, color);
    }

    fn end(&mut self, hdc: HDC, left: i32, band_top: i32) {
        self.0.end_at(hdc, left, band_top);
    }

    fn band_dc(&self) -> Option<HDC> {
        Some(self.0.dc())
    }

    fn name(&self) -> String {
        "GDI".to_string()
    }
}

/// Whether `text` holds an emoji or a mark that makes one (a variation
/// selector, a joiner): what GDI draws in black and white.
pub fn has_emoji(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c as u32,
            0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B50 | 0x2B55 | 0x231A..=0x23FF
            | 0xFE0F | 0x200D)
    })
}

struct Pending {
    rect: Rect,
    text: String,
    font: Font,
    size: f32,
    color: Rgba,
}

/// The automatic mode: GDI for everything, DirectWrite only for the words
/// that hold an emoji, drawn over the band in its buffer, before the band is put on the window.
/// A page without emoji never loads DirectWrite.
pub struct AutoSurface {
    gdi: GdiSurface,
    dw: Dw,
    pending: Vec<Pending>,
    /// The band being painted: its width, top and height.
    band: (i32, i32, i32),
}

impl AutoSurface {
    pub fn new() -> Self {
        Self {
            gdi: GdiSurface(Gdi::new()),
            dw: Dw::lazy(true),
            pending: Vec::new(),
            band: (0, 0, 0),
        }
    }
}

impl Default for AutoSurface {
    fn default() -> Self {
        Self::new()
    }
}

impl Measure for AutoSurface {
    fn text_width(&mut self, text: &str, font: Font, size: f32) -> f32 {
        if has_emoji(text) {
            self.dw.text_width(text, font, size)
        } else {
            self.gdi.text_width(text, font, size)
        }
    }

    fn wants_color(&mut self, word: &str) -> bool {
        has_emoji(word)
    }
}

impl Surface for AutoSurface {
    fn begin(&mut self, hdc: HDC, band: Band, background: Rgba) {
        self.gdi.begin(hdc, band, background);
        self.band = (band.w, band.top, band.h);
        self.pending.clear();
    }

    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, color: Rgba) {
        if has_emoji(text) {
            self.pending.push(Pending {
                rect,
                text: text.to_string(),
                font,
                size,
                color,
            });
        } else {
            self.gdi.text(rect, text, font, size, color);
        }
    }

    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        self.gdi.fill(rect, radius, color);
    }

    fn end(&mut self, hdc: HDC, left: i32, band_top: i32) {
        // The emoji go into the band's own buffer, and the band reaches the
        // window once: drawn over a band already shown they flashed.
        if !self.pending.is_empty() {
            let (w, _, h) = self.band;
            let dc = self.gdi.0.dc();
            self.dw.begin(
                dc,
                Band {
                    left: 0,
                    top: 0,
                    w,
                    h,
                },
                Rgba(0, 0, 0, 0),
            );
            for p in self.pending.drain(..) {
                self.dw.text(p.rect, &p.text, p.font, p.size, p.color);
            }
            self.dw.end(dc, 0, 0);
        }
        self.gdi.end(hdc, left, band_top);
    }

    fn band_dc(&self) -> Option<HDC> {
        self.gdi.band_dc()
    }

    fn idle(&mut self) {
        self.dw.idle();
    }

    fn idle_after_ms(&self) -> Option<u32> {
        self.dw.is_live().then_some(3000)
    }

    fn name(&self) -> String {
        let state = if self.dw.is_live() {
            "live"
        } else {
            "not loaded"
        };
        format!("auto (GDI, DirectWrite for emoji: {state})")
    }
}

/// A band of the window: where it is and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
}

/// The text column: its left edge and its width.
pub fn column(width: i32, scale: f32) -> (f32, f32) {
    let room = (width as f32 - (BAR + 2.0 * MARGIN) * scale).max(120.0);
    let w = room.min(COLUMN * scale);
    let x = ((width as f32 - BAR * scale - w) / 2.0).max(MARGIN * scale);
    (x, w)
}

/// The thumb's height, or none when everything fits.
pub fn thumb_size(total: f32, view_h: f32, scale: f32) -> Option<f32> {
    (total > view_h).then(|| (view_h * view_h / total).max(24.0 * scale))
}

/// Where the preview is in its window, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Place {
    /// A window's whole client area.
    pub fn whole(w: i32, h: i32) -> Self {
        Self { x: 0, y: 0, w, h }
    }
}

/// Lays out what is in view and paints it onto `hdc`, in `place`. The text is
/// read from `source`, which the caller keeps.
pub fn paint(
    surface: &mut dyn Surface,
    doc: &mut Doc,
    source: &mut dyn TextSource,
    hdc: HDC,
    place: Place,
    scale: f32,
) {
    let Place {
        x: left_edge,
        y: top_edge,
        w,
        h,
    } = place;
    let (left, column_w) = column(w, scale);
    let view_h = h as f32;
    doc.set_width(column_w, scale);
    doc.set_view_height(view_h);
    doc.settle(surface, source, view_h);
    let shown = doc.visible(surface, source, view_h);
    let (total, at) = doc.extent();
    let thumb = thumb_size(total, view_h, scale).map(|size| (at / (total - view_h).max(1.0), size));
    let theme = *doc.theme();

    // Painted in bands a few lines high, so no buffer grows with the window.
    let band_h = (BAND * scale).round() as i32;
    for band_top in (0..h).step_by(band_h as usize) {
        // The last band stops at the bottom of the place.
        let band = Band {
            left: left_edge,
            top: top_edge + band_top,
            w,
            h: band_h.min(h - band_top),
        };
        surface.begin(hdc, band, theme.bg);
        let (top, bottom) = (band_top as f32, (band_top + band.h) as f32);
        let mut late = Vec::new();
        for &(i, seg_y) in &shown {
            let selected = doc.selected_in(i);
            let Some(layout) = doc.layout_of(i) else {
                continue;
            };
            let painter = BandPainter {
                left,
                dy: seg_y - top,
                theme: &theme,
                selected,
            };
            // The band in this segment's own coordinates.
            let pictures = painter.items(surface, layout, top - seg_y, bottom - seg_y);
            for (src, x, y, w, h) in pictures {
                match surface.band_dc() {
                    Some(dc) => doc.pictures.draw(dc, &src, (x, y, w, h)),
                    None => late.push((src, x + left_edge, y + band.top, w, h)),
                }
            }
        }
        if let Some((fraction, size)) = thumb {
            let bar = BAR * scale;
            let at = (view_h - size) * fraction.clamp(0.0, 1.0) - top;
            let rect = Rect::new(w as f32 - bar + 3.0 * scale, at, bar - 6.0 * scale, size);
            surface.fill(rect, 4.0 * scale, theme.thumb);
        }
        surface.end(hdc, left_edge, band.top);
        if !late.is_empty() {
            draw_late(hdc, doc, band, &late);
        }
    }
    doc.pictures.drop_unused();
}

/// Draws the pictures of a surface that has no DC of its own, onto the
/// window's, clipped to their band as the rest of it is: a picture scrolled
/// partly out of the preview would otherwise cover what is around it (the
/// tabs, the status bar, the editor).
fn draw_late(hdc: HDC, doc: &mut Doc, band: Band, late: &[PictureAt]) {
    // SAFETY: the caller's paint DC, its clip restored below.
    let saved = unsafe { SaveDC(hdc) };
    // SAFETY: the same DC.
    unsafe {
        IntersectClipRect(
            hdc,
            band.left,
            band.top,
            band.left + band.w,
            band.top + band.h,
        )
    };
    for (src, x, y, w, h) in late {
        doc.pictures.draw(hdc, src, (*x, *y, *w, *h));
    }
    // SAFETY: the state saved above.
    let _ = unsafe { RestoreDC(hdc, saved) };
}

/// What the items of one segment are painted into a band with.
struct BandPainter<'a> {
    /// The column's left edge.
    left: f32,
    /// The segment's top, in the band's coordinates.
    dy: f32,
    theme: &'a Theme,
    selected: Option<std::ops::Range<u32>>,
}

/// A picture to draw: its address and its rectangle in the band.
type PictureAt = (String, i32, i32, i32, i32);

impl BandPainter<'_> {
    /// Draws what of `layout` lies between `from` and `to`; the pictures are
    /// returned, for they need the document's store.
    fn items(
        &self,
        surface: &mut dyn Surface,
        layout: &Layout,
        from: f32,
        to: f32,
    ) -> Vec<PictureAt> {
        let mut pictures = Vec::new();
        let first = layout.blocks.partition_point(|b| b.bottom < from);
        for block in &layout.blocks[first..] {
            if block.top > to {
                break;
            }
            for item in &layout.items[block.first..block.end] {
                if item.bottom() < from {
                    continue;
                }
                match item {
                    Item::Text(run) => self.run(surface, run),
                    Item::Fill {
                        x,
                        y,
                        w,
                        h,
                        radius,
                        color,
                    } => {
                        let rect = Rect::new(self.left + x, y + self.dy, *w, *h);
                        surface.fill(rect, *radius, *color);
                    }
                    Item::Picture {
                        x, y, w, h, src, ..
                    } => pictures.push((
                        src.clone(),
                        (self.left + x).round() as i32,
                        (y + self.dy).round() as i32,
                        w.round() as i32,
                        h.round() as i32,
                    )),
                }
            }
        }
        pictures
    }

    /// A run of text, the selection behind it.
    fn run(&self, surface: &mut dyn Surface, run: &TextRun) {
        let rect = Rect::new(self.left + run.x, run.y + self.dy, run.w, run.h);
        let covered = self.selected.as_ref().and_then(|s| select::covered(run, s));
        if let Some(covered) = covered {
            let from = surface.text_width(&run.text[..covered.start], run.font, run.size);
            let mut width = if run.text.is_empty() {
                run.size * 0.5
            } else {
                surface.text_width(&run.text[..covered.end], run.font, run.size) - from
            };
            // A selection that goes on takes the space after the run with it,
            // so that a selected line has no holes.
            let ends = run.map.last().map_or(0, |p| p.src + p.len);
            if covered.end == run.text.len() && self.selected.as_ref().is_some_and(|s| s.end > ends)
            {
                width += surface.text_width(" ", run.font, run.size);
            }
            let mark = Rect::new(rect.x + from, rect.y, width, rect.h);
            surface.fill(mark, 0.0, self.theme.selection);
        }
        // Room to spare: words measured apart can come short of the run drawn
        // whole, and a box a pixel short gets an ellipsis.
        let room = Rect::new(rect.x, rect.y, rect.w + run.size, rect.h);
        surface.text(room, &run.text, run.font, run.size, run.color);
    }
}
