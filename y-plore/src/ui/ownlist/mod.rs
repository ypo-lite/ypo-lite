//! The list of our own (`docs/design/own-list-plan.md`): a child window that
//! paints the rows itself, behind [`ListControl`] like today's. Its layouts
//! (`docs/design/display-plan.md`): details, rows under a header, as S19
//! measured them; list, small pictures and names down then across, scrolling
//! sideways (step 6); content, full-width rows with the name large and the
//! date and size labelled (step 5); the grid, pictures with their names
//! under them (step 4). Only details has the header and the columns.
//!
//! | File | What |
//! | --- | --- |
//! | `mod.rs` | The window's state, [`ListControl`], scrolling |
//! | `handler.rs` | The window procedure: messages become changes of the state and notices |
//! | `select.rs`, `geometry.rs`, `input.rs` | Selection, places, double click and type-ahead: no window, tested |
//! | `place.rs` | The one layout code (from S18) the places come from: details and grid now, list and groups later |
//! | `columns.rs` | Which columns there are (git's after the name), in what order, how wide |
//! | `fit.rs`, `tip.rs` | A column fitted to its rows (a double click on a divider); the tip over a name |
//! | `paint.rs`, `header.rs` | The rows, one row high; the header control |
//! | `rename.rs` | The rename box, over the name |
//! | `access/` | What a screen reader sees: UI Automation providers, and the events |
//!
//! **Each list window has its own state**, behind its window procedure, never
//! one for the process. Calls to Windows that send messages (the scroll bar,
//! the header, the focus, painting at once) re-enter the procedure: **no
//! borrow of the state is held across such a call**. A change is made inside
//! [`with`], then Windows is called.
//!
//! The list copies nothing of the listing: it reads the shared
//! [`Rows`](crate::ui::view::rows::Rows) when it paints or maps a row to an
//! entry, and tells the view what the user did by a `WM_NOTIFY` to the parent
//! ([`Notice`]), sent only from the user's own input, never from a call of
//! the view.
//!
//! Screen readers: `access/` (UI Automation), which names a row by its item.
//!
//! What Windows' list view does is all here (step 7 of the plan); what is left is the
//! gate, step 8.

pub mod access;
mod columns;
mod fit;
mod geometry;
mod gesture;
mod handler;
mod header;
mod input;
mod paint;
mod place;
mod rename;
mod select;
mod tip;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontIndirectW, DeleteObject, GetDC, GetObjectW, GetTextExtentPoint32W, GetTextMetricsW,
    HFONT, InvalidateRect, LOGFONTW, ReleaseDC, SelectObject, TEXTMETRICW, UpdateWindow,
};
use windows::Win32::UI::Controls::{CloseThemeData, HTHEME, NMHDR, SetScrollInfo, SetWindowTheme};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MoveWindow, SB_HORZ, SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SW_HIDE, SW_INVALIDATE,
    SW_SHOW, ScrollWindowEx, SendMessageW, ShowWindow, WINDOW_EX_STYLE, WM_NOTIFY, WM_THEMECHANGED,
    WS_CHILD, WS_CLIPCHILDREN, WS_HSCROLL, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowSpec};
use y_plore::controls::dark::UxDark;
use y_plore::controls::text::{scale, wide};
use y_plore::listing::SortKey;
use y_plore::model::display::{Display, Layout, Spacing};

use crate::ui::listimages;
use crate::ui::view::control::{Area, ListControl, Notice};
use crate::ui::view::rows::{SharedRows, colors};

pub use columns::Column;
use columns::Columns;
use geometry::{Cells, Geometry, key_target};
use gesture::{Gesture, between};
use handler::Handler;
use input::{DoubleClick, Typed};
use place::Arrow;
use select::{Keys, Order, Picker};

const CLASS: &str = "YpoLite.YPlore.OwnList";

/// The room a row has above and below its picture together, at 100 %: compact
/// spacing (the light display, as y-plore always was), then normal.
const COMPACT_ROOM: i32 = 4;
const NORMAL_ROOM: i32 = 14;

/// The timer that scrolls while a rectangle is drawn past the edge.
const SCROLL_TIMER: usize = 1;
/// The timer of a second click on a name that is selected: when it ends
/// without a third, the name is edited.
const RENAME_TIMER: usize = 2;

/// `NMHDR::code` of the notice a list sends its parent (a private number: the
/// controls' own are near zero from below).
const NOTICE: u32 = 0x4F57_0001;

/// What a notice's `WM_NOTIFY` points to.
#[repr(C)]
struct Message {
    header: NMHDR,
    notice: Cell<Option<Notice>>,
}

/// Tells the parent what the user did, and waits for it to have heard.
fn notify(hwnd: HWND, parent: HWND, notice: Notice) {
    let message = Message {
        header: NMHDR {
            hwndFrom: hwnd,
            idFrom: 0,
            code: NOTICE,
        },
        notice: Cell::new(Some(notice)),
    };
    // SAFETY: a synchronous message to our parent; `message` lives over it.
    unsafe {
        SendMessageW(
            parent,
            WM_NOTIFY,
            Some(WPARAM(0)),
            Some(LPARAM(&message as *const Message as isize)),
        );
    }
}

#[derive(Clone, Copy)]
struct Metrics {
    /// A row's height; the grid's, a cell's.
    row: i32,
    /// The picture's side.
    picture: i32,
    /// Where a picture starts: details, from the left; grid, from the cell's
    /// top.
    indent: i32,
    /// The grid's cell's width; 0 in details.
    cell: i32,
}

/// The content layout's name: the list's font a fifth larger (S18's), and
/// struck through for a deleted item. Made from the list's font, freed when
/// dropped.
struct Large {
    plain: HFONT,
    struck: HFONT,
    /// A line's height.
    height: i32,
}

