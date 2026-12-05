//! The git panel's window (`docs/design/git-plan.md`, G16), docked at the
//! right of the list: a child window of ours that paints a header (the
//! branch, "read again", "close"), the edge its width is dragged by, and why
//! there is nothing; and holds a virtual list of the changes, which draws only
//! the lines shown. What the lines are is `y_plore::vcs::panel`.
//!
//! It tells its window what the user asked with [`WM_GIT_PANEL`], posted.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontIndirectW, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, GetObjectW, HFONT, InvalidateRect, LOGFONTW,
    PAINTSTRUCT, ScreenToClient, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPOSTPAINT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, HIMAGELIST, ILC_COLOR32, ImageList_Create,
    ImageList_Destroy, LIST_VIEW_ITEM_STATE_FLAGS, LVCF_WIDTH, LVCOLUMNW, LVIF_IMAGE, LVIF_INDENT,
    LVIF_STATE, LVIF_TEXT, LVIR_ICON, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE,
    LVM_GETITEMRECT, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_SETBKCOLOR, LVM_SETCOLUMNWIDTH,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMCOUNT, LVM_SETITEMSTATE,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVN_GETDISPINFOW, LVN_ITEMACTIVATE, LVN_KEYDOWN,
    LVN_ODFINDITEMW, LVNI_FOCUSED, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_EX_LABELTIP, LVS_NOCOLUMNHEADER, LVS_OWNERDATA, LVS_REPORT, LVS_SHAREIMAGELISTS,
    LVS_SHOWSELALWAYS, LVS_SINGLESEL, LVSICF_NOSCROLL, LVSIL_SMALL, NM_CLICK, NM_CUSTOMDRAW, NMHDR,
    NMITEMACTIVATE, NMLVCUSTOMDRAW, NMLVDISPINFOW, NMLVKEYDOWN, SetWindowTheme, WC_LISTVIEW,
    WM_MOUSELEAVE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
    TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_F5, VK_LEFT, VK_RETURN, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClientRect, IDC_SIZEWE, LoadCursorW, MoveWindow, SW_HIDE,
    SW_SHOWNA, SendMessageW, SetCursor, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NOTIFY, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SETFONT, WM_THEMECHANGED, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_TABSTOP,
};
use windows::core::{PCWSTR, PWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec, client_size, lparam_point, post_box};
use y_plore::controls::dark::UxDark;
use y_plore::controls::text::{message_font, scale, wide};
use y_plore::vcs::panel::{Folds, Key, Line, Model, empty_text, full_path, title};
use y_plore::vcs::session::Seen;

pub use y_plore::msgs::WM_GIT_PANEL;

use crate::ui::frame::Palette;
use crate::ui::gitcolumn;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba};

/// The widths it takes, in device-independent pixels: the least it is shown
/// at, and what it is never dragged beyond.
pub const MIN_WIDTH: u16 = 160;
pub const MAX_WIDTH: u16 = 700;

/// Device-independent pixels: the header's height, the draggable edge, a
/// header's button, the room before a line's text, a symbol's side.
const HEADER: i32 = 32;
const EDGE: i32 = 5;
const BUTTON: i32 = 28;
const SLOT: i32 = 18;
const ROW: i32 = 20;
const SYMBOL: i32 = 10;

const SELECTED_AND_FOCUSED: LIST_VIEW_ITEM_STATE_FLAGS =
    LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);

const GLYPH_REFRESH: &str = "\u{E72C}";
const GLYPH_CLOSE: &str = "\u{E8BB}";

/// What the user asked of the panel.
pub enum Event {
    /// A file's line was activated: its root, and its path from it.
    Open {
        root: String,
        relative: String,
    },
    /// Its menu, at a point of the screen: its full path.
    Menu {
        path: String,
        at: POINT,
    },
    /// `Ctrl+C` on it.
    Copy {
        path: String,
    },
    /// "Read again" (the header's button, F5).
    Refresh,
    Close,
    /// Its edge is dragged: the width it is to take, in physical pixels.
    Resize(i32),
    /// The drag ended.
    Resized,
    /// Esc: the keyboard goes back to the file list.
    ToList,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Refresh,
    Close,
}

/// What a click or a key does to the lines.
enum Act {
    Fold(usize, bool),
    Toggle(usize),
    Open(usize),
    Select(usize),
}

