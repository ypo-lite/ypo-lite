//! The preview as a control, as `y_textedit::TextEdit` is for the editor: a host
//! gives it a place in its window, the mouse and the keys; it paints, scrolls,
//! selects, shows where a link goes and says which link was clicked.
//!
//! The host keeps the window, the clipboard, the timers, the mouse capture
//! and what opening a link means. The renderer and the text are lent at each
//! call ([`Ctx`]): one renderer serves every view.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_NEXT, VK_PRIOR, VK_UP,
};
use y_text::TextSource;

use crate::doc::Doc;
use crate::render::{self, BAR, Place, Surface};

mod hit;
mod lightbox;
mod tip;

/// A line scrolled by an arrow, and by a notch of the wheel, at 100%.
const LINE_STEP: f32 = 48.0;
const WHEEL_STEP: f32 = 80.0;
/// A page is this much of the view.
const PAGE_STEP: f32 = 0.9;
/// A press that moves no further than this is a click, at 100%.
const CLICK_SLOP: f32 = 4.0;

/// What a view needs to measure, paint and read, lent for one call.
pub struct Ctx<'a> {
    pub surface: &'a mut dyn Surface,
    pub source: &'a mut dyn TextSource,
}

/// The pointer the host shows over the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Arrow,
    Text,
    Hand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    None,
    Thumb,
    /// Selecting from this source byte.
    Text(u64),
    /// Pressed on a picture, to see it larger.
    Picture,
}

/// A press that may turn out to be a click on a link or a picture.
struct Press {
    target: Target,
    at: (i32, i32),
}

enum Target {
    Link(String),
    Picture(String),
}

/// One document's preview: what is shown, where, and what is selected.
pub struct View {
    doc: Doc,
    place: Place,
    scale: f32,
    drag: Drag,
    press: Option<Press>,
    /// The last press: when and where, to tell a double click.
    clicked: Option<(Instant, i32, i32)>,
    tip: Option<tip::Tip>,
    lightbox: Option<lightbox::Lightbox>,
}

impl View {
    /// Gives back what was laid out and decoded, made again when painted. The
    /// place and the selection stay.
    pub fn release(&mut self) {
        self.doc.release();
        self.tip = None;
    }

    pub fn new(source: &mut dyn TextSource) -> Self {
        Self {
            doc: Doc::new(source),
            place: Place::whole(1, 1),
            scale: 1.0,
            drag: Drag::None,
            press: None,
            clicked: None,
            tip: None,
            lightbox: None,
        }
    }

    /// The document, for its theme, base folder, selection and figures.
    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    pub fn doc_mut(&mut self) -> &mut Doc {
        &mut self.doc
    }

    /// Where the view is in the window, and at what scale. `paint` sets it
    /// too; input is read against the last one.
    pub fn set_place(&mut self, place: Place, scale: f32) {
        self.place = place;
        self.scale = scale;
        let width = render::column(place.w, scale).1;
        self.doc.set_width(width, scale);
        self.doc.set_view_height(place.h as f32);
    }

    pub fn paint(&mut self, ctx: &mut Ctx, hdc: HDC, place: Place, scale: f32) {
        self.set_place(place, scale);
        self.paint_with_tip(ctx, hdc);
    }

    /// Takes the text's changes in; says whether to repaint.
    pub fn sync(&mut self, ctx: &mut Ctx) -> bool {
        let changed = self.doc.sync(ctx.source);
        if changed {
            self.tip = None;
            self.lightbox = None;
        }
        changed
    }

    /// Puts the line that shows source byte `byte` at the top.
    pub fn seek_byte(&mut self, ctx: &mut Ctx, byte: u64) {
        self.doc
            .seek_byte(&mut *ctx.surface, ctx.source, byte, self.place.h as f32);
    }

