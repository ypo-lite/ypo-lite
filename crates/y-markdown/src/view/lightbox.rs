//! A picture seen larger, over whatever area the host gives (its window): it
//! opens fitted, a click shows it at its own pixels and fits it again, a drag
//! moves around it, and a click beside it or Escape closes it.
//!
//! While it is open the view takes the mouse, the wheel and the keys for it.
//! The picture is decoded for it alone and given back when it closes.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_OVER, AlphaBlend, BLENDFUNCTION, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, FillRect, HDC, IntersectClipRect, RestoreDC, SaveDC, SelectObject,
};
use y_core::paint::{Font, colorref};

use super::tip::{self, Boxed};
use super::{CLICK_SLOP, Ctx, Pointer, View, WHEEL_STEP};
use crate::layout::Pictures;
use crate::picture::Held;
use crate::render::{Band, Place};

/// Left around a fitted picture, and above the caption, at 100%.
const MARGIN: f32 = 32.0;
/// How dark what is behind gets, of 255.
const DIM: u8 = 200;
const CAPTION_SIZE: f32 = 13.0;

/// The picture being looked at.
pub(super) struct Lightbox {
    src: String,
    natural: (u32, u32),
    /// Shown at its own pixels rather than fitted.
    actual: bool,
    /// How far the picture is moved from the middle of the area.
    pan: (i32, i32),
    /// Where the overlay is, as last painted.
    area: Place,
    held: Option<Held>,
    grab: Option<Grab>,
}

/// The button held on the overlay.
struct Grab {
    at: (i32, i32),
    pan: (i32, i32),
    moved: bool,
}

/// The size a picture of `natural` pixels is shown at in `area`, and whether
/// it can be shown larger than that.
fn shown_size(natural: (u32, u32), area: Place, scale: f32, actual: bool) -> ((i32, i32), bool) {
    let (nw, nh) = (natural.0.max(1) as f32, natural.1.max(1) as f32);
    let margin = 2.0 * MARGIN * scale;
    let (room_w, room_h) = (
        (area.w as f32 - margin).max(1.0),
        (area.h as f32 - margin).max(1.0),
    );
    // Never larger than the page would show it.
    let fit = scale.min(room_w / nw).min(room_h / nh);
    let zoomable = fit < 1.0;
    let factor = if actual && zoomable { 1.0 } else { fit };
    let side = |n: f32| (n * factor).round().max(1.0) as i32;
    ((side(nw), side(nh)), zoomable)
}

/// The picture's left or top edge on one axis: in the middle when it fits,
/// else moved by `pan`, without leaving a gap at either end.
fn edge(start: i32, length: i32, size: i32, pan: i32) -> i32 {
    let middle = start + (length - size) / 2;
    if size <= length {
        middle
    } else {
        (middle + pan).clamp(start + length - size, start)
    }
}

impl Lightbox {
    fn rect(&self, scale: f32) -> Place {
        let ((w, h), _) = shown_size(self.natural, self.area, scale, self.actual);
        let a = self.area;
        Place {
            x: edge(a.x, a.w, w, self.pan.0),
            y: edge(a.y, a.h, h, self.pan.1),
            w,
            h,
        }
    }

    fn zoomable(&self, scale: f32) -> bool {
        shown_size(self.natural, self.area, scale, false).1
    }

    /// Moves the picture, keeping `pan` within what moves it.
    fn pan_to(&mut self, pan: (i32, i32), scale: f32) {
        self.pan = pan;
        let shown = self.rect(scale);
        let a = self.area;
        self.pan = (
            shown.x - (a.x + (a.w - shown.w) / 2),
            shown.y - (a.y + (a.h - shown.h) / 2),
        );
    }

    /// Between fitted and actual size, the point (`x`, `y`) of the picture
    /// staying under the pointer.
    fn toggle(&mut self, (x, y): (i32, i32), scale: f32) {
        let before = self.rect(scale);
        let along = |at: i32, from: i32, size: i32| (at - from) as f32 / size.max(1) as f32;
        let (fx, fy) = (along(x, before.x, before.w), along(y, before.y, before.h));
        self.actual = !self.actual;
        let ((w, h), _) = shown_size(self.natural, self.area, scale, self.actual);
        let a = self.area;
        let left = x - (fx * w as f32) as i32;
        let top = y - (fy * h as f32) as i32;
        self.pan_to(
            (left - (a.x + (a.w - w) / 2), top - (a.y + (a.h - h) / 2)),
            scale,
        );
    }
}

