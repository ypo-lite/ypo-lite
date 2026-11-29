//! The light list: a child window of our own, **compact details only**, over
//! the app's [`Listing`]. What it keeps for each item is one bit
//! (`select.rs`); names, order and icon numbers are the listing's.
//!
//! Calls into Windows that send messages (the scroll bar, the header, the
//! focus) re-enter the window procedure, so the state sits in [`LIGHT`] and
//! **no borrow is held across such a call**.
//!
//! Spike limits: no sort, rename, drag, menu, tips, rubber band, sideways
//! scrolling or accessibility.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetTextMetricsW, HDC, HFONT, InvalidateRect, ReleaseDC, SelectObject, TEXTMETRICW,
    UpdateWindow,
};
use windows::Win32::UI::Controls::{
    HDF_LEFT, HDF_RIGHT, HDF_SORTUP, HDF_STRING, HDI_FORMAT, HDI_TEXT, HDI_WIDTH, HDITEMW,
    HDM_INSERTITEMW, HDN_ITEMCHANGEDW, HDS_BUTTONS, HDS_FULLDRAG, HDS_HORZ,
    HEADER_CONTROL_FORMAT_FLAGS, HIMAGELIST, NMHDR, NMHEADERW, SetScrollInfo, SetWindowTheme,
    WC_HEADERW, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL,
    VK_DOWN, VK_END, VK_F9, VK_HOME, VK_NEXT, VK_PRIOR, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DLGC_WANTARROWS, DLGC_WANTCHARS, GetScrollInfo, MoveWindow, PostMessageW,
    SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT,
    SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS, SPI_GETWHEELSCROLLLINES, SW_INVALIDATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ScrollWindowEx, SendMessageW, SystemParametersInfoW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CHAR, WM_DESTROY, WM_ERASEBKGND, WM_GETDLGCODE,
    WM_GETOBJECT, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NOTIFY,
    WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_VSCROLL, WS_CHILD, WS_CLIPCHILDREN, WS_TABSTOP,
    WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, PWSTR, Result, w};
use y_core::window::{self, WindowHandler, WindowSpec, hiword, loword, lparam_point};
use y_plore::icons::system_image_list_small;
use y_plore::listing::Listing;
use y_plore::ui::{message_font, scale, wide};

use crate::paint::{self, Buffer};
use crate::select::Selection;
use crate::uia::provider;

/// To the parent: `F9`.
pub const WM_TRIM: u32 = WM_APP + 20;

/// Today's columns: titles and widths at 100 % (`FileList::create`).
const COLUMNS: [(&str, i32); 3] = [("Name", 320), ("Modified", 140), ("Size", 90)];

const MK_SHIFT: usize = 0x4;
const MK_CONTROL: usize = 0x8;
const TYPE_AHEAD: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy)]
pub struct Metrics {
    /// A row's height.
    pub row: i32,
    /// The picture's side.
    pub picture: i32,
    /// Where a picture starts.
    pub indent: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Keys {
    pub shift: bool,
    pub control: bool,
}

pub struct Light {
    /// Whether screen readers are answered (S20).
    uia: bool,
    pub hwnd: HWND,
    parent: HWND,
    header: HWND,
    pub dpi: u32,
    pub buffer: Buffer,
    pub listing: Rc<Listing>,
    pub selection: Selection,
    /// The row with the focus, and the one `Shift` extends from.
    pub focus: Option<usize>,
    anchor: usize,
    pub hover: Option<usize>,
    /// Pixels scrolled.
    pub scroll: i32,
    pub widths: [i32; 3],
    pub font: HFONT,
    font_height: i32,
    pub images: HIMAGELIST,
    /// Where a row's texts are built.
    pub units: Vec<u16>,
    typed: (Vec<u16>, Instant),
}

thread_local! {
    static LIGHT: RefCell<Option<Light>> = const { RefCell::new(None) };
}

/// Runs `work` on the list's state; `None` if there is none or it is in use.
pub fn with<T>(work: impl FnOnce(&mut Light) -> T) -> Option<T> {
    LIGHT.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(work))
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: our own windows; pointers given live over the call.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn line_height(font: HFONT) -> i32 {
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: the screen's DC, given back at once, with its font put back.
    unsafe {
        let dc: HDC = GetDC(None);
        let old = SelectObject(dc, font.into());
        let _ = GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
    }
    metrics.tmHeight.max(1)
}

impl Light {
    pub fn metrics(&self) -> Metrics {
        let picture = scale(16, self.dpi);
        Metrics {
            // S18's compact details, never less than the text.
            row: (picture + scale(4, self.dpi)).max(self.font_height + 2),
            picture,
            indent: scale(6, self.dpi),
        }
    }