    /// Whether (`x`, `y`) of the window is in the view.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let p = self.place;
        x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h
    }

    /// The mouse is held: the host keeps it captured and sends the moves.
    pub fn dragging(&self) -> bool {
        self.drag != Drag::None || self.picture_held()
    }

    /// The host lost the capture.
    pub fn let_go(&mut self) {
        self.drop_grab();
        self.drag = Drag::None;
        self.press = None;
    }

    fn on_scrollbar(&self, x: i32) -> bool {
        x as f32 >= (self.place.x + self.place.w) as f32 - BAR * self.scale
    }

    /// The left button went down in the view.
    pub fn mouse_down(&mut self, ctx: &mut Ctx, x: i32, y: i32, shift: bool) {
        self.tip = None;
        if self.lightbox.is_some() {
            self.grab_picture(x, y);
            return;
        }
        if self.on_scrollbar(x) {
            self.drag = Drag::Thumb;
            self.drag_thumb(ctx, y);
            return;
        }
        // A picture that is not a link opens larger.
        if self.link_at(ctx, x, y).is_none()
            && let Some(src) = self.picture_at(ctx, x, y)
        {
            self.press = Some(Press {
                target: Target::Picture(src),
                at: (x, y),
            });
            self.drag = Drag::Picture;
            return;
        }
        let Some(hit) = self.hit(ctx, x, y) else {
            return;
        };
        let now = Instant::now();
        let double = self.clicked.is_some_and(|(then, at_x, at_y)| {
            let slop = (CLICK_SLOP * self.scale) as i32;
            now - then <= Duration::from_millis(u64::from(y_core::window::double_click_ms()))
                && (x - at_x).abs() <= slop
                && (y - at_y).abs() <= slop
        });
        self.clicked = Some((now, x, y));
        if double {
            self.doc.select(hit.word.start, hit.word.end);
            self.press = None;
            return;
        }
        // Shift grows the selection from its far end.
        let from = match self.doc.selection() {
            Some(s) if shift && hit.byte < s.start => s.end,
            Some(s) if shift => s.start,
            _ => hit.byte,
        };
        self.doc.select(from, hit.byte);
        self.press = hit.link.map(|link| Press {
            target: Target::Link(link),
            at: (x, y),
        });
        self.drag = Drag::Text(from);
    }

    /// The pointer moved while held.
    pub fn drag_to(&mut self, ctx: &mut Ctx, x: i32, y: i32) {
        if self.lightbox.is_some() {
            self.drag_picture(x, y);
            return;
        }
        match self.drag {
            Drag::None => {}
            Drag::Picture => {
                let slop = (CLICK_SLOP * self.scale) as i32;
                if self
                    .press
                    .as_ref()
                    .is_some_and(|p| (x - p.at.0).abs() > slop || (y - p.at.1).abs() > slop)
                {
                    self.press = None;
                }
            }
            Drag::Thumb => self.drag_thumb(ctx, y),
            Drag::Text(from) => {
                let slop = (CLICK_SLOP * self.scale) as i32;
                if self
                    .press
                    .as_ref()
                    .is_some_and(|p| (x - p.at.0).abs() <= slop && (y - p.at.1).abs() <= slop)
                {
                    return;
                }
                self.press = None;
                let (top, bottom) = (self.place.y, self.place.y + self.place.h);
                if y < top {
                    self.scroll_by(ctx, (y - top) as f32);
                } else if y >= bottom {
                    self.scroll_by(ctx, (y - bottom) as f32);
                }
                if let Some(hit) = self.hit(ctx, x, y.min(bottom - 1).max(top)) {
                    self.doc.select(from, hit.byte);
                }
            }
        }
    }

    /// The left button went up. A link that was clicked is returned, for the
    /// host to open; one inside the document is followed here, and a picture
    /// clicked is shown larger.
    pub fn mouse_up(&mut self, ctx: &mut Ctx) -> Option<String> {
        if self.lightbox.is_some() {
            self.release_picture();
            return None;
        }
        self.drag = Drag::None;
        let link = match self.press.take()?.target {
            Target::Link(link) => link,
            Target::Picture(src) => {
                self.enlarge(&src);
                return None;
            }
        };
        match link.strip_prefix('#') {
            Some(slug) => {
                let h = self.place.h as f32;
                self.doc.seek_anchor(&mut *ctx.surface, ctx.source, slug, h);
                None
            }
            None => Some(link),
        }
    }

    pub fn pointer(&mut self, ctx: &mut Ctx, x: i32, y: i32) -> Pointer {
        if self.lightbox.is_some() {
            return self.picture_pointer(x, y);
        }
        if self.picture_at(ctx, x, y).is_some() {
            return Pointer::Hand;
        }
        if self.on_scrollbar(x) {
            return Pointer::Arrow;
        }
        match self.hit(ctx, x, y) {
            Some(hit) if hit.link.is_some() => Pointer::Hand,
            Some(hit) if hit.over_text => Pointer::Text,
            _ => Pointer::Arrow,
        }
    }

    /// Scrolls by `dy` pixels; says whether the view moved.
    pub fn scroll_by(&mut self, ctx: &mut Ctx, dy: f32) -> bool {
        let before = self.doc.anchor();
        self.doc
            .scroll_by(&mut *ctx.surface, ctx.source, dy, self.place.h as f32);
        self.doc.anchor() != before
    }

    /// The wheel turned by `delta` (120 per notch).
    pub fn wheel(&mut self, ctx: &mut Ctx, delta: i16) -> bool {
        if self.lightbox.is_some() {
            return self.wheel_picture(delta);
        }
        self.scroll_by(ctx, -f32::from(delta) / 120.0 * WHEEL_STEP * self.scale)
    }

    /// The scrolling keys, Ctrl+A and Escape. `true` if the key was used.
    /// Copying is the host's: it owns the clipboard. Over an enlarged picture
    /// every key is used, and Escape closes it.
    pub fn key(&mut self, ctx: &mut Ctx, vk: u16, ctrl: bool) -> bool {
        if self.lightbox.is_some() {
            if vk == VK_ESCAPE.0 {
                self.lightbox = None;
            }
            return true;
        }
        let page = self.place.h as f32 * PAGE_STEP;
        let line = LINE_STEP * self.scale;
        match vk {
            k if ctrl && k == u16::from(b'A') => self.doc.select_all(),
            k if k == VK_ESCAPE.0 && self.doc.selection().is_some() => self.doc.select(0, 0),
            k if k == VK_UP.0 => return self.consume(ctx, -line),
            k if k == VK_DOWN.0 => return self.consume(ctx, line),
            k if k == VK_PRIOR.0 => return self.consume(ctx, -page),
            k if k == VK_NEXT.0 => return self.consume(ctx, page),
            k if k == VK_HOME.0 => self.doc.home(),
            k if k == VK_END.0 => {
                let h = self.place.h as f32;
                self.doc.end(&mut *ctx.surface, ctx.source, h);
            }
            _ => return false,
        }
        true
    }

    fn consume(&mut self, ctx: &mut Ctx, dy: f32) -> bool {
        self.scroll_by(ctx, dy);
        true
    }

    /// The selected text as shown.
    pub fn selected_text(&mut self, ctx: &mut Ctx) -> Option<String> {
        self.doc.selected_text(&mut *ctx.surface, ctx.source)
    }

    /// The selection as Markdown.
    pub fn selected_source(&mut self, ctx: &mut Ctx) -> Option<String> {
        self.doc.selected_source(&mut *ctx.surface, ctx.source)
    }

    /// Moves the thumb so that its middle is under the mouse at `y`.
    fn drag_thumb(&mut self, ctx: &mut Ctx, y: i32) {
        let view_h = self.place.h as f32;
        let (total, _) = self.doc.extent();
        if let Some(size) = render::thumb_size(total, view_h, self.scale) {
            let fraction = ((y - self.place.y) as f32 - size / 2.0) / (view_h - size).max(1.0);
            self.doc
                .seek(&mut *ctx.surface, ctx.source, fraction, view_h);
        }
    }
}
