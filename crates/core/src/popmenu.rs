//! Our own popup menu, drawn with GDI. Unlike a Windows menu it can start with
//! a row of icon buttons (Cut, Copy, Paste…, as in Windows 11's Explorer), and
//! it has a light and a dark look. Sub-menus open beside their row.
//!
//! # Use
//!
//! Build a list of [`Item`]s and give it to [`track`], which shows the menu and
//! returns what was chosen. Like `TrackPopupMenu`, `track` runs its own message
//! loop until the menu is closed, so call it through
//! [`window::defer`](crate::window::defer) from a window's handler. The owner
//! must be the foreground window, or the menu closes at once.
//!
//! The mouse and the keys (↑ ↓ ← → Home End Enter Space Esc Tab) work the menu.
//! A [`Controller`] can watch it while it is open: it sees every message first
//! and gets a tick every 20 ms. y-plore uses this to start and watch the helper
//! process of the Windows shell menu.
//!
//! A full example is in `crates/core/docs/popup-menus.md`. To choose between
//! this menu and a Windows one, see `crates/core/docs/which-one.md`.
//!
//! # Limits
//!
//! No screen reader support, no scrolling when the menu is taller than the
//! screen, a fixed width, and no tooltips on the icon buttons yet. The shadow
//! is the one of Windows 11.
//!
//! # Inside
//!
//! This file has the windows and the loop, `levels` the open menus and what the
//! mouse and the keys do to them, `draw` the painting ([`Gdi`]). The first
//! popup alone captures the mouse, so the position of the mouse comes from the
//! screen point, not from the window under it.

mod draw;
mod levels;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient, UpdateWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GA_ROOT, GetAncestor, GetForegroundWindow, GetMessageW, MSG,
    PostQuitMessage, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WM_CAPTURECHANGED, WM_CHAR, WM_ERASEBKGND,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_PAINT, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SYSCHAR,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WindowFromPoint,
};
use windows::core::Result;

use crate::monitor::Monitor;
use crate::paint::Gdi;
use crate::window::{self, WindowHandler, WindowSpec, lparam_point};
use levels::Stack;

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
    /// Draws a `›`: the entry leads elsewhere, which is the caller's to do
    /// when it is chosen. A menu of ours is an [`Item::Submenu`].
    pub chevron: bool,
}

/// A row that opens a menu beside it. It is never chosen itself.
#[derive(Clone)]
pub struct Submenu {
    pub label: String,
    pub glyph: Option<char>,
    pub items: Vec<Item>,
}