impl Large {
    fn new(font: HFONT) -> Self {
        let mut log = LOGFONTW::default();
        // SAFETY: a font of the view's, and a buffer of the size given; the
        // fonts made are ours, deleted by `Drop`.
        unsafe {
            GetObjectW(
                font.into(),
                size_of::<LOGFONTW>() as i32,
                Some((&raw mut log).cast()),
            );
            log.lfHeight = log.lfHeight * 6 / 5;
            let plain = CreateFontIndirectW(&log);
            log.lfStrikeOut = 1;
            let struck = CreateFontIndirectW(&log);
            Self {
                plain,
                struck,
                height: line_height(plain),
            }
        }
    }
}

impl Drop for Large {
    fn drop(&mut self) {
        for font in [self.plain, self.struck] {
            // SAFETY: our own fonts, selected nowhere once painting ended.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

/// Where a content row's texts go, in the coordinates of its `area`.
struct ContentPlaces {
    /// The highlight's left and right.
    highlight: (i32, i32),
    /// Where the picture's left is.
    picture: i32,
    /// The name, and the line under it (its type, git's words).
    name: RECT,
    second: RECT,
    /// The right column's two lines: the date, the size.
    right_first: RECT,
    right_second: RECT,
}

struct State {
    hwnd: HWND,
    parent: HWND,
    header: HWND,
    dpi: u32,
    dark: bool,
    /// The visual style the rows' states are drawn with, as Windows' list view
    /// draws them (opened when painting; none if the style cannot be had).
    theme: HTHEME,
    /// The text colour of the header (a `COLORREF`), once a theme was applied.
    header_text: Option<u32>,
    rows: SharedRows,
    /// How many rows there are, as the view last said.
    count: usize,
    /// Which listing the rows are of: it changes with each folder shown (or
    /// read again), so that what a screen reader holds of the one is not taken
    /// for the other's.
    generation: u64,
    /// What the screen readers were told.
    said: access::Said,
    picker: Picker,
    hover: Option<usize>,
    /// The folder row that files dragged over the list would go into.
    drop: Option<usize>,
    /// The selection painted as the focus pane's or not, whatever has the
    /// keyboard (`ListControl::set_emphasis`).
    emphasis: Option<bool>,
    /// Pixels scrolled.
    scroll: i32,
    /// Pixels the columns are scrolled to the left.
    scroll_x: i32,
    /// The columns shown, and how wide.
    columns: Columns,
    /// The column of each item of the header, by the item's number (not its
    /// place: the user moves them).
    items: Vec<Column>,
    /// The sort the header shows.
    sort: (SortKey, bool),
    /// The tab's display: its layout, compact or normal spacing.
    layout: Layout,
    spacing: Spacing,
    /// The grid's column the keyboard was last in: up and down keep it.
    slot: usize,
    /// The side of the pictures, in pixels (the tab's size, scaled).
    picture: i32,
    font_height: i32,
    /// The content layout's name font.
    large: Large,
    /// The list layout: the widest name of the listing, in pixels, and how
    /// far it was measured (the listing's generation, its entries).
    widest: i32,
    measured: (u64, usize),
    /// The grid: the focused item's name opened over the cells below, as
    /// last painted (the row, the client area it covers).
    opened: Option<(usize, RECT)>,
    /// Where a row's texts are built.
    units: Vec<u16>,
    typed: Typed,
    clicks: DoubleClick,
    /// What the left button is doing.
    gesture: Gesture,
    /// The rename box, while there is one.
    edit: Option<rename::Edit>,
    /// The tooltip over a name, and the text it was last given.
    tip: HWND,
    tip_text: Vec<u16>,
}

/// The window's state; `None` until the window exists. Shared by the window
/// procedure and the [`OwnList`] the view holds.
type Core = Rc<RefCell<Option<State>>>;

/// Runs `work` on the state; `None` if there is none or it is in use.
fn with<T>(core: &Core, work: impl FnOnce(&mut State) -> T) -> Option<T> {
    core.try_borrow_mut().ok()?.as_mut().map(work)
}

/// Runs `work` with the rows mapped to entries as the listing says.
fn ordered<T>(rows: &SharedRows, count: usize, work: impl FnOnce(&Order) -> T) -> T {
    let guard = rows.try_borrow().ok();
    let entry = |row: usize| {
        guard
            .as_ref()
            .and_then(|rows| rows.listing.row(row))
            .map(|(index, _)| index)
    };
    let order = Order {
        rows: if guard.is_some() { count } else { 0 },
        entry: &entry,
    };
    work(&order)
}

fn line_height(font: HFONT) -> i32 {
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: the screen's DC, given back at once, with its font put back.
    unsafe {
        let dc = GetDC(None);
        let old = SelectObject(dc, font.into());
        let _ = GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
    }
    metrics.tmHeight.max(1)
}

/// What a key did.
enum Key {
    /// The focus moved (or the selection changed): show this row.
    Moved(Option<usize>),
    /// Enter on this row.
    Open(usize),
    /// Not ours: the view decides.
    Forward,
    Ignore,
}

impl State {
    /// Lets go of the visual style: it is opened again when painting, as the
    /// theme, the dark mode or the DPI changed.
    fn close_theme(&mut self) {
        if !self.theme.is_invalid() {
            // SAFETY: a theme this list opened, closed once.
            let _ = unsafe { CloseThemeData(self.theme) };
            self.theme = HTHEME::default();
        }
    }

    fn metrics(&self) -> Metrics {
        let picture = self.picture;
        let px = |value| scale(value, self.dpi);
        let roomy = |tight, wide| {
            px(match self.spacing {
                Spacing::Compact => tight,
                Spacing::Normal => wide,
            })
        };
        if self.layout == Layout::List {
            // As details' rows, in columns as wide as the widest name (the
            // list view's own way: one width for all), within limits.
            let room = match self.spacing {
                Spacing::Compact => COMPACT_ROOM,
                Spacing::Normal => NORMAL_ROOM,
            };
            let name = self.widest.clamp(px(60), px(320));
            return Metrics {
                row: (picture + px(room)).max(self.font_height + 2),
                picture,
                indent: px(6),
                cell: px(6) + picture + px(6) + name + px(14),
            };
        }
        if self.layout == Layout::Content {
            // S18's content: the picture, the name and a line under it.
            return Metrics {
                row: picture.max(self.large.height + self.font_height + px(2)) + roomy(6, 16),
                picture,
                indent: px(30),
                cell: 0,
            };
        }
        if self.layout == Layout::Grid {
            // S18's grid: the picture, then two lines of name.
            let indent = roomy(3, 6);
            return Metrics {
                row: indent + picture + px(GRID_GAP) + 2 * self.font_height + roomy(4, 8),
                picture,
                indent,
                cell: (picture + roomy(16, 28)).max(roomy(72, 76)),
            };
        }
        // Around the picture: S18's compact details, or the room of normal
        // spacing (set by eye beside Explorer's).
        let room = match self.spacing {
            Spacing::Compact => COMPACT_ROOM,
            Spacing::Normal => NORMAL_ROOM,
        };
        Metrics {
            // Never less than the text.
            row: (picture + scale(room, self.dpi)).max(self.font_height + 2),
            picture,
            indent: px(6),
            cell: 0,
        }
    }

    fn grid(&self) -> bool {
        self.layout == Layout::Grid
    }

    /// Whether the rows have columns under a header: details only.
    fn has_columns(&self) -> bool {
        self.layout.has_columns()
    }

    fn content(&self) -> bool {
        self.layout == Layout::Content
    }

    fn list(&self) -> bool {
        self.layout == Layout::List
    }

    /// The list layout: the widest name measured, from where it was left
    /// (the listing grows as it is read); again from the start for another
    /// listing, another font, or fewer entries. Nothing in other layouts.
    fn measure_names(&mut self) {
        if !self.list() {
            return;
        }
        let Ok(rows) = self.rows.try_borrow() else {
            return;
        };
        let entries = rows.listing.len();
        let (generation, done) = self.measured;
        let start = if generation == self.generation && done <= entries {
            done
        } else {
            self.widest = 0;
            0
        };
        if start < entries {
            let mut widest = self.widest;
            // SAFETY: our own window's DC, given back at once with its font
            // put back; each name is read where the listing keeps it.
            unsafe {
                let dc = GetDC(Some(self.hwnd));
                let old = SelectObject(dc, rows.font.into());
                let mut size = SIZE::default();
                for index in start..entries {
                    let _ = GetTextExtentPoint32W(dc, rows.listing.name(index), &mut size);
                    widest = widest.max(size.cx);
                }
                SelectObject(dc, old);
                ReleaseDC(Some(self.hwnd), dc);
            }
            self.widest = widest;
        }
        self.measured = (self.generation, entries);
    }

    /// The font a name is written in, for the box and the tip too.
    fn name_font(&self, list_font: HFONT) -> HFONT {
        if self.content() {
            self.large.plain
        } else {
            list_font
        }
    }

    /// Where a content row's texts go, its row being `area` (full width).
    /// The right column starts at the same place in every row: about two
    /// thirds across (S18), never on the name's minimum room.
    fn content_places(&self, area: RECT) -> ContentPlaces {
        let metrics = self.metrics();
        let px = |value| scale(value, self.dpi);
        let right_edge = area.right - px(18);
        let picture = area.left + metrics.indent;
        let name_left = picture + metrics.picture + px(8);
        let column = (area.left + (area.right - area.left) * 63 / 100).max(name_left + px(120));
        let (large, plain) = (self.large.height, self.font_height);
        let top = area.top + (area.bottom - area.top - large - plain) / 2;
        let line = |left, right, top, height| RECT {
            left,
            top,
            right,
            bottom: top + height,
        };
        ContentPlaces {
            highlight: (area.left + px(5), right_edge),
            picture,
            name: line(name_left, column - px(8), top, large),
            second: line(name_left, column - px(8), top + large, plain),
            right_first: line(column, right_edge - px(8), top, large),
            right_second: line(column, right_edge - px(8), top + large, plain),
        }
    }

    fn geometry(&self) -> Geometry {
        let (width, height) = window::client_size(self.hwnd);
        let metrics = self.metrics();
        let grid = self.grid().then(|| Cells {
            width: metrics.cell,
            left: scale(5, self.dpi),
            inset: scale(18, self.dpi),
        });
        let columns = self.has_columns();
        let list = self.list().then_some(metrics.cell);
        let mut g = Geometry {
            row: metrics.row,
            // Without columns, no header, and nothing to scroll sideways.
            top: if columns { scale(26, self.dpi) } else { 0 },
            width,
            height,
            scroll: self.scroll,
            // The list scrolls sideways along its columns.
            scroll_x: if columns || list.is_some() {
                self.scroll_x
            } else {
                0
            },
            content: if columns { self.columns.total() } else { width },
            rows: self.count,
            grid,
            list,
        };
        if list.is_some() {
            // How far the columns go: what scrolls sideways.
            g.content = g.length();
        }
        g
    }

    /// The grid: the picture's rectangle in a cell.
    fn grid_picture(&self, cell: RECT) -> RECT {
        let metrics = self.metrics();
        let left = (cell.left + cell.right - metrics.picture) / 2;
        let top = cell.top + metrics.indent;
        RECT {
            left,
            top,
            right: left + metrics.picture,
            bottom: top + metrics.picture,
        }
    }

    /// The grid: where a cell's name is written, its two lines.
    fn grid_label(&self, cell: RECT) -> RECT {
        let (pad, picture) = (scale(GRID_GAP, self.dpi), self.grid_picture(cell));
        RECT {
            left: cell.left + pad,
            top: picture.bottom + pad,
            right: cell.right - pad,
            bottom: picture.bottom + pad + 2 * self.font_height,
        }
    }

    /// Where `row`'s name is written, in the client area: details, its cell
    /// of the name's column, one line high as the row; grid, its two lines.
    fn name_area(&self, row: usize) -> Option<RECT> {
        if row >= self.count {
            return None;
        }
        let g = self.geometry();
        if self.grid() {
            return g.cell(row).map(|cell| self.grid_label(cell));
        }
        if self.content() {
            return g.cell(row).map(|cell| self.content_places(cell).name);
        }
        if self.list() {
            let (metrics, pad) = (self.metrics(), scale(6, self.dpi));
            return g.cell(row).map(|cell| RECT {
                left: cell.left + metrics.indent + metrics.picture + pad,
                right: cell.right - pad,
                ..cell
            });
        }
        let (metrics, pad) = (self.metrics(), scale(6, self.dpi));
        let top = g.row_top(row);
        Some(RECT {
            left: metrics.indent + metrics.picture + pad - self.scroll_x,
            top,
            right: self.columns.width(Column::Name) - pad - self.scroll_x,
            bottom: top + g.row,
        })
    }

    /// The grid: the part of `row`'s name its text covers (its width, on one
    /// line, or the two lines when it needs more).
    fn grid_text(&self, row: usize) -> Option<RECT> {
        let area = self.name_area(row)?;
        let rows = self.rows.try_borrow().ok()?;
        let (entry, _) = rows.listing.row(row)?;
        let wide = rename::width_of(self.hwnd, rows.font, &rows.name(entry));
        let room = area.right - area.left;
        if wide >= room {
            return Some(area);
        }
        let left = area.left + (room - wide) / 2;
        Some(RECT {
            left,
            top: area.top,
            right: left + wide,
            bottom: area.top + self.font_height,
        })
    }

    /// The grid's focused item when it is selected and its name needs more
    /// than its cell's two lines: the row, and the client area its whole name
    /// takes from the cell's label down (over the cells below, to the
    /// window's bottom at most), Explorer's way. Measured on `dc`, whose font
    /// it changes. Not while the name is being edited.
    fn opening(
        &self,
        rows: &crate::ui::view::rows::Rows,
        dc: windows::Win32::Graphics::Gdi::HDC,
    ) -> Option<(usize, RECT)> {
        use windows::Win32::Graphics::Gdi::{
            DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_NOPREFIX, DT_WORDBREAK, DrawTextW,
        };
        if !self.grid() || self.edit.is_some() {
            return None;
        }
        let row = self.picker.focus?;
        let (index, _) = rows.listing.row(row)?;
        if !self.picker.selection.has(index) {
            return None;
        }
        let label = self.name_area(row)?;
        let mut name = rows.listing.name(index).to_vec();
        if name.is_empty() {
            return None;
        }
        let mut whole = label;
        // SAFETY: a DC of the caller's, given our font; a text not empty.
        let high = unsafe {
            SelectObject(dc, rows.font.into());
            DrawTextW(
                dc,
                &mut name,
                &mut whole,
                DT_CALCRECT | DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
            )
        };
        if high <= 2 * self.font_height {
            return None;
        }
        let pad = scale(GRID_GAP, self.dpi);
        let g = self.geometry();
        Some((
            row,
            RECT {
                left: label.left - pad,
                top: label.top - pad,
                right: label.right + pad,
                bottom: (label.top + high + pad).min(g.height),
            },
        ))
    }

    /// The rows the rectangle from `from` (a client x, a height among the
    /// rows) to the client point `to` touches.
    fn rubber_rows(&self, from: (i32, i32), to: (i32, i32)) -> Vec<usize> {
        let g = self.geometry();
        let (left, top, right, bottom) = between(from, (to.0 + g.scroll_x, g.content_y(to.1)));
        if self.grid() || self.list() {
            return g.cells_touched(left, top, right, bottom);
        }
        let across = g.content;
        if right < 0 || left >= across {
            return Vec::new();
        }
        g.rows_touched(top, bottom).into_iter().flatten().collect()
    }

    /// The rectangle being drawn, in the client area, kept under the header
    /// and inside the window; none if there is none.
    fn rubber_client(&self) -> Option<RECT> {
        let Gesture::Rubber { from, to, .. } = &self.gesture else {
            return None;
        };
        let g = self.geometry();
        let (left, top, right, bottom) =
            between((from.0 - g.scroll_x, from.1 - g.scroll + g.top), *to);
        Some(RECT {
            left,
            top: top.max(g.top),
            right: right + 1,
            bottom: (bottom + 1).min(g.height),
        })
        .filter(|band| band.right > band.left && band.bottom > band.top)
    }

    /// The pointer is at `point` while a rectangle is drawn: what it touches
    /// is the selection (with what was before, if Ctrl was held).
    fn update_rubber(&mut self, point: (i32, i32)) {
        let Gesture::Rubber { from, base, .. } = std::mem::take(&mut self.gesture) else {
            return;
        };
        let rows = self.rubber_rows(from, point);
        self.pick(|picker, order| picker.rubber(base.as_ref(), rows, order));
        self.gesture = Gesture::Rubber {
            from,
            to: point,
            base,
        };
    }

    /// Whether the point (`x`, `y`) is on `row`'s name's text (not on the
    /// rest of the row): where a second click starts a rename.
    fn on_label(&self, row: usize, x: i32, y: i32) -> bool {
        if self.grid() {
            return self.grid_text(row).is_some_and(|text| inside(text, x, y));
        }
        if self.content() || self.list() {
            let Some(area) = self.name_area(row) else {
                return false;
            };
            let Ok(rows) = self.rows.try_borrow() else {
                return false;
            };
            let Some((entry, _)) = rows.listing.row(row) else {
                return false;
            };
            let font = self.name_font(rows.font);
            let wide = rename::width_of(self.hwnd, font, &rows.name(entry));
            let text = RECT {
                right: (area.left + wide).min(area.right),
                ..area
            };
            return inside(text, x, y);
        }
        let Ok(rows) = self.rows.try_borrow() else {
            return false;
        };
        let Some((entry, _)) = rows.listing.row(row) else {
            return false;
        };
        let metrics = self.metrics();
        let left = metrics.indent + metrics.picture + scale(6, self.dpi);
        let wide = rename::width_of(self.hwnd, rows.font, &rows.name(entry));
        (left..left + wide.min(self.columns.width(Column::Name) - left))
            .contains(&(x + self.scroll_x))
    }

    /// The item at a point of the client area. In the grid, only on its
    /// picture or its name's text: the rest of a cell is empty space, where a
    /// rectangle starts.
    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        // A name opened over the cells below is its item's.
        if let Some((row, area)) = self.opened
            && self.grid()
            && inside(area, x, y)
        {
            return Some(row);
        }
        let g = self.geometry();
        let row = g.row_at(x + g.scroll_x, y, g.content)?;
        if !self.grid() {
            return Some(row);
        }
        let on_picture = g
            .cell(row)
            .is_some_and(|cell| inside(self.grid_picture(cell), x, y));
        (on_picture || self.on_label(row, x, y)).then_some(row)
    }

    /// Runs `work` on the picker, with the rows mapped to entries.
    fn pick<T>(&mut self, work: impl FnOnce(&mut Picker, &Order) -> T) -> T {
        ordered(&self.rows, self.count, |order| {
            work(&mut self.picker, order)
        })
    }

    fn on_key(&mut self, code: u16, keys: Keys) -> Key {
        if code == VK_SPACE.0 && keys.control {
            return Key::Moved(self.pick(|picker, order| picker.toggle_focused(order)));
        }
        if code == u16::from(b'A') && keys.control && !keys.shift {
            self.pick(|picker, order| picker.select_all(order));
            return Key::Moved(self.picker.focus);
        }
        if code == VK_RETURN.0 {
            return match (keys.control, self.picker.focus) {
                (false, Some(row)) => Key::Open(row),
                (false, None) => Key::Ignore,
                // Ctrl+Enter opens tabs: the view decides.
                (true, _) => Key::Forward,
            };
        }
        if self.grid() || self.list() {
            return self.grid_key(code, keys);
        }
        let page = self.geometry().rows_per_page();
        match key_target(code, self.picker.focus, self.count, page) {
            Some(row) => {
                self.pick(|picker, order| picker.go(row, keys, order));
                Key::Moved(Some(row))
            }
            None => Key::Forward,
        }
    }

    /// A key of movement in the grid or the list: the arrows go both ways
    /// (the list's up and down go through the items in order), a page is a
    /// view's height (the list's: its width).
    fn grid_key(&mut self, code: u16, keys: Keys) -> Key {
        let last = match self.count.checked_sub(1) {
            Some(last) => last,
            None => return Key::Forward,
        };
        let g = self.geometry();
        let arrow = match code {
            c if c == VK_UP.0 => Some(Arrow::Up),
            c if c == VK_DOWN.0 => Some(Arrow::Down),
            c if c == VK_LEFT.0 => Some(Arrow::Left),
            c if c == VK_RIGHT.0 => Some(Arrow::Right),
            _ => None,
        };
        let focus = self.picker.focus;
        let wanted = match (arrow, focus) {
            // At an edge the focus stays.
            (Some(arrow), Some(at)) => g.step(at, arrow, self.slot).unwrap_or(at),
            (Some(_), None) => 0,
            _ if code == VK_HOME.0 => 0,
            _ if code == VK_END.0 => last,
            _ if code == VK_PRIOR.0 || code == VK_NEXT.0 => {
                g.page(focus.unwrap_or(0), code == VK_NEXT.0, self.slot)
            }
            _ => return Key::Forward,
        };
        // Up and down keep the column, to come back to it past a short lane.
        if !matches!(arrow, Some(Arrow::Up | Arrow::Down)) {
            self.slot = g.slot_of(wanted);
        }
        self.pick(|picker, order| picker.go(wanted, keys, order));
        Key::Moved(Some(wanted))
    }

    /// A character typed: the next item whose name starts with what was typed.
    fn type_ahead(&mut self, character: char) -> Option<usize> {
        if character.is_control() || !self.typed.add(character, std::time::Instant::now()) {
            return None;
        }
        let start = self
            .picker
            .focus
            .map_or(0, |at| at + usize::from(self.typed.is_first()));
        let found = self
            .rows
            .try_borrow()
            .ok()?
            .listing
            .find_prefix(start, self.typed.text())?;
        self.pick(|picker, order| picker.go(found, Keys::default(), order));
        Some(found)
    }
}

/// The room between the grid's picture and its name, and at the name's sides,
/// at 100 %.
pub(super) const GRID_GAP: i32 = 3;

fn inside(area: RECT, x: i32, y: i32) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

/// Repaints the window.
fn repaint(core: &Core) {
    if let Some(hwnd) = with(core, |s| s.hwnd) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// Keeps the scroll position inside the rows, and shows it on the bar.
fn update_scroll(core: &Core) {
    let Some((hwnd, down, across)) = with(core, |s| {
        let g = s.geometry();
        s.scroll = g.clamp(s.scroll);
        s.scroll_x = g.clamp_x(s.scroll_x);
        let down = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (g.content_height() - 1).max(0),
            nPage: g.view_height() as u32,
            nPos: s.scroll,
            ..Default::default()
        };
        // The bar is there only when the columns do not fit.
        let across = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (g.content - 1).max(0),
            nPage: g.width.max(1) as u32,
            nPos: s.scroll_x,
            ..Default::default()
        };
        (s.hwnd, down, across)
    }) else {
        return;
    };
    // SAFETY: our own window's scroll bars; nothing is borrowed.
    unsafe {
        SetScrollInfo(hwnd, SB_VERT, &down, true);
        SetScrollInfo(hwnd, SB_HORZ, &across, true);
    }
}

/// The header follows the window's width, and the scroll bar its height.
/// Which columns are shown, or their order or widths, changed from outside the
/// header: its items are made again, and the rows follow.
fn columns_changed(core: &Core) {
    let Some((header, columns, sort)) = with(core, |s| {
        s.items = s.columns.shown().collect();
        // The sideways scroll may now be past the end.
        s.scroll_x = 0;
        (s.header, s.columns, s.sort)
    }) else {
        return;
    };
    header::rebuild(header, &columns, sort);
    layout(core);
}

fn layout(core: &Core) {
    update_scroll(core);
    place_header(core);
    repaint(core);
    rename::fit(core);
}

/// The header goes with the columns: scrolled to the left as they are, and as
/// wide as they are if that is more than the window. The grid has none.
fn place_header(core: &Core) {
    let Some((header, left, width, top, grid)) = with(core, |s| {
        let g = s.geometry();
        (
            s.header,
            -g.scroll_x,
            g.width.max(g.content),
            g.top,
            !s.has_columns(),
        )
    }) else {
        return;
    };
    // SAFETY: our own child; nothing is borrowed.
    unsafe {
        let _ = ShowWindow(header, if grid { SW_HIDE } else { SW_SHOW });
        if !grid {
            let _ = MoveWindow(header, left, 0, width, top, true);
        }
    }
}

/// Scrolls the columns to `wanted` pixels from the left.
fn scroll_x_to(core: &Core, wanted: i32) {
    let Some((hwnd, before)) = with(core, |s| (s.hwnd, s.scroll_x)) else {
        return;
    };
    // What waits to be painted is painted where it is, before anything moves.
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { UpdateWindow(hwnd) };
    let Some(after) = with(core, |s| {
        s.scroll_x = s.geometry().clamp_x(wanted);
        s.hover = None;
        s.scroll_x
    }) else {
        return;
    };
    if after == before {
        return;
    }
    update_scroll(core);
    place_header(core);
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    // A name being edited goes with its row.
    rename::fit(core);
}

/// Scrolls to `wanted` pixels. What stays on the screen is moved by Windows,
/// and only the rows that come in are painted.
fn scroll_to(core: &Core, wanted: i32) {
    let Some((hwnd, before)) = with(core, |s| (s.hwnd, s.scroll)) else {
        return;
    };
    // What waits to be painted is painted where it is, before anything moves.
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { UpdateWindow(hwnd) };
    let Some((after, area)) = with(core, |s| {
        let g = s.geometry();
        s.scroll = g.clamp(wanted);
        s.hover = None;
        let area = RECT {
            left: 0,
            top: g.top,
            right: g.width,
            bottom: g.height,
        };
        (s.scroll, area)
    }) else {
        return;
    };
    if after == before {
        return;
    }
    update_scroll(core);
    // SAFETY: our own window, a rectangle that lives over the calls.
    unsafe {
        if (after - before).abs() < area.bottom - area.top {
            ScrollWindowEx(
                hwnd,
                0,
                before - after,
                Some(&raw const area),
                Some(&raw const area),
                None,
                None,
                SW_INVALIDATE,
            );
        } else {
            let _ = InvalidateRect(Some(hwnd), Some(&area), false);
        }
    }
    // A name being edited goes with its row.
    rename::fit(core);
}

/// Scrolls as little as needed for `row` to show (the list: sideways).
fn show_row(core: &Core, row: usize) {
    if let Some((wanted, sideways)) = with(core, |s| {
        let g = s.geometry();
        (g.scroll_to_show(row), g.sideways())
    }) {
        if sideways {
            scroll_x_to(core, wanted);
        } else {
            scroll_to(core, wanted);
        }
    }
}

/// The list, as the view holds it.
pub struct OwnList {
    core: Core,
    hwnd: HWND,
}

impl OwnList {
    pub fn create(parent: HWND, dpi: u32, font: HFONT, rows: SharedRows) -> Result<Self> {
        let core = Core::default();
        let spec = WindowSpec::new(CLASS, "")
            .with_style(
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | WS_CLIPCHILDREN,
                WINDOW_EX_STYLE(0),
            )
            .with_owner(parent);
        let hwnd = window::create(&spec, Box::new(Handler { core: core.clone() }))?;
        let columns = Columns::new(dpi, None);
        let sort = (SortKey::Name, false);
        let header = header::make(hwnd, font, &columns, sort)?;
        // SAFETY: our own window; a literal.
        let _ = unsafe { SetWindowTheme(hwnd, windows::core::w!("Explorer"), PCWSTR::null()) };
        *core.borrow_mut() = Some(State {
            hwnd,
            parent,
            header,
            dpi,
            dark: false,
            theme: HTHEME::default(),
            header_text: None,
            rows,
            count: 0,
            generation: 0,
            said: access::Said::default(),
            picker: Picker::default(),
            hover: None,
            drop: None,
            emphasis: None,
            scroll: 0,
            scroll_x: 0,
            items: columns.shown().collect(),
            columns,
            sort,
            layout: Layout::default(),
            spacing: Spacing::default(),
            slot: 0,
            picture: listimages::base(),
            font_height: line_height(font),
            large: Large::new(font),
            widest: 0,
            measured: (u64::MAX, 0),
            opened: None,
            units: Vec::with_capacity(300),
            typed: Typed::default(),
            clicks: DoubleClick::default(),
            gesture: Gesture::None,
            edit: None,
            tip: HWND::default(),
            tip_text: Vec::new(),
        });
        update_scroll(&core);
        tip::create(&core, hwnd);
        Ok(Self { core, hwnd })
    }
}

impl ListControl for OwnList {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }

    fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Notice>)> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.hwnd || header.code != NOTICE {
            return None;
        }
        // SAFETY: our own `notify` sent this code, with a `Message`.
        let message = unsafe { &*(lparam.0 as *const Message) };
        Some((LRESULT(0), message.notice.take()))
    }

    fn set_dpi(&mut self, dpi: u32, font: HFONT, git: Option<bool>) {
        let Some((header, columns, sort)) = with(&self.core, |s| {
            let before = s.dpi;
            s.dpi = dpi;
            s.close_theme();
            s.font_height = line_height(font);
            s.large = Large::new(font);
            // Another font: the names are measured again.
            s.measured = (u64::MAX, 0);
            s.measure_names();
            s.columns.rescale(before, dpi);
            s.columns.set_git(dpi, git);
            s.items = s.columns.shown().collect();
            (s.header, s.columns, s.sort)
        }) else {
            return;
        };
        // SAFETY: our own header.
        unsafe {
            SendMessageW(
                header,
                windows::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(0)),
            );
        }
        header::rebuild(header, &columns, sort);
        layout(&self.core);
    }

    fn apply_theme(&mut self, ux: &UxDark, dark: bool) {
        let (_, text) = colors(dark);
        let Some(header) = with(&self.core, |s| {
            s.dark = dark;
            s.header_text = Some(text.0);
            s.header
        }) else {
            return;
        };
        // The scroll bar takes the window's theme.
        ux.allow_for_window(self.hwnd, dark);
        let name = wide(if dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        // SAFETY: our own window; a NUL-terminated name.
        unsafe {
            let _ = SetWindowTheme(self.hwnd, PCWSTR(name.as_ptr()), PCWSTR::null());
            SendMessageW(self.hwnd, WM_THEMECHANGED, None, None);
            let _ = InvalidateRect(Some(self.hwnd), None, true);
        }
        header::apply_theme(header, ux, dark);
        tip::apply_theme(&self.core, ux, dark);
    }

    /// The git column comes and goes with the repository (`Some(words)` shows
    /// it, after the name).
    fn set_git_column(&mut self, git: Option<bool>, dpi: u32) {
        let Some((header, columns, sort)) = with(&self.core, |s| {
            s.columns.set_git(dpi, git);
            s.items = s.columns.shown().collect();
            (s.header, s.columns, s.sort)
        }) else {
            return;
        };
        header::rebuild(header, &columns, sort);
        layout(&self.core);
    }

    #[cfg(test)]
    fn has_git_column(&self) -> bool {
        with(&self.core, |s| s.columns.has_git()) == Some(true)
    }

    fn set_display(&mut self, display: Display) {
        let changed = with(&self.core, |s| {
            let picture = listimages::pixels(display.size());
            if s.layout == display.layout && s.spacing == display.spacing && s.picture == picture {
                return false;
            }
            // The item at the top stays at the top, at its new place.
            let before = s.geometry();
            let top = before.first_row();
            // How far the view starts into that item's lane.
            let into = (before.top - before.row_top(top)).max(0);
            s.layout = display.layout;
            s.spacing = display.spacing;
            s.picture = picture;
            s.slot = 0;
            s.measure_names();
            let after = s.geometry();
            if after.sideways() {
                // The list: that item's column at the left.
                s.scroll = 0;
                s.scroll_x = after.scroll_to_top(top);
            } else {
                if before.sideways() {
                    s.scroll_x = 0;
                }
                // The lane's place among the lanes, as the content counts.
                let at = after.content_y(after.row_top(top));
                s.scroll = after.clamp(at + into * after.row / before.row.max(1));
            }
            s.hover = None;
            true
        });
        if changed == Some(true) {
            rename::cancel(&self.core);
            layout(&self.core);
        }
    }

    fn set_sort_arrow(&mut self, key: SortKey, descending: bool) {
        let sort = (key, descending);
        if let Some((header, items)) = with(&self.core, |s| {
            s.sort = sort;
            (s.header, s.items.clone())
        }) {
            header::set_arrow(header, &items, sort);
        }
    }

    fn set_count(&mut self, rows: usize, growing: bool) {
        if !growing {
            // Another folder: a name being edited is not of it.
            rename::cancel(&self.core);
        }
        with(&self.core, |s| {
            s.count = rows;
            if !growing {
                s.picker = Picker::default();
                s.scroll = 0;
                s.hover = None;
                s.drop = None;
                s.clicks.forget();
                s.gesture = Gesture::None;
                s.generation += 1;
                // The list starts at its left; details keep their columns.
                if s.list() {
                    s.scroll_x = 0;
                }
            }
            s.measure_names();
        });
        update_scroll(&self.core);
        repaint(&self.core);
        if !growing {
            access::rows_changed(&self.core, false);
            access::announce(&self.core);
        }
    }

    fn reset(
        &mut self,
        rows: usize,
        selected: &[usize],
        focused: Option<usize>,
        anchor: Option<usize>,
    ) {
        with(&self.core, |s| {
            s.count = rows;
            s.hover = None;
            s.measure_names();
            s.pick(|picker, order| picker.reset(order, selected, focused, anchor));
        });
        update_scroll(&self.core);
        repaint(&self.core);
        access::rows_changed(&self.core, true);
        access::announce(&self.core);
    }

    fn next_selected(&self, after: Option<usize>) -> Option<usize> {
        with(&self.core, |s| {
            s.pick(|picker, order| picker.next_selected(after, order))
        })
        .flatten()
    }

    fn selected_count(&self) -> usize {
        with(&self.core, |s| s.picker.selection.count()).unwrap_or(0)
    }

    fn focused(&self) -> Option<usize> {
        with(&self.core, |s| s.picker.focus).flatten()
    }

    fn anchor(&self) -> Option<usize> {
        with(&self.core, |s| s.picker.anchor).flatten()
    }

    fn select(&mut self, row: usize) {
        with(&self.core, |s| {
            s.pick(|picker, order| picker.set(row, true, order))
        });
        repaint(&self.core);
        access::announce(&self.core);
    }

    fn clear_selection(&mut self) {
        with(&self.core, |s| s.picker.clear());
        repaint(&self.core);
        access::announce(&self.core);
    }

    fn focus_row(&mut self, row: usize) {
        with(&self.core, |s| {
            s.pick(|picker, order| picker.set(row, true, order));
            s.picker.focus = Some(row);
            s.picker.anchor = Some(row);
        });
        repaint(&self.core);
        access::announce(&self.core);
    }

    #[cfg(test)]
    fn set_anchor(&mut self, row: usize) {
        with(&self.core, |s| s.picker.anchor = Some(row));
    }

    fn top_row(&self) -> usize {
        with(&self.core, |s| s.geometry().first_row()).unwrap_or(0)
    }

    fn ensure_visible(&self, row: usize) {
        show_row(&self.core, row);
    }

    fn scroll_to_top(&self, row: usize, rows: usize) {
        let row = row.min(rows.saturating_sub(1));
        if let Some((wanted, sideways)) = with(&self.core, |s| {
            let g = s.geometry();
            (g.scroll_to_top(row), g.sideways())
        }) {
            if sideways {
                scroll_x_to(&self.core, wanted);
            } else {
                scroll_to(&self.core, wanted);
            }
        }
    }

    fn row_at(&self, client: POINT) -> Option<usize> {
        with(&self.core, |s| s.row_at(client.x, client.y)).flatten()
    }

    fn name_rect(&self, row: usize) -> Option<RECT> {
        with(&self.core, |s| s.name_area(row)).flatten()
    }

    fn set_emphasis(&mut self, emphasis: Option<bool>) {
        let changed = with(&self.core, |s| {
            std::mem::replace(&mut s.emphasis, emphasis) != emphasis
        });
        if changed == Some(true) {
            repaint(&self.core);
        }
    }

    fn set_drop_row(&mut self, row: Option<usize>) {
        let changed = with(&self.core, |s| std::mem::replace(&mut s.drop, row) != row);
        if changed == Some(true) {
            repaint(&self.core);
        }
    }

    #[cfg(test)]
    fn drop_row(&self) -> Option<usize> {
        with(&self.core, |s| s.drop).flatten()
    }

    fn rows_area(&self) -> Area {
        with(&self.core, |s| {
            let g = s.geometry();
            if g.sideways() {
                // The list: its left and right are the edges; the speed is
                // still counted in items' heights, a column being wide.
                return Area {
                    top: 0,
                    bottom: g.width,
                    row: g.row,
                    sideways: true,
                };
            }
            Area {
                top: g.top,
                bottom: g.height,
                row: g.row,
                sideways: false,
            }
        })
        .unwrap_or(Area {
            top: 0,
            bottom: 0,
            row: 1,
            sideways: false,
        })
    }

    fn scroll_pixels(&mut self, by: i32) {
        match with(&self.core, |s| {
            (s.geometry().sideways(), s.scroll, s.scroll_x)
        }) {
            Some((true, _, x)) => scroll_x_to(&self.core, x + by),
            Some((false, y, _)) => scroll_to(&self.core, y + by),
            None => {}
        }
    }

    fn optional_columns(&self) -> Vec<(Column, bool)> {
        with(&self.core, |s| {
            Column::OPTIONAL
                .into_iter()
                .filter(|&column| column != Column::Git || s.columns.has_git())
                .map(|column| (column, !s.columns.is_hidden(column)))
                .collect()
        })
        .unwrap_or_default()
    }

    fn set_hidden_columns(&mut self, hidden: &[Column]) {
        let changed = with(&self.core, |s| s.columns.set_hidden(hidden));
        if changed == Some(true) {
            columns_changed(&self.core);
        }
    }

    fn fit_column(&mut self, column: Column) {
        let item = with(&self.core, |s| s.items.iter().position(|&c| c == column)).flatten();
        if let Some(item) = item {
            fit::to_content(&self.core, item);
        }
    }

    fn reset_columns(&mut self) {
        with(&self.core, |s| s.columns.reset(s.dpi));
        columns_changed(&self.core);
    }

    fn edit_name(&mut self, row: usize) -> Option<HWND> {
        rename::start(&self.core, row)
    }

    fn cancel_edit(&mut self) {
        rename::cancel(&self.core);
    }
}
