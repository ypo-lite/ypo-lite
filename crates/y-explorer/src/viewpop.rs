//! A popup of choices that stays open: rows of tiles, of segments, of check
//! boxes and sliders, drawn with the GDI painter, shown over a status bar's View button.
//! **Each choice applies at once** and the popup stays, so choices can be
//! tried; Enter chooses and closes; Esc, a click elsewhere or the button again
//! close it. Keys: arrows move between the choices (up and down by rows), Tab
//! too, Space or Enter chooses.
//!
//! What the rows say, and what a choice does, is the application's
//! ([`Choices`]). The button's face is painted here too ([`paint_button`]).
//!
//! Not done yet: screen readers do not see the choices.

use std::borrow::Cow;
use std::cell::Cell as Flag;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, HWND_TOP, SWP_SHOWWINDOW, SetWindowPos, WA_INACTIVE,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WS_BORDER,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use y_core::frame::Palette;
use y_core::monitor::Monitor;
use y_core::window::{
    self, WindowHandler, WindowSpec, hiword, loword, lparam_point, track_mouse_leave,
};

use crate::controls::paint::{Align, Font, Gdi, Rect, Rgba, glyph};

/// A tile: a picture over a word.
pub struct Tile {
    pub id: u32,
    pub picture: &'static str,
    pub word: &'static str,
    pub on: bool,
}

pub struct Segment {
    pub id: u32,
    pub word: String,
    pub on: bool,
}

/// One row of the popup.
pub enum Row {
    /// Tiles under a title.
    Tiles(&'static str, Vec<Tile>),
    /// A label, then segments; `arrow` is a small button at the right, the
    /// direction of a sort (true: down).
    Segments {
        label: &'static str,
        segments: Vec<Segment>,
        arrow: Option<(u32, bool)>,
    },
    Check {
        id: u32,
        label: &'static str,
        /// The keys that switch it, if any.
        keys: String,
        on: bool,
    },
    /// `value` written over a slider, with a button at each end. The buttons
    /// are choices like the others; the slider between them is the mouse's
    /// ([`Choices::slide`]). One in a popup.
    Slider {
        value: String,
        less: u32,
        more: u32,
        /// The knob and the marks, from 0 to 1.
        at: f32,
        marks: Vec<f32>,
    },
    /// A line across, taking no room.
    Line,
    Gap,
}

/// What the popup offers. After each choice the rows are asked for again; they
/// keep the same total height.
pub trait Choices {
    fn rows(&self) -> Vec<Row>;
    /// `id` was chosen: apply it, and tell the owner of the popup.
    fn choose(&mut self, owner: HWND, id: u32);
    /// The choice a key with Ctrl stands for.
    fn shortcut(&self, _key: u16) -> Option<u32> {
        None
    }
    /// The choice Ctrl and a notch of the wheel stands for.
    fn wheel(&self, _up: bool) -> Option<u32> {
        None
    }
    /// Whether the wheel does so only with Ctrl.
    fn wheel_needs_ctrl(&self) -> bool {
        true
    }
    /// The slider was pressed or dragged to `at`, from 0 to 1.
    fn slide(&mut self, _owner: HWND, _at: f32) {}
}

// --- Geometry, in device-independent pixels (pure, tested) ------------------------

const PAD: f32 = 10.0;
const WIDTH: f32 = 330.0;
const TITLE_H: f32 = 22.0;
const TILE_W: f32 = 72.0;
const TILE_H: f32 = 54.0;
const ROW_H: f32 = 32.0;
const LABEL_W: f32 = 70.0;
const SEGMENT_H: f32 = 26.0;
const GAP: f32 = 9.0;
const DIRECTION_W: f32 = 30.0;
/// The side of a slider's knob.
const KNOB: f32 = 12.0;

type Area = (f32, f32, f32, f32);

/// How one choice looks.
#[derive(Clone)]
enum Face {
    Tile(&'static str, &'static str),
    Word(String),
    Arrow(bool),
    Check(&'static str, String),
}

#[derive(Clone)]
struct Item {
    id: u32,
    area: Area,
    face: Face,
    on: bool,
}

/// A slider's line: where it is, its knob and its marks.
struct Track {
    area: Area,
    at: f32,
    marks: Vec<f32>,
}

impl Track {
    fn holds(&self, x: f32, y: f32) -> bool {
        let (ix, iy, w, h) = self.area;
        x >= ix && x < ix + w && y >= iy && y < iy + h
    }

