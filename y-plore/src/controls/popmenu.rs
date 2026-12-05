//! The internal context menu (spike S10): a popup drawn by us with GDI, so it
//! can have what a native `HMENU` cannot: a first row of icon buttons (Cut,
//! Copy, Paste, Rename, Delete, as in Windows 11's Explorer), our own order
//! and grouping, and the dark theme.
//!
//! [`track`] is modal, like `TrackPopupMenu`: it creates a topmost,
//! non-activating popup, captures the mouse, runs its own message loop and
//! returns what was chosen. Keyboard messages that go to the focused window of
//! the owner are taken in that loop (↑ ↓ ← → Home End Enter Space Esc Tab).
//! The caller's [`Controller`] sees every message first and a tick every
//! 20 ms: that is where the helper process of the shell menu is started and
//! watched while this menu is open.
//!
//! Not done (yet): tooltips on the icon buttons, submenus, anti-aliased hover
//! fills; the shadow is DWM's (Windows 11).

use std::cell::{Cell as StdCell, RefCell};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateFontIndirectW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW,
    EndPaint, FillRect, GetStockObject, HDC, HFONT, InvalidateRect, LOGFONTW, LineTo, MoveToEx,
    NULL_PEN, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, ScreenToClient, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT, UpdateWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GA_ROOT, GetAncestor, GetForegroundWindow, GetMessageW,
    KillTimer, MSG, PostMessageW, PostQuitMessage, SW_SHOWNOACTIVATE, SetTimer, ShowWindow,
    WINDOW_EX_STYLE, WM_CAPTURECHANGED, WM_CHAR, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT,
    WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WindowFromPoint,
};
use windows::core::Result;
use y_core::monitor::Monitor;
use y_core::window::{self, WindowHandler, WindowSpec, lparam_point};

use crate::controls::text::{message_font, scale, wide};

/// One icon button of the first row.
#[derive(Clone)]
pub struct Button {
    pub id: u32,
    /// A glyph of "Segoe MDL2 Assets" (`\u{E8C8}` is Copy).
    pub glyph: char,
    pub tip: &'static str,
    pub enabled: bool,
}

/// A text row.
#[derive(Clone)]
pub struct Entry {
    pub id: u32,
    pub label: String,
    /// Right-aligned, dimmed: a shortcut.
    pub hint: String,
    pub glyph: Option<char>,
    pub enabled: bool,
    /// Draws a `›`: the entry leads to another menu.
    pub chevron: bool,
}

#[derive(Clone)]
pub enum Item {
    Icons(Vec<Button>),
    Entry(Entry),
    Separator,
}

pub enum Close {
    Chose(u32),
    /// Esc, a click outside, another window in front...
    Dismissed(&'static str),
}

pub struct Outcome {
    pub close: Close,
    /// From the start of [`track`] to the first paint finished: what the user
    /// waits for between the click and a visible menu.
    pub first_paint: Option<Duration>,
    /// Where the menu was (its top-left corner, screen coordinates): where
    /// the shell menu replaces it.
    pub origin: POINT,
}

/// What the caller watches while the menu is open.
pub trait Controller {
    /// The menu is on screen.
    fn opened(&mut self) {}
    /// Every 20 ms, with the time since the menu opened.
    fn tick(&mut self, _since_open: Duration) {}
    /// The highlighted entry changed (mouse or keys); `None` if none is.
    fn hover(&mut self, _id: Option<u32>) {}
    /// Sees every message of the thread before it is dispatched; `true`
    /// means consumed.
    fn message(&mut self, _msg: &MSG) -> bool {
        false
    }
}

enum Kind {
    Button {
        glyph: char,
    },
    Entry {
        label: String,
        hint: String,
        glyph: Option<char>,
        chevron: bool,
    },
    Separator,
}

struct Cell {
    rect: RECT,
    id: u32,
    enabled: bool,
    selectable: bool,
    /// Row number; the buttons of the icon row share one.
    row: usize,
    kind: Kind,
}

struct State {
    cells: Vec<Cell>,
    hot: Option<usize>,
    size: (i32, i32),
    dpi: u32,
    dark: bool,
    text_font: HFONT,
    icon_font: HFONT,
    started: Instant,
    first_paint: StdCell<Option<Duration>>,
}

thread_local! {
    static MENU: RefCell<Option<State>> = const { RefCell::new(None) };
}

const WIDTH: i32 = 280;
const PAD: i32 = 4;
const ICON_ROW: i32 = 46;
const ENTRY: i32 = 34;
const SEPARATOR: i32 = 9;
const TIMER: usize = 1;

struct Palette {
    background: u32,
    text: u32,
    dim: u32,
    disabled: u32,
    hover: u32,
    separator: u32,
}

fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: rgb(44, 44, 44),
            text: rgb(255, 255, 255),
            dim: rgb(170, 170, 170),
            disabled: rgb(112, 112, 112),
            hover: rgb(66, 66, 66),
            separator: rgb(68, 68, 68),
        }
    } else {
        Palette {
            background: rgb(249, 249, 249),
            text: rgb(27, 27, 27),
            dim: rgb(105, 105, 105),
            disabled: rgb(165, 165, 165),
            hover: rgb(232, 232, 232),
            separator: rgb(224, 224, 224),
        }
    }
}