struct State {
    main: isize,
    list: HWND,
    dpi: u32,
    dark: bool,
    colors: Palette,
    font: HFONT,
    bold: HFONT,
    /// An empty image list: it makes room before the text, and gives the rows
    /// their height.
    room: HIMAGELIST,
    root: String,
    model: Option<Model>,
    lines: Vec<Line>,
    folds: Folds,
    title: String,
    /// Why there are no lines.
    empty: [String; 2],
    painter: Gdi,
    hover: Option<Button>,
    tracking: bool,
    dragging: bool,
    /// Text handed to the list; it must outlive the notification.
    text: Vec<u16>,
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own windows and controls.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn tell(main: isize, event: Event) {
    let _ = post_box(HWND(main as _), WM_GIT_PANEL, WPARAM(0), event);
}

/// The list's own colours: those of the file list beside it.
fn list_colors(dark: bool) -> (Rgba, Rgba) {
    if dark {
        (Rgba::rgb(0x20_2020), Rgba::rgb(0xF0_F0F0))
    } else {
        (Rgba::rgb(0xFF_FFFF), Rgba::rgb(0x00_0000))
    }
}

fn colorref(color: Rgba) -> COLORREF {
    let Rgba(red, green, blue, _) = color;
    COLORREF(u32::from_le_bytes([red, green, blue, 0]))
}

/// The message font and its bold.
fn fonts(dpi: u32) -> (HFONT, HFONT) {
    let font = message_font(dpi);
    let mut log = LOGFONTW::default();
    // SAFETY: our font, and a buffer of the size given.
    let bold = unsafe {
        GetObjectW(
            font.into(),
            size_of::<LOGFONTW>() as i32,
            Some((&raw mut log).cast::<c_void>()),
        );
        log.lfWeight = 600;
        CreateFontIndirectW(&log)
    };
    (font, bold)
}

fn room(dpi: u32) -> HIMAGELIST {
    // SAFETY: an image list of our own, destroyed when replaced or dropped.
    unsafe { ImageList_Create(scale(SLOT, dpi), scale(ROW, dpi), ILC_COLOR32, 0, 1) }
}

impl State {
    /// Where the header's buttons are, in a panel `width` wide.
    fn button(&self, button: Button, width: i32) -> RECT {
        let side = scale(BUTTON, self.dpi);
        let from_right = match button {
            Button::Close => 1,
            Button::Refresh => 2,
        };
        let left = width - from_right * side - scale(2, self.dpi);
        let top = (scale(HEADER, self.dpi) - side) / 2;
        RECT {
            left,
            top,
            right: left + side,
            bottom: top + side,
        }
    }