    /// Where along the slider `x` is.
    fn at(&self, x: f32) -> f32 {
        let (left, _, width, _) = self.area;
        ((x - left - KNOB / 2.0) / (width - KNOB)).clamp(0.0, 1.0)
    }
}

/// Where each choice is, what is written beside them, and the popup's size.
struct Grid {
    track: Option<Track>,
    items: Vec<Item>,
    /// Titles and labels, dimmed, with their sizes of letters.
    texts: Vec<(Cow<'static, str>, Area, f32)>,
    lines: Vec<f32>,
    size: (f32, f32),
}

impl Grid {
    fn new(rows: Vec<Row>) -> Self {
        let mut items = Vec::new();
        let mut texts = Vec::new();
        let mut lines = Vec::new();
        let mut track = None;
        let mut y = PAD;
        for row in rows {
            match row {
                Row::Tiles(title, tiles) => {
                    texts.push((title.into(), (PAD, y, WIDTH - 2.0 * PAD, TITLE_H), 11.0));
                    y += TITLE_H;
                    for (n, tile) in tiles.into_iter().enumerate() {
                        let x = PAD + n as f32 * (TILE_W + 4.0);
                        items.push(Item {
                            id: tile.id,
                            area: (x, y, TILE_W, TILE_H),
                            face: Face::Tile(tile.picture, tile.word),
                            on: tile.on,
                        });
                    }
                    y += TILE_H;
                }
                Row::Segments {
                    label,
                    segments,
                    arrow,
                } => {
                    texts.push((label.into(), (PAD, y, LABEL_W, ROW_H), 12.0));
                    let top = y + (ROW_H - SEGMENT_H) / 2.0;
                    let taken = arrow.map_or(0.0, |_| DIRECTION_W + 6.0);
                    let w = (WIDTH - 2.0 * PAD - LABEL_W - taken) / segments.len().max(1) as f32;
                    for (n, segment) in segments.into_iter().enumerate() {
                        let x = PAD + LABEL_W + n as f32 * w;
                        items.push(Item {
                            id: segment.id,
                            area: (x, top, w, SEGMENT_H),
                            face: Face::Word(segment.word),
                            on: segment.on,
                        });
                    }
                    if let Some((id, down)) = arrow {
                        let x = WIDTH - PAD - DIRECTION_W;
                        items.push(Item {
                            id,
                            area: (x, top, DIRECTION_W, SEGMENT_H),
                            face: Face::Arrow(down),
                            on: false,
                        });
                    }
                    y += ROW_H;
                }
                Row::Check {
                    id,
                    label,
                    keys,
                    on,
                } => {
                    items.push(Item {
                        id,
                        area: (PAD, y, WIDTH - 2.0 * PAD, ROW_H),
                        face: Face::Check(label, keys),
                        on,
                    });
                    y += ROW_H;
                }
                Row::Slider {
                    value,
                    less,
                    more,
                    at,
                    marks,
                } => {
                    texts.push((value.into(), (PAD, y, WIDTH - 2.0 * PAD, TITLE_H), 12.0));
                    y += TITLE_H;
                    let top = y + (ROW_H - SEGMENT_H) / 2.0;
                    let ends = [
                        (less, PAD, "\u{2212}"),
                        (more, WIDTH - PAD - DIRECTION_W, "+"),
                    ];
                    for (end, x, sign) in ends {
                        items.push(Item {
                            id: end,
                            area: (x, top, DIRECTION_W, SEGMENT_H),
                            face: Face::Word(sign.to_string()),
                            on: false,
                        });
                    }
                    let left = PAD + DIRECTION_W + 4.0;
                    let area = (left, top, WIDTH - 2.0 * left, SEGMENT_H);
                    track = Some(Track { area, at, marks });
                    y += ROW_H;
                }
                Row::Line => lines.push(y - GAP / 2.0 - 2.0),
                Row::Gap => y += GAP,
            }
        }
        Self {
            track,
            items,
            texts,
            lines,
            size: (WIDTH, y + PAD),
        }
    }