    pub fn client(&self) -> (i32, i32) {
        window::client_size(self.hwnd)
    }

    /// The header's height.
    pub fn top_edge(&self) -> i32 {
        scale(26, self.dpi)
    }

    pub fn view_height(&self) -> i32 {
        (self.client().1 - self.top_edge()).max(1)
    }

    /// Rows wholly seen at once.
    pub fn rows_per_page(&self) -> usize {
        (self.view_height() / self.metrics().row).max(1) as usize
    }

    pub fn max_scroll(&self) -> i32 {
        (self.listing.rows() as i32 * self.metrics().row - self.view_height()).max(0)
    }

    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        if y < self.top_edge() || x >= self.widths.iter().sum() {
            return None;
        }
        let row = ((y - self.top_edge() + self.scroll) / self.metrics().row) as usize;
        (row < self.listing.rows()).then_some(row)
    }

    fn select_row(&mut self, row: usize, on: bool) {
        if let Some((index, _)) = self.listing.row(row) {
            self.selection.set(index, on);
        }
    }

    pub fn row_selected(&self, row: usize) -> bool {
        self.listing
            .row(row)
            .is_some_and(|(index, _)| self.selection.has(index))
    }

    /// Selects from the anchor to `row`, and nothing else unless `keep`.
    fn select_to(&mut self, row: usize, keep: bool) {
        if !keep {
            self.selection.clear();
        }
        for each in self.anchor.min(row)..=self.anchor.max(row) {
            self.select_row(each, true);
        }
    }

    /// The focus on `row`, with what the keys say about the selection.
    fn go(&mut self, row: usize, keys: Keys) {
        self.focus = Some(row);
        if keys.shift {
            self.select_to(row, keys.control);
        } else if !keys.control {
            self.selection.clear();
            self.select_row(row, true);
            self.anchor = row;
        }
    }

    fn click(&mut self, row: usize, keys: Keys) {
        if keys.control && !keys.shift {
            let on = !self.row_selected(row);
            self.select_row(row, on);
            self.focus = Some(row);
            self.anchor = row;
        } else {
            self.go(row, keys);
        }
    }

    /// Where a key takes the focus.
    fn target(&self, code: u16) -> Option<usize> {
        let last = self.listing.rows().checked_sub(1)?;
        let page = self.rows_per_page();
        let now = self.focus;
        match code {
            c if c == VK_UP.0 => Some(now.map_or(0, |at| at.saturating_sub(1))),
            c if c == VK_DOWN.0 => Some(now.map_or(0, |at| (at + 1).min(last))),
            c if c == VK_PRIOR.0 => Some(now.unwrap_or(0).saturating_sub(page)),
            c if c == VK_NEXT.0 => Some((now.unwrap_or(0) + page).min(last)),
            c if c == VK_HOME.0 => Some(0),
            c if c == VK_END.0 => Some(last),
            _ => None,
        }
    }

    pub fn select_all(&mut self) {
        let listing = self.listing.clone();
        for &index in &listing.order {
            self.selection.set(index as usize, true);
        }
    }
}

pub fn repaint() {
    if let Some((hwnd, parent)) = with(|l| (l.hwnd, l.parent)) {
        // SAFETY: our own windows; a message with no pointer.
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
            let _ = PostMessageW(Some(parent), crate::WM_CHANGED, WPARAM(0), LPARAM(0));
        }
    }
    announce();
}

/// Tells a screen reader what changed, if this list answers one.
fn announce() {
    if let Some((hwnd, true)) = with(|l| (l.hwnd, l.uia)) {
        provider::announce(hwnd);
    }
}

/// What a screen reader may ask of one row.
#[derive(Clone, Copy)]
pub enum Pick {
    /// The focus on it, the selection as it is.
    Focus,
    /// It and nothing else.
    Only,
    Add,
    Remove,
}

