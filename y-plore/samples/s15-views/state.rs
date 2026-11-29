//! What the spike holds, and the one place it lives.
//!
//! The list sends notifications while we send it messages. So the state is not
//! in the window's handler, and **no borrow is held across a message to the
//! list**: functions take out what they need, then send.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontIndirectW, GetObjectW, GetSysColor, HFONT, LOGFONTW,
};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use y_plore::dark::UxDark;
use y_plore::ui::{local_minutes, message_font, scale};

use crate::groups::{self, Facts, Sections, When};
use crate::images::{self, Images};
use crate::options::{Layout, Options, Way};
use crate::owner_groups::Registration;
use crate::rows::{DAY, Row};

pub fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own windows and controls.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// What a place in the list holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    /// A row, by its number.
    Item(usize),
    /// A heading of our own (way C), by its section.
    Heading(usize),
}

/// The pixels of a layout at a size and a density.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// The picture's side.
    pub side: i32,
    /// The images' canvas.
    pub canvas: (i32, i32),
    /// Grid: the cells. Tiles: the tile. List: the column's width, first.
    pub cell: (i32, i32),
}

pub fn metrics(options: &Options, dpi: u32) -> Metrics {
    let px = |value| scale(value, dpi);
    let side = px(options.size());
    let roomy = |tight, wide| px(if options.compact { tight } else { wide });
    let (canvas, cell) = match options.layout {
        // Compact adds nothing: the control has a margin of its own. Whether
        // that is already as tight as Explorer's is a question to answer.
        Layout::Details | Layout::List => ((side, side + roomy(0, 8)), (side + px(220), 0)),
        // Two lines of text need about 36 at 100 %.
        Layout::Content => ((side, side.max(px(36)) + roomy(4, 16)), (0, 0)),
        Layout::Grid => {
            let text = px(if options.two_lines { 36 } else { 20 });
            let width = (side + roomy(20, 48)).max(roomy(80, 104));
            ((side, side), (width, side + text + roomy(6, 22)))
        }
        Layout::Tiles => ((side, side), (px(260), side.max(px(48)) + roomy(4, 16))),
    };
    Metrics { side, canvas, cell }
}

pub struct Spike {
    pub parent: HWND,
    pub list: HWND,
    pub status: HWND,
    pub dpi: u32,
    pub font: HFONT,
    pub bold: HFONT,
    pub ux: UxDark,
    pub options: Options,
    pub rows: Rc<Vec<Row>>,
    pub when: When,
    pub sections: Rc<Sections>,
    pub lines: Vec<Line>,
    /// Way C: the sections folded, by number.
    pub folded: BTreeSet<usize>,
    pub images: Option<Images>,
    /// Way A: kept as long as the control.
    pub registration: Option<Registration>,
    /// Text handed to the control; it must outlive the notification.
    pub text: Vec<u16>,
    /// How often the control asked for a tile's lines, for the text of a
    /// column after the name, and for an item's overlay.
    pub asked: [u32; 3],
    /// The last `LVN_ODCACHEHINT`.
    pub hint: Option<Range<i32>>,
    /// How long the last change took.
    pub took: Duration,
    /// What went wrong, for the status bar.
    pub problem: String,
}

thread_local! {
    pub static SPIKE: RefCell<Option<Spike>> = const { RefCell::new(None) };
}

/// Runs `work` on the state; `None` if it is not there or already in use.
pub fn with<T>(work: impl FnOnce(&mut Spike) -> T) -> Option<T> {
    SPIKE.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(work))
}

/// The local day of a `FILETIME`, counted from 1601-01-01, a Monday.
fn local_day(filetime: i64) -> i64 {
    local_minutes(filetime).map_or(0, |minutes| minutes / 1440)
}

/// Today and the starts of the ranges around it; `now` is a `FILETIME`.
pub fn when(now: i64) -> When {
    let today = local_day(now);
    // 1601-01-01 is 134 774 days before 1970-01-01.
    let (year, month, day) = y_plore::model::civil_from_days(today - 134_774);
    let first = today - (day - 1);
    let (_, _, last) = y_plore::model::civil_from_days(first - 1 - 134_774);
    let mut january = first;
    for _ in 1..month {
        let (_, _, length) = y_plore::model::civil_from_days(january - 1 - 134_774);
        january -= length;
    }
    debug_assert_eq!(
        y_plore::model::civil_from_days(january - 134_774),
        (year, 1, 1)
    );
    When {
        today,
        month: first,
        last_month: first - last,
        year: january,
    }
}

