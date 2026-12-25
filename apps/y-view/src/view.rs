//! Where a picture goes in the window, and which part of it is wanted. Sizes
//! are in screen pixels, so that 100 % is one picture pixel per screen pixel
//! whatever the DPI.

/// The smallest and largest zooms.
pub const LIMITS: (f64, f64) = (0.02, 32.0);
/// How much of the visible size is decoded beyond each of its sides, so that
/// a short pan finds the pixels there.
const MARGIN: u32 = 6;

/// The size `natural` is shown at in `room`: as large as fits, never larger
/// than itself.
pub fn fitted(natural: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let factor = Mode::Fit.scale(natural, room);
    let side = |n: u32| ((f64::from(n) * factor).round() as u32).max(1);
    (side(natural.0), side(natural.1))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    /// The whole picture, never enlarged: how one is first shown.
    #[default]
    Fit,
    /// The whole picture as large as the window allows: "Fit" when asked for.
    Whole,
    /// As wide as the window.
    Width,
    /// The window covered.
    Fill,
    /// A chosen zoom; 1 is 100 %.
    Zoom(f64),
}

impl Mode {
    pub fn scale(self, natural: (u32, u32), room: (u32, u32)) -> f64 {
        let across = f64::from(room.0) / f64::from(natural.0.max(1));
        let down = f64::from(room.1) / f64::from(natural.1.max(1));
        match self {
            Mode::Fit => across.min(down).min(1.0),
            Mode::Whole => across.min(down),
            Mode::Width => across,
            Mode::Fill => across.max(down),
            Mode::Zoom(zoom) => zoom,
        }
    }
}

/// A rectangle of the picture, in its own pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn whole(size: (u32, u32)) -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: size.0,
            h: size.1,
        }
    }

    fn holds(self, other: Rect) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.w >= other.x + other.w
            && self.y + self.h >= other.y + other.h
    }
}

/// What to decode of a picture that does not fit: a rectangle of it, and the
/// pixels to make of it (never more than the rectangle's own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub rect: Rect,
    pub out: (u32, u32),
}

/// How a picture is looked at: its zoom, and the point of it in the middle of
/// the window, as fractions of its sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub mode: Mode,
    centre: (f64, f64),
}

impl Default for View {
    fn default() -> Self {
        View {
            mode: Mode::default(),
            centre: (0.5, 0.5),
        }
    }
}

impl View {
    /// The point in the middle of the window.
    pub fn centre(self) -> (f64, f64) {
        self.centre
    }

    /// A view told by another window.
    pub fn at(mode: Mode, (x, y): (f64, f64)) -> View {
        let within = |v: f64| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.5
            }
        };
        View {
            mode,
            centre: (within(x), within(y)),
        }
    }
}

/// Where a picture of a size lands in a window of a size.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub scale: f64,
    /// Where the picture's left top corner is in the window.
    origin: (f64, f64),
    natural: (u32, u32),
    room: (u32, u32),
}

/// The start of a side of `shown` pixels in `room`: centred if it fits, else
/// with `centre` in the middle as far as no gap shows.
fn place(shown: f64, room: f64, centre: f64) -> f64 {
    if shown <= room {
        (room - shown) / 2.0
    } else {
        (room / 2.0 - centre * shown).clamp(room - shown, 0.0)
    }
}

impl View {
    pub fn with(mode: Mode) -> View {
        View {
            mode,
            ..View::default()
        }
    }

    pub fn layout(&self, natural: (u32, u32), room: (u32, u32)) -> Layout {
        let scale = self.mode.scale(natural, room);
        let side = |n: u32, room: u32, centre| place(f64::from(n) * scale, f64::from(room), centre);
        Layout {
            scale,
            origin: (
                side(natural.0, room.0, self.centre.0),
                side(natural.1, room.1, self.centre.1),
            ),
            natural,
            room,
        }
    }

    /// The centre that `origin` gives.
    fn settle(&mut self, scale: f64, origin: (f64, f64), natural: (u32, u32), room: (u32, u32)) {
        let side = |origin: f64, n: u32, room: u32| {
            ((f64::from(room) / 2.0 - origin) / (f64::from(n.max(1)) * scale)).clamp(0.0, 1.0)
        };
        self.centre = (
            side(origin.0, natural.0, room.0),
            side(origin.1, natural.1, room.1),
        );
    }

