//! The list of our own (`docs/design/own-list.md`): a child window that
//! paints the rows itself, behind [`ListControl`] like today's. Its layouts
//! (`docs/design/display-views.md`): details, rows under a header, as S19
//! measured them; list, small pictures and names down then across, scrolling
//! sideways (step 6); content, full-width rows with the name large and the
//! date and size labelled (step 5); the grid, pictures with their names
//! under them (step 4). Only details has the header and the columns.
//!
//! | File | What |
//! | --- | --- |
//! | (this file) | The window's state and [`OwnList`] |
//! | `handler.rs` | The window procedure: messages become changes of the state and notices |
//! | `state.rs`, `scroll.rs`, `list_control.rs` | What the state works out; the layout and scrolling; [`ListControl`] |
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
//! [`Rows`](crate::list::controller::rows::Rows) when it paints or maps a row to an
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
mod list_control;
mod paint;
mod place;
mod rename;
mod scroll;
mod select;
mod state;
mod tip;

use scroll::GRID_GAP;
use scroll::{
    columns_changed, inside, layout, place_header, repaint, scroll_to, scroll_x_to, show_row,
    update_scroll,
};

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::controls::dark::UxDark;
use crate::controls::text::{scale, wide};
use crate::list::read::SortKey;
use crate::tab::display::{Display, Layout, Spacing};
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
    SW_SHOW, ScrollWindowEx, SendMessageW, WINDOW_EX_STYLE, WM_NOTIFY, WM_THEMECHANGED, WS_CHILD,
    WS_CLIPCHILDREN, WS_HSCROLL, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowSpec};

use crate::icons::listimages;
use crate::list::controller::control::{Area, ListControl, Notice};
use crate::list::controller::rows::{SharedRows, colors};

pub use columns::Column;
use columns::Columns;
use geometry::{Cells, Geometry, key_target};
use gesture::{Gesture, between};
use handler::Handler;
pub use handler::wheeled_within;
use input::DoubleClick;
pub use input::Typed;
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