    fn item_at(&self, x: f32, y: f32) -> Option<u32> {
        self.items
            .iter()
            .find(|item| {
                let (ix, iy, w, h) = item.area;
                x >= ix && x < ix + w && y >= iy && y < iy + h
            })
            .map(|item| item.id)
    }

    fn index(&self, id: u32) -> usize {
        self.items
            .iter()
            .position(|item| item.id == id)
            .unwrap_or(0)
    }

    /// Where the focus goes from `from` by an arrow: left and right to the
    /// item before or after on the same line, up and down to the nearest
    /// item of the line above or below.
    fn step(&self, from: u32, key: u16) -> u32 {
        if self.items.is_empty() {
            return from;
        }
        let at = self.index(from);
        let (x, y, w, _) = self.items[at].area;
        let center = x + w / 2.0;
        let same_line = |item: &&Item| (item.area.1 - y).abs() < 1.0;
        match key {
            k if k == VK_LEFT.0 => {
                let before = at.checked_sub(1).map(|b| &self.items[b]);
                before.filter(same_line).map_or(from, |item| item.id)
            }
            k if k == VK_RIGHT.0 => {
                let after = self.items.get(at + 1);
                after.filter(same_line).map_or(from, |item| item.id)
            }
            k if k == VK_UP.0 || k == VK_DOWN.0 => {
                let down = k == VK_DOWN.0;
                // The next line's top, then its item nearest the column.
                let line = self
                    .items
                    .iter()
                    .map(|item| item.area.1)
                    .filter(|iy| if down { *iy > y + 1.0 } else { *iy < y - 1.0 })
                    .fold(None, |best: Option<f32>, iy| match best {
                        Some(b) if (down && b <= iy) || (!down && b >= iy) => Some(b),
                        _ => Some(iy),
                    });
                let Some(line) = line else { return from };
                let off = |item: &Item| (item.area.0 + item.area.2 / 2.0 - center).abs();
                self.items
                    .iter()
                    .filter(|item| (item.area.1 - line).abs() < 1.0)
                    .min_by(|a, b| off(a).total_cmp(&off(b)))
                    .map_or(from, |item| item.id)
            }
            k if k == VK_HOME.0 => self.items[0].id,
            k if k == VK_END.0 => self.items[self.items.len() - 1].id,
            _ => from,
        }
    }