    /// Drags the picture by screen pixels.
    pub fn pan(&mut self, by: (i32, i32), natural: (u32, u32), room: (u32, u32)) {
        let layout = self.layout(natural, room);
        let origin = (
            layout.origin.0 + f64::from(by.0),
            layout.origin.1 + f64::from(by.1),
        );
        self.settle(layout.scale, origin, natural, room);
        // Held to what the window shows, so that dragging back answers at once.
        let held = self.layout(natural, room).origin;
        self.settle(layout.scale, held, natural, room);
    }

    /// Looks in `mode`, the point of the picture at `at` staying there.
    pub fn zoom_to(&mut self, mode: Mode, at: (i32, i32), natural: (u32, u32), room: (u32, u32)) {
        let layout = self.layout(natural, room);
        let scale = mode.scale(natural, room).clamp(LIMITS.0, LIMITS.1);
        let side = |at: i32, origin: f64| {
            let point = (f64::from(at) - origin) / layout.scale;
            f64::from(at) - point * scale
        };
        let origin = (side(at.0, layout.origin.0), side(at.1, layout.origin.1));
        self.mode = match mode {
            Mode::Zoom(_) => Mode::Zoom(scale),
            fitted => fitted,
        };
        self.settle(scale, origin, natural, room);
    }
}

impl Layout {
    /// Whether it is wider, or higher, than the window.
    pub fn overflows(&self) -> (bool, bool) {
        let over = |n: u32, room: u32| f64::from(n) * self.scale > f64::from(room) + 0.5;
        (
            over(self.natural.0, self.room.0),
            over(self.natural.1, self.room.1),
        )
    }

    /// Where `rect` of the picture is in the window: left, top, width, height.
    pub fn on_screen(&self, rect: Rect) -> (i32, i32, i32, i32) {
        let at = |origin: f64, n: u32| (origin + f64::from(n) * self.scale).round() as i32;
        // The size is rounded by itself, as the decoded one was: the pixels
        // are then copied one for one, never stretched by one.
        let long = |n: u32| (f64::from(n) * self.scale).round() as i32;
        (
            at(self.origin.0, rect.x),
            at(self.origin.1, rect.y),
            long(rect.w),
            long(rect.h),
        )
    }

    /// The part of the picture that is seen.
    fn visible(&self) -> Rect {
        let side = |origin: f64, n: u32, room: u32| {
            let from = (-origin / self.scale).floor().clamp(0.0, f64::from(n)) as u32;
            let to = ((f64::from(room) - origin) / self.scale)
                .ceil()
                .clamp(0.0, f64::from(n)) as u32;
            (from, to.saturating_sub(from).max(1))
        };
        let (x, w) = side(self.origin.0, self.natural.0, self.room.0);
        let (y, h) = side(self.origin.1, self.natural.1, self.room.1);
        Rect { x, y, w, h }
    }

    /// What to decode, given what was asked last: none if the whole picture
    /// fits, `held` while it still serves.
    pub fn part(&self, held: Option<Part>) -> Option<Part> {
        if self.overflows() == (false, false) {
            return None;
        }
        let out = |rect: Rect| {
            let side = |n: u32| ((f64::from(n) * self.scale.min(1.0)).round() as u32).max(1);
            (side(rect.w), side(rect.h))
        };
        let seen = self.visible();
        if let Some(held) = held
            && held.rect.holds(seen)
            && held.out == out(held.rect)
        {
            return Some(held);
        }
        let grow = |from: u32, length: u32, all: u32| {
            let by = length / MARGIN;
            let start = from.saturating_sub(by);
            (start, (from + length + by).min(all) - start)
        };
        let (x, w) = grow(seen.x, seen.w, self.natural.0);
        let (y, h) = grow(seen.y, seen.h, self.natural.1);
        let rect = Rect { x, y, w, h };
        Some(Part {
            rect,
            out: out(rect),
        })
    }
}

#[cfg(test)]
mod tests;