pub fn pick(row: usize, how: Pick) {
    let done = with(|l| {
        if row >= l.listing.rows() {
            return false;
        }
        match how {
            Pick::Focus => l.focus = Some(row),
            Pick::Only => l.go(row, Keys::default()),
            Pick::Add => l.select_row(row, true),
            Pick::Remove => l.select_row(row, false),
        }
        true
    });
    if done == Some(true) {
        if matches!(how, Pick::Focus | Pick::Only) {
            show_row(row);
        }
        repaint();
    }
}

/// Keeps the scroll position inside the rows, and shows it on the bar.
fn update_scroll() {
    let Some((hwnd, info)) = with(|l| {
        l.scroll = l.scroll.clamp(0, l.max_scroll());
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (l.listing.rows() as i32 * l.metrics().row - 1).max(0),
            nPage: l.view_height() as u32,
            nPos: l.scroll,
            ..Default::default()
        };
        (l.hwnd, info)
    }) else {
        return;
    };
    // SAFETY: our own window's scroll bar; nothing is borrowed.
    unsafe { SetScrollInfo(hwnd, SB_VERT, &info, true) };
}

/// Scrolls to `wanted`. With the row buffer, what stays on screen is moved by
/// Windows and only the rows that come in are painted.
pub fn scroll_to(wanted: i32) {
    let Some((hwnd, before)) = with(|l| (l.hwnd, l.scroll)) else {
        return;
    };
    // What waits to be painted is painted where it is, before anything moves.
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { UpdateWindow(hwnd) };
    let Some((after, buffer, mut area)) = with(|l| {
        l.scroll = wanted.clamp(0, l.max_scroll());
        l.hover = None;
        let (width, height) = l.client();
        let area = windows::Win32::Foundation::RECT {
            left: 0,
            top: l.top_edge(),
            right: width,
            bottom: height,
        };
        (l.scroll, l.buffer, area)
    }) else {
        return;
    };
    if after == before {
        return;
    }
    update_scroll();
    // SAFETY: our own window, a rectangle that lives over the calls.
    unsafe {
        if buffer == Buffer::Row && (after - before).abs() < area.bottom - area.top {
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
            let _ = InvalidateRect(Some(hwnd), Some(&raw mut area), false);
        }
    }
}

pub fn show_row(row: usize) {
    let wanted = with(|l| {
        let height = l.metrics().row;
        let top = row as i32 * height;
        l.scroll.min(top).max(top + height - l.view_height())
    });
    if let Some(wanted) = wanted {
        scroll_to(wanted);
    }
}