    /// Tab and Shift+Tab: the next or the previous item, round.
    fn cycle(&self, from: u32, back: bool) -> u32 {
        let n = self.items.len();
        if n == 0 {
            return from;
        }
        let at = self.index(from);
        self.items[if back { (at + n - 1) % n } else { (at + 1) % n }].id
    }
}

// --- The window --------------------------------------------------------------------

thread_local! {
    /// The menu that is open, if one is: one at a time.
    static OPEN: Flag<isize> = const { Flag::new(0) };
    /// When a menu was last closed because another window came to the front,
    /// and whose button it was: a click on that button that closed it must
    /// not open it again at once.
    static CLOSED: Flag<Option<(isize, Instant)>> = const { Flag::new(None) };
}

/// Whether a click on `owner`'s View button now would only close the menu
/// (it was open when the click began).
pub fn just_closed(owner: HWND) -> bool {
    CLOSED.get().is_some_and(|(window, when)| {
        window == owner.0 as isize && when.elapsed() < Duration::from_millis(400)
    })
}

/// Closes the open menu, if any.
pub fn close() {
    let open = OPEN.get();
    if open != 0 {
        // SAFETY: a window of ours, or one already gone (then this fails).
        let _ = unsafe { DestroyWindow(HWND(open as _)) };
    }
}

struct Menu<C> {
    owner: HWND,
    choices: C,
    grid: Grid,
    colors: Palette,
    painter: Gdi,
    /// Posted to the owner when the popup is gone.
    closed: u32,
    hover: Option<u32>,
    /// Where the keys are; drawn only once a key was used.
    focus: u32,
    keyboard: bool,
    scale: f32,
    tracking: bool,
    /// The slider's knob is held.
    sliding: bool,
}

/// Shows `choices` for `owner`, the popup's bottom right corner at the screen
/// point `corner` (over the button), the focus on the first choice that is on.
/// `keyboard`: opened by a key, so the focus shows. `closed` is posted to
/// `owner` when the popup is gone.
pub fn show<C: Choices + 'static>(
    owner: HWND,
    corner: POINT,
    choices: C,
    colors: Palette,
    keyboard: bool,
    closed: u32,
) {
    close();
    let dpi = y_core::window::dpi(owner);
    let scale = dpi as f32 / 96.0;
    let grid = Grid::new(choices.rows());
    let first = grid.items.iter().find(|item| item.on);
    let focus = first.or(grid.items.first()).map_or(0, |item| item.id);
    let (w, h) = grid.size;
    let menu = Menu {
        owner,
        choices,
        grid,
        colors,
        painter: Gdi::new(),
        closed,
        hover: None,
        focus,
        keyboard,
        scale,
        tracking: false,
        sliding: false,
    };
    let spec = WindowSpec::new("YpoLite.ViewPopup", "View")
        .with_style(WS_POPUP | WS_BORDER, WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0))
        .with_owner(owner);
    let Ok(hwnd) = window::create(&spec, Box::new(menu)) else {
        return;
    };
    let (w, h) = (
        (w * scale).round() as i32 + 2,
        (h * scale).round() as i32 + 2,
    );
    let wanted = POINT {
        x: corner.x - w,
        y: corner.y - h - (2.0 * scale) as i32,
    };
    let spot = Monitor::from_point(corner).keep_inside(wanted, (w, h));
    OPEN.set(hwnd.0 as isize);
    // SAFETY: our own new window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), spot.x, spot.y, w, h, SWP_SHOWWINDOW);
        y_core::window::set_foreground(hwnd);
    }
}

fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

impl<C: Choices> Menu<C> {
    fn item_at(&self, x: i32, y: i32) -> Option<u32> {
        self.grid
            .item_at(x as f32 / self.scale, y as f32 / self.scale)
    }

    fn invalidate(hwnd: HWND) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    /// The slider is held at the window's `x`.
    fn slide(&mut self, hwnd: HWND, x: i32) {
        let Some(track) = &self.grid.track else {
            return;
        };
        let at = track.at(x as f32 / self.scale);
        self.choices.slide(self.owner, at);
        self.grid = Grid::new(self.choices.rows());
        Self::invalidate(hwnd);
    }

    fn choose(&mut self, hwnd: HWND, id: u32) {
        self.choices.choose(self.owner, id);
        // What is chosen may have changed the other rows' choices.
        self.grid = Grid::new(self.choices.rows());
        Self::invalidate(hwnd);
    }

    fn close(&self, hwnd: HWND) {
        let window = hwnd.0 as isize;
        // Not inside the handler: the window's handler is dropped with it.
        window::defer(move || {
            // SAFETY: our own window (if it is gone already, this fails).
            let _ = unsafe { DestroyWindow(HWND(window as _)) };
        });
    }

    fn key(&mut self, hwnd: HWND, key: u16) -> bool {
        let ctrl = key_down(VK_CONTROL.0);
        self.keyboard = true;
        if ctrl && let Some(id) = self.choices.shortcut(key) {
            self.choose(hwnd, id);
            return true;
        }
        match key {
            k if k == VK_ESCAPE.0 => self.close(hwnd),
            k if k == VK_RETURN.0 => {
                self.choose(hwnd, self.focus);
                self.close(hwnd);
            }
            k if k == VK_SPACE.0 => self.choose(hwnd, self.focus),
            k if k == VK_TAB.0 => {
                self.focus = self.grid.cycle(self.focus, key_down(VK_SHIFT.0));
                Self::invalidate(hwnd);
            }
            k if [
                VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0, VK_HOME.0, VK_END.0,
            ]
            .contains(&k) =>
            {
                self.focus = self.grid.step(self.focus, k);
                Self::invalidate(hwnd);
            }
            _ => return false,
        }
        true
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let (w, h) = (client.right, client.bottom);
        let colors = self.colors;
        let mut painter = ItemPainter {
            p: &mut self.painter,
            scale: self.scale,
            colors,
            hover: self.hover,
            focus: self.keyboard.then_some(self.focus),
        };
        painter.p.begin(w, h, colors.body);
        painter.p.clear(colors.body);
        painter.labels(&self.grid);
        for item in &self.grid.items {
            painter.item(item);
        }
        if let Some(track) = &self.grid.track {
            painter.track(track);
        }
        painter.p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

/// Paints the menu's parts, with what it reads of the menu borrowed beside
/// the painter.
struct ItemPainter<'a> {
    p: &'a mut Gdi,
    scale: f32,
    colors: Palette,
    hover: Option<u32>,
    /// The keyboard's item, when the keyboard is in use.
    focus: Option<u32>,
}

impl ItemPainter<'_> {
    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    fn to_px(&self, (x, y, w, h): (f32, f32, f32, f32)) -> Rect {
        let scale = self.scale;
        Rect::new(x * scale, y * scale, w * scale, h * scale)
    }

