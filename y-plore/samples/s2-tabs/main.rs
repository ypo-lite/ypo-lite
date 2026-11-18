//! Spike S2: tabs in the title bar without WinUI, drawn by one of three
//! renderers, with the memory each one costs shown in the window. See
//! `docs/spikes.md`, and "Tab behaviour" in `docs/design/file-explorer.md`
//! for what the strip is meant to do.
//!
//! ```text
//! s2-tabs [gdi|cpu|d2d] [--no-mica]
//! ```
//!
//! The window keeps its standard frame on the left, right and bottom (so
//! resizing, Aero Snap and the shadow stay Windows' own) and takes over the
//! caption: `WM_NCCALCSIZE` removes it, `WM_NCHITTEST` says which part of
//! our strip is caption, a top resize edge, a tab, or a caption button. The
//! maximize button answers `HTMAXBUTTON`, which is what makes Windows 11
//! show the Snap Layouts flyout over it; the caption buttons' clicks are
//! handled here rather than by `DefWindowProc`, which would paint the old
//! Windows 95-style buttons over ours.
//!
//! Dragging a tab (the Firefox/Opera model): inside the strip, the tab
//! follows the pointer and the others slide aside. Out of the strip, a
//! floating copy of the tab follows the pointer (an overlay; no window yet).
//! Released over the strip of an `s2-tabs` window (this one included), the
//! tab goes there, at the marker; released anywhere else, it opens in a new
//! window at that spot, or, if it was the window's only tab, its window
//! moves there. Ctrl copies instead of moving, Esc cancels. This window keeps
//! the capture all along; a window of another process receives the tab as
//! `WM_COPYDATA`.
//!
//! Keys: Ctrl+T new tab, Ctrl+Shift+T reopen the last closed one, Ctrl+W
//! close (not a pinned tab), Ctrl+N new window, Ctrl+Tab / Ctrl+PgDn and
//! Ctrl+Shift+Tab / Ctrl+PgUp switch, Ctrl+Shift+PgDn/PgUp move the tab,
//! Ctrl+1..8 / Ctrl+9 go to a tab / the last one, Ctrl+P pin or unpin, F2
//! cycle how Windows' own caption buttons are hidden (see `Hiding`), F8 time
//! 200 repaints, F9 trim the working set. Mouse: middle-click closes,
//! right-click opens the tab menu, + adds.
//!
//! Tool buttons sit at the right of the strip, before the caption buttons
//! (see `Tool`): for now only "search tabs", whose click lists the tabs in a
//! plain menu, standing in for the search menu or overlay to come. A
//! right-click on the strip anywhere but on a tab (the empty strip, +, a tool
//! button) opens the system menu, which we track ourselves (see
//! `system_menu`), as does Alt+Space.

#![windows_subsystem = "windows"]

mod cpu;
mod d2d;
mod gdi;
mod painter;

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_MAINWINDOW, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmGetWindowAttribute,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient, UpdateWindow,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::Controls::{
    MARGINS, SetWindowThemeAttribute, WM_MOUSELEAVE, WTA_NONCLIENT, WTA_OPTIONS,
    WTNCA_NODRAWCAPTION, WTNCA_NODRAWICON, WTNCA_NOSYSMENU,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_F2, VK_F8, VK_F9, VK_NEXT, VK_PRIOR, VK_SHIFT,
    VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, DefWindowProcW, EnableMenuItem, GW_HWNDNEXT, GWL_EXSTYLE, GWL_STYLE,
    GetClassNameW, GetClientRect, GetCursorPos, GetSystemMenu, GetTopWindow, GetWindow,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, HTCAPTION, HTCLIENT, HTCLOSE,
    HTMAXBUTTON, HTMINBUTTON, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsIconic, IsWindowVisible, IsZoomed,
    KillTimer, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, NCCALCSIZE_PARAMS, PostMessageW, SC_CLOSE,
    SC_KEYMENU, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, SM_CXFRAME,
    SM_CXPADDEDBORDER, SM_CYFRAME, SMTO_ABORTIFHUNG, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
    SetForegroundWindow, SetMenuDefaultItem, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WINDOWPLACEMENT, WM_ACTIVATE,
    WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_COPYDATA, WM_CREATE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
    WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONUP, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_SIZE, WM_SYSCOMMAND, WM_TIMER, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_SYSMENU,
};
use windows::core::Result;
use y_core::menu::PopupMenu;
use y_core::overlay::{self, Overlay, OverlaySpec, TextAlign};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::metrics::{memory, trim};

use painter::{Align, Font, Painter, Rect, Rgba, glyph, icon_face};

/// Repaints the memory line once a second.
const TIMER: usize = 1;
/// Drives the sliding of tabs, while any is still moving.
const ANIM_TIMER: usize = 2;
const ANIM_MS: u32 = 15;
const CLASS: &str = "YpoLite.YPlore.S2";
/// A `YpoLite.*` class without a caption: y-snap ignores it, and so does
/// `strip_under` (it is click-through).
const GHOST_CLASS: &str = "YpoLite.YPlore.S2.Ghost";

/// Posted by a window dragging a tab to the window whose strip the pointer
/// is over: `wParam` 0 = gone, 1 = over it with an unpinned tab, 2 = with a
/// pinned one; `lParam` = the pointer's screen x.
const WM_TAB_HOVER: u32 = WM_APP + 2;
/// `COPYDATASTRUCT::dwData` of a dropped tab ("YPLT").
const DROP_MAGIC: usize = 0x5950_4C54;