fn holds(p: Place, x: i32, y: i32) -> bool {
    x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h
}

impl View {
    /// Shows the picture `src` of the page larger. `false` if it cannot be.
    pub fn enlarge(&mut self, src: &str) -> bool {
        let Some(natural) = self.doc.pictures.picture_size(src) else {
            return false;
        };
        self.tip = None;
        self.lightbox = Some(Lightbox {
            src: src.to_string(),
            natural,
            actual: false,
            pan: (0, 0),
            area: self.place,
            held: None,
            grab: None,
        });
        true
    }

    /// The picture shown larger, if one is.
    pub fn enlarged(&self) -> Option<&str> {
        self.lightbox.as_ref().map(|l| l.src.as_str())
    }

    /// Closes the enlarged picture. `true` if one was open.
    pub fn close_picture(&mut self) -> bool {
        self.lightbox.take().is_some()
    }

    /// The pixels of the picture `src`, to copy: its width, its height and
    /// its rows from the top, premultiplied BGRA.
    pub fn picture_pixels(&mut self, src: &str) -> Option<(u32, u32, Vec<u8>)> {
        self.doc.pictures.pixels(src)
    }

    /// The picture `src` as the PNG file it is, if it is one: what a copy
    /// takes to lose nothing.
    pub fn picture_png(&self, src: &str) -> Option<Vec<u8>> {
        self.doc.pictures.png(src)
    }

    /// Paints the enlarged picture, if one is open, over `area` of `hdc`,
    /// which holds what is behind it. The host paints both into a buffer, or
    /// the dimming would flicker.
    pub fn paint_picture(&mut self, ctx: &mut Ctx, hdc: HDC, area: Place) {
        let scale = self.scale;
        let Some(lightbox) = self.lightbox.as_mut() else {
            return;
        };
        lightbox.area = area;
        let shown = lightbox.rect(scale);
        if lightbox
            .held
            .as_ref()
            .is_none_or(|h| h.asked() != (shown.w, shown.h))
        {
            lightbox.held = self.doc.pictures.load(&lightbox.src, (shown.w, shown.h));
        }
        // SAFETY: the DC is the caller's; what is saved is restored below.
        let saved = unsafe {
            let saved = SaveDC(hdc);
            IntersectClipRect(hdc, area.x, area.y, area.x + area.w, area.y + area.h);
            saved
        };
        dim(hdc, area);
        // A transparent picture is seen on the page's background.
        fill(hdc, shown, colorref(self.doc.theme().bg));
        if let Some(held) = &lightbox.held {
            held.draw(hdc, shown.x, shown.y);
        }
        let caption = caption(lightbox, shown, scale, &mut |s, size| {
            ctx.surface.text_width(s, Font::Ui, size)
        });
        tip::draw(&mut *ctx.surface, hdc, self.doc.theme(), &caption);
        // SAFETY: the state saved above.
        let _ = unsafe { RestoreDC(hdc, saved) };
    }

    pub(super) fn grab_picture(&mut self, x: i32, y: i32) {
        if let Some(l) = self.lightbox.as_mut() {
            l.grab = Some(Grab {
                at: (x, y),
                pan: l.pan,
                moved: false,
            });
        }
    }

    pub(super) fn drag_picture(&mut self, x: i32, y: i32) {
        let scale = self.scale;
        let Some(l) = self.lightbox.as_mut() else {
            return;
        };
        let Some(grab) = l.grab.as_mut() else {
            return;
        };
        let (dx, dy) = (x - grab.at.0, y - grab.at.1);
        let slop = (CLICK_SLOP * scale) as i32;
        grab.moved |= dx.abs() > slop || dy.abs() > slop;
        if grab.moved {
            let pan = (grab.pan.0 + dx, grab.pan.1 + dy);
            l.pan_to(pan, scale);
        }
    }

    /// The button went up: a press that did not move is a click.
    pub(super) fn release_picture(&mut self) {
        let scale = self.scale;
        let Some(l) = self.lightbox.as_mut() else {
            return;
        };
        let Some(grab) = l.grab.take().filter(|g| !g.moved) else {
            return;
        };
        let (x, y) = grab.at;
        if holds(l.rect(scale), x, y) && l.zoomable(scale) {
            l.toggle(grab.at, scale);
        } else {
            self.lightbox = None;
        }
    }