    /// The titles, the rows' labels and the lines.
    fn labels(&mut self, grid: &Grid) {
        let colors = self.colors;
        for (text, area, size) in &grid.texts {
            let (area, size) = (self.to_px(*area), *size);
            self.p
                .text(area, text, Font::Ui, self.s(size), colors.dim, Align::Left);
        }
        for &y in &grid.lines {
            let line = self.to_px((PAD, y, WIDTH - 2.0 * PAD, 1.0 / self.scale));
            self.p.fill(line, 0.0, colors.border);
        }
    }

    /// A slider: its line, filled up to the knob, its marks and its knob.
    fn track(&mut self, track: &Track) {
        let colors = self.colors;
        let (x, y, w, h) = track.area;
        let (from, length, middle) = (x + KNOB / 2.0, w - KNOB, y + h / 2.0);
        let line = self.to_px((from, middle - 1.5, length, 3.0));
        self.p.fill(line, self.s(1.5), colors.border);
        let done = self.to_px((from, middle - 1.5, length * track.at, 3.0));
        self.p.fill(done, self.s(1.5), colors.accent);
        for &mark in &track.marks {
            let tick = self.to_px((from + length * mark - 0.5, middle + 4.0, 1.0, 5.0));
            self.p.fill(tick, 0.0, colors.dim);
        }
        let knob = (from + length * track.at - KNOB / 2.0, middle - KNOB / 2.0);
        let knob = self.to_px((knob.0, knob.1, KNOB, KNOB));
        self.p.fill(knob, self.s(KNOB / 2.0), colors.accent);
    }

    /// One item: its background, then its face.
    fn item(&mut self, item: &Item) {
        let colors = self.colors;
        let area = self.to_px(item.area);
        let lit = item.on && !matches!(item.face, Face::Check(..));
        let face = Rect::new(
            area.x + self.s(1.0),
            area.y + self.s(1.0),
            area.w - self.s(2.0),
            area.h - self.s(2.0),
        );
        let (round, ring) = (self.s(5.0), self.s(6.0));
        if self.focus == Some(item.id) {
            // The focus: a ring of the accent colour.
            self.p.fill(area, ring, colors.accent);
            self.p.fill(face, round, colors.body);
        }
        if lit {
            self.p.fill(face, round, colors.selection);
        } else if self.hover == Some(item.id) {
            self.p.fill(face, round, colors.hover);
        }
        let text = if lit {
            Rgba::rgb(0xFFFFFF)
        } else {
            colors.text
        };
        match &item.face {
            Face::Tile(picture, word) => {
                let (y6, y30) = (area.y + self.s(6.0), area.y + self.s(30.0));
                let (h24, h18, big, ui) = (self.s(24.0), self.s(18.0), self.s(18.0), self.s(12.0));
                self.p.text(
                    Rect::new(area.x, y6, area.w, h24),
                    picture,
                    Font::Icon,
                    big,
                    text,
                    Align::Center,
                );
                self.p.text(
                    Rect::new(area.x, y30, area.w, h18),
                    word,
                    Font::Ui,
                    ui,
                    text,
                    Align::Center,
                );
            }
            Face::Word(word) => self.word(area, word, text),
            Face::Arrow(down) => {
                let arrow = if *down {
                    glyph::ARROW_DOWN
                } else {
                    glyph::ARROW_UP
                };
                let size = self.s(12.0);
                self.p
                    .text(area, arrow, Font::Icon, size, text, Align::Center);
            }
            Face::Check(label, keys) => self.check_row(area, item.on, label, keys),
        }
    }