    fn button_at(&self, (x, y): (i32, i32), width: i32) -> Option<Button> {
        [Button::Refresh, Button::Close]
            .into_iter()
            .find(|&button| {
                let area = self.button(button, width);
                (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
            })
    }

    fn paint(&mut self, hwnd: HWND) {
        let (width, height) = client_size(hwnd);
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let colors = self.colors;
        let (body, _) = list_colors(self.dark);
        let px = |value: i32| scale(value, self.dpi) as f32;
        let (header, edge, pad) = (px(HEADER), px(EDGE), px(6));
        let buttons: Vec<(Button, RECT)> = [Button::Refresh, Button::Close]
            .into_iter()
            .map(|button| (button, self.button(button, width)))
            .collect();
        let title_width = (buttons[0].1.left as f32 - edge - 2.0 * pad).max(0.0);
        let size = px(12);
        let p = &mut self.painter;
        p.begin(width, height, colors.strip);
        p.clear(body);
        p.fill(Rect::new(0.0, 0.0, width as f32, header), 0.0, colors.strip);
        p.text(
            Rect::new(edge + pad, 0.0, title_width, header),
            &self.title,
            Font::Ui,
            size,
            colors.text,
            Align::Left,
        );
        for (button, area) in buttons {
            let area = Rect::new(
                area.left as f32,
                area.top as f32,
                (area.right - area.left) as f32,
                (area.bottom - area.top) as f32,
            );
            if self.hover == Some(button) {
                p.fill(area, px(4), colors.hover);
            }
            let glyph = match button {
                Button::Refresh => GLYPH_REFRESH,
                Button::Close => GLYPH_CLOSE,
            };
            p.text(area, glyph, Font::Icon, px(11), colors.text, Align::Center);
        }
        if self.lines.is_empty() {
            let line = px(20);
            for (at, text) in (0u8..).zip(&self.empty) {
                p.text(
                    Rect::new(
                        edge + pad,
                        header + pad + f32::from(at) * line,
                        (width as f32 - edge - 2.0 * pad).max(0.0),
                        line,
                    ),
                    text,
                    Font::Ui,
                    size,
                    colors.dim.over(body),
                    Align::Left,
                );
            }
        }
        // A hairline at the left, between the list and the panel.
        p.fill(
            Rect::new(0.0, 0.0, 1.0, height as f32),
            0.0,
            colors.dim.with_alpha(60),
        );
        p.end(hdc);
        // SAFETY: paired with BeginPaint above.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }

    fn on_dispinfo(&mut self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
        let item = &mut info.item;
        let Some(&line) = self.lines.get(item.iItem as usize) else {
            return;
        };
        if item.mask.contains(LVIF_IMAGE) {
            // There is no image: its room is where the symbol is drawn.
            item.iImage = 0;
        }
        if item.mask.contains(LVIF_INDENT) {
            item.iIndent = i32::from(matches!(line, Line::File { .. }));
        }
        if item.mask.contains(LVIF_TEXT) {
            self.text.clear();
            if let Some(model) = &self.model {
                self.text.extend(model.text(line).encode_utf16());
            }
            self.text.push(0);
            item.pszText = PWSTR(self.text.as_mut_ptr());
        }
    }

    fn on_custom_draw(&self, lparam: LPARAM) -> LRESULT {
        // SAFETY: a list view sends an NMLVCUSTOMDRAW with this code.
        let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
        let stage = draw.nmcd.dwDrawStage;
        let at = draw.nmcd.dwItemSpec;
        let line = self.lines.get(at).copied();
        let answer = if stage == CDDS_PREPAINT {
            CDRF_NOTIFYITEMDRAW
        } else if stage == CDDS_ITEMPREPAINT {
            let header = matches!(line, Some(Line::Header { .. }));
            let font = if header { self.bold } else { self.font };
            // SAFETY: the DC the control draws with, our own font.
            unsafe { SelectObject(draw.nmcd.hdc, font.into()) };
            CDRF_NEWFONT | CDRF_NOTIFYPOSTPAINT
        } else if stage == CDDS_ITEMPOSTPAINT {
            if let Some(line) = line {
                self.draw_mark(draw, at, line);
            }
            CDRF_DODEFAULT
        } else {
            CDRF_DODEFAULT
        };
        LRESULT(answer as isize)
    }

    /// What goes in the room before a line's text: a header's chevron, a
    /// file's symbol.
    fn draw_mark(&self, draw: &NMLVCUSTOMDRAW, at: usize, line: Line) {
        let mut area = RECT {
            left: LVIR_ICON as i32,
            ..Default::default()
        };
        if send(self.list, LVM_GETITEMRECT, at, &mut area as *mut _ as isize) == 0 {
            return;
        }
        area.right = area.left + scale(SLOT, self.dpi);
        let text = list_colors(self.dark).1;
        match line {
            Line::Header { folded, .. } => {
                let mut chevron: Vec<u16> = if folded { "▸" } else { "▾" }.encode_utf16().collect();
                // SAFETY: the DC the control draws with.
                unsafe {
                    SelectObject(draw.nmcd.hdc, self.font.into());
                    SetBkMode(draw.nmcd.hdc, TRANSPARENT);
                    SetTextColor(draw.nmcd.hdc, colorref(text));
                    DrawTextW(
                        draw.nmcd.hdc,
                        &mut chevron,
                        &mut area,
                        DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
                    );
                }
            }
            Line::File { section, index } => {
                let state = self
                    .model
                    .as_ref()
                    .and_then(|model| model.file(section, index))
                    .map(|(_, state)| state);
                if let Some(state) = state {
                    let size = scale(SYMBOL, self.dpi);
                    gitcolumn::symbol(
                        draw.nmcd.hdc,
                        area.left + (area.right - area.left - size) / 2,
                        area.top + (area.bottom - area.top - size) / 2,
                        size,
                        state,
                        gitcolumn::Look {
                            dpi: self.dpi,
                            dark: self.dark,
                            text,
                        },
                    );
                }
            }
        }
    }

    /// A file line's full path.
    fn path_of(&self, row: usize) -> Option<String> {
        let Line::File { section, index } = *self.lines.get(row)? else {
            return None;
        };
        let (change, _) = self.model.as_ref()?.file(section, index)?;
        Some(full_path(&self.root, &change.path))
    }

    /// The root and path of a file line.
    fn target_of(&self, row: usize) -> Option<(String, String)> {
        let Line::File { section, index } = *self.lines.get(row)? else {
            return None;
        };
        let (change, _) = self.model.as_ref()?.file(section, index)?;
        Some((self.root.clone(), change.path.clone()))
    }
}

fn focused_row(list: HWND) -> Option<usize> {
    usize::try_from(send(
        list,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_FOCUSED as isize,
    ))
    .ok()
}

fn selected_row(list: HWND) -> Option<usize> {
    usize::try_from(send(
        list,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_SELECTED as isize,
    ))
    .ok()
}

fn select_row(list: HWND, row: usize) {
    let item = LVITEMW {
        mask: LVIF_STATE,
        state: SELECTED_AND_FOCUSED,
        stateMask: SELECTED_AND_FOCUSED,
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, row, &item as *const _ as isize);
}

/// The key of the selected line, then the new lines shown with it selected
/// again. `change` makes the new lines. No borrow of the state is held while
/// the list is told, since it notifies back.
fn relist(state: &Rc<RefCell<State>>, change: impl FnOnce(&mut State)) {
    let list = state.borrow().list;
    let picked = selected_row(list);
    let (count, selected) = {
        let mut state = state.borrow_mut();
        let key: Option<Key> = picked.and_then(|row| {
            let line = *state.lines.get(row)?;
            state.model.as_ref()?.key(line)
        });
        change(&mut state);
        state.lines = state
            .model
            .as_ref()
            .map_or_else(Vec::new, |model| model.lines(state.folds));
        let selected = key
            .as_ref()
            .and_then(|key| state.model.as_ref()?.find(&state.lines, key));
        (state.lines.len(), selected)
    };
    // Nothing stays selected by its row: the rows may be other files now.
    let clear = LVITEMW {
        stateMask: SELECTED_AND_FOCUSED,
        ..Default::default()
    };
    send(
        list,
        LVM_SETITEMSTATE,
        usize::MAX,
        &clear as *const _ as isize,
    );
    send(list, LVM_SETITEMCOUNT, count, LVSICF_NOSCROLL as isize);
    if let Some(row) = selected {
        select_row(list, row);
    }
    // SAFETY: our own child.
    let _ = unsafe { ShowWindow(list, if count == 0 { SW_HIDE } else { SW_SHOWNA }) };
    // SAFETY: repaint our own child.
    let _ = unsafe { InvalidateRect(Some(list), None, false) };
}

/// The list fills the panel under the header, right of the edge; its one
/// column fills it.
fn place_list(hwnd: HWND, list: HWND, dpi: u32) {
    let (width, height) = client_size(hwnd);
    let (edge, header) = (scale(EDGE, dpi), scale(HEADER, dpi));
    // SAFETY: our own child.
    let _ = unsafe {
        MoveWindow(
            list,
            edge,
            header,
            (width - edge).max(0),
            (height - header).max(0),
            true,
        )
    };
    fit_column(list);
}

fn fit_column(list: HWND) {
    let mut client = RECT::default();
    // SAFETY: a query of our own child.
    let _ = unsafe { GetClientRect(list, &mut client) };
    send(list, LVM_SETCOLUMNWIDTH, 0, client.right as isize);
}

fn act(state: &Rc<RefCell<State>>, act: Act) {
    let (line, list, main) = {
        let state = state.borrow();
        let row = match act {
            Act::Fold(row, _) | Act::Toggle(row) | Act::Open(row) | Act::Select(row) => row,
        };
        (state.lines.get(row).copied(), state.list, state.main)
    };
    match (act, line) {
        (Act::Fold(_, folded), Some(Line::Header { section, .. })) => {
            relist(state, |state| state.folds.set(section, folded));
            fit_column(list);
        }
        (
            Act::Toggle(_),
            Some(Line::Header {
                section, folded, ..
            }),
        ) => {
            relist(state, |state| state.folds.set(section, !folded));
            fit_column(list);
        }
        (Act::Open(row), Some(Line::File { .. })) => {
            let target = state.borrow().target_of(row);
            if let Some((root, relative)) = target {
                tell(main, Event::Open { root, relative });
            }
        }
        (Act::Select(row), Some(_)) => {
            select_row(list, row);
            send(list, LVM_ENSUREVISIBLE, row, 0);
        }
        _ => {}
    }
}

/// The row of a file's section header.
fn header_above(lines: &[Line], row: usize) -> Option<usize> {
    lines
        .get(..=row)?
        .iter()
        .rposition(|line| matches!(line, Line::Header { .. }))
}

fn on_key(state: &Rc<RefCell<State>>, key: u16) {
    let (main, list) = {
        let state = state.borrow();
        (state.main, state.list)
    };
    if key == VK_ESCAPE.0 {
        tell(main, Event::ToList);
        return;
    }
    if key == VK_F5.0 {
        tell(main, Event::Refresh);
        return;
    }
    let Some(row) = focused_row(list) else { return };
    // SAFETY: only reads the keyboard's state.
    let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
    if ctrl && key == u16::from(b'C') {
        let path = state.borrow().path_of(row);
        if let Some(path) = path {
            tell(main, Event::Copy { path });
        }
        return;
    }
    let line = state.borrow().lines.get(row).copied();
    match line {
        Some(Line::Header { .. }) if key == VK_LEFT.0 => act(state, Act::Fold(row, true)),
        Some(Line::Header { .. }) if key == VK_RIGHT.0 => act(state, Act::Fold(row, false)),
        Some(Line::File { .. }) if key == VK_LEFT.0 => {
            let header = header_above(&state.borrow().lines, row);
            if let Some(header) = header {
                act(state, Act::Select(header));
            }
        }
        _ => {}
    }
}

/// The list's notifications.
fn on_notify(state: &Rc<RefCell<State>>, lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let header = unsafe { &*(lparam.0 as *const NMHDR) };
    if state.try_borrow().ok()?.list != header.hwndFrom {
        return None;
    }
    match header.code {
        LVN_GETDISPINFOW => {
            state.try_borrow_mut().ok()?.on_dispinfo(lparam);
            Some(LRESULT(0))
        }
        NM_CUSTOMDRAW => Some(state.try_borrow().ok()?.on_custom_draw(lparam)),
        // The list is virtual: nothing is found by typing.
        LVN_ODFINDITEMW => Some(LRESULT(-1)),
        // One click folds or unfolds a header.
        NM_CLICK => {
            // SAFETY: the structure that goes with this code.
            let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
            if let Ok(row) = usize::try_from(row) {
                act(state, Act::Toggle(row));
            }
            Some(LRESULT(0))
        }
        // Enter or a double click. On a header, Enter only: the double
        // click's first click already folded it.
        LVN_ITEMACTIVATE => {
            // SAFETY: the structure that goes with this code.
            let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
            if let Ok(row) = usize::try_from(row) {
                act(state, Act::Open(row));
                // SAFETY: only reads the keyboard's state.
                if unsafe { GetKeyState(i32::from(VK_RETURN.0)) } < 0 {
                    act(state, Act::Toggle(row));
                }
            }
            Some(LRESULT(0))
        }
        LVN_KEYDOWN => {
            // SAFETY: this code carries an NMLVKEYDOWN.
            let key = unsafe { (*(lparam.0 as *const NMLVKEYDOWN)).wVKey };
            on_key(state, key);
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// The right button, or the menu key.
fn on_context_menu(state: &Rc<RefCell<State>>, lparam: LPARAM) {
    let list = state.borrow().list;
    // The selected line: a click on no line leaves none, though the focus
    // mark stays where it was.
    let Some(row) = selected_row(list) else {
        return;
    };
    let (path, main) = {
        let state = state.borrow();
        (state.path_of(row), state.main)
    };
    let Some(path) = path else { return };
    let at = if lparam.0 == -1 {
        let mut area = RECT::default();
        send(list, LVM_GETITEMRECT, row, &mut area as *mut _ as isize);
        let mut at = POINT {
            x: area.left,
            y: area.bottom,
        };
        // SAFETY: converts for our own child.
        let _ = unsafe { ClientToScreen(list, &mut at) };
        at
    } else {
        let (x, y) = lparam_point(lparam);
        POINT { x, y }
    };
    tell(main, Event::Menu { path, at });
}

/// The window's handler. All is in the shared state, borrowed only while no
/// message that could come back is sent.
struct Handler(Rc<RefCell<Option<Rc<RefCell<State>>>>>);

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let shared = self.0.try_borrow().ok()?.clone()?;
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                shared.try_borrow_mut().ok()?.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_NOTIFY => on_notify(&shared, lparam),
            WM_SETFOCUS => {
                let list = shared.try_borrow().ok()?.list;
                // SAFETY: our own child.
                let _ = unsafe { SetFocus(Some(list)) };
                Some(LRESULT(0))
            }
            WM_CONTEXTMENU => {
                on_context_menu(&shared, lparam);
                Some(LRESULT(0))
            }
            WM_SETCURSOR => {
                let state = shared.try_borrow().ok()?;
                let mut at = y_core::monitor::cursor_position().unwrap_or_default();
                // SAFETY: converts for our own window.
                let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                let on_edge = HWND(wparam.0 as _) == hwnd && at.x < scale(EDGE, state.dpi);
                if !on_edge {
                    return None;
                }
                // SAFETY: a system cursor.
                unsafe {
                    if let Ok(cursor) = LoadCursorW(None, IDC_SIZEWE) {
                        SetCursor(Some(cursor));
                    }
                }
                Some(LRESULT(1))
            }
            WM_LBUTTONDOWN => {
                let (x, _) = lparam_point(lparam);
                let edge = {
                    let mut state = shared.try_borrow_mut().ok()?;
                    state.dragging = x < scale(EDGE, state.dpi);
                    state.dragging
                };
                if edge {
                    // SAFETY: our own window.
                    unsafe { SetCapture(hwnd) };
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let at = lparam_point(lparam);
                let (width, _) = client_size(hwnd);
                let mut state = shared.try_borrow_mut().ok()?;
                if state.dragging {
                    // The right edge stays: the width is what is left of it,
                    // from the pointer.
                    tell(state.main, Event::Resize(width - at.0));
                    return Some(LRESULT(0));
                }
                let hover = state.button_at(at, width);
                if hover != state.hover {
                    state.hover = hover;
                    // SAFETY: repaint our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                if !state.tracking {
                    let mut event = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: a valid structure for our own window.
                    let _ = unsafe { TrackMouseEvent(&mut event) };
                    state.tracking = true;
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                let mut state = shared.try_borrow_mut().ok()?;
                state.tracking = false;
                if state.hover.take().is_some() {
                    // SAFETY: repaint our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let (width, _) = client_size(hwnd);
                let (dragged, button, main) = {
                    let mut state = shared.try_borrow_mut().ok()?;
                    let dragged = std::mem::take(&mut state.dragging);
                    let button = state.button_at(lparam_point(lparam), width);
                    (dragged, button, state.main)
                };
                if dragged {
                    // SAFETY: a query, then our own capture given up.
                    if unsafe { GetCapture() } == hwnd {
                        let _ = unsafe { ReleaseCapture() };
                    }
                    tell(main, Event::Resized);
                } else if let Some(button) = button {
                    tell(
                        main,
                        match button {
                            Button::Refresh => Event::Refresh,
                            Button::Close => Event::Close,
                        },
                    );
                }
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                let mut state = shared.try_borrow_mut().ok()?;
                if std::mem::take(&mut state.dragging) {
                    tell(state.main, Event::Resized);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// A window's git panel, made when first opened.
pub struct GitPanel {
    hwnd: HWND,
    state: Rc<RefCell<State>>,
}

impl GitPanel {
    /// A hidden panel in `main`, which gets its events.
    pub fn new(main: HWND, dpi: u32, colors: Palette) -> Result<Self> {
        let slot = Rc::new(RefCell::new(None));
        let spec = WindowSpec::new("YpoLite.YPlore.GitPanel", "")
            .with_style(
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                WINDOW_EX_STYLE(0),
            )
            .with_owner(main);
        let hwnd = window::create(&spec, Box::new(Handler(slot.clone())))?;
        let style = LVS_REPORT
            | LVS_NOCOLUMNHEADER
            | LVS_OWNERDATA
            | LVS_SINGLESEL
            | LVS_SHOWSELALWAYS
            | LVS_SHAREIMAGELISTS;
        // SAFETY: plain child creation; the panel outlives its list.
        let list = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_LISTVIEW,
                PCWSTR::null(),
                // Shown once it has lines: until then it would cover why
                // there are none.
                WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                None,
                None,
            )
        }?;
        let extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        send(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            extended as usize,
            extended as isize,
        );
        let column = LVCOLUMNW {
            mask: LVCF_WIDTH,
            cx: scale(200, dpi),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, 0, &column as *const _ as isize);
        let room = room(dpi);
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, room.0);
        let (font, bold) = fonts(dpi);
        send(list, WM_SETFONT, font.0 as usize, 0);
        let state = Rc::new(RefCell::new(State {
            main: main.0 as isize,
            list,
            dpi,
            dark: colors.dark,
            colors,
            font,
            bold,
            room,
            root: String::new(),
            model: None,
            lines: Vec::new(),
            folds: Folds::default(),
            title: String::new(),
            empty: Default::default(),
            painter: Gdi::new(),
            hover: None,
            tracking: false,
            dragging: false,
            text: Vec::new(),
        }));
        *slot.borrow_mut() = Some(state.clone());
        Ok(Self { hwnd, state })
    }

    /// Shows what is seen of git. `looking`: a look is under way. The same
    /// status again leaves the list as it is.
    pub fn show(&self, seen: &Seen, looking: bool) {
        let empty = empty_text(seen, looking);
        let (same, list) = {
            let mut state = self.state.borrow_mut();
            state.title = title(seen);
            state.empty = empty.map_or_else(Default::default, |lines| lines.map(String::from));
            let same = match (seen, &state.model) {
                (Seen::Ready { root, status }, Some(model)) => {
                    *root == state.root && model.is_of(status)
                }
                (Seen::Ready { .. }, None) => false,
                (_, model) => model.is_none(),
            };
            (same, state.list)
        };
        if !same {
            relist(&self.state, |state| match seen {
                Seen::Ready { root, status } => {
                    state.root = root.clone();
                    state.model = Some(Model::new(status.clone()));
                }
                _ => {
                    state.root.clear();
                    state.model = None;
                }
            });
            fit_column(list);
        }
        self.repaint();
    }

    /// Puts the panel there, or hides it (`width` 0).
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        let (list, dpi) = {
            let state = self.state.borrow();
            (state.list, state.dpi)
        };
        // SAFETY: our own windows.
        unsafe {
            if width <= 0 {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                return;
            }
            let _ = MoveWindow(self.hwnd, x, y, width, height, true);
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
        }
        place_list(self.hwnd, list, dpi);
        self.repaint();
    }

    pub fn repaint(&self) {
        let list = self.state.borrow().list;
        // SAFETY: repaint our own windows.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
            let _ = InvalidateRect(Some(list), None, false);
        }
    }

    /// Whether the keyboard is in the panel.
    pub fn has_focus(&self) -> bool {
        // SAFETY: a plain query.
        let focus = unsafe { GetFocus() };
        focus == self.hwnd || focus == self.state.borrow().list
    }

    /// The keyboard to the panel's list; a first line is marked if none was.
    pub fn focus(&self) {
        let (list, empty) = {
            let state = self.state.borrow();
            (state.list, state.lines.is_empty())
        };
        // SAFETY: our own windows.
        let _ = unsafe { SetFocus(Some(if empty { self.hwnd } else { list })) };
        if !empty && focused_row(list).is_none() {
            select_row(list, 0);
        }
    }

    pub fn apply_theme(&self, ux: &UxDark, colors: Palette) {
        let list = {
            let mut state = self.state.borrow_mut();
            state.colors = colors;
            state.dark = colors.dark;
            state.list
        };
        ux.allow_for_window(list, colors.dark);
        let name = wide(if colors.dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        // SAFETY: our own control; a NUL-terminated name.
        unsafe {
            let _ = SetWindowTheme(list, PCWSTR(name.as_ptr()), PCWSTR::null());
            SendMessageW(list, WM_THEMECHANGED, None, None);
        }
        let (back, text) = list_colors(colors.dark);
        send(list, LVM_SETBKCOLOR, 0, colorref(back).0 as isize);
        send(list, LVM_SETTEXTBKCOLOR, 0, colorref(back).0 as isize);
        send(list, LVM_SETTEXTCOLOR, 0, colorref(text).0 as isize);
        self.repaint();
        // SAFETY: repaint our own child.
        let _ = unsafe { InvalidateRect(Some(list), None, true) };
    }

    pub fn set_dpi(&self, dpi: u32) {
        let (list, old_fonts, old_room, new_font, new_room) = {
            let mut state = self.state.borrow_mut();
            let old = (state.font, state.bold);
            let old_room = state.room;
            state.dpi = dpi;
            (state.font, state.bold) = fonts(dpi);
            state.room = room(dpi);
            (state.list, old, old_room, state.font, state.room)
        };
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, new_room.0);
        send(list, WM_SETFONT, new_font.0 as usize, 1);
        // SAFETY: ours, which the list no longer has.
        unsafe {
            let _ = ImageList_Destroy(Some(old_room));
            let _ = DeleteObject(old_fonts.0.into());
            let _ = DeleteObject(old_fonts.1.into());
        }
    }
}

impl Drop for GitPanel {
    fn drop(&mut self) {
        // SAFETY: our own window, if its parent has not taken it already.
        let _ = unsafe { DestroyWindow(self.hwnd) };
        let state = self.state.borrow();
        // SAFETY: ours, which no window uses any more.
        unsafe {
            let _ = ImageList_Destroy(Some(state.room));
            let _ = DeleteObject(state.font.into());
            let _ = DeleteObject(state.bold.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::frame::palette;
    use windows::core::w;
    use y_plore::vcs::panel::Section;

    /// The real window, **never shown**, painted in every state: a panel that
    /// crashed as it was painted passed every test of what it says.
    #[test]
    fn the_panel_paints_every_state_off_screen() {
        use std::sync::Arc;
        use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC};
        use windows::Win32::UI::WindowsAndMessaging::{PRF_CLIENT, WM_PRINTCLIENT, WS_POPUP};
        use y_plore::vcs::status::RepoStatus;

        // SAFETY: a plain window of a system class, without `WS_VISIBLE`.
        let parent = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                600,
                400,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a hidden window");
        let panel = GitPanel::new(parent, 96, palette(false)).expect("the panel");
        panel.place(0, 0, 300, 300);
        let root = || r"C:\r".to_string();
        let ready = |output: &[u8]| Seen::Ready {
            root: root(),
            status: Arc::new(RepoStatus::parse(output)),
        };
        let states = [
            (Seen::Outside, true),
            (Seen::Outside, false),
            (Seen::Untrusted { root: root() }, false),
            (Seen::Blocked { root: root() }, false),
            (Seen::Hidden { root: root() }, false),
            (Seen::Reading { root: root() }, false),
            (
                Seen::Failed {
                    root: root(),
                    message: String::new(),
                },
                false,
            ),
            (ready(b"# branch.head main\x00"), false),
            (ready(b"1 MM N... 1 1 1 a b both\x00? new\x00"), false),
        ];
        for (seen, looking) in states {
            panel.show(&seen, looking);
            send(panel.hwnd, WM_PAINT, 0, 0);
            let list = panel.state.borrow().list;
            // SAFETY: a memory DC of ours, for the list to paint in.
            unsafe {
                let dc = CreateCompatibleDC(None);
                send(list, WM_PRINTCLIENT, dc.0 as usize, PRF_CLIENT as isize);
                let _ = DeleteDC(dc);
            }
        }
        // Staged, Changes and Untracked: a header and a file each.
        let texts: Vec<String> = {
            let state = panel.state.borrow();
            let model = state.model.as_ref().expect("the changes");
            state.lines.iter().map(|&line| model.text(line)).collect()
        };
        assert_eq!(
            texts,
            [
                "Staged (1)",
                "both",
                "Changes (1)",
                "both",
                "Untracked (1)",
                "new",
            ]
        );
        drop(panel);
        // SAFETY: ours.
        let _ = unsafe { DestroyWindow(parent) };
    }

    #[test]
    fn a_file_s_header_is_the_one_above_it() {
        let header = |section| Line::Header {
            section,
            count: 1,
            folded: false,
        };
        let file = |section| Line::File { section, index: 0 };
        let lines = [
            header(Section::Staged),
            file(Section::Staged),
            header(Section::Untracked),
            file(Section::Untracked),
        ];
        assert_eq!(header_above(&lines, 1), Some(0));
        assert_eq!(header_above(&lines, 3), Some(2));
        assert_eq!(header_above(&lines, 9), None);
    }
}
