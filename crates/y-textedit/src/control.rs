//! The editor on the screen: the text a line at a time, the caret, the
//! scrollbar, and what the keys and the mouse do. The host gives the
//! rectangle ([`Area`]), the colours ([`Theme`]) and the events; it keeps the
//! window, the tabs, the timers and the status bar.
//!
//! Painting is in `paint`, the keys and the mouse in `input`, both for the
//! bytes of a binary file in `hex`; what they share (the geometry, the state
//! held between events) is here.

use changes::LineChange;
use std::time::Instant;

use y_core::paint::Gdi;

use crate::document::TextView;

pub(crate) mod changes;
mod command;
mod hex;
mod input;
mod options;
mod paint;
mod style;

pub use command::{Command, Ran};
pub use options::{Options, WrapIndent};
pub use style::{Face, LanguageFont, Style, SyntaxStyles, Theme};

/// The keys held with a press of the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The selection grows to the pointer.
    pub shift: bool,
    /// A caret more.
    pub ctrl: bool,
    /// A column.
    pub alt: bool,
}

impl From<bool> for Held {
    /// Shift alone, or nothing.
    fn from(shift: bool) -> Self {
        Self {
            shift,
            ..Self::default()
        }
    }
}

/// The text's left margin, in device-independent pixels.
const MARGIN: f32 = 8.0;
/// The scrollbar's width, in device-independent pixels.
const SCROLL_W: f32 = 14.0;
/// The thumb is never shorter than this, in device-independent pixels.
const THUMB_MIN: f32 = 24.0;
/// Lines a notch of the wheel scrolls.
const WHEEL_LINES: i64 = 3;
/// Cells a notch of the wheel scrolls across.
const WHEEL_COLUMNS: i64 = 6;
/// The margin of the numbers has room for this many digits at least, so that
/// it does not move with each power of ten in a small file.
const MIN_DIGITS: u32 = 4;
/// Two clicks this close (device-independent pixels) can make a double click.
const CLICK_SLOP: f32 = 4.0;

/// Where the editor is in its window, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// The left edge, inclusive.
    pub left: i32,
    /// The top edge, inclusive.
    pub top: i32,
    /// The right edge, exclusive: the scrollbar is inside it, at the right.
    pub right: i32,
    /// The bottom edge, exclusive.
    pub bottom: i32,
}

impl Area {
    /// Whether (`x`, `y`) is in it.
    #[must_use]
    pub fn holds(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// What the held left button is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    /// Nothing: the button is up, or was pressed outside the editor.
    None,
    /// The scrollbar's thumb follows the pointer.
    Thumb,
    /// The thumb of the scrollbar across does.
    Across,
    /// A selection grows to the pointer.
    Selecting,
    /// A column grows to the pointer.
    Column,
    /// Whole lines are selected, from the one starting here to the pointer.
    Lines(u64),
    /// Bytes are selected, from the one here to the pointer.
    Bytes(u64),
    /// The selection was pressed, at this point: dragged once the pointer has
    /// left it.
    Text { x: i32, y: i32, moved: bool },
}

/// The editor of one document: its text, caret and selection, and what the
/// screen needs of them (see the crate's doc).
pub struct TextEdit {
    view: TextView,
    /// One line high: the text is painted a line at a time.
    lines: Gdi,
    /// The face of the text, and what some languages change of it.
    face: Face,
    fonts: Vec<LanguageFont>,
    /// The lines are numbered, left of the text.
    line_numbers: bool,
    /// The lines not saved are marked in the margin.
    changed_lines: bool,
    /// The caret's line is marked.
    current_line: bool,
    /// What the margin marks as changed.
    changes: std::rc::Rc<[LineChange]>,
    /// The width of a character, as last measured (pixels).
    char_w: f32,
    /// The scrollbar across was painted, at the bottom.
    across_bar: bool,
    drag: Drag,
    /// Where the caret was painted: its x, the top of its line and the
    /// line's height, in pixels of the host's window.
    caret_at: Option<(i32, i32, i32)>,
    /// Whether the caret is drawn (the host makes it blink).
    caret_visible: bool,
    /// The last click: when, where, and how many in a row (a double click
    /// selects a word, a triple one the line).
    last_click: Option<(Instant, i32, i32)>,
    clicks: u8,
    /// Tab was used as a key (to indent): the character it types is not.
    tab_used: bool,
    /// Enter keeps the indent (see [`Options::auto_indent`]), and Shift was
    /// down with the Enter whose character is coming.
    auto_indent: bool,
    shift_enter: bool,
    /// The first half of a character that came as two UTF-16 units.
    high_surrogate: Option<u16>,
}

impl TextEdit {
    /// Gives back what painting made (the line's bitmap, the file's pages),
    /// for an editor that is out of sight.
    pub fn rest(&mut self) {
        self.lines = Gdi::new();
        self.view.rest();
    }

    /// An editor for `view`, with the caret shown and nothing held.
    pub fn new(view: TextView) -> Self {
        Self {
            view,
            lines: Gdi::new(),
            face: Face::default(),
            fonts: Vec::new(),
            line_numbers: Options::default().line_numbers,
            changed_lines: Options::default().changed_lines,
            current_line: Options::default().current_line,
            changes: std::rc::Rc::from([]),
            char_w: 8.0,
            across_bar: false,
            drag: Drag::None,
            caret_at: None,
            caret_visible: true,
            last_click: None,
            clicks: 0,
            tab_used: false,
            auto_indent: Options::default().auto_indent,
            shift_enter: false,
            high_surrogate: None,
        }
    }