    /// A button's word, in its middle.
    fn word(&mut self, area: Rect, word: &str, color: Rgba) {
        let size = self.s(12.0);
        self.p
            .text(area, word, Font::Ui, size, color, Align::Center);
    }

    /// A check row: its box, its label and its keys.
    fn check_row(&mut self, area: Rect, on: bool, label: &str, keys: &str) {
        let colors = self.colors;
        let check = if on {
            glyph::CHECKBOX_ON
        } else {
            glyph::CHECKBOX
        };
        let (s4, box_w) = (self.s(4.0), self.s(28.0));
        let (s14, s12, s11) = (self.s(14.0), self.s(12.0), self.s(11.0));
        let (label_w, keys_x, keys_w) = (self.s(160.0), self.s(60.0), self.s(52.0));
        self.p.text(
            Rect::new(area.x + s4, area.y, box_w, area.h),
            check,
            Font::Icon,
            s14,
            colors.text,
            Align::Center,
        );
        self.p.text(
            Rect::new(area.x + s4 + box_w + s4, area.y, label_w, area.h),
            label,
            Font::Ui,
            s12,
            colors.text,
            Align::Left,
        );
        self.p.text(
            Rect::new(area.x + area.w - keys_x, area.y, keys_w, area.h),
            keys,
            Font::Ui,
            s11,
            colors.dim,
            Align::Left,
        );
    }
}