thread_local! {
    /// Open windows: the process ends with the last one.
    static WINDOWS: Cell<usize> = const { Cell::new(0) };
    /// Shared by every window, so new tabs get distinct names.
    static NEXT_NAME: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Renderer {
    Gdi,
    Cpu,
    D2d,
}

impl Renderer {
    /// One painter per window. Direct2D falls back to GDI if it cannot start.
    fn painter(self) -> Box<dyn Painter> {
        match self {
            Renderer::Gdi => Box::new(gdi::Gdi::new()),
            Renderer::Cpu => Box::new(cpu::Cpu::new()),
            Renderer::D2d => match d2d::D2d::new() {
                Ok(painter) => Box::new(painter),
                Err(_) => Box::new(gdi::Gdi::new()),
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Button {
    Min,
    Max,
    Close,
}

/// A button of the strip's tool area, between the tabs and the caption
/// buttons, listed left to right in `TOOLS`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    /// Finds a tab among many (Firefox's "List all tabs", Opera's tab
    /// search). For now a menu of the tabs; later a menu or overlay with a
    /// search box.
    Search,
}

const TOOLS: [Tool; 1] = [Tool::Search];

impl Tool {
    fn glyph(self) -> &'static str {
        match self {
            Tool::Search => glyph::SEARCH,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    None,
    Tab(usize),
    TabClose(usize),
    NewTab,
    Tool(Tool),
    Button(Button),
    Caption,
    Body,
}

#[derive(Clone, Debug)]
struct Tab {
    /// Stands for the folder: two tabs with the same title show the same
    /// folder (see the duplicate highlight).
    title: String,
    pinned: bool,
    /// Where the tab is drawn relative to its slot, in pixels, while it
    /// slides to it after a reorder; decays to 0.
    shift: f32,
}

impl Tab {
    fn new(title: String, pinned: bool) -> Tab {
        Tab {
            title,
            pinned,
            shift: 0.0,
        }
    }
}

/// A fresh tab with a made-up folder name.
fn fresh_tab() -> Tab {
    let next = NEXT_NAME.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    let names = [
        "Documents",
        "src",
        "Downloads",
        "ypo-lite",
        "target",
        "Pictures",
        "docs",
        "Desktop",
    ];
    let name = names[next % names.len()];
    let title = if next > names.len() {
        format!("{name} {next}")
    } else {
        name.to_string()
    };
    Tab::new(title, false)
}

/// Tabs as `WM_COPYDATA` carries them: the drop point's screen x on the
/// first line, then one line per tab, `P` (pinned) or `-` and the title.
fn encode_tabs(x: i32, tabs: &[Tab]) -> Vec<u8> {
    let mut text = format!("{x}\n");
    for tab in tabs {
        text.push(if tab.pinned { 'P' } else { '-' });
        text.push_str(&tab.title.replace('\n', " "));
        text.push('\n');
    }
    text.into_bytes()
}

fn decode_tabs(bytes: &[u8]) -> Option<(i32, Vec<Tab>)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    let x = lines.next()?.parse().ok()?;
    let tabs: Vec<Tab> = lines
        .filter_map(|line| {
            let mut chars = line.chars();
            let pinned = match chars.next()? {
                'P' => true,
                '-' => false,
                _ => return None,
            };
            Some(Tab::new(chars.as_str().to_string(), pinned))
        })
        .collect();
    (!tabs.is_empty()).then_some((x, tabs))
}

/// A tab held by the left button.
struct Drag {
    /// Its current index (it changes as it is reordered).
    index: usize,
    /// Its index when grabbed (where a Ctrl+drag leaves a copy).
    origin: usize,
    /// Past the click threshold: a click on a tab is not a drag.
    moved: bool,
    start: (f32, f32),
    /// Where the tab was grabbed, from its left edge.
    grab_dx: f32,
    /// The pointer's client x.
    pointer_x: f32,
    /// Out of our strip: the floating copy is shown.
    ghost: Option<Overlay>,
    /// The other window whose strip the pointer is over, while out.
    target: Option<HWND>,
}

struct Palette {
    strip: Rgba,
    body: Rgba,
    hover: Rgba,
    text: Rgba,
    dim: Rgba,
    close_hover: Rgba,
    accent: Rgba,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            strip: Rgba::rgb(0x202020),
            body: Rgba::rgb(0x2C2C2C),
            hover: Rgba(255, 255, 255, 18),
            text: Rgba::rgb(0xFFFFFF),
            dim: Rgba(255, 255, 255, 150),
            close_hover: Rgba::rgb(0xC42B1C),
            accent: Rgba::rgb(0x4CC2FF),
        }
    } else {
        Palette {
            strip: Rgba::rgb(0xF0F0F0),
            body: Rgba::rgb(0xFBFBFB),
            hover: Rgba(0, 0, 0, 14),
            text: Rgba::rgb(0x1A1A1A),
            dim: Rgba(0, 0, 0, 140),
            close_hover: Rgba::rgb(0xC42B1C),
            accent: Rgba::rgb(0x0067C0),
        }
    }
}

/// How Windows' own caption buttons are kept out of the extended frame
/// (F2 cycles; only matters with Mica).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hiding {
    /// Remove `WS_SYSMENU`: no system menu, so no caption buttons drawn.
    NoSysMenu,
    /// `SetWindowThemeAttribute(WTNCA_NODRAWCAPTION | NODRAWICON | NOSYSMENU)`.
    ThemeAttribute,
    /// Nothing: Windows' buttons show through (the original bug).
    Off,
}

impl Hiding {
    fn name(self) -> &'static str {
        match self {
            Hiding::NoSysMenu => "no WS_SYSMENU",
            Hiding::ThemeAttribute => "theme attribute WTNCA_*",
            Hiding::Off => "off",
        }
    }
}

struct App {
    hiding: Hiding,
    renderer: Renderer,
    painter: Box<dyn Painter>,
    mica: bool,
    dark: bool,
    active_window: bool,
    dpi: u32,
    tabs: Vec<Tab>,
    active: usize,
    /// Closed tabs, for Ctrl+Shift+T.
    closed: Vec<Tab>,
    hover: Hit,
    pressed: Hit,
    drag: Option<Drag>,
    tracking: bool,
    last_paint: Duration,
    bench: Option<Duration>,
    /// Another window's tab is over our strip: the pointer's client x, and
    /// whether that tab is pinned (it goes in the matching group).
    drop_marker: Option<(f32, bool)>,
    /// The width of normal tabs, frozen after a close by mouse until the
    /// pointer leaves the strip, so the next close button is under it.
    frozen: Option<f32>,
    /// The sliding timer is running.
    animating: bool,
}

/// The geometry of the strip at the current size and DPI.
struct Layout {
    strip_h: f32,
    /// Each tab's slot, in order.
    tabs: Vec<Rect>,
    new_tab: Rect,
    /// The tool buttons, left to right, just left of the caption buttons.
    tools: Vec<(Tool, Rect)>,
    buttons: [(Button, Rect); 3],
    scale: f32,
}

/// Creates and shows a window with `tabs`. `bounds` is x, y, width, height
/// of the window, or the system's default placement.
fn open_window(
    renderer: Renderer,
    want_mica: bool,
    hiding: Hiding,
    tabs: Vec<Tab>,
    active: usize,
    bounds: Option<(i32, i32, i32, i32)>,
) -> Result<HWND> {
    let painter = renderer.painter();
    let mica = want_mica && painter.has_alpha();
    let title = format!("s2-tabs ({})", painter.name());
    let app = App {
        hiding,
        renderer,
        painter,
        mica,
        dark: y_core::theme::is_dark(),
        active_window: true,
        dpi: 96,
        active: active.min(tabs.len().saturating_sub(1)),
        tabs,
        closed: Vec::new(),
        hover: Hit::None,
        pressed: Hit::None,
        drag: None,
        tracking: false,
        last_paint: Duration::ZERO,
        bench: None,
        drop_marker: None,
        frozen: None,
        animating: false,
    };
    let (position, size) = bounds.map_or(
        (
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (CW_USEDEFAULT, CW_USEDEFAULT),
        ),
        |(x, y, w, h)| ((x, y), (w, h)),
    );
    let spec = WindowSpec::new(CLASS, &title)
        .with_style(WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0))
        .with_bounds(position, size);
    let hwnd = window::create(&spec, Box::new(app))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    Ok(hwnd)
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    // SAFETY: a plain query.
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(key as i32) < 0 }
}

/// The `s2-tabs` window (of any process) whose tab strip is under `point`.
/// The first visible window under the point decides: a strip covered by
/// another window is not a target. Click-through windows (the floating tab,
/// y-snap's overlays) are looked through.
fn strip_under(point: POINT) -> Option<HWND> {
    // SAFETY: read-only queries on top-level windows, which may vanish
    // meanwhile; every failure just ends the search.
    unsafe {
        let mut window = GetTopWindow(None).ok()?;
        loop {
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as _,
                size_of::<u32>() as u32,
            );
            let click_through =
                GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            let candidate = IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
                && cloaked == 0
                && !click_through;
            if candidate {
                let mut rect = RECT::default();
                let known = DwmGetWindowAttribute(
                    window,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    &mut rect as *mut RECT as _,
                    size_of::<RECT>() as u32,
                )
                .is_ok()
                    || GetWindowRect(window, &mut rect).is_ok();
                let inside = point.x >= rect.left
                    && point.x < rect.right
                    && point.y >= rect.top
                    && point.y < rect.bottom;
                if known && inside {
                    let mut buffer = [0u16; 64];
                    let length = GetClassNameW(window, &mut buffer).max(0) as usize;
                    if String::from_utf16_lossy(&buffer[..length]) != CLASS {
                        return None;
                    }
                    let mut client = point;
                    let _ = ScreenToClient(window, &mut client);
                    let strip = (40 * GetDpiForWindow(window) / 96) as i32;
                    return (client.y >= 0 && client.y < strip).then_some(window);
                }
            }
            window = GetWindow(window, GW_HWNDNEXT).ok()?;
        }
    }
}

fn post_hover(target: HWND, wparam: usize, x: i32) {
    // SAFETY: a posted message; the window may be gone, which is harmless.
    let _ = unsafe {
        PostMessageW(
            Some(target),
            WM_TAB_HOVER,
            WPARAM(wparam),
            LPARAM(x as isize),
        )
    };
}

fn to_color(c: Rgba) -> overlay::Color {
    overlay::Color::rgba(c.0, c.1, c.2, c.3)
}

impl App {
    fn s(&self, value: f32) -> f32 {
        value * self.dpi as f32 / 96.0
    }

