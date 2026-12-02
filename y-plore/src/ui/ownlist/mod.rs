//! The list of our own (`docs/design/own-list-plan.md`): a child window that
//! paints the rows itself, behind [`ListControl`] like today's. **Compact
//! details only** for now, as S19 measured it.
//!
//! | File | What |
//! | --- | --- |
//! | `mod.rs` | The window's state, [`ListControl`], scrolling |
//! | `handler.rs` | The window procedure: messages become changes of the state and notices |
//! | `select.rs`, `geometry.rs`, `input.rs` | Selection, places, double click and type-ahead: no window, tested |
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
//! What today's list does is all here (step 7 of the plan); what is left is the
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
mod rename;
mod select;
mod tip;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetTextMetricsW, HFONT, InvalidateRect, ReleaseDC, SelectObject, TEXTMETRICW,
    UpdateWindow,
};
use windows::Win32::UI::Controls::{CloseThemeData, HTHEME, NMHDR, SetScrollInfo, SetWindowTheme};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_RETURN, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    MoveWindow, SB_HORZ, SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SW_INVALIDATE,
    ScrollWindowEx, SendMessageW, WINDOW_EX_STYLE, WM_NOTIFY, WM_THEMECHANGED, WS_CHILD,
    WS_CLIPCHILDREN, WS_HSCROLL, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowSpec};
use y_plore::dark::UxDark;
use y_plore::listing::SortKey;
use y_plore::ui::{scale, wide};

use crate::ui::listimages;
use crate::ui::view::control::{Area, ListControl, Notice};
use crate::ui::view::rows::{SharedRows, colors};

pub use columns::Column;
use columns::Columns;
use geometry::{Geometry, key_target};
use gesture::{Gesture, between};
use handler::Handler;
use input::{DoubleClick, Typed};
use select::{Keys, Order, Picker};

const CLASS: &str = "YpoLite.YPlore.OwnList";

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
    /// A row's height.
    row: i32,
    /// The picture's side.
    picture: i32,
    /// Where a picture starts.
    indent: i32,
}

struct State {
    hwnd: HWND,
    parent: HWND,
    header: HWND,
    dpi: u32,
    dark: bool,
    /// The visual style the rows' states are drawn with, as today's list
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
    font_height: i32,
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
        let picture = listimages::size();
        Metrics {
            // S18's compact details, never less than the text.
            row: (picture + scale(4, self.dpi)).max(self.font_height + 2),
            picture,
            indent: scale(6, self.dpi),
        }
    }

    fn geometry(&self) -> Geometry {
        let (width, height) = window::client_size(self.hwnd);
        Geometry {
            row: self.metrics().row,
            top: scale(26, self.dpi),
            width,
            height,
            scroll: self.scroll,
            scroll_x: self.scroll_x,
            content: self.columns.total(),
            rows: self.count,
        }
    }

    /// The rows the rectangle from `from` (a client x, a height among the
    /// rows) to the client point `to` touches.
    fn rubber_rows(
        &self,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Option<std::ops::RangeInclusive<usize>> {
        let g = self.geometry();
        let across = self.columns.total();
        let (left, top, right, bottom) = between(from, (to.0 + self.scroll_x, g.content_y(to.1)));
        if right < 0 || left >= across {
            return None;
        }
        g.rows_touched(top, bottom)
    }

    /// The rectangle being drawn, in the client area, kept under the header
    /// and inside the window; none if there is none.
    fn rubber_client(&self) -> Option<RECT> {
        let Gesture::Rubber { from, to, .. } = &self.gesture else {
            return None;
        };
        let g = self.geometry();
        let (left, top, right, bottom) =
            between((from.0 - self.scroll_x, from.1 - g.scroll + g.top), *to);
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

    /// Whether the point `x` of `row` is on the name's text (not on the rest
    /// of the row): where a second click starts a rename.
    fn on_label(&self, row: usize, x: i32) -> bool {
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

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        self.geometry()
            .row_at(x + self.scroll_x, y, self.columns.total())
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
        let page = self.geometry().rows_per_page();
        match key_target(code, self.picker.focus, self.count, page) {
            Some(row) => {
                self.pick(|picker, order| picker.go(row, keys, order));
                Key::Moved(Some(row))
            }
            None => Key::Forward,
        }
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
            nMax: (g.rows as i32 * g.row - 1).max(0),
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
/// wide as they are if that is more than the window.
fn place_header(core: &Core) {
    let Some((header, left, width, top)) = with(core, |s| {
        let g = s.geometry();
        (s.header, -g.scroll_x, g.width.max(g.content), g.top)
    }) else {
        return;
    };
    // SAFETY: our own child; nothing is borrowed.
    let _ = unsafe { MoveWindow(header, left, 0, width, top, true) };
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

/// Scrolls as little as needed for `row` to show.
fn show_row(core: &Core, row: usize) {
    if let Some(wanted) = with(core, |s| s.geometry().scroll_to_show(row)) {
        scroll_to(core, wanted);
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
            scroll: 0,
            scroll_x: 0,
            items: columns.shown().collect(),
            columns,
            sort,
            font_height: line_height(font),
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
            }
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
        if let Some(wanted) = with(&self.core, |s| s.geometry().scroll_to_top(row)) {
            scroll_to(&self.core, wanted);
        }
    }

    fn row_at(&self, client: POINT) -> Option<usize> {
        with(&self.core, |s| s.row_at(client.x, client.y)).flatten()
    }

    fn name_rect(&self, row: usize) -> Option<RECT> {
        with(&self.core, |s| {
            if row >= s.count {
                return None;
            }
            let (g, metrics, pad) = (s.geometry(), s.metrics(), scale(6, s.dpi));
            let top = g.row_top(row);
            Some(RECT {
                left: metrics.indent + metrics.picture + pad - s.scroll_x,
                top,
                right: s.columns.width(Column::Name) - pad - s.scroll_x,
                bottom: top + g.row,
            })
        })
        .flatten()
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
            Area {
                top: g.top,
                bottom: g.height,
                row: g.row,
            }
        })
        .unwrap_or(Area {
            top: 0,
            bottom: 0,
            row: 1,
        })
    }

    fn scroll_pixels(&mut self, by: i32) {
        if let Some(wanted) = with(&self.core, |s| s.scroll + by) {
            scroll_to(&self.core, wanted);
        }
    }

    fn optional_columns(&self) -> Option<Vec<(Column, bool)>> {
        with(&self.core, |s| {
            Column::OPTIONAL
                .into_iter()
                .filter(|&column| column != Column::Git || s.columns.has_git())
                .map(|column| (column, !s.columns.is_hidden(column)))
                .collect()
        })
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