#[derive(Clone)]
pub enum Item {
    Icons(Vec<Button>),
    Entry(Entry),
    Submenu(Submenu),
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

struct State {
    stack: Stack,
    dark: bool,
    /// The back buffer and the fonts, for as long as the menu is open.
    painter: Gdi,
    started: Instant,
    first_paint: Option<Duration>,
}

thread_local! {
    static MENU: RefCell<Option<State>> = const { RefCell::new(None) };
}

const TIMER: usize = 1;

/// The popup of one level.
struct Surface {
    hwnd: HWND,
    /// The level it was made for.
    serial: u32,
}

/// A popup's window procedure: it only paints; input is taken in the loop.
struct Popup {
    depth: usize,
}

impl WindowHandler for Popup {
    fn handle_message(&mut self, hwnd: HWND, msg: u32, _w: WPARAM, _l: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            // The pointer over (or around) the menu is the arrow, whatever the
            // window under it had made it.
            WM_SETCURSOR => {
                window::set_arrow_cursor();
                Some(LRESULT(1))
            }
            WM_MOUSEACTIVATE => Some(LRESULT(3)), // MA_NOACTIVATE
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

impl Popup {
    fn paint(&self, hwnd: HWND) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: the standard paint sequence on our own window.
        unsafe {
            let hdc = BeginPaint(hwnd, &mut paint);
            MENU.with(|menu| {
                let Ok(mut menu) = menu.try_borrow_mut() else {
                    return;
                };
                let Some(state) = menu.as_mut() else { return };
                let Some(level) = state.stack.levels.get(self.depth) else {
                    return;
                };
                draw::draw(
                    hdc,
                    &mut state.painter,
                    level,
                    state.stack.dpi(),
                    state.dark,
                );
                state
                    .first_paint
                    .get_or_insert_with(|| state.started.elapsed());
            });
            let _ = EndPaint(hwnd, &paint);
        }
    }
}

/// The width and height the menu of `items` takes at `dpi`, to place it above
/// a point.
pub fn size(items: &[Item], dpi: u32) -> (i32, i32) {
    levels::layout(items, dpi).1
}

/// [`track`] for a menu that needs nothing of its window while it is open:
/// the id chosen, `None` if it was dismissed. A modal loop, as `track` is.
///
/// # Errors
///
/// The menu's window cannot be made.
pub fn choose(owner: HWND, items: &[Item], at: POINT, dark: bool) -> Result<Option<u32>> {
    struct Nothing;
    impl Controller for Nothing {}
    Ok(match track(owner, items, at, dark, &mut Nothing)?.close {
        Close::Chose(id) => Some(id),
        Close::Dismissed(_) => None,
    })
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
    let stack = Stack::new(items, at, Monitor::from_point(at));
    let root = &stack.levels[0];
    let (position, size) = (root.origin, root.size);
    MENU.with(|menu| {
        *menu.borrow_mut() = Some(State {
            stack,
            dark,
            painter: Gdi::new(),
            started,
            first_paint: None,
        })
    });
    let popup = open(owner, 0, position, size)?;
    crate::window::capture_mouse(popup);
    crate::window::set_timer(popup, TIMER, 20);
    let mut surfaces = vec![Surface {
        hwnd: popup,
        serial: 0,
    }];
    controller.opened();
    let (close, replay) = run(owner, &mut surfaces, controller);

    // The painter's buffer and fonts go with the state.
    let first_paint = MENU.with(|menu| menu.borrow_mut().take().and_then(|s| s.first_paint));
    // SAFETY: our own windows, timer and capture.
    unsafe {
        crate::window::kill_timer(popup, TIMER);
        crate::window::release_capture();
        for surface in surfaces.iter().rev() {
            let _ = DestroyWindow(surface.hwnd);
        }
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

/// Makes and shows the popup of level `depth`.
fn open(owner: HWND, depth: usize, position: POINT, size: (i32, i32)) -> Result<HWND> {
    let spec = WindowSpec::new("YpoLite.YPlore.PopMenu", "")
        .with_style(
            WS_POPUP,
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
        )
        .with_bounds((position.x, position.y), size)
        .with_owner(owner);
    let popup = window::create(&spec, Box::new(Popup { depth }))?;

    // SAFETY: our own popup window; rounded corners are a Windows 11 nicety.
    unsafe {
        let _ = DwmSetWindowAttribute(
            popup,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &DWMWCP_ROUND as *const _ as *const _,
            size_of_val(&DWMWCP_ROUND) as u32,
        );
        crate::window::show(popup, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(popup);
    }
    Ok(popup)
}

/// The menu's own message loop, until something is chosen or it is
/// dismissed; with where a right click outside the menu was, to be done
/// again once the menu is gone.
fn run(
    owner: HWND,
    surfaces: &mut Vec<Surface>,
    controller: &mut dyn Controller,
) -> (Option<Close>, Option<POINT>) {
    let popup = surfaces[0].hwnd;
    let opened = Instant::now();
    let mut close = None;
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
                act(owner, surfaces, controller, |stack| {
                    stack.tick(Instant::now())
                });
                // SAFETY: plain queries.
                let foreground = unsafe { GetForegroundWindow() };
                if foreground != unsafe { GetAncestor(owner, GA_ROOT) }
                    && surfaces.iter().all(|s| s.hwnd != foreground)
                {
                    close = Some(Close::Dismissed("lost the foreground"));
                }
            }
            WM_MOUSEMOVE if message.hwnd == popup => {
                let at = screen_point(message.lParam);
                act(owner, surfaces, controller, |stack| {
                    stack.pointer_moved(at, Instant::now())
                });
            }
            WM_LBUTTONUP | WM_RBUTTONUP if message.hwnd == popup => {
                let at = screen_point(message.lParam);
                close = act(owner, surfaces, controller, |stack| stack.click(at)).flatten();
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN if message.hwnd == popup => {
                let at = screen_point(message.lParam);
                if !with_stack(|stack| stack.contains(at)).unwrap_or_default() {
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
                if !crate::window::has_capture(popup) {
                    close = Some(Close::Dismissed("capture lost"));
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let key = message.wParam.0 as u16;
                close = act(owner, surfaces, controller, |stack| stack.key(key)).flatten();
            }
            // The keyboard belongs to the menu while it is open.
            WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => {}
            _ => {
                // SAFETY: dispatching the thread's own message.
                unsafe { DispatchMessageW(&message) };
            }
        }
    }
    (close, replay)
}

/// The screen point of a mouse message of the first popup, which has the mouse.
fn screen_point(lparam: LPARAM) -> POINT {
    let (x, y) = lparam_point(lparam);
    let origin = with_stack(|stack| stack.levels[0].origin).unwrap_or_default();
    POINT {
        x: origin.x + x,
        y: origin.y + y,
    }
}

/// `f` on the open menus. The borrow ends with it: making or destroying a
/// window sends messages that paint, which borrows too.
fn with_stack<T>(f: impl FnOnce(&mut Stack) -> T) -> Option<T> {
    MENU.with(|menu| menu.borrow_mut().as_mut().map(|state| f(&mut state.stack)))
}

/// Does `f` to the menus, then makes the screen follow: popups made and
/// destroyed, repainted, and the controller told of the lit row.
fn act<T>(
    owner: HWND,
    surfaces: &mut Vec<Surface>,
    controller: &mut dyn Controller,
    f: impl FnOnce(&mut Stack) -> T,
) -> Option<T> {
    let (result, changed, hovered) = with_stack(|stack| {
        let before = (stack.shown(), stack.hovered_id());
        let result = f(stack);
        let hovered = stack.hovered_id();
        (
            result,
            stack.shown() != before.0,
            (hovered != before.1).then_some(hovered),
        )
    })?;
    if changed {
        sync(owner, surfaces);
        for surface in surfaces.iter() {
            // SAFETY: repaint our own popup.
            let _ = unsafe { InvalidateRect(Some(surface.hwnd), None, false) };
        }
    }
    if let Some(id) = hovered {
        controller.hover(id);
    }
    Some(result)
}

/// One popup for each open level.
fn sync(owner: HWND, surfaces: &mut Vec<Surface>) {
    let wanted: Vec<(u32, POINT, (i32, i32))> = with_stack(|stack| {
        stack
            .levels
            .iter()
            .map(|l| (l.serial, l.origin, l.size))
            .collect()
    })
    .unwrap_or_default();
    let kept = surfaces
        .iter()
        .zip(&wanted)
        .take_while(|(surface, level)| surface.serial == level.0)
        .count();
    for surface in surfaces.drain(kept..).rev() {
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(surface.hwnd) };
    }
    for (depth, &(serial, position, size)) in wanted.iter().enumerate().skip(kept) {
        // A sub-menu whose window cannot be made is not shown; the menu goes on.
        let Ok(hwnd) = open(owner, depth, position, size) else {
            break;
        };
        surfaces.push(Surface { hwnd, serial });
    }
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
    crate::window::post(target, WM_RBUTTONDOWN, WPARAM(MK_RBUTTON), at);
    crate::window::post(target, WM_RBUTTONUP, WPARAM(0), at);
}