fn layout(items: &[Item], dpi: u32) -> (Vec<Cell>, (i32, i32)) {
    let width = scale(WIDTH, dpi);
    let pad = scale(PAD, dpi);
    let mut cells = Vec::new();
    let mut y = pad;
    for (row, item) in items.iter().enumerate() {
        match item {
            Item::Icons(buttons) => {
                let height = scale(ICON_ROW, dpi);
                let each = ((width - 2 * pad) / buttons.len().max(1) as i32).min(scale(56, dpi));
                for (n, button) in buttons.iter().enumerate() {
                    let left = pad + n as i32 * each;
                    cells.push(Cell {
                        rect: RECT {
                            left,
                            top: y,
                            right: left + each,
                            bottom: y + height,
                        },
                        id: button.id,
                        enabled: button.enabled,
                        selectable: true,
                        row,
                        kind: Kind::Button {
                            glyph: button.glyph,
                        },
                    });
                }
                y += height;
            }
            Item::Entry(entry) => {
                let height = scale(ENTRY, dpi);
                cells.push(Cell {
                    rect: RECT {
                        left: pad,
                        top: y,
                        right: width - pad,
                        bottom: y + height,
                    },
                    id: entry.id,
                    enabled: entry.enabled,
                    selectable: true,
                    row,
                    kind: Kind::Entry {
                        label: entry.label.clone(),
                        hint: entry.hint.clone(),
                        glyph: entry.glyph,
                        chevron: entry.chevron,
                    },
                });
                y += height;
            }
            Item::Separator => {
                let height = scale(SEPARATOR, dpi);
                cells.push(Cell {
                    rect: RECT {
                        left: pad,
                        top: y,
                        right: width - pad,
                        bottom: y + height,
                    },
                    id: 0,
                    enabled: false,
                    selectable: false,
                    row,
                    kind: Kind::Separator,
                });
                y += height;
            }
        }
    }
    (cells, (width, y + pad))
}

fn icon_font(dpi: u32) -> HFONT {
    let mut font = LOGFONTW {
        lfHeight: -scale(16, dpi),
        lfWeight: 400,
        lfCharSet: DEFAULT_CHARSET,
        lfQuality: CLEARTYPE_QUALITY,
        ..Default::default()
    };
    for (slot, unit) in font
        .lfFaceName
        .iter_mut()
        .zip("Segoe MDL2 Assets".encode_utf16())
    {
        *slot = unit;
    }
    // SAFETY: a valid LOGFONTW.
    unsafe { CreateFontIndirectW(&font) }
}

fn draw_text(
    hdc: HDC,
    text: &str,
    rect: &mut RECT,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    // An empty `Vec` points nowhere, where `DrawTextW` would read to add an
    // ellipsis.
    if text.is_empty() {
        return;
    }
    let mut text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: a valid DC and a UTF-16 buffer.
    unsafe {
        DrawTextW(
            hdc,
            &mut text,
            rect,
            flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        )
    };
}

