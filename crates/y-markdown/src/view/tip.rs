//! The tooltip that says where the link under the pointer goes, and the link
//! under a point for a host's "Copy link".
//!
//! The address is shown as the document has it; nothing is fetched. The view
//! draws the tooltip itself, inside its own place, and shows it without delay
//! so that it needs no timer of the host's.

use windows::Win32::Graphics::Gdi::{ExcludeClipRect, HDC, RestoreDC, SaveDC};
use y_core::paint::{Font, Rect};

use super::{Ctx, View};
use crate::render::{self, Band, Place, Surface};
use crate::theme::Theme;

/// At 100%: the text's size, the space around it, how far under the pointer
/// the box hangs, the widest it gets.
const SIZE: f32 = 13.0;
const PADDING: f32 = 6.0;
const DROP: f32 = 22.0;
const WIDEST: f32 = 560.0;

/// A tooltip being shown.
pub(super) struct Tip {
    url: String,
    /// Where the pointer was when it came onto the link: the box stays there
    /// while the pointer moves along it.
    at: (i32, i32),
    /// The view as it was then: once it has scrolled or been resized, the
    /// link is no longer there.
    anchor: (usize, f32),
    place: Place,
}

/// A line of text in a box to draw, in the window's pixels.
pub(super) struct Boxed {
    pub band: Band,
    pub text: String,
    pub size: f32,
    pub padding: f32,
}

impl View {
    /// The address of the link at (`x`, `y`) of the window, as written.
    pub fn link_at(&mut self, ctx: &mut Ctx, x: i32, y: i32) -> Option<String> {
        if !self.contains(x, y) || self.on_scrollbar(x) {
            return None;
        }
        self.hit(ctx, x, y)?.link
    }

    /// The pointer moved, nothing held. `true` if the tooltip came, went or
    /// changed, and the view is to be painted again.
    pub fn hover(&mut self, ctx: &mut Ctx, x: i32, y: i32) -> bool {
        let covered = self.dragging() || self.lightbox.is_some();
        let url = if covered {
            None
        } else {
            self.link_at(ctx, x, y)
        };
        let shown = self
            .tip
            .as_ref()
            .filter(|t| self.still_holds(t))
            .map(|t| &t.url);
        if shown == url.as_ref() {
            return false;
        }
        self.tip = url.map(|url| Tip {
            url,
            at: (x, y),
            anchor: self.doc.anchor(),
            place: self.place,
        });
        true
    }

    /// The pointer left the view, or something covers it. `true` if there was
    /// a tooltip to take away.
    pub fn leave(&mut self) -> bool {
        self.tip.take().is_some()
    }

    fn still_holds(&self, tip: &Tip) -> bool {
        tip.anchor == self.doc.anchor() && tip.place == self.place
    }

    /// Paints the page, and over it the tooltip if there is one. The page is
    /// kept off the tooltip's rectangle, so that it does not flicker.
    pub(super) fn paint_with_tip(&mut self, ctx: &mut Ctx, hdc: HDC) {
        if self.tip.as_ref().is_some_and(|t| !self.still_holds(t)) {
            self.tip = None;
        }
        let boxed = self
            .tip
            .as_ref()
            .map(|tip| self.boxed(&mut *ctx.surface, tip));
        // SAFETY: the DC is the caller's; what is saved is restored below.
        let saved = boxed.as_ref().map(|b| unsafe {
            let saved = SaveDC(hdc);
            let Band { left, top, w, h } = b.band;
            ExcludeClipRect(hdc, left, top, left + w, top + h);
            saved
        });
        let (surface, source) = (&mut *ctx.surface, &mut *ctx.source);
        render::paint(surface, &mut self.doc, source, hdc, self.place, self.scale);
        if let Some(saved) = saved {
            // SAFETY: the state saved above.
            let _ = unsafe { RestoreDC(hdc, saved) };
        }
        if let Some(boxed) = boxed {
            draw(surface, hdc, self.doc.theme(), &boxed);
        }
    }

    /// Where the tooltip goes: under the pointer, above it when there is no
    /// room below, and always inside the view.
    fn boxed(&self, surface: &mut dyn Surface, tip: &Tip) -> Boxed {
        let size = SIZE * self.scale;
        let padding = (PADDING * self.scale).round();
        let p = self.place;
        let widest = (WIDEST * self.scale)
            .min(p.w as f32 - 2.0 * padding)
            .max(size * 4.0);
        let text = shortened(&tip.url, widest - 2.0 * padding, |s| {
            surface.text_width(s, Font::Ui, size)
        });
        let width = surface.text_width(&text, Font::Ui, size);
        let w = (width + 2.0 * padding).ceil() as i32 + 2;
        let h = (size * 1.4 + padding).ceil() as i32;
        let below = tip.at.1 + (DROP * self.scale) as i32;
        let top = if below + h <= p.y + p.h {
            below
        } else {
            tip.at.1 - h - padding as i32
        };
        Boxed {
            band: Band {
                left: tip.at.0.min(p.x + p.w - w).max(p.x),
                top: top.max(p.y),
                w,
                h,
            },
            text,
            size,
            padding,
        }
    }
}

pub(super) fn draw(surface: &mut dyn Surface, hdc: HDC, theme: &Theme, boxed: &Boxed) {
    let band = boxed.band;
    let (w, h) = (band.w as f32, band.h as f32);
    surface.begin(hdc, band, theme.block_bg);
    for edge in [
        Rect::new(0.0, 0.0, w, 1.0),
        Rect::new(0.0, h - 1.0, w, 1.0),
        Rect::new(0.0, 0.0, 1.0, h),
        Rect::new(w - 1.0, 0.0, 1.0, h),
    ] {
        surface.fill(edge, 0.0, theme.border);
    }
    // Room to spare, as for the page's runs: a box a pixel short gets an
    // ellipsis.
    let text = Rect::new(boxed.padding, 0.0, w - boxed.padding + boxed.size, h);
    surface.text(text, &boxed.text, Font::Ui, boxed.size, theme.text);
    surface.end(hdc, band.left, band.top);
}

/// `url` cut in its middle until `width_of` says it fits in `room`: where it
/// leads and how it ends are what tell links apart.
fn shortened(url: &str, room: f32, mut width_of: impl FnMut(&str) -> f32) -> String {
    if width_of(url) <= room {
        return url.to_string();
    }
    let chars: Vec<char> = url.chars().collect();
    let cut = |kept: usize| {
        let head = kept - kept / 3;
        let mut text: String = chars[..head].iter().collect();
        text.push('…');
        text.extend(&chars[chars.len() - kept / 3..]);
        text
    };
    // The most characters that fit, by halving.
    let (mut fits, mut over) = (0, chars.len());
    while over - fits > 1 {
        let middle = (fits + over) / 2;
        if width_of(&cut(middle)) <= room {
            fits = middle;
        } else {
            over = middle;
        }
    }
    cut(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character one pixel wide.
    fn count(s: &str) -> f32 {
        s.chars().count() as f32
    }

    #[test]
    fn a_short_address_is_shown_whole() {
        assert_eq!(
            shortened("https://a.example", 40.0, count),
            "https://a.example"
        );
    }

    #[test]
    fn a_long_address_keeps_its_start_and_end() {
        let short = shortened(
            "https://example.com/a/very/long/path/page.html",
            20.0,
            count,
        );
        assert_eq!(count(&short), 20.0);
        assert!(short.starts_with("https://exam"));
        assert!(short.ends_with(".html"));
    }

    #[test]
    fn no_room_at_all_leaves_the_mark() {
        assert_eq!(shortened("https://example.com", 0.0, count), "…");
    }
}