    /// The document, to read.
    pub fn view(&self) -> &TextView {
        &self.view
    }

    /// The document, to change (an edit, an undo, a scroll).
    pub fn view_mut(&mut self) -> &mut TextView {
        &mut self.view
    }

    /// The scrollbar's thumb is held (the tests tell it from a selection).
    #[cfg(test)]
    fn holding_thumb(&self) -> bool {
        self.drag == Drag::Thumb
    }

    /// The lines the margin marks at the next paint, in the order of their
    /// lines.
    pub fn set_changes(&mut self, changes: std::rc::Rc<[LineChange]>) {
        self.changes = changes;
    }

    /// Shows or hides the caret at the next paint: the host drives the
    /// blinking, and hides it while the window has not the focus.
    pub fn set_caret_visible(&mut self, visible: bool) {
        self.caret_visible = visible;
    }

    /// Where the caret was last painted (x, top, height): the host tells the
    /// input method, so that the emoji panel opens next to it.
    pub fn caret_point(&self) -> Option<(i32, i32, i32)> {
        self.caret_at
    }

    /// Selects a match and brings it into view, clear of the `covered`
    /// pixels at the bottom of the editor (a box of the host's).
    pub fn show_match(&mut self, start: u64, end: u64, covered: i32, scale: f32) {
        let rows = self.covered_rows(covered, scale);
        self.view.show_match(start, end, rows);
    }

    /// [`TextView::go_to`], with the covered height in pixels.
    pub fn go_to(&mut self, line: u64, column: usize, covered: i32, scale: f32) {
        let rows = self.covered_rows(covered, scale);
        self.view.go_to(line, column, rows);
    }

    /// Goes to the byte at `at` of a document shown as bytes, above what
    /// `covered` pixels hide at the bottom. `false` past the end.
    pub fn go_to_offset(&mut self, at: u64, covered: i32, scale: f32) -> bool {
        let rows = self.covered_rows(covered, scale);
        self.view.go_to_byte(at, rows)
    }

    fn covered_rows(&self, covered: i32, scale: f32) -> usize {
        let line = self.line_height(scale).max(1);
        ((covered.max(0) + line - 1) / line) as usize
    }

    /// The mouse is held, on the thumb or in the text: the host keeps it
    /// captured and sends the moves to [`TextEdit::drag_to`].
    pub fn dragging(&self) -> bool {
        self.drag != Drag::None
    }

    /// The host lost the mouse capture, or gave up the drag (Escape): nothing
    /// is dropped.
    pub fn let_go(&mut self) {
        self.drag = Drag::None;
        self.view.end_drag(false, false);
    }

    /// Height of a line, in pixels.
    fn line_height(&self, scale: f32) -> i32 {
        let face = self.face_in_use();
        (face.size * scale * face.line_height).round() as i32
    }

    /// The face of this document's language.
    fn face_in_use(&self) -> Face {
        let language = self.view.language();
        match self.fonts.iter().find(|f| f.language == language) {
            Some(own) => own.over(&self.face),
            None => self.face.clone(),
        }
    }

    /// The width of the numbers' margin, in pixels; nothing without them.
    fn gutter(&self, scale: f32) -> i32 {
        // The rows of bytes start with their offset.
        if !self.line_numbers || self.view.shows_bytes() {
            return 0;
        }
        let digits = (self.view.total_lines().ilog10() + 1).max(MIN_DIGITS);
        (MARGIN * scale + digits as f32 * self.char_w).round() as i32
    }

    /// Where the first column of the text is, in pixels from the window's
    /// left.
    fn text_left(&self, area: Area, scale: f32) -> f32 {
        (area.left + self.gutter(scale)) as f32 + MARGIN * scale
    }

    fn bar_left(area: Area, scale: f32) -> i32 {
        area.right - (SCROLL_W * scale).round() as i32
    }

    /// Whether `y` is on the scrollbar across.
    fn on_across_bar(&self, area: Area, scale: f32, y: i32) -> bool {
        self.across_bar && y >= Self::bar_top(area, scale) && y < area.bottom
    }

    /// Where the scrollbar across starts when there is one.
    fn bar_top(area: Area, scale: f32) -> i32 {
        area.bottom - (SCROLL_W * scale).round() as i32
    }

    /// The left and width of the thumb across inside its track (pixels from
    /// the track's left).
    fn across_thumb(&self, area: Area, scale: f32) -> (i32, i32) {
        let track = (Self::bar_left(area, scale) - area.left).max(1);
        let (at, shown) = self.view.across();
        let length = ((f64::from(track) * shown) as i32)
            .max((THUMB_MIN * scale) as i32)
            .min(track);
        ((f64::from(track - length) * at) as i32, length)
    }

    /// The thumb's top and height inside the track (pixels from the track's
    /// top).
    fn thumb(&self, area: Area, scale: f32) -> (i32, i32) {
        let track = (area.bottom - area.top).max(1);
        let length = ((track as f64 * self.view.shown_fraction()) as i32)
            .max((THUMB_MIN * scale) as i32)
            .min(track);
        (
            ((track - length) as f64 * self.view.fraction()) as i32,
            length,
        )
    }
}

#[cfg(test)]
mod tests;