fn draw(hdc: HDC, state: &State) {
    let colors = palette(state.dark);
    let (width, height) = state.size;
    // SAFETY: GDI on a DC we are painting, with objects we create and release.
    unsafe {
        let memory = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, width, height);
        let old_bitmap = SelectObject(memory, bitmap.into());

        let background = CreateSolidBrush(windows::Win32::Foundation::COLORREF(colors.background));
        FillRect(
            memory,
            &RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            background,
        );
        let _ = DeleteObject(background.into());
        SetBkMode(memory, TRANSPARENT);

        let hover = CreateSolidBrush(windows::Win32::Foundation::COLORREF(colors.hover));
        let radius = scale(8, state.dpi);
        for (index, cell) in state.cells.iter().enumerate() {
            let color = |enabled: bool, normal: u32| if enabled { normal } else { colors.disabled };
            if cell.selectable && state.hot == Some(index) && cell.enabled {
                let old_brush = SelectObject(memory, hover.into());
                let old_pen = SelectObject(memory, GetStockObject(NULL_PEN));
                let r = cell.rect;
                let _ = RoundRect(
                    memory,
                    r.left,
                    r.top,
                    r.right + 1,
                    r.bottom + 1,
                    radius,
                    radius,
                );
                SelectObject(memory, old_pen);
                SelectObject(memory, old_brush);
            }
            let mut r = cell.rect;
            match &cell.kind {
                Kind::Separator => {
                    let pen = CreatePen(
                        PS_SOLID,
                        1,
                        windows::Win32::Foundation::COLORREF(colors.separator),
                    );
                    let old_pen = SelectObject(memory, pen.into());
                    let middle = (r.top + r.bottom) / 2;
                    let _ = MoveToEx(memory, r.left + scale(6, state.dpi), middle, None);
                    let _ = LineTo(memory, r.right - scale(6, state.dpi), middle);
                    SelectObject(memory, old_pen);
                    let _ = DeleteObject(pen.into());
                }
                Kind::Button { glyph } => {
                    let old_font = SelectObject(memory, state.icon_font.into());
                    SetTextColor(
                        memory,
                        windows::Win32::Foundation::COLORREF(color(cell.enabled, colors.text)),
                    );
                    draw_text(memory, &glyph.to_string(), &mut r, DT_CENTER);
                    SelectObject(memory, old_font);
                }
                Kind::Entry {
                    label,
                    hint,
                    glyph,
                    chevron,
                } => {
                    let inner = scale(12, state.dpi);
                    if let Some(glyph) = glyph {
                        let old_font = SelectObject(memory, state.icon_font.into());
                        SetTextColor(
                            memory,
                            windows::Win32::Foundation::COLORREF(color(cell.enabled, colors.text)),
                        );
                        let mut slot = RECT {
                            left: r.left + inner,
                            right: r.left + inner + scale(24, state.dpi),
                            ..r
                        };
                        draw_text(memory, &glyph.to_string(), &mut slot, DT_LEFT);
                        SelectObject(memory, old_font);
                    }
                    let old_font = SelectObject(memory, state.text_font.into());
                    let mut right = r.right - inner;
                    if *chevron {
                        SetTextColor(memory, windows::Win32::Foundation::COLORREF(colors.dim));
                        let mut slot = RECT {
                            left: right - scale(12, state.dpi),
                            right,
                            ..r
                        };
                        draw_text(memory, "\u{203A}", &mut slot, DT_RIGHT);
                        right -= scale(18, state.dpi);
                    }
                    if !hint.is_empty() {
                        SetTextColor(memory, windows::Win32::Foundation::COLORREF(colors.dim));
                        let mut slot = RECT {
                            left: r.left + scale(150, state.dpi),
                            right,
                            ..r
                        };
                        draw_text(memory, hint, &mut slot, DT_RIGHT);
                    }
                    SetTextColor(
                        memory,
                        windows::Win32::Foundation::COLORREF(color(cell.enabled, colors.text)),
                    );
                    let mut slot = RECT {
                        left: r.left + inner + scale(34, state.dpi),
                        right: right - scale(if hint.is_empty() { 0 } else { 60 }, state.dpi),
                        ..r
                    };
                    draw_text(memory, label, &mut slot, DT_LEFT | DT_END_ELLIPSIS);
                    SelectObject(memory, old_font);
                }
            }
        }
        let _ = DeleteObject(hover.into());

        let _ = BitBlt(hdc, 0, 0, width, height, Some(memory), 0, 0, SRCCOPY);
        SelectObject(memory, old_bitmap);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
    }
    if state.first_paint.get().is_none() {
        state.first_paint.set(Some(state.started.elapsed()));
    }
}