    pub(super) fn picture_held(&self) -> bool {
        self.lightbox.as_ref().is_some_and(|l| l.grab.is_some())
    }

    pub(super) fn drop_grab(&mut self) {
        if let Some(l) = self.lightbox.as_mut() {
            l.grab = None;
        }
    }

    pub(super) fn picture_pointer(&self, x: i32, y: i32) -> Pointer {
        match &self.lightbox {
            Some(l) if l.zoomable(self.scale) && holds(l.rect(self.scale), x, y) => Pointer::Hand,
            _ => Pointer::Arrow,
        }
    }

    pub(super) fn wheel_picture(&mut self, delta: i16) -> bool {
        let scale = self.scale;
        let Some(l) = self.lightbox.as_mut() else {
            return false;
        };
        let before = l.pan;
        let by = (f32::from(delta) / 120.0 * WHEEL_STEP * scale) as i32;
        l.pan_to((l.pan.0, l.pan.1 + by), scale);
        l.pan != before
    }
}

/// The line at the bottom: what the picture is and what a click does.
fn caption(
    l: &Lightbox,
    shown: Place,
    scale: f32,
    width_of: &mut dyn FnMut(&str, f32) -> f32,
) -> Boxed {
    let size = CAPTION_SIZE * scale;
    let padding = (8.0 * scale).round();
    let name = l.src.rsplit(['/', '\\']).next().unwrap_or(&l.src);
    let (w, h) = l.natural;
    let percent = (f64::from(shown.w) * 100.0 / f64::from(w.max(1))).round();
    let click = match (l.zoomable(scale), l.actual) {
        (false, _) => "",
        (true, false) => "Click: actual size    ",
        (true, true) => "Click: fit    Drag: move    ",
    };
    let text = format!("{name}    {w} × {h}    {percent}%    {click}Esc: close");
    let box_w = (width_of(&text, size) + 2.0 * padding).ceil() as i32 + 2;
    let box_h = (size * 1.4 + padding).ceil() as i32;
    let a = l.area;
    Boxed {
        band: Band {
            left: (a.x + (a.w - box_w) / 2).max(a.x),
            top: a.y + a.h - box_h - (4.0 * scale) as i32,
            w: box_w.min(a.w),
            h: box_h,
        },
        text,
        size,
        padding,
    }
}

fn fill(hdc: HDC, place: Place, color: COLORREF) {
    let rect = RECT {
        left: place.x,
        top: place.y,
        right: place.x + place.w,
        bottom: place.y + place.h,
    };
    // SAFETY: a brush of ours, freed here, on the caller's DC.
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, &rect, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// Darkens what `hdc` shows in `area`.
fn dim(hdc: HDC, area: Place) {
    let blending = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: DIM,
        AlphaFormat: 0,
    };
    // SAFETY: a memory DC of ours, whose one black pixel is stretched over the
    // area, and freed here.
    unsafe {
        let dc = CreateCompatibleDC(Some(hdc));
        let pixel = windows::Win32::Graphics::Gdi::CreateCompatibleBitmap(hdc, 1, 1);
        let old = SelectObject(dc, pixel.into());
        fill(dc, Place::whole(1, 1), COLORREF(0));
        let _ = AlphaBlend(
            hdc, area.x, area.y, area.w, area.h, dc, 0, 0, 1, 1, blending,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(pixel.into());
        let _ = DeleteDC(dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Place = Place {
        x: 0,
        y: 40,
        w: 864,
        h: 664,
    };

    #[test]
    fn a_large_picture_is_fitted_then_shown_at_its_pixels() {
        assert_eq!(
            shown_size((1600, 800), AREA, 1.0, false),
            ((800, 400), true)
        );
        assert_eq!(
            shown_size((1600, 800), AREA, 1.0, true),
            ((1600, 800), true)
        );
    }

    #[test]
    fn a_small_picture_is_not_enlarged() {
        assert_eq!(shown_size((100, 50), AREA, 1.0, false), ((100, 50), false));
        assert_eq!(shown_size((100, 50), AREA, 1.0, true), ((100, 50), false));
    }

    #[test]
    fn moving_leaves_no_gap_at_an_end() {
        assert_eq!(edge(0, 800, 400, 999), 200);
        assert_eq!(edge(0, 800, 1600, 9999), 0);
        assert_eq!(edge(0, 800, 1600, -9999), -800);
        assert_eq!(edge(0, 800, 1600, 0), -400);
    }
}