/// `now` as a `FILETIME`.
pub fn now() -> i64 {
    // 1601 to 1970.
    const EPOCH: i64 = 134_774 * DAY;
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(EPOCH, |since| EPOCH + (since.as_nanos() / 100) as i64)
}

fn bold_of(font: HFONT) -> HFONT {
    let mut log = LOGFONTW::default();
    // SAFETY: a font, and a buffer of the size given.
    unsafe {
        GetObjectW(
            font.into(),
            size_of::<LOGFONTW>() as i32,
            Some((&raw mut log).cast()),
        );
        log.lfWeight = 700;
        CreateFontIndirectW(&log)
    }
}

impl Spike {
    pub fn new(parent: HWND, status: HWND, dpi: u32, rows: Vec<Row>, options: Options) -> Self {
        let font = message_font(dpi);
        let mut spike = Self {
            parent,
            list: HWND::default(),
            status,
            dpi,
            font,
            bold: bold_of(font),
            ux: UxDark::load(),
            options,
            rows: Rc::new(rows),
            when: when(now()),
            sections: Rc::default(),
            lines: Vec::new(),
            folded: BTreeSet::new(),
            images: None,
            registration: None,
            text: Vec::with_capacity(128),
            asked: [0; 3],
            hint: None,
            took: Duration::ZERO,
            problem: String::new(),
        };
        spike.regroup();
        spike
    }

    /// The sections and the lines, from the options.
    pub fn regroup(&mut self) {
        let facts: Vec<(String, &Row)> = self.rows.iter().map(|row| (row.text(), row)).collect();
        let facts: Vec<Facts> = facts
            .iter()
            .map(|(name, row)| Facts {
                name,
                extension: row.extension(),
                folder: row.folder,
                size: row.size,
                day: local_day(row.modified),
            })
            .collect();
        self.sections = Rc::new(groups::group(&facts, self.options.grouping, self.when));
        self.folded.clear();
        self.relines();
    }

    pub fn relines(&mut self) {
        self.lines = if self.options.grouped_by() == Some(Way::C) {
            let mut lines = Vec::new();
            for (at, section) in self.sections.list.iter().enumerate() {
                lines.push(Line::Heading(at));
                if !self.folded.contains(&at) {
                    let items = &self.sections.order[section.first..section.first + section.count];
                    lines.extend(items.iter().map(|&row| Line::Item(row)));
                }
            }
            lines
        } else {
            self.sections
                .order
                .iter()
                .map(|&row| Line::Item(row))
                .collect()
        };
    }

    pub fn colors(&self) -> (COLORREF, COLORREF) {
        if self.options.dark {
            (COLORREF(0x0020_2020), COLORREF(0x00F0_F0F0))
        } else {
            // SAFETY: plain system colour queries.
            unsafe {
                (
                    COLORREF(GetSysColor(COLOR_WINDOW)),
                    COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                )
            }
        }
    }

    /// The made-up marks of a row: an overlay's number, and whether it is
    /// faded as a cut file.
    pub fn marks(&self, row: usize) -> (u32, bool) {
        if !self.options.marks {
            return (0, false);
        }
        let overlay = match row % 5 {
            1 => images::MODIFIED,
            3 => images::NEW,
            _ => 0,
        };
        (overlay, row % 11 == 7)
    }

    pub fn describe(&self) -> String {
        let o = &self.options;
        let grouping = match o.grouped_by() {
            Some(way) => format!(
                "by {} ({}, {} sections)",
                o.grouping.name().to_lowercase(),
                way.name(),
                self.sections.list.len()
            ),
            None => "not grouped".to_string(),
        };
        let mut line = format!(
            "{} {} | {} | {grouping} | {} rows | {:.0} ms",
            o.layout.name(),
            o.size(),
            if o.compact { "compact" } else { "normal" },
            self.rows.len(),
            self.took.as_secs_f64() * 1000.0,
        );
        if !self.problem.is_empty() {
            line = format!("PROBLEM: {} | {line}", self.problem);
        }
        line
    }
}