fn held(key: u16) -> bool {
    // SAFETY: only reads the keyboard's state.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

pub fn key(code: u16, keys: Keys) {
    let shown = with(|l| {
        if code == VK_SPACE.0 && keys.control {
            let row = l.focus?;
            let on = !l.row_selected(row);
            l.select_row(row, on);
            return Some(row);
        }
        if code == u16::from(b'A') && keys.control {
            l.select_all();
            return l.focus;
        }
        let row = l.target(code)?;
        l.go(row, keys);
        Some(row)
    })
    .flatten();
    if let Some(row) = shown {
        show_row(row);
    }
    repaint();
}

/// A character typed: the next item whose name starts with what was typed.
pub fn typed(character: char) {
    if character.is_control() {
        return;
    }
    let found = with(|l| {
        if l.typed.1.elapsed() > TYPE_AHEAD {
            l.typed.0.clear();
        }
        if l.typed.0.is_empty() && character == ' ' {
            return None;
        }
        let mut units = [0u16; 2];
        l.typed
            .0
            .extend_from_slice(character.encode_utf16(&mut units));
        l.typed.1 = Instant::now();
        let start = l
            .focus
            .map_or(0, |at| at + usize::from(l.typed.0.len() == 1));
        let found = l.listing.find_prefix(start, &l.typed.0)?;
        l.go(found, Keys::default());
        Some(found)
    })
    .flatten();
    if let Some(row) = found {
        show_row(row);
        repaint();
    }
}

fn press(hwnd: HWND, x: i32, y: i32, flags: usize) {
    // SAFETY: our own window; nothing is borrowed.
    let _ = unsafe { SetFocus(Some(hwnd)) };
    let keys = Keys {
        shift: flags & MK_SHIFT != 0,
        control: flags & MK_CONTROL != 0,
    };
    let clicked = with(|l| {
        let row = l.row_at(x, y);
        match row {
            Some(row) => l.click(row, keys),
            None if !keys.control => l.selection.clear(),
            None => {}
        }
        row
    })
    .flatten();
    if let Some(row) = clicked {
        show_row(row);
    }
    repaint();
}

/// The pointer is on another row, or none: only those two are painted again.
fn hover_over(row: Option<usize>) {
    let dirty = with(|l| {
        if row == l.hover {
            return None;
        }
        let before = std::mem::replace(&mut l.hover, row);
        let (top, height, scroll) = (l.top_edge(), l.metrics().row, l.scroll);
        let width = l.client().0;
        let area = |row: usize| {
            let y = top + row as i32 * height - scroll;
            windows::Win32::Foundation::RECT {
                left: 0,
                top: y.max(top),
                right: width,
                bottom: y + height,
            }
        };
        Some((l.hwnd, [before.map(area), row.map(area)]))
    })
    .flatten();
    if let Some((hwnd, areas)) = dirty {
        for area in areas.into_iter().flatten() {
            // SAFETY: our own window.
            let _ = unsafe { InvalidateRect(Some(hwnd), Some(&raw const area), false) };
        }
    }
}

fn moved(hwnd: HWND, x: i32, y: i32) {
    hover_over(with(|l| l.row_at(x, y)).flatten());
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: a structure of the size given, for our own window.
    let _ = unsafe { TrackMouseEvent(&mut track) };
}

fn wheel(delta: i32) {
    let mut lines: u32 = 3;
    // SAFETY: the setting is one `u32`.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&raw mut lines).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let wanted = with(|l| l.scroll - delta * l.metrics().row * lines.min(20) as i32 / 120);
    if let Some(wanted) = wanted {
        scroll_to(wanted);
    }
}

fn scroll_bar(hwnd: HWND, code: u16) {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_TRACKPOS,
        ..Default::default()
    };
    // SAFETY: our own window's scroll bar, a structure of the size given.
    let _ = unsafe { GetScrollInfo(hwnd, SB_VERT, &mut info) };
    let wanted = with(|l| {
        let line = l.metrics().row;
        // Whole rows a page, as the list view does.
        let page = l.rows_per_page() as i32 * line;
        match i32::from(code) {
            c if c == SB_LINEUP.0 => l.scroll - line,
            c if c == SB_LINEDOWN.0 => l.scroll + line,
            c if c == SB_PAGEUP.0 => l.scroll - page,
            c if c == SB_PAGEDOWN.0 => l.scroll + page,
            c if c == SB_THUMBTRACK.0 || c == SB_THUMBPOSITION.0 => info.nTrackPos,
            _ => l.scroll,
        }
    });
    if let Some(wanted) = wanted {
        scroll_to(wanted);
    }
}

fn header_format(column: usize) -> HEADER_CONTROL_FORMAT_FLAGS {
    let side = if column == 2 { HDF_RIGHT } else { HDF_LEFT };
    // The listing is sorted by name.
    let arrow = if column == 0 { HDF_SORTUP.0 } else { 0 };
    HEADER_CONTROL_FORMAT_FLAGS(HDF_STRING.0 | side.0 | arrow)
}

/// Windows' own header control, alone, above our rows (as S18).
fn make_header(parent: HWND, font: HFONT, widths: [i32; 3]) -> Result<HWND> {
    let style = WINDOW_STYLE(HDS_HORZ | HDS_BUTTONS | HDS_FULLDRAG) | WS_CHILD | WS_VISIBLE;
    // SAFETY: plain child creation.
    let header = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WC_HEADERW,
            PCWSTR::null(),
            style,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            None,
            None,
        )
    }?;
    send(header, WM_SETFONT, font.0 as usize, 0);
    for (at, ((title, _), width)) in COLUMNS.iter().zip(widths).enumerate() {
        let mut title = wide(title);
        let item = HDITEMW {
            mask: HDI_TEXT | HDI_WIDTH | HDI_FORMAT,
            cxy: width,
            pszText: PWSTR(title.as_mut_ptr()),
            fmt: header_format(at),
            ..Default::default()
        };
        send(header, HDM_INSERTITEMW, at, &item as *const _ as isize);
    }
    // SAFETY: our own child; literals.
    let _ = unsafe { SetWindowTheme(header, w!("ItemsView"), PCWSTR::null()) };
    Ok(header)
}