    fn layout(&self, width: f32) -> Layout {
        let scale = self.dpi as f32 / 96.0;
        let strip_h = self.s(40.0);
        let top = self.s(6.0);
        let button_w = self.s(46.0);
        let buttons = [
            (
                Button::Min,
                Rect::new(width - 3.0 * button_w, 0.0, button_w, strip_h),
            ),
            (
                Button::Max,
                Rect::new(width - 2.0 * button_w, 0.0, button_w, strip_h),
            ),
            (
                Button::Close,
                Rect::new(width - button_w, 0.0, button_w, strip_h),
            ),
        ];
        let left = self.s(8.0);
        let new_w = self.s(36.0);
        // Tool buttons: the size of +, a small gap before the caption buttons.
        let tools_left = width - 3.0 * button_w - self.s(4.0) - TOOLS.len() as f32 * new_w;
        let tools = TOOLS
            .iter()
            .enumerate()
            .map(|(i, &tool)| {
                let x = tools_left + i as f32 * new_w;
                let rect = Rect::new(
                    x + self.s(4.0),
                    top + self.s(3.0),
                    new_w - self.s(8.0),
                    strip_h - top - self.s(8.0),
                );
                (tool, rect)
            })
            .collect();
        // Leave room to grab the window by the strip even with many tabs.
        let right = tools_left - self.s(40.0) - new_w;
        let pinned_w = self.s(44.0);
        let pinned = self.pinned_count() as f32;
        let normal = self.tabs.len() as f32 - pinned;
        let room = (right - left - pinned * pinned_w).max(0.0);
        let normal_w = match self.frozen {
            Some(width) => width,
            None if normal > 0.0 => (room / normal).clamp(self.s(56.0), self.s(220.0)),
            None => self.s(220.0),
        };
        let mut x = left;
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                let w = if tab.pinned { pinned_w } else { normal_w };
                let rect = Rect::new(x, top, w, strip_h - top);
                x += w;
                rect
            })
            .collect();
        let new_tab = Rect::new(
            x + self.s(4.0),
            top + self.s(3.0),
            new_w - self.s(8.0),
            strip_h - top - self.s(8.0),
        );
        Layout {
            strip_h,
            tabs,
            new_tab,
            tools,
            buttons,
            scale,
        }
    }

    fn current_layout(&self, hwnd: HWND) -> Layout {
        let (width, _) = Self::client_size(hwnd);
        self.layout(width as f32)
    }

    fn close_box(&self, tab: Rect) -> Rect {
        let size = self.s(24.0);
        Rect::new(
            tab.x + tab.w - size - self.s(6.0),
            tab.y + (tab.h - size) / 2.0 - self.s(1.0),
            size,
            size,
        )
    }

    fn shows_close(&self, index: usize, rect: Rect) -> bool {
        !self.tabs[index].pinned && (index == self.active || rect.w >= self.s(100.0))
    }

    fn client_size(hwnd: HWND) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut rect) };
        (rect.right, rect.bottom)
    }

    fn hit(&self, hwnd: HWND, x: f32, y: f32) -> Hit {
        let layout = self.current_layout(hwnd);
        if y >= layout.strip_h {
            return Hit::Body;
        }
        for (button, rect) in layout.buttons {
            if rect.contains(x, y) {
                return Hit::Button(button);
            }
        }
        for &(tool, rect) in &layout.tools {
            if rect.contains(x, y) {
                return Hit::Tool(tool);
            }
        }
        for (index, rect) in layout.tabs.iter().enumerate() {
            if rect.contains(x, y) {
                if self.shows_close(index, *rect) && self.close_box(*rect).contains(x, y) {
                    return Hit::TabClose(index);
                }
                return Hit::Tab(index);
            }
        }
        if layout.new_tab.contains(x, y) {
            return Hit::NewTab;
        }
        Hit::Caption
    }

    fn invalidate(hwnd: HWND) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    fn set_hover(&mut self, hwnd: HWND, hit: Hit) {
        if self.hover != hit {
            self.hover = hit;
            Self::invalidate(hwnd);
        }
    }

    /// Whether the pointer is over our strip (client area or caption).
    fn pointer_in_strip(&self, hwnd: HWND) -> bool {
        let mut point = cursor();
        // SAFETY: our own window.
        let _ = unsafe { ScreenToClient(hwnd, &mut point) };
        let (width, _) = Self::client_size(hwnd);
        point.x >= 0 && point.x < width && point.y >= 0 && (point.y as f32) < self.s(40.0)
    }

    /// The pointer left the strip: tabs take their natural width again.
    fn unfreeze(&mut self, hwnd: HWND) {
        if self.frozen.take().is_some() {
            Self::invalidate(hwnd);
        }
    }

    fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    /// `at`, moved into the group a tab goes in: pinned tabs first.
    fn clamp_to_group(&self, at: usize, pinned: bool) -> usize {
        let pinned_count = self.pinned_count();
        if pinned {
            at.min(pinned_count)
        } else {
            at.clamp(pinned_count, self.tabs.len())
        }
    }

    /// Inserts `tab` after the active one (as browsers do), in its group.
    fn insert_after_active(&mut self, tab: Tab) {
        let at = self.clamp_to_group((self.active + 1).min(self.tabs.len()), tab.pinned);
        self.tabs.insert(at, tab);
        self.active = at;
    }

    fn new_tab(&mut self) {
        self.insert_after_active(fresh_tab());
    }

    /// Removes a tab, keeping the active one active where possible.
    fn take_tab(&mut self, index: usize) -> Tab {
        let tab = self.tabs.remove(index);
        // Hover and press name tabs by index: after a removal they may point
        // past the end (or at another tab). The next mouse move sets them
        // again.
        self.hover = Hit::None;
        self.pressed = Hit::None;
        if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        tab
    }

    /// The window closes with its last tab.
    fn close_if_empty(&self, hwnd: HWND) {
        if self.tabs.is_empty() {
            // Posted: destroying the window from inside its own handler
            // would free the handler under our feet.
            // SAFETY: our own window.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    fn close_tab(&mut self, hwnd: HWND, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let mut tab = self.take_tab(index);
        tab.shift = 0.0;
        self.closed.push(tab);
        self.close_if_empty(hwnd);
    }

    /// A close by mouse: the widths freeze first (see `frozen`).
    fn close_tab_by_mouse(&mut self, hwnd: HWND, index: usize) {
        if self.frozen.is_none() {
            let layout = self.current_layout(hwnd);
            self.frozen = self
                .tabs
                .iter()
                .zip(&layout.tabs)
                .find(|(tab, _)| !tab.pinned)
                .map(|(_, rect)| rect.w);
        }
        self.close_tab(hwnd, index);
    }

    fn reopen_tab(&mut self) {
        if let Some(tab) = self.closed.pop() {
            self.insert_after_active(tab);
        }
    }

    fn toggle_pin(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let mut tab = self.tabs.remove(index);
        tab.pinned = !tab.pinned;
        // Pinned tabs live at the left; the tab goes to the boundary of the
        // two groups (last pinned, or first unpinned).
        let at = self.pinned_count();
        self.tabs.insert(at, tab);
        self.active = at;
    }

    /// Moves tab `from` to `to` (same group), the tabs in between sliding
    /// from where they were drawn.
    fn move_tab(&mut self, hwnd: HWND, from: usize, to: usize) {
        if from == to || to >= self.tabs.len() {
            return;
        }
        let before = self.current_layout(hwnd);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        let after = self.current_layout(hwnd);
        let (low, high) = (from.min(to), from.max(to));
        for index in low..=high {
            // Where this tab was drawn before the move.
            let old = if index == to {
                from
            } else if from < to {
                index + 1
            } else {
                index - 1
            };
            self.tabs[index].shift += before.tabs[old].x - after.tabs[index].x;
        }
        if self.active == from {
            self.active = to;
        } else if from < self.active && self.active <= to {
            self.active -= 1;
        } else if to <= self.active && self.active < from {
            self.active += 1;
        }
        self.animate(hwnd);
    }

    fn animate(&mut self, hwnd: HWND) {
        if !self.animating {
            self.animating = true;
            // SAFETY: our own window.
            unsafe { SetTimer(Some(hwnd), ANIM_TIMER, ANIM_MS, None) };
        }
        Self::invalidate(hwnd);
    }

    fn animation_step(&mut self, hwnd: HWND) {
        let mut moving = false;
        for tab in &mut self.tabs {
            tab.shift *= 0.55;
            if tab.shift.abs() < 0.5 {
                tab.shift = 0.0;
            } else {
                moving = true;
            }
        }
        if !moving {
            self.animating = false;
            // SAFETY: our own window and timer.
            let _ = unsafe { KillTimer(Some(hwnd), ANIM_TIMER) };
        }
        Self::invalidate(hwnd);
    }

    /// Where a tab dropped at client `x` goes.
    fn insertion_index(&self, layout: &Layout, x: f32, pinned: bool) -> usize {
        let before = layout.tabs.iter().filter(|r| r.x + r.w / 2.0 < x).count();
        self.clamp_to_group(before, pinned)
    }

    /// The x of the boundary in front of tab `index` (or after the last).
    fn boundary_x(&self, layout: &Layout, index: usize) -> f32 {
        match (layout.tabs.get(index), layout.tabs.last()) {
            (Some(rect), _) => rect.x,
            (None, Some(last)) => last.x + last.w,
            (None, None) => self.s(8.0),
        }
    }

    /// The restored size of this window, even when maximized.
    fn restored_size(hwnd: HWND) -> (i32, i32) {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // SAFETY: our own window, a sized structure.
        let _ = unsafe { GetWindowPlacement(hwnd, &mut placement) };
        let r = placement.rcNormalPosition;
        ((r.right - r.left).max(400), (r.bottom - r.top).max(300))
    }

    /// Opens a window with `tabs` beside this one.
    fn open_beside(&self, hwnd: HWND, tabs: Vec<Tab>) {
        let mut rect = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
        let offset = self.s(32.0) as i32;
        let (w, h) = Self::restored_size(hwnd);
        let _ = open_window(
            self.renderer,
            self.mica,
            self.hiding,
            tabs,
            0,
            Some((rect.left + offset, rect.top + offset, w, h)),
        );
    }

    /// The top-left corner of a window whose first tab, grabbed at
    /// `grab_dx`, sits under the pointer.
    fn window_origin_for(&self, point: POINT, grab_dx: f32) -> (i32, i32) {
        // SAFETY: plain metric queries.
        let border = unsafe {
            GetSystemMetricsForDpi(SM_CXFRAME, self.dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, self.dpi)
        };
        (
            point.x - border - self.s(8.0) as i32 - grab_dx.min(self.s(36.0)) as i32,
            point.y - self.s(20.0) as i32,
        )
    }

    // --- Dragging a tab -------------------------------------------------

    /// The floating copy of tab `index`, shown while it is out of the strip.
    fn make_ghost(&self, index: usize, width: f32) -> Option<Overlay> {
        let colors = palette(self.dark);
        let (w, h) = (width.min(self.s(220.0)) as i32, self.s(34.0) as i32);
        let mut ghost = Overlay::new(&OverlaySpec::new(GHOST_CLASS, (w, h))).ok()?;
        let ui = overlay::Font::new("Segoe UI", self.s(12.0) as i32, false).ok()?;
        let icons = overlay::Font::new(icon_face(), self.s(13.0) as i32, false).ok()?;
        let tab = &self.tabs[index];
        let pad = self.s(12.0) as i32;
        let glyph_w = self.s(16.0) as i32;
        let canvas = ghost.canvas_mut();
        canvas.clear(to_color(colors.body));
        let glyph_text = if tab.pinned {
            glyph::PIN
        } else {
            glyph::FOLDER
        };
        let _ = canvas.draw_text(
            glyph_text,
            RECT {
                left: pad,
                top: 0,
                right: pad + glyph_w,
                bottom: h,
            },
            &icons,
            to_color(colors.text),
            TextAlign::Centre,
        );
        let _ = canvas.draw_text_ellipsis(
            &tab.title,
            RECT {
                left: pad + glyph_w + self.s(8.0) as i32,
                top: 0,
                right: w - pad,
                bottom: h,
            },
            &ui,
            to_color(colors.text),
            TextAlign::Left,
        );
        canvas.round_corners(self.s(7.0) as i32);
        ghost.set_opacity(225);
        Some(ghost)
    }

    /// Where the floating tab's top-left corner goes, from the pointer.
    fn ghost_offset(&self, grab_dx: f32) -> (i32, i32) {
        (grab_dx.min(self.s(36.0)) as i32, self.s(17.0) as i32)
    }

    fn on_drag_move(&mut self, hwnd: HWND, x: f32, y: f32) {
        let layout = self.current_layout(hwnd);
        let (width, _) = Self::client_size(hwnd);
        let slack = self.s(20.0);
        let Some(drag) = &mut self.drag else { return };
        if !drag.moved && ((x - drag.start.0).abs() > 4.0 || (y - drag.start.1).abs() > 4.0) {
            drag.moved = true;
        }
        if !drag.moved {
            return;
        }
        drag.pointer_x = x;
        let index = drag.index;
        let grab_dx = drag.grab_dx;
        let inside =
            y >= -slack && y < layout.strip_h + slack && x >= -slack && x < width as f32 + slack;

        if inside {
            // Back in (or still in) our strip: no floating copy, and the
            // tab is reordered as its middle passes its neighbours'.
            if drag.ghost.take().is_some()
                && let Some(target) = drag.target.take()
            {
                post_hover(target, 0, 0);
            }
            let rect = layout.tabs[index];
            let middle = x - grab_dx + rect.w / 2.0;
            let pinned = self.tabs[index].pinned;
            let mut to = index;
            while to + 1 < self.tabs.len()
                && self.tabs[to + 1].pinned == pinned
                && middle > layout.tabs[to + 1].x + layout.tabs[to + 1].w / 2.0
            {
                to += 1;
            }
            while to > 0
                && self.tabs[to - 1].pinned == pinned
                && middle < layout.tabs[to - 1].x + layout.tabs[to - 1].w / 2.0
            {
                to -= 1;
            }
            if to != index {
                self.move_tab(hwnd, index, to);
                // The dragged tab is drawn at the pointer, not slid.
                self.tabs[to].shift = 0.0;
                if let Some(drag) = &mut self.drag {
                    drag.index = to;
                }
            }
            Self::invalidate(hwnd);
            return;
        }

        // Out of the strip: the floating copy follows the pointer.
        if drag.ghost.is_none() {
            let width = layout.tabs[index].w.max(self.s(140.0));
            let ghost = self.make_ghost(index, width);
            if let Some(drag) = &mut self.drag {
                drag.ghost = ghost;
            }
            Self::invalidate(hwnd);
        }
        let point = cursor();
        let target = strip_under(point).filter(|&t| t != hwnd);
        let pinned = self.tabs[index].pinned;
        let (dx, dy) = self.ghost_offset(grab_dx);
        let Some(drag) = &mut self.drag else { return };
        if let Some(ghost) = &drag.ghost {
            let _ = ghost.show_at(POINT {
                x: point.x - dx,
                y: point.y - dy,
            });
        }
        if target != drag.target {
            if let Some(old) = drag.target {
                post_hover(old, 0, 0);
            }
            drag.target = target;
        }
        if let Some(target) = target {
            post_hover(target, 1 + usize::from(pinned), point.x);
        }
    }

    /// Ends a drag: `drop` false cancels it (Esc, lost capture).
    fn end_drag(&mut self, hwnd: HWND, drop: bool) {
        // Taken first: releasing the capture sends WM_CAPTURECHANGED, which
        // must find no drag left.
        let Some(drag) = self.drag.take() else { return };
        // SAFETY: we hold the capture (or just lost it, which is harmless).
        let _ = unsafe { ReleaseCapture() };
        let out = drag.ghost.is_some();
        drop_ghost(drag.ghost);
        Self::invalidate(hwnd);
        let copy = key_down(VK_CONTROL.0);
        if drop && drag.moved && !out && copy {
            // Ctrl+drag within the strip: the tab moved, a copy stays where
            // it was (Firefox).
            let mut tab = self.tabs[drag.index].clone();
            tab.shift = 0.0;
            let at = self.clamp_to_group(drag.origin.min(self.tabs.len()), tab.pinned);
            self.tabs.insert(at, tab);
            if at <= drag.index {
                self.active = drag.index + 1;
            }
            return;
        }
        if !drop || !drag.moved || !out {
            if let Some(target) = drag.target {
                post_hover(target, 0, 0);
            }
            return;
        }
        let index = drag.index;
        let point = cursor();

        if let Some(target) = drag.target {
            let tab = self.tabs[index].clone();
            if self.send_tab(hwnd, target, point.x, tab) {
                if !copy {
                    self.take_tab(index);
                    self.close_if_empty(hwnd);
                }
                // SAFETY: a plain window call.
                let _ = unsafe { SetForegroundWindow(target) };
            } else {
                post_hover(target, 0, 0);
            }
            return;
        }

        // Dropped elsewhere: a new window there, or, for the only tab, this
        // window moves there.
        let (x, y) = self.window_origin_for(point, drag.grab_dx);
        if self.tabs.len() == 1 && !copy {
            // SAFETY: our own window.
            unsafe {
                if IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            return;
        }
        let mut tab = if copy {
            self.tabs[index].clone()
        } else {
            self.take_tab(index)
        };
        tab.shift = 0.0;
        let (w, h) = Self::restored_size(hwnd);
        let _ = open_window(
            self.renderer,
            self.mica,
            self.hiding,
            vec![tab],
            0,
            Some((x, y, w, h)),
        );
    }

    /// Gives `tab` to the window `target` (any process), dropped at screen
    /// x. Whether it took it.
    fn send_tab(&self, hwnd: HWND, target: HWND, x: i32, tab: Tab) -> bool {
        let payload = encode_tabs(x, &[tab]);
        let data = COPYDATASTRUCT {
            dwData: DROP_MAGIC,
            cbData: payload.len() as u32,
            lpData: payload.as_ptr() as _,
        };
        let mut accepted = 0usize;
        // SAFETY: `data` and `payload` outlive the call; a hung target is
        // given up on after two seconds.
        let sent = unsafe {
            SendMessageTimeoutW(
                target,
                WM_COPYDATA,
                WPARAM(hwnd.0 as usize),
                LPARAM(&data as *const COPYDATASTRUCT as isize),
                SMTO_ABORTIFHUNG,
                2000,
                Some(&mut accepted),
            )
        };
        sent.0 != 0 && accepted != 0
    }

    /// Tabs dropped on our strip at screen `x`.
    fn receive(&mut self, hwnd: HWND, x: i32, tabs: Vec<Tab>) {
        let mut point = POINT { x, y: 0 };
        // SAFETY: our own window.
        let _ = unsafe { ScreenToClient(hwnd, &mut point) };
        let layout = self.current_layout(hwnd);
        let mut previous: Option<usize> = None;
        let mut first = None;
        for tab in tabs {
            let at = match previous {
                None => self.insertion_index(&layout, point.x as f32, tab.pinned),
                Some(previous) => self.clamp_to_group(previous + 1, tab.pinned),
            };
            self.tabs.insert(at, tab);
            first.get_or_insert(at);
            previous = Some(at);
        }
        if let Some(first) = first {
            self.active = first;
        }
    }

    /// The right-click menu of a tab, kept short as in Explorer.
    fn tab_menu(&mut self, hwnd: HWND, index: usize, at: POINT) {
        const CLOSE: u32 = 1;
        const CLOSE_OTHERS: u32 = 2;
        const CLOSE_RIGHT: u32 = 3;
        const NEW_WINDOW: u32 = 4;
        const PIN: u32 = 5;
        const REOPEN: u32 = 6;
        const DUPLICATE: u32 = 7;
        let Ok(menu) = PopupMenu::new() else {
            return;
        };
        let pinned = self.tabs[index].pinned;
        let _ = menu.add_item(CLOSE, "Close tab\tCtrl+W");
        let _ = menu.add_item(CLOSE_OTHERS, "Close other tabs");
        let _ = menu.add_item(CLOSE_RIGHT, "Close tabs to the right");
        if self.tabs.len() > 1 {
            let _ = menu.add_item(NEW_WINDOW, "Open in new window");
        } else {
            let _ = menu.add_disabled_item("Open in new window");
        }
        let _ = menu.add_separator();
        let _ = menu.add_item(PIN, if pinned { "Unpin tab" } else { "Pin tab" });
        let _ = menu.add_item(DUPLICATE, "Duplicate tab");
        if self.closed.is_empty() {
            let _ = menu.add_disabled_item("Reopen closed tab\tCtrl+Shift+T");
        } else {
            let _ = menu.add_item(REOPEN, "Reopen closed tab\tCtrl+Shift+T");
        }
        let Some(command) = menu.track_below(hwnd, at) else {
            return;
        };
        if index >= self.tabs.len() {
            return;
        }
        match command {
            CLOSE => self.close_tab(hwnd, index),
            CLOSE_OTHERS => {
                // Pinned tabs stay, as in browsers.
                let keep = self.tabs.remove(index);
                let (mut kept, others): (Vec<Tab>, Vec<Tab>) =
                    self.tabs.drain(..).partition(|t| t.pinned);
                self.closed.extend(others);
                kept.push(keep);
                self.active = kept.len() - 1;
                self.tabs = kept;
            }
            CLOSE_RIGHT => {
                let right: Vec<Tab> = self.tabs.drain(index + 1..).collect();
                let (pinned, unpinned): (Vec<Tab>, Vec<Tab>) =
                    right.into_iter().partition(|t| t.pinned);
                self.tabs.extend(pinned);
                self.closed.extend(unpinned);
                if self.active >= self.tabs.len() || self.active > index {
                    self.active = index;
                }
            }
            NEW_WINDOW => {
                let tab = self.take_tab(index);
                self.open_beside(hwnd, vec![tab]);
            }
            PIN => self.toggle_pin(index),
            DUPLICATE => {
                let mut tab = self.tabs[index].clone();
                tab.shift = 0.0;
                self.tabs.insert(index + 1, tab);
                self.active = index + 1;
            }
            REOPEN => self.reopen_tab(),
            _ => {}
        }
        // Tabs were removed or moved: hover/press indices are stale.
        self.hover = Hit::None;
        self.pressed = Hit::None;
        Self::invalidate(hwnd);
    }

    // --- Frame ------------------------------------------------------------

    fn apply_frame(&self, hwnd: HWND) {
        let dark = i32::from(self.dark);
        // SAFETY: attributes of our own window, with the documented sizes.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as _,
                4,
            );
            if self.mica {
                let backdrop = DWMSBT_MAINWINDOW.0;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &backdrop as *const _ as _,
                    4,
                );
            }
            // With Mica, the whole client is "glass" and our transparent
            // pixels let the backdrop through; without, no extension at all.
            let margins = if self.mica {
                MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                }
            } else {
                MARGINS::default()
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }

    /// Hides (or not) the caption buttons Windows itself keeps drawing in an
    /// extended frame. Without this they show through our transparent strip,
    /// under our own buttons.
    fn apply_hiding(&self, hwnd: HWND) {
        let hiding = if self.mica { self.hiding } else { Hiding::Off };
        // SAFETY: style and theme attribute of our own window.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let style = if hiding == Hiding::NoSysMenu {
                style & !WS_SYSMENU.0
            } else {
                style | WS_SYSMENU.0
            };
            SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
            let all = WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON | WTNCA_NOSYSMENU;
            let options = WTA_OPTIONS {
                dwFlags: if hiding == Hiding::ThemeAttribute {
                    all
                } else {
                    0
                },
                dwMask: all,
            };
            let _ = SetWindowThemeAttribute(
                hwnd,
                WTA_NONCLIENT,
                &options as *const _ as _,
                size_of::<WTA_OPTIONS>() as u32,
            );
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        Self::invalidate(hwnd);
    }

    /// The system menu at screen point `at`, shown by us in every hiding
    /// mode: without `WS_SYSMENU`, `DefWindowProc` no longer shows it, and
    /// the parts of the strip that are client area (+, tool buttons) never
    /// had it. `DefWindowProc` greys the items that do not apply before
    /// showing it; tracking it ourselves, so do we.
    fn system_menu(hwnd: HWND, at: POINT) {
        // SAFETY: the window's own system menu, tracked modally.
        unsafe {
            let menu = GetSystemMenu(hwnd, false);
            if menu.is_invalid() {
                return;
            }
            let zoomed = IsZoomed(hwnd).as_bool();
            let iconic = IsIconic(hwnd).as_bool();
            let state = |on: bool| MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED };
            let _ = EnableMenuItem(menu, SC_RESTORE, state(zoomed || iconic));
            let _ = EnableMenuItem(menu, SC_MOVE, state(!zoomed && !iconic));
            let _ = EnableMenuItem(menu, SC_SIZE, state(!zoomed && !iconic));
            let _ = EnableMenuItem(menu, SC_MINIMIZE, state(!iconic));
            let _ = EnableMenuItem(menu, SC_MAXIMIZE, state(!zoomed));
            let _ = SetMenuDefaultItem(menu, SC_CLOSE, 0);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                at.x,
                at.y,
                None,
                hwnd,
                None,
            );
            if command.0 != 0 {
                // lParam 0, as from the keyboard: Move and Size then work
                // with the arrow keys, as from Windows' own system menu.
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_SYSCOMMAND,
                    WPARAM(command.0 as usize),
                    LPARAM(0),
                );
            }
        }
    }

    /// Client point → screen point.
    fn to_screen(hwnd: HWND, x: f32, y: f32) -> POINT {
        let mut at = POINT {
            x: x as i32,
            y: y as i32,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(hwnd, &mut at) };
        at
    }

    /// What a click on a tool button does.
    fn run_tool(&mut self, hwnd: HWND, tool: Tool) {
        let layout = self.current_layout(hwnd);
        let Some(&(_, rect)) = layout.tools.iter().find(|(t, _)| *t == tool) else {
            return;
        };
        match tool {
            Tool::Search => self.tab_list(hwnd, rect),
        }
    }

    /// The search tool, for now: every tab in a menu under the button, the
    /// active one checked; choosing one activates it. Stands in for the
    /// search menu or overlay to come.
    fn tab_list(&mut self, hwnd: HWND, button: Rect) {
        let Ok(menu) = PopupMenu::new() else {
            return;
        };
        for (index, tab) in self.tabs.iter().enumerate() {
            let text = if tab.pinned {
                format!("{} (pinned)", tab.title)
            } else {
                tab.title.clone()
            };
            let _ = menu.add_check_item(index as u32 + 1, &text, index == self.active);
        }
        let at = Self::to_screen(hwnd, button.x, button.y + button.h);
        if let Some(command) = menu.track_below(hwnd, at) {
            let index = command as usize - 1;
            if index < self.tabs.len() {
                self.active = index;
            }
        }
        self.hover = Hit::None;
        Self::invalidate(hwnd);
    }

    // --- Painting -----------------------------------------------------------

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let started = Instant::now();
        let (width, height) = Self::client_size(hwnd);
        let colors = palette(self.dark);
        let layout = self.layout(width as f32);
        let strip = if self.mica && self.painter.has_alpha() {
            Rgba::TRANSPARENT
        } else {
            colors.strip
        };
        let text = if self.active_window {
            colors.text
        } else {
            colors.dim
        };
        let ui = 12.0 * layout.scale;
        let icon = 10.0 * layout.scale;
        let radius = 7.0 * layout.scale;
        let pinned_count = self.pinned_count();

        // Where each tab is drawn: its slot, shifted while it slides; the
        // dragged tab at the pointer, kept within its group.
        let dragged = self
            .drag
            .as_ref()
            .filter(|d| d.moved && d.ghost.is_none())
            .map(|d| (d.index, d.pointer_x - d.grab_dx));
        let out = self
            .drag
            .as_ref()
            .filter(|d| d.ghost.is_some())
            .map(|d| d.index);
        let rects: Vec<Rect> = layout
            .tabs
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let mut rect = *slot;
                match dragged {
                    Some((i, x)) if i == index => {
                        let group = if self.tabs[index].pinned {
                            0..pinned_count
                        } else {
                            pinned_count..self.tabs.len()
                        };
                        let first = layout.tabs[group.start].x;
                        let last = layout.tabs[group.end - 1];
                        rect.x = x.clamp(first, last.x + last.w - rect.w);
                    }
                    _ => rect.x += self.tabs[index].shift,
                }
                rect
            })
            .collect();
        // Drawn in order, the dragged tab last (on top).
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        if let Some((i, _)) = dragged {
            order.retain(|&o| o != i);
            order.push(i);
        }
        // Tabs showing the same folder as the hovered one.
        let hovered = match self.hover {
            Hit::Tab(i) | Hit::TabClose(i) if self.drag.is_none() && i < self.tabs.len() => Some(i),
            _ => None,
        };
        let twin = |index: usize| {
            hovered.is_some_and(|h| h != index && self.tabs[h].title == self.tabs[index].title)
        };
        // Where another window's tab would land if dropped now.
        let marker = self.drop_marker.map(|(x, pinned)| {
            let at = self.insertion_index(&layout, x, pinned);
            let x = self.boundary_x(&layout, at);
            let top = self.s(10.0);
            Rect::new(
                x - self.s(1.5),
                top,
                self.s(3.0),
                layout.strip_h - top - self.s(6.0),
            )
        });
        let closes: Vec<(bool, Rect)> = rects
            .iter()
            .enumerate()
            .map(|(index, rect)| (self.shows_close(index, *rect), self.close_box(*rect)))
            .collect();
        let twins: Vec<bool> = (0..self.tabs.len()).map(twin).collect();

        let p = &mut self.painter;
        p.begin(hwnd, width, height, colors.strip);
        p.clear(strip);
        let body = Rect::new(
            0.0,
            layout.strip_h,
            width as f32,
            height as f32 - layout.strip_h,
        );
        p.fill(body, 0.0, colors.body);

        for &index in &order {
            let rect = rects[index];
            let tab = &self.tabs[index];
            let inset = 3.0 * layout.scale;
            let inner = Rect::new(
                rect.x + inset,
                rect.y + inset,
                rect.w - 2.0 * inset,
                rect.h - 2.0 * inset,
            );
            // Background: the active tab merges into the body (drawn taller,
            // its rounded bottom covered by a square of body colour); a tab
            // being dragged out is dimmed.
            if index == self.active {
                p.fill(
                    Rect::new(rect.x, rect.y, rect.w, rect.h + radius),
                    radius,
                    colors.body,
                );
                p.fill(
                    Rect::new(rect.x, layout.strip_h, rect.w, radius + 1.0),
                    0.0,
                    colors.body,
                );
            } else if hovered == Some(index) {
                p.fill(inner, radius, colors.hover);
            }
            if twins[index] {
                p.fill(inner, radius, colors.accent.with_alpha(60));
            }
            let color = if out == Some(index) {
                text.with_alpha(text.3 / 2)
            } else {
                text
            };

            let pad = 12.0 * layout.scale;
            if tab.pinned {
                p.text(
                    rect,
                    glyph::PIN,
                    Font::Icon,
                    icon * 1.2,
                    color,
                    Align::Center,
                );
                continue;
            }
            let glyph_box = Rect::new(rect.x + pad, rect.y, 16.0 * layout.scale, rect.h);
            p.text(
                glyph_box,
                glyph::FOLDER,
                Font::Icon,
                icon * 1.3,
                color,
                Align::Center,
            );
            let (close, close_box) = closes[index];
            let text_x = glyph_box.x + glyph_box.w + 8.0 * layout.scale;
            let text_right = if close {
                close_box.x
            } else {
                rect.x + rect.w - pad
            };
            p.text(
                Rect::new(text_x, rect.y, (text_right - text_x).max(0.0), rect.h),
                &tab.title,
                Font::Ui,
                ui,
                color,
                Align::Left,
            );
            if close {
                if self.hover == Hit::TabClose(index) && self.drag.is_none() {
                    p.fill(close_box, 4.0 * layout.scale, colors.hover);
                }
                p.text(
                    close_box,
                    glyph::CLOSE,
                    Font::Icon,
                    8.0 * layout.scale,
                    color,
                    Align::Center,
                );
            }
        }
        if self.hover == Hit::NewTab {
            p.fill(layout.new_tab, 4.0 * layout.scale, colors.hover);
        }
        p.text(
            layout.new_tab,
            glyph::ADD,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );
        for &(tool, rect) in &layout.tools {
            let hit = Hit::Tool(tool);
            if self.pressed == hit {
                p.fill(
                    rect,
                    4.0 * layout.scale,
                    colors.hover.with_alpha(colors.hover.3 * 2),
                );
            } else if self.hover == hit {
                p.fill(rect, 4.0 * layout.scale, colors.hover);
            }
            p.text(
                rect,
                tool.glyph(),
                Font::Icon,
                icon * 1.1,
                text,
                Align::Center,
            );
        }
        if let Some(marker) = marker {
            p.fill(marker, 1.5 * layout.scale, colors.accent);
        }

        // SAFETY: our own window.
        let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
        for (button, rect) in layout.buttons {
            let hovered = self.hover == Hit::Button(button);
            let pressed = self.pressed == Hit::Button(button);
            let mut glyph_color = text;
            if hovered || pressed {
                if button == Button::Close {
                    p.fill(
                        rect,
                        0.0,
                        colors
                            .close_hover
                            .with_alpha(if pressed { 200 } else { 255 }),
                    );
                    glyph_color = Rgba::rgb(0xFFFFFF);
                } else {
                    p.fill(
                        rect,
                        0.0,
                        colors
                            .hover
                            .with_alpha(colors.hover.3 * if pressed { 2 } else { 1 }),
                    );
                }
            }
            let glyph = match button {
                Button::Min => glyph::MINIMIZE,
                Button::Max if maximized => glyph::RESTORE,
                Button::Max => glyph::MAXIMIZE,
                Button::Close => glyph::CLOSE,
            };
            p.text(rect, glyph, Font::Icon, icon, glyph_color, Align::Center);
        }

        // The body: what this spike measures.
        let lines = [
            format!("Tab: {}", self.tabs.get(self.active).map_or("", |t| t.title.as_str())),
            format!(
                "Renderer: {} · Mica: {} · {} theme · Windows' caption buttons hidden by: {}",
                p.name(),
                if !self.mica { "off".to_string() } else if p.has_alpha() { "on".into() } else { "off (GDI has no alpha)".into() },
                if self.dark { "dark" } else { "light" },
                if self.mica { self.hiding.name() } else { "not needed (no extended frame)" }
            ),
            format!(
                "Last paint {:.2} ms{}",
                self.last_paint.as_secs_f64() * 1000.0,
                self.bench.map_or(String::new(), |d| format!(" · F8 average over 200 repaints: {:.2} ms", d.as_secs_f64() * 1000.0))
            ),
            memory().summary(),
            "Ctrl+T new · Ctrl+Shift+T reopen · Ctrl+W close · Ctrl+N window · Ctrl+Tab, Ctrl+PgUp/PgDn, Ctrl+1..9 switch · Ctrl+Shift+PgUp/PgDn move · Ctrl+P pin".into(),
            "Drag a tab: along the strip reorders; out of it, drop on a strip to move it there or elsewhere for a new window · Ctrl copies · Esc cancels".into(),
            "Hovering a tab highlights the others with the same folder · F2 caption-button fix · F8 time · F9 trim".into(),
            "Search button lists the tabs · Right-click the strip (not a tab) or Alt+Space: system menu".into(),
        ];
        let line_h = 24.0 * layout.scale;
        for (i, line) in lines.iter().enumerate() {
            let rect = Rect::new(
                24.0 * layout.scale,
                layout.strip_h + 20.0 * layout.scale + i as f32 * line_h,
                width as f32 - 48.0 * layout.scale,
                line_h,
            );
            p.text(rect, line, Font::Ui, ui * 1.15, colors.text, Align::Left);
        }

        p.end(hdc);
        self.last_paint = started.elapsed();
        // SAFETY: paired with BeginPaint above.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }

    fn top_resize_edge(&self) -> i32 {
        // SAFETY: plain metric queries.
        unsafe {
            GetSystemMetricsForDpi(SM_CYFRAME, self.dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, self.dpi)
        }
    }

    fn button_from_ht(code: usize) -> Option<Button> {
        match code as u32 {
            HTMINBUTTON => Some(Button::Min),
            HTMAXBUTTON => Some(Button::Max),
            HTCLOSE => Some(Button::Close),
            _ => None,
        }
    }

    fn press(&self, hwnd: HWND, button: Button) {
        // SAFETY: our own window.
        unsafe {
            match button {
                Button::Min => {
                    let _ = ShowWindow(hwnd, SW_MINIMIZE);
                }
                Button::Max => {
                    let _ = ShowWindow(
                        hwnd,
                        if IsZoomed(hwnd).as_bool() {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        },
                    );
                }
                Button::Close => {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    fn track(&mut self, hwnd: HWND, nonclient: bool) {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: if nonclient {
                TME_LEAVE | TME_NONCLIENT
            } else {
                TME_LEAVE
            },
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: a valid structure for our own window.
        let _ = unsafe { TrackMouseEvent(&mut event) };
        self.tracking = true;
    }

    fn on_key(&mut self, hwnd: HWND, key: u16) -> bool {
        let ctrl = key_down(VK_CONTROL.0);
        let shift = key_down(VK_SHIFT.0);
        let n = self.tabs.len();
        match (ctrl, key) {
            (_, k) if k == VK_ESCAPE.0 && self.drag.is_some() => self.end_drag(hwnd, false),
            (true, k) if k == b'T' as u16 && shift => self.reopen_tab(),
            (true, k) if k == b'T' as u16 => self.new_tab(),
            (true, k) if k == b'W' as u16 => {
                // Pinned tabs are not closed by the keyboard.
                if !self.tabs[self.active].pinned {
                    self.close_tab(hwnd, self.active);
                }
            }
            (true, k) if k == b'N' as u16 => self.open_beside(hwnd, vec![fresh_tab()]),
            (true, k) if k == b'P' as u16 => self.toggle_pin(self.active),
            (true, k) if (b'1' as u16..=b'8' as u16).contains(&k) => {
                self.active = ((k - b'1' as u16) as usize).min(n - 1);
            }
            (true, k) if k == b'9' as u16 => self.active = n - 1,
            (true, k) if (k == VK_NEXT.0 || k == VK_PRIOR.0) && shift => {
                // Move the active tab within its group.
                let from = self.active;
                let to = if k == VK_NEXT.0 {
                    from + 1
                } else {
                    from.wrapping_sub(1)
                };
                if to < n && self.tabs[to].pinned == self.tabs[from].pinned {
                    self.move_tab(hwnd, from, to);
                }
            }
            (true, k) if k == VK_TAB.0 || k == VK_NEXT.0 || k == VK_PRIOR.0 => {
                let back = (k == VK_TAB.0 && shift) || k == VK_PRIOR.0;
                self.active = if back {
                    (self.active + n - 1) % n
                } else {
                    (self.active + 1) % n
                };
            }
            (_, k) if k == VK_F8.0 => {
                let started = Instant::now();
                for _ in 0..200 {
                    Self::invalidate(hwnd);
                    // SAFETY: our own window; paints synchronously.
                    let _ = unsafe { UpdateWindow(hwnd) };
                }
                self.bench = Some(started.elapsed() / 200);
            }
            (_, k) if k == VK_F9.0 => trim(),
            (_, k) if k == VK_F2.0 => {
                self.hiding = match self.hiding {
                    Hiding::NoSysMenu => Hiding::ThemeAttribute,
                    Hiding::ThemeAttribute => Hiding::Off,
                    Hiding::Off => Hiding::NoSysMenu,
                };
                self.apply_hiding(hwnd);
            }
            _ => return false,
        }
        Self::invalidate(hwnd);
        true
    }
}

/// Hides and frees the floating tab.
fn drop_ghost(ghost: Option<Overlay>) {
    if let Some(ghost) = ghost {
        ghost.hide();
    }
}

fn point(lparam: LPARAM) -> (f32, f32) {
    (
        (lparam.0 & 0xFFFF) as i16 as f32,
        ((lparam.0 >> 16) & 0xFFFF) as i16 as f32,
    )
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CREATE => {
                WINDOWS.with(|n| n.set(n.get() + 1));
                // SAFETY: our own window.
                self.dpi = unsafe { GetDpiForWindow(hwnd) };
                self.apply_frame(hwnd);
                self.apply_hiding(hwnd);
                // Re-run WM_NCCALCSIZE now that we handle it.
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER, 1000, None) };
                Some(LRESULT(0))
            }
            WM_NCCALCSIZE if wparam.0 != 0 => {
                // SAFETY: with wParam TRUE, lParam is an NCCALCSIZE_PARAMS.
                let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
                let top = params.rgrc[0].top;
                // Let Windows compute the left/right/bottom frame, then put
                // the top back: no caption, no top border.
                // SAFETY: forwarding the same message.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                params.rgrc[0].top = top;
                // SAFETY: our own window.
                if unsafe { IsZoomed(hwnd) }.as_bool() {
                    // A maximized window hangs over the monitor edge by its
                    // frame; keep the strip on screen.
                    params.rgrc[0].top += self.top_resize_edge();
                }
                Some(LRESULT(0))
            }
            WM_NCHITTEST => {
                // SAFETY: forwarding the same message.
                let default = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                if default.0 != HTCLIENT as isize {
                    return Some(default);
                }
                let (sx, sy) = point(lparam);
                let mut p = POINT {
                    x: sx as i32,
                    y: sy as i32,
                };
                // SAFETY: our own window.
                let _ = unsafe { ScreenToClient(hwnd, &mut p) };
                // SAFETY: our own window.
                let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
                let edge = self.top_resize_edge();
                if !maximized && p.y < edge {
                    let (width, _) = Self::client_size(hwnd);
                    let code = if p.x < edge * 2 {
                        HTTOPLEFT
                    } else if p.x >= width - edge * 2 {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    };
                    return Some(LRESULT(code as isize));
                }
                let code = match self.hit(hwnd, p.x as f32, p.y as f32) {
                    Hit::Button(Button::Min) => HTMINBUTTON,
                    Hit::Button(Button::Max) => HTMAXBUTTON,
                    Hit::Button(Button::Close) => HTCLOSE,
                    Hit::Caption => HTCAPTION,
                    _ => HTCLIENT,
                };
                Some(LRESULT(code as isize))
            }
            WM_NCMOUSEMOVE => {
                let hit = Self::button_from_ht(wparam.0).map_or(Hit::Caption, Hit::Button);
                if !self.tracking {
                    self.track(hwnd, true);
                }
                self.set_hover(hwnd, hit);
                if Self::button_from_ht(wparam.0).is_some() {
                    return Some(LRESULT(0));
                }
                None
            }
            WM_NCMOUSELEAVE => {
                self.tracking = false;
                self.pressed = Hit::None;
                self.set_hover(hwnd, Hit::None);
                if !self.pointer_in_strip(hwnd) {
                    self.unfreeze(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                let button = Self::button_from_ht(wparam.0)?;
                self.pressed = Hit::Button(button);
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_NCRBUTTONUP if wparam.0 as u32 == HTCAPTION => {
                let (x, y) = point(lparam);
                let at = POINT {
                    x: x as i32,
                    y: y as i32,
                };
                Self::system_menu(hwnd, at);
                Some(LRESULT(0))
            }
            // Alt+Space: without `WS_SYSMENU`, DefWindowProc would ignore it.
            WM_SYSCOMMAND
                if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU && lparam.0 == b' ' as isize =>
            {
                let at = Self::to_screen(hwnd, self.s(8.0), self.s(40.0));
                Self::system_menu(hwnd, at);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP => {
                let button = Self::button_from_ht(wparam.0)?;
                let was = std::mem::replace(&mut self.pressed, Hit::None);
                Self::invalidate(hwnd);
                if was == Hit::Button(button) {
                    self.press(hwnd, button);
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lparam);
                if self.drag.is_some() {
                    self.on_drag_move(hwnd, x, y);
                    return Some(LRESULT(0));
                }
                if !self.tracking {
                    self.track(hwnd, false);
                }
                let hit = self.hit(hwnd, x, y);
                if hit == Hit::Body {
                    self.unfreeze(hwnd);
                }
                self.set_hover(hwnd, hit);
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                if self.drag.is_none() {
                    self.set_hover(hwnd, Hit::None);
                    if !self.pointer_in_strip(hwnd) {
                        self.unfreeze(hwnd);
                    }
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = point(lparam);
                match self.hit(hwnd, x, y) {
                    Hit::Tab(index) => {
                        self.active = index;
                        let tab_x = self.current_layout(hwnd).tabs[index].x;
                        self.drag = Some(Drag {
                            index,
                            origin: index,
                            moved: false,
                            start: (x, y),
                            grab_dx: x - tab_x,
                            pointer_x: x,
                            ghost: None,
                            target: None,
                        });
                        // SAFETY: our own window.
                        unsafe { SetCapture(hwnd) };
                    }
                    hit @ (Hit::TabClose(_) | Hit::NewTab | Hit::Tool(_)) => self.pressed = hit,
                    _ => {}
                }
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                if self.drag.is_some() {
                    self.end_drag(hwnd, true);
                    return Some(LRESULT(0));
                }
                let (x, y) = point(lparam);
                let hit = self.hit(hwnd, x, y);
                let pressed = std::mem::replace(&mut self.pressed, Hit::None);
                if hit == pressed {
                    match hit {
                        Hit::TabClose(index) => self.close_tab_by_mouse(hwnd, index),
                        Hit::NewTab => self.new_tab(),
                        Hit::Tool(tool) => self.run_tool(hwnd, tool),
                        _ => {}
                    }
                }
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                // Someone else took the mouse (a menu, Alt+Tab): no drop.
                if lparam.0 != hwnd.0 as isize {
                    self.end_drag(hwnd, false);
                }
                Some(LRESULT(0))
            }
            WM_MBUTTONUP => {
                let (x, y) = point(lparam);
                if let Hit::Tab(index) | Hit::TabClose(index) = self.hit(hwnd, x, y) {
                    self.close_tab_by_mouse(hwnd, index);
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let (x, y) = point(lparam);
                let at = Self::to_screen(hwnd, x, y);
                match self.hit(hwnd, x, y) {
                    Hit::Tab(index) | Hit::TabClose(index) => self.tab_menu(hwnd, index, at),
                    // The rest of the strip is the title bar: its menu.
                    Hit::NewTab | Hit::Tool(_) | Hit::Caption => {
                        self.pressed = Hit::None;
                        Self::system_menu(hwnd, at);
                        Self::invalidate(hwnd);
                    }
                    _ => return None,
                }
                Some(LRESULT(0))
            }
            WM_TAB_HOVER => {
                self.drop_marker = if wparam.0 == 0 {
                    None
                } else {
                    let mut at = POINT {
                        x: lparam.0 as i32,
                        y: 0,
                    };
                    // SAFETY: our own window.
                    let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                    Some((at.x as f32, wparam.0 == 2))
                };
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_COPYDATA => {
                // SAFETY: with WM_COPYDATA, lParam is a COPYDATASTRUCT valid
                // for the duration of the call.
                let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
                if data.dwData != DROP_MAGIC || data.lpData.is_null() {
                    return None;
                }
                // SAFETY: as above, cbData bytes at lpData.
                let bytes = unsafe {
                    std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)
                };
                self.drop_marker = None;
                Self::invalidate(hwnd);
                let Some((x, tabs)) = decode_tabs(bytes) else {
                    return Some(LRESULT(0));
                };
                self.receive(hwnd, x, tabs);
                Some(LRESULT(1))
            }
            WM_KEYDOWN => {
                if self.on_key(hwnd, wparam.0 as u16) {
                    Some(LRESULT(0))
                } else {
                    None
                }
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_SIZE => {
                Self::invalidate(hwnd);
                None
            }
            WM_ACTIVATE => {
                self.active_window = (wparam.0 & 0xFFFF) != 0;
                Self::invalidate(hwnd);
                None
            }
            WM_SETTINGCHANGE => {
                let dark = y_core::theme::is_dark();
                if dark != self.dark {
                    self.dark = dark;
                    self.apply_frame(hwnd);
                    Self::invalidate(hwnd);
                }
                None
            }
            WM_DPICHANGED => {
                self.dpi = (wparam.0 & 0xFFFF) as u32;
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == ANIM_TIMER => {
                self.animation_step(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER => {
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                // SAFETY: our own window and timers.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER);
                    let _ = KillTimer(Some(hwnd), ANIM_TIMER);
                }
                if let Some(drag) = self.drag.take() {
                    if let Some(target) = drag.target {
                        post_hover(target, 0, 0);
                    }
                    drop_ghost(drag.ghost);
                }
                let left = WINDOWS.with(|n| {
                    n.set(n.get().saturating_sub(1));
                    n.get()
                });
                if left == 0 {
                    window::quit(0);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let renderer = match args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
    {
        Some("gdi") => Renderer::Gdi,
        Some("d2d") => Renderer::D2d,
        _ => Renderer::Cpu,
    };
    let mica = !args.iter().any(|a| a == "--no-mica");
    let mut tabs: Vec<Tab> = (0..4).map(|_| fresh_tab()).collect();
    tabs[0].pinned = true;
    open_window(renderer, mica, Hiding::NoSysMenu, tabs, 1, None)?;
    window::run_message_loop()
}