impl<C: Choices> WindowHandler for Menu<C> {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking {
                    self.tracking = track_mouse_leave(hwnd);
                }
                if self.sliding {
                    self.slide(hwnd, x);
                }
                let over = self.item_at(x, y);
                if over != self.hover {
                    self.hover = over;
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                if self.hover.take().is_some() {
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL if wparam.0 & 0x8 != 0 || !self.choices.wheel_needs_ctrl() => {
                let up = (hiword(wparam.0) as i16) > 0;
                if let Some(id) = self.choices.wheel(up) {
                    self.choose(hwnd, id);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                if let Some(id) = self.item_at(x, y) {
                    self.focus = id;
                    self.choose(hwnd, id);
                }
                let (px, py) = (x as f32 / self.scale, y as f32 / self.scale);
                if self.grid.track.as_ref().is_some_and(|t| t.holds(px, py)) {
                    self.sliding = true;
                    // SAFETY: our own window.
                    unsafe { SetCapture(hwnd) };
                    self.slide(hwnd, x);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.sliding => {
                self.sliding = false;
                // SAFETY: releases this thread's capture.
                let _ = unsafe { ReleaseCapture() };
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                self.sliding = false;
                Some(LRESULT(0))
            }
            // Tab and the arrows are ours, not the dialog manager's.
            WM_GETDLGCODE => Some(LRESULT(0x0004 | 0x0001)),
            WM_KEYDOWN if self.key(hwnd, wparam.0 as u16) => Some(LRESULT(0)),
            // Another window came to the front: the menu has done its job.
            WM_ACTIVATE if u32::from(loword(wparam.0)) == WA_INACTIVE => {
                CLOSED.set(Some((self.owner.0 as isize, Instant::now())));
                self.close(hwnd);
                None
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_NCDESTROY => {
                if OPEN.get() == hwnd.0 as isize {
                    OPEN.set(0);
                }
                y_core::window::post(self.owner, self.closed, WPARAM(0), LPARAM(0));
                None
            }
            _ => None,
        }
    }
}

// --- The button that opens it -----------------------------------------------------

/// The View button's face.
pub struct Button {
    /// A glyph of the icon font, and a word.
    pub picture: &'static str,
    pub word: Cow<'static, str>,
    pub hover: bool,
    /// The popup is open: the button shows it.
    pub open: bool,
}

/// Space at each side of the button's content, at 96 DPI.
const INNER: f32 = 8.0;
const BETWEEN: f32 = 6.0;
const ICON: f32 = 13.0;
const LETTERS: f32 = 12.0;
const CHEVRON: f32 = 8.0;

impl Button {
    /// How wide it is, in physical pixels.
    pub fn width(&self, p: &mut Gdi, scale: f32) -> f32 {
        let word = p.text_width(&self.word, Font::Ui, LETTERS * scale);
        ((INNER + ICON + BETWEEN + BETWEEN + CHEVRON + INNER) * scale + word).ceil()
    }

    /// Paints picture, word and chevron from `left`, in a bar `height` tall
    /// whose top is at 0.
    pub fn paint(&self, p: &mut Gdi, left: f32, height: f32, scale: f32, colors: &Palette) {
        let width = self.width(p, scale);
        let face = Rect::new(left, 3.0 * scale, width, height - 6.0 * scale);
        if self.open {
            p.fill(face, 4.0 * scale, colors.selection.with_alpha(120));
        } else if self.hover {
            p.fill(face, 4.0 * scale, colors.hover);
        }
        let (icon, letters, chevron) = (ICON * scale, LETTERS * scale, CHEVRON * scale);
        let gap = BETWEEN * scale;
        let row = |x: f32, w: f32| Rect::new(x, 1.0, w, height - 1.0);
        let mut x = left + INNER * scale;
        p.text(
            row(x, icon),
            self.picture,
            Font::Icon,
            icon,
            colors.text,
            Align::Center,
        );
        x += icon + gap;
        let word = p.text_width(&self.word, Font::Ui, letters);
        p.text(
            row(x, word + 1.0),
            &self.word,
            Font::Ui,
            letters,
            colors.text,
            Align::Left,
        );
        x += word + gap;
        p.text(
            row(x, chevron),
            glyph::CHEVRON_DOWN,
            Font::Icon,
            chevron,
            colors.dim,
            Align::Center,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        let tile = |id| Tile {
            id,
            picture: "",
            word: "",
            on: id == 1,
        };
        let segment = |id| Segment {
            id,
            word: String::new(),
            on: false,
        };
        let check = |id| Row::Check {
            id,
            label: "",
            keys: String::new(),
            on: false,
        };
        vec![
            Row::Tiles("Layout", vec![tile(1), tile(2), tile(3)]),
            Row::Gap,
            Row::Segments {
                label: "Sort by",
                segments: vec![segment(10), segment(11)],
                arrow: Some((12, false)),
            },
            Row::Line,
            Row::Gap,
            check(20),
            check(21),
        ]
    }

    #[test]
    fn every_choice_is_inside_the_popup_and_none_overlap() {
        let grid = Grid::new(rows());
        let (w, h) = grid.size;
        for (n, item) in grid.items.iter().enumerate() {
            let (x, y, iw, ih) = item.area;
            assert!(x >= 0.0 && y >= 0.0 && x + iw <= w && y + ih <= h);
            for other in &grid.items[n + 1..] {
                let (ox, oy, ow, oh) = other.area;
                let apart = x + iw <= ox || ox + ow <= x || y + ih <= oy || oy + oh <= y;
                assert!(apart, "{} and {}", item.id, other.id);
            }
            assert_eq!(grid.item_at(x + iw / 2.0, y + ih / 2.0), Some(item.id));
        }
    }

    #[test]
    fn the_arrows_move_by_lines_and_along_them() {
        let grid = Grid::new(rows());
        assert_eq!(grid.step(1, VK_DOWN.0), 10, "the nearest of the line below");
        assert_eq!(grid.step(10, VK_RIGHT.0), 11);
        assert_eq!(grid.step(11, VK_RIGHT.0), 12);
        assert_eq!(grid.step(1, VK_LEFT.0), 1, "first on its line");
        assert_eq!(grid.step(10, VK_DOWN.0), 20);
        assert_eq!(grid.step(20, VK_DOWN.0), 21);
        assert_eq!(grid.step(21, VK_DOWN.0), 21, "last line");
        assert_eq!(grid.cycle(21, false), 1, "Tab goes round");
        assert_eq!(grid.cycle(1, true), 21);
    }
}