/// A column was resized.
fn header_notify(lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let from = unsafe { &*(lparam.0 as *const NMHDR) };
    if with(|l| l.header) != Some(from.hwndFrom) || from.code != HDN_ITEMCHANGEDW {
        return None;
    }
    // SAFETY: this code carries an NMHEADERW.
    let change = unsafe { &*(lparam.0 as *const NMHEADERW) };
    // SAFETY: when not null it lives for the notification.
    if let Some(item) = unsafe { change.pitem.as_ref() }
        && item.mask.0 & HDI_WIDTH.0 != 0
    {
        with(|l| {
            if let Some(width) = l.widths.get_mut(change.iItem as usize) {
                *width = item.cxy;
            }
        });
        repaint();
    }
    Some(LRESULT(0))
}

/// All the state is in [`LIGHT`].
struct Handler;

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_PAINT => {
                // SAFETY: only asks which window has the keyboard.
                paint::on_paint(hwnd, unsafe { GetFocus() } == hwnd);
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_GETOBJECT if with(|l| l.uia) == Some(true) => {
                return provider::on_get_object(hwnd, wparam, lparam);
            }
            WM_DESTROY => provider::on_destroy(hwnd),
            WM_SIZE => {
                if let Some((header, width, height)) =
                    with(|l| (l.header, l.client().0, l.top_edge()))
                {
                    // SAFETY: our own child.
                    let _ = unsafe { MoveWindow(header, 0, 0, width, height, true) };
                    update_scroll();
                    repaint();
                }
            }
            WM_SETFOCUS => {
                repaint();
                if with(|l| l.uia) == Some(true) {
                    provider::focus_gained(hwnd);
                }
            }
            WM_KILLFOCUS => repaint(),
            WM_GETDLGCODE => {
                return Some(LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS) as isize));
            }
            WM_LBUTTONDOWN => press(hwnd, x, y, wparam.0),
            WM_MOUSEMOVE => moved(hwnd, x, y),
            WM_MOUSELEAVE => hover_over(None),
            WM_MOUSEWHEEL => wheel(i32::from(hiword(wparam.0) as i16)),
            WM_VSCROLL => scroll_bar(hwnd, loword(wparam.0)),
            WM_KEYDOWN => {
                let code = wparam.0 as u16;
                if code == VK_F9.0 {
                    let parent = with(|l| l.parent);
                    // SAFETY: a message with no pointer.
                    let _ = unsafe { PostMessageW(parent, WM_TRIM, WPARAM(0), LPARAM(0)) };
                } else {
                    let keys = Keys {
                        shift: held(VK_SHIFT.0),
                        control: held(VK_CONTROL.0),
                    };
                    key(code, keys);
                }
            }
            WM_CHAR => {
                if let Some(character) = char::from_u32(wparam.0 as u32) {
                    typed(character);
                }
            }
            WM_NOTIFY => return header_notify(lparam),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// Makes the list as a child of `parent`. One per thread, in this spike.
pub fn create(parent: HWND, listing: Rc<Listing>, buffer: Buffer, uia: bool) -> Result<HWND> {
    let spec = WindowSpec::new("YpoLite.YPlore.S19.List", "")
        .with_style(
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE(0),
        )
        .with_owner(parent);
    let hwnd = window::create(&spec, Box::new(Handler))?;
    // SAFETY: our own window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let font = message_font(dpi);
    let widths = COLUMNS.map(|(_, width)| scale(width, dpi));
    let header = make_header(hwnd, font, widths)?;
    // SAFETY: our own window; a literal.
    let _ = unsafe { SetWindowTheme(hwnd, w!("Explorer"), PCWSTR::null()) };
    let state = Light {
        uia,
        hwnd,
        parent,
        header,
        dpi,
        buffer,
        selection: Selection::new(listing.len()),
        focus: (listing.rows() > 0).then_some(0),
        listing,
        anchor: 0,
        hover: None,
        scroll: 0,
        widths,
        font,
        font_height: line_height(font),
        images: system_image_list_small(),
        units: Vec::with_capacity(300),
        typed: (Vec::new(), Instant::now()),
    };
    LIGHT.set(Some(state));
    update_scroll();
    Ok(hwnd)
}

/// The header follows the window once there is a state to ask.
pub fn place_header() {
    if let Some((header, width, height)) = with(|l| (l.header, l.client().0, l.top_edge())) {
        // SAFETY: our own child.
        let _ = unsafe { MoveWindow(header, 0, 0, width, height, true) };
        update_scroll();
    }
}
