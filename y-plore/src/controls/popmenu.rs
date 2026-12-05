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
//! It draws with the app's painter ([`Gdi`]): the text in the system's
//! message font size, the glyphs in the icon face of the rest of the app, the
//! hover with anti-aliased corners.
//!
//! Not done (yet): tooltips on the icon buttons, submenus; the shadow is
//! DWM's (Windows 11).

use std::cell::{Cell as StdCell, RefCell};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient, UpdateWindow,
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

use crate::controls::paint::{Align, Font, Gdi, Rect, Rgba};
use crate::controls::text::{message_font_height, scale};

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
    /// The back buffer and the fonts, for as long as the menu is open.
    painter: Gdi,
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
    background: Rgba,
    text: Rgba,
    dim: Rgba,
    disabled: Rgba,
    hover: Rgba,
    separator: Rgba,
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba(r, g, b, 255)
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

fn rect(r: RECT) -> Rect {
    Rect::new(
        r.left as f32,
        r.top as f32,
        (r.right - r.left) as f32,
        (r.bottom - r.top) as f32,
    )
}

fn draw(hdc: HDC, state: &mut State) {
    let colors = palette(state.dark);
    let (width, height) = state.size;
    let dpi = state.dpi;
    let s = |value: i32| scale(value, dpi) as f32;
    let text_size = message_font_height(dpi);
    let icon_size = s(16);
    let p = &mut state.painter;
    p.begin(width, height, colors.background);
    p.clear(colors.background);
    for (index, cell) in state.cells.iter().enumerate() {
        let color = |normal: Rgba| {
            if cell.enabled {
                normal
            } else {
                colors.disabled
            }
        };
        let r = rect(cell.rect);
        if cell.selectable && state.hot == Some(index) && cell.enabled {
            p.fill(r, s(4), colors.hover);
        }
        match &cell.kind {
            Kind::Separator => {
                let middle = (r.y + r.h / 2.0).floor();
                let inset = s(6);
                p.fill(
                    Rect::new(r.x + inset, middle, r.w - 2.0 * inset, 1.0),
                    0.0,
                    colors.separator,
                );
            }
            Kind::Button { glyph } => {
                let glyph = glyph.to_string();
                p.text(
                    r,
                    &glyph,
                    Font::Icon,
                    icon_size,
                    color(colors.text),
                    Align::Center,
                );
            }
            Kind::Entry {
                label,
                hint,
                glyph,
                chevron,
            } => {
                let inner = s(12);
                if let Some(glyph) = glyph {
                    let slot = Rect::new(r.x + inner, r.y, s(24), r.h);
                    let glyph = glyph.to_string();
                    p.text(
                        slot,
                        &glyph,
                        Font::Icon,
                        icon_size,
                        color(colors.text),
                        Align::Left,
                    );
                }
                let mut right = r.x + r.w - inner;
                if *chevron {
                    let slot = Rect::new(right - s(12), r.y, s(12), r.h);
                    p.text(
                        slot,
                        "\u{203A}",
                        Font::Ui,
                        text_size,
                        colors.dim,
                        Align::Right,
                    );
                    right -= s(18);
                }
                if !hint.is_empty() {
                    let left = r.x + s(150);
                    let slot = Rect::new(left, r.y, right - left, r.h);
                    p.text(slot, hint, Font::Ui, text_size, colors.dim, Align::Right);
                }
                let left = r.x + inner + s(34);
                let end = right - if hint.is_empty() { 0.0 } else { s(60) };
                let slot = Rect::new(left, r.y, end - left, r.h);
                p.text(
                    slot,
                    label,
                    Font::Ui,
                    text_size,
                    color(colors.text),
                    Align::Left,
                );
            }
        }
    }
    p.end(hdc);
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
                        if let Ok(mut menu) = menu.try_borrow_mut()
                            && let Some(state) = menu.as_mut()
                        {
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
            painter: Gdi::new(),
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

    // The painter's buffer and fonts go with the state.
    let first_paint = MENU.with(|menu| {
        let state = menu.borrow_mut().take();
        state.and_then(|state| state.first_paint.get())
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GdiFlush, SelectObject,
    };

    fn items() -> Vec<Item> {
        let button = |id, glyph, enabled| Button {
            id,
            glyph,
            tip: "",
            enabled,
        };
        let entry = |id, label: &str, hint: &str, glyph, chevron| {
            Item::Entry(Entry {
                id,
                label: label.into(),
                hint: hint.into(),
                glyph,
                enabled: id != 4,
                chevron,
            })
        };
        vec![
            Item::Icons(vec![
                button(1, '\u{E8C6}', true),
                button(2, '\u{E8C8}', false),
            ]),
            entry(3, "Open", "Enter", Some('\u{E8E5}'), false),
            Item::Separator,
            entry(4, "Disabled", "", None, false),
            entry(5, "More options…", "", Some('\u{E712}'), true),
        ]
    }

    /// The menu's pixels, drawn off screen with `hot` highlighted.
    fn painted(dark: bool, hot: Option<usize>) -> Vec<u32> {
        let (cells, size) = layout(&items(), 96);
        let mut state = State {
            cells,
            hot,
            size,
            dpi: 96,
            dark,
            painter: Gdi::new(),
            started: Instant::now(),
            first_paint: StdCell::new(None),
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: a DIB section of ours selected in a DC of ours, read after
        // a flush, and both freed here.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap =
                CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, bitmap.into());
            draw(dc, &mut state);
            let _ = GdiFlush();
            let pixels =
                std::slice::from_raw_parts(bits.cast::<u32>(), (size.0 * size.1) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            assert!(
                state.first_paint.get().is_some(),
                "the first paint is timed"
            );
            pixels
        }
    }

    #[test]
    fn the_menu_paints_off_screen_and_the_hover_shows() {
        for dark in [false, true] {
            let plain = painted(dark, None);
            let background = palette(dark).background.packed();
            assert_eq!(plain[0], background, "the corner is the background");
            assert!(plain.iter().any(|&p| p != background), "something is drawn");
            // The first entry highlighted: its pixels change.
            assert_ne!(painted(dark, Some(2)), plain);
        }
    }
}