/// The popup's window procedure: it only paints; input is taken in the loop.
struct Popup;

impl WindowHandler for Popup {
    fn handle_message(&mut self, hwnd: HWND, msg: u32, _w: WPARAM, _l: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_MOUSEACTIVATE => Some(LRESULT(3)), // MA_NOACTIVATE
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                // SAFETY: the standard paint sequence on our own window.
                unsafe {
                    let hdc = BeginPaint(hwnd, &mut paint);
                    MENU.with(|menu| {
                        if let Some(state) = menu.borrow().as_ref() {
                            draw(hdc, state);
                        }
                    });
                    let _ = EndPaint(hwnd, &paint);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn contains(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

fn usable(cell: &Cell) -> bool {
    cell.selectable && cell.enabled
}

fn centre(cell: &Cell) -> i32 {
    (cell.rect.left + cell.rect.right) / 2
}

/// The cell a vertical key goes to: in the next (previous) row that has a
/// usable cell, the one nearest in x; wraps around.
fn step_vertical(cells: &[Cell], current: Option<usize>, down: bool) -> Option<usize> {
    let rows: Vec<usize> = {
        let mut rows: Vec<usize> = cells.iter().filter(|c| usable(c)).map(|c| c.row).collect();
        rows.dedup();
        rows
    };
    let first = rows.first().copied()?;
    let last = rows.last().copied()?;
    let (target, x) = match current {
        None => (if down { first } else { last }, None),
        Some(current) => {
            let row = cells[current].row;
            let next = if down {
                rows.iter().copied().find(|&r| r > row).unwrap_or(first)
            } else {
                rows.iter()
                    .rev()
                    .copied()
                    .find(|&r| r < row)
                    .unwrap_or(last)
            };
            (next, Some(centre(&cells[current])))
        }
    };
    cells
        .iter()
        .enumerate()
        .filter(|(_, c)| usable(c) && c.row == target)
        .min_by_key(|(_, c)| x.map_or(0, |x| (centre(c) - x).abs()))
        .map(|(index, _)| index)
}

/// Next (previous) usable cell in the same row, no wrap.
fn step_horizontal(cells: &[Cell], current: Option<usize>, right: bool) -> Option<usize> {
    let current = current?;
    let row = cells[current].row;
    let candidates = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| usable(c) && c.row == row);
    if right {
        candidates.map(|(i, _)| i).find(|&i| i > current)
    } else {
        candidates.map(|(i, _)| i).rev().find(|&i| i < current)
    }
}

/// Shows the menu with its top-left corner near `at` (kept inside the work
/// area) and runs it until something is chosen or it is dismissed.
pub fn track(
    owner: HWND,
    items: &[Item],
    at: POINT,
    dark: bool,
    controller: &mut dyn Controller,
) -> Result<Outcome> {
    let started = Instant::now();
    let monitor = Monitor::from_point(at);
    let dpi = monitor.dpi;
    let (cells, size) = layout(items, dpi);
    let position = monitor.keep_inside(at, size);

    let spec = WindowSpec::new("YpoLite.YPlore.PopMenu", "")
        .with_style(
            WS_POPUP,
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
        )
        .with_bounds((position.x, position.y), size)
        .with_owner(owner);
    let popup = window::create(&spec, Box::new(Popup))?;

    MENU.with(|menu| {
        *menu.borrow_mut() = Some(State {
            cells,
            hot: None,
            size,
            dpi,
            dark,
            text_font: message_font(dpi),
            icon_font: icon_font(dpi),
            started,
            first_paint: StdCell::new(None),
        });
    });
    let hot_id = |hot: Option<usize>| {
        MENU.with(|menu| {
            let menu = menu.borrow();
            hot.and_then(|i| menu.as_ref().map(|s| s.cells[i].id))
        })
    };

    // SAFETY: our own popup window; rounded corners are a Windows 11 nicety.
    unsafe {
        let _ = DwmSetWindowAttribute(
            popup,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &DWMWCP_ROUND as *const _ as *const _,
            size_of_val(&DWMWCP_ROUND) as u32,
        );
        let _ = ShowWindow(popup, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(popup);
        SetCapture(popup);
        SetTimer(Some(popup), TIMER, 20, None);
    }
    controller.opened();
    let opened = Instant::now();

    let set_hot = |hot: Option<usize>, controller: &mut dyn Controller| {
        let changed = MENU.with(|menu| {
            let mut menu = menu.borrow_mut();
            let state = menu.as_mut().expect("state set above");
            let changed = state.hot != hot;
            state.hot = hot;
            changed
        });
        if changed {
            // SAFETY: repaint our own popup.
            let _ = unsafe { InvalidateRect(Some(popup), None, false) };
            controller.hover(hot_id(hot));
        }
    };
    let cell_at = |x: i32, y: i32| {
        MENU.with(|menu| {
            menu.borrow()
                .as_ref()
                .and_then(|s| s.cells.iter().position(|c| contains(&c.rect, x, y)))
        })
    };
    let current = || MENU.with(|menu| menu.borrow().as_ref().and_then(|s| s.hot));
    let with_cells = |f: &dyn Fn(&[Cell]) -> Option<usize>| {
        MENU.with(|menu| menu.borrow().as_ref().and_then(|s| f(&s.cells)))
    };
    let activate = |index: Option<usize>| -> Option<Close> {
        let index = index?;
        MENU.with(|menu| {
            let menu = menu.borrow();
            let cell = &menu.as_ref()?.cells[index];
            usable(cell).then_some(Close::Chose(cell.id))
        })
    };

    let mut close = None;
    // Where a right click outside the menu was, to be done again once the
    // menu is gone.
    let mut replay: Option<POINT> = None;
    let mut message = MSG::default();
    while close.is_none() {
        // SAFETY: the thread's own message loop.
        let got = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if got.0 <= 0 {
            // SAFETY: hand WM_QUIT to the outer loop.
            unsafe { PostQuitMessage(message.wParam.0 as i32) };
            close = Some(Close::Dismissed("quit"));
            break;
        }
        if message.message == WM_QUIT {
            close = Some(Close::Dismissed("quit"));
            break;
        }
        if controller.message(&message) {
            continue;
        }
        match message.message {
            WM_TIMER if message.hwnd == popup => {
                controller.tick(opened.elapsed());
                // SAFETY: plain queries.
                let foreground = unsafe { GetForegroundWindow() };
                if foreground != unsafe { GetAncestor(owner, GA_ROOT) } && foreground != popup {
                    close = Some(Close::Dismissed("lost the foreground"));
                }
            }
            WM_MOUSEMOVE if message.hwnd == popup => {
                let (x, y) = lparam_point(message.lParam);
                let hot = cell_at(x, y)
                    .filter(|&i| with_cells(&|cells| usable(&cells[i]).then_some(i)).is_some());
                set_hot(hot, controller);
            }
            WM_LBUTTONUP | WM_RBUTTONUP if message.hwnd == popup => {
                let (x, y) = lparam_point(message.lParam);
                if let Some(chosen) = activate(cell_at(x, y)) {
                    close = Some(chosen);
                }
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN if message.hwnd == popup => {
                let (x, y) = lparam_point(message.lParam);
                if x < 0 || y < 0 || x >= size.0 || y >= size.1 {
                    close = Some(Close::Dismissed("click outside"));
                    // As Explorer's menus do, a right click elsewhere is not
                    // lost: it closes this menu and acts where it was.
                    if message.message == WM_RBUTTONDOWN {
                        replay = Some(message.pt);
                    }
                }
            }
            WM_CAPTURECHANGED if message.hwnd == popup => {
                // Someone else took the mouse (a menu of ours, another app).
                // SAFETY: a plain query.
                if unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetCapture() } != popup {
                    close = Some(Close::Dismissed("capture lost"));
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let key = message.wParam.0 as u16;
                match key {
                    k if k == VK_ESCAPE.0 => close = Some(Close::Dismissed("Esc")),
                    k if k == VK_DOWN.0 || k == VK_TAB.0 => {
                        let hot = current();
                        set_hot(
                            with_cells(&|cells| step_vertical(cells, hot, true)),
                            controller,
                        );
                    }
                    k if k == VK_UP.0 => {
                        let hot = current();
                        set_hot(
                            with_cells(&|cells| step_vertical(cells, hot, false)),
                            controller,
                        );
                    }
                    k if k == VK_RIGHT.0 || k == VK_LEFT.0 => {
                        let hot = current();
                        let right = k == VK_RIGHT.0;
                        match with_cells(&|cells| step_horizontal(cells, hot, right)) {
                            Some(next) => set_hot(Some(next), controller),
                            // Right on an entry with a chevron opens it.
                            None if right => close = activate(hot).filter(|_| chevron_at(hot)),
                            None => {}
                        }
                    }
                    k if k == VK_HOME.0 => {
                        set_hot(
                            with_cells(&|cells| step_vertical(cells, None, true)),
                            controller,
                        );
                    }
                    k if k == VK_END.0 => {
                        set_hot(
                            with_cells(&|cells| step_vertical(cells, None, false)),
                            controller,
                        );
                    }
                    k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                        close = activate(current());
                    }
                    _ => {}
                }
            }
            // The keyboard belongs to the menu while it is open.
            WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => {}
            _ => {
                // SAFETY: dispatching the thread's own message.
                unsafe { DispatchMessageW(&message) };
            }
        }
    }

    let first_paint = MENU.with(|menu| {
        let state = menu.borrow_mut().take();
        state.and_then(|state| {
            // SAFETY: fonts we created.
            unsafe {
                let _ = DeleteObject(state.text_font.into());
                let _ = DeleteObject(state.icon_font.into());
            }
            state.first_paint.get()
        })
    });
    // SAFETY: our own window, timer and capture.
    unsafe {
        let _ = KillTimer(Some(popup), TIMER);
        let _ = ReleaseCapture();
        let _ = DestroyWindow(popup);
    }
    if let Some(point) = replay {
        replay_right_click(point);
    }
    let _ = wide; // keeps the shared helper import used in every build
    Ok(Outcome {
        close: close.unwrap_or(Close::Dismissed("closed")),
        first_paint,
        origin: position,
    })
}

/// Does again a right click that closed the menu, on the window under it: as
/// if the menu had not been there. The window gets the press and the release,
/// so that it makes its own context menu.
fn replay_right_click(screen: POINT) {
    // SAFETY: plain queries on windows of this thread or process.
    let target = unsafe { WindowFromPoint(screen) };
    if target.is_invalid() {
        return;
    }
    let mut client = screen;
    // SAFETY: a point that lives over the call.
    let _ = unsafe { ScreenToClient(target, &mut client) };
    // `MAKELPARAM`: two signed 16-bit halves.
    let at = LPARAM(
        ((u32::from(client.y as i16 as u16) << 16) | u32::from(client.x as i16 as u16)) as i32
            as isize,
    );
    const MK_RBUTTON: usize = 0x2;
    // SAFETY: posts to a window; no pointer is passed.
    unsafe {
        let _ = PostMessageW(Some(target), WM_RBUTTONDOWN, WPARAM(MK_RBUTTON), at);
        let _ = PostMessageW(Some(target), WM_RBUTTONUP, WPARAM(0), at);
    }
}

fn chevron_at(hot: Option<usize>) -> bool {
    MENU.with(|menu| {
        let menu = menu.borrow();
        let Some(index) = hot else { return false };
        menu.as_ref()
            .is_some_and(|s| matches!(s.cells[index].kind, Kind::Entry { chevron: true, .. }))
    })
}
