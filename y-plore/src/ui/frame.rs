//! The window's own frame (phase 1, milestone M1): the title bar is a strip we
//! draw, holding the tab and Windows' three caption buttons, as decided by
//! spike S2 (GDI, no Mica).
//!
//! The window keeps its standard frame on the left, right and bottom (so
//! resizing, Aero Snap and the shadow stay Windows' own) and takes over the
//! caption: `WM_NCCALCSIZE` removes it, `WM_NCHITTEST` says which part of the
//! strip is caption, a top resize edge, or a caption button. The maximize
//! button answers `HTMAXBUTTON`, which is what makes Windows 11 show the Snap
//! Layouts flyout over it. The caption buttons' clicks are handled here
//! rather than by `DefWindowProc`, which would paint the old Windows 95-style
//! buttons over ours. The system menu (right-click on the caption, Alt+Space)
//! is tracked by us, so it shows where we want it.
//!
//! The tabs (phase 2, `docs/design/phase-2-plan.md`): `+`, closing,
//! scrolling, reordering by dragging, and dragging a tab out of the strip,
//! into another window's strip or into a window of its own (`carry`). The
//! empty part of the strip is caption: the window is dragged by it.
//!
//! Files: `drag.rs` (holding a tab), `caption.rs` (the non-client
//! messages and the system menu), `paint.rs` (painting the strip),
//! `layout.rs` (where everything is), `carry.rs` (a tab between windows).

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{ClientToScreen, HDC, InvalidateRect, ScreenToClient};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_CONTROL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, EnableMenuItem, GetSystemMenu, HTCAPTION, HTCLIENT, HTCLOSE, HTMAXBUTTON,
    HTMINBUTTON, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsIconic, IsZoomed, KillTimer, MF_BYCOMMAND,
    MF_ENABLED, MF_GRAYED, NCCALCSIZE_PARAMS, PostMessageW, SC_CLOSE, SC_KEYMENU, SC_MAXIMIZE,
    SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, SM_CXPADDEDBORDER, SM_CYFRAME, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetMenuDefaultItem, SetTimer, SetWindowPos, ShowWindow,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_ACTIVATE, WM_CLOSE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
    WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONUP, WM_SETTINGCHANGE, WM_SIZE,
    WM_SYSCOMMAND,
};

use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, GetMenuState, MF_SEPARATOR, MF_STRING, ModifyMenuW,
};
use windows::core::PCWSTR;
use y_core::monitor::cursor_position;
use y_core::overlay::Overlay;
use y_core::window::{client_size, loword, lparam_point};
use y_plore::controls::text::wide;
use y_plore::settings::CloseButton;

use crate::ui::looks;
use crate::ui::navbar::{Shortcut, with_key};
use crate::ui::sidebar;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba, glyph};

mod caption;
pub mod carry;
mod drag;
mod layout;
mod paint;

use drag::Drag;
pub use drag::dragging;

/// The system menu's *Exit y-plore* (every window closes, all kept in the
/// session): posted as `WM_SYSCOMMAND` for the window to handle. A system
/// command of our own: below `0xF000`, a multiple of 16.
pub const SC_EXIT: u32 = 0x0010;
/// The system menu's *Settings…*: the settings app (see `settings_app`).
pub const SC_SETTINGS: u32 = 0x0020;

pub use carry::WM_TAB_HOVER;
pub use layout::{Arrow, Button, Hit, Layout, Opts, Tool};
use layout::{STRIP_H, TAB_RADIUS};

#[derive(Clone, Copy)]
pub struct Palette {
    pub strip: Rgba,
    pub body: Rgba,
    pub hover: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub close_hover: Rgba,
    /// A text field's background (the address box).
    pub field: Rgba,
    pub border: Rgba,
    /// The highlighted row of the suggestions.
    pub selection: Rgba,
    /// The marker of where a tab from another window would be dropped.
    pub accent: Rgba,
    /// The dark theme (a folder's colour has a version for each).
    pub dark: bool,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            strip: Rgba::rgb(0x202020),
            body: Rgba::rgb(0x2C2C2C),
            hover: Rgba(255, 255, 255, 18),
            text: Rgba::rgb(0xFFFFFF),
            dim: Rgba(255, 255, 255, 150),
            close_hover: Rgba::rgb(0xC42B1C),
            field: Rgba::rgb(0x2B2B2B),
            border: Rgba::rgb(0x4A4A4A),
            selection: Rgba::rgb(0x0F4A85),
            accent: Rgba::rgb(0x4CC2FF),
            dark: true,
        }
    } else {
        Palette {
            strip: Rgba::rgb(0xF0F0F0),
            body: Rgba::rgb(0xFBFBFB),
            hover: Rgba(0, 0, 0, 14),
            text: Rgba::rgb(0x1A1A1A),
            dim: Rgba(0, 0, 0, 140),
            close_hover: Rgba::rgb(0xC42B1C),
            field: Rgba::rgb(0xFFFFFF),
            border: Rgba::rgb(0xD5D5D5),
            selection: Rgba::rgb(0xCCE4F7),
            accent: Rgba::rgb(0x0067C0),
            dark: false,
        }
    }
}

/// The state of the frame, and what it does with the window's messages.
pub struct Frame {
    dpi: u32,
    dark: bool,
    /// The window is the active one: titles are dimmed when it is not.
    active: bool,
    hover: Hit,
    pressed: Hit,
    tracking: bool,
    painter: Gdi,
    /// The tabs, as the strip shows them, and which one is the active one.
    labels: Vec<TabLabel>,
    active_tab: usize,
    close_button: CloseButton,
    /// Tracking the pointer in the client area (the strip's hover).
    client_tracking: bool,
    /// How far the row of tabs is scrolled (pixels), and the width the tabs
    /// keep after a close by mouse (see `layout::Opts`).
    scroll: f32,
    frozen: Option<f32>,
    /// What the strip asks the app to do, until taken.
    event: Option<StripEvent>,
    /// A tab held by the left button.
    drag: Option<Drag>,
    /// Where each tab is drawn relative to its slot while it slides after a
    /// reorder (pixels); decays to 0.
    shifts: Vec<f32>,
    animating: bool,
    /// A tab of another window is over our strip: the pointer's client x,
    /// and whether that tab is pinned (it goes in the matching group).
    incoming: Option<(f32, bool)>,
}

/// What a tab shows and is told apart by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabLabel {
    pub title: String,
    /// The folder, for the tooltip and to find the tabs showing the same one.
    pub path: String,
    /// Pinned: small, icon only, no close button.
    pub pinned: bool,
    /// The folder's look (D11): its own glyph and colour on the tab.
    pub look: y_plore::look::Look,
    /// Its second pane's tab, if it has one (dual pane): *A | B*, two icons.
    pub second: Option<SecondHalf>,
    /// The second pane's icon in front (it is the focus pane).
    pub second_front: bool,
    /// One of the pair of the tab shown (its partner, or its owner): the
    /// pair's colour.
    pub paired: bool,
}

/// What a tab shows of its second pane's tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondHalf {
    pub title: String,
    pub path: String,
    pub look: y_plore::look::Look,
}

/// What a click on the strip means for the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripEvent {
    Activate(usize),
    Close(usize),
    NewTab,
    /// The chevron: the tab-list menu; the point is under it (client).
    ListTabs(i32, i32),
    /// The magnifier: quick jump.
    QuickJump,
    /// A right-click on a tab (its index), at this client point: its menu.
    TabMenu(usize, i32, i32),
    /// A dragged tab went from this place to that one (the tabs in between
    /// slide): the app moves it in its list too.
    Moved(usize, usize),
    /// A dragged tab was dropped in the strip with Ctrl held: a copy of the
    /// tab (first index) is left where it was grabbed (second).
    CopyLeft(usize, usize),
    /// A tab was dragged out of the strip and dropped: onto the strip of
    /// `target`, or elsewhere (a window of its own there). `at` is the
    /// screen point of the drop, `grab_dx` where the tab was held from its
    /// left edge (pixels), `copy` whether Ctrl was held.
    DropOut {
        index: usize,
        target: Option<HWND>,
        at: (i32, i32),
        grab_dx: i32,
        copy: bool,
    },
}

fn invalidate(hwnd: HWND) {
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

impl Frame {
    /// Whether the window is the active one.
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn new() -> Self {
        Self {
            dpi: 96,
            dark: y_core::theme::is_dark(),
            active: true,
            hover: Hit::None,
            pressed: Hit::None,
            tracking: false,
            painter: Gdi::new(),
            labels: Vec::new(),
            active_tab: 0,
            close_button: CloseButton::default(),
            client_tracking: false,
            scroll: 0.0,
            frozen: None,
            event: None,
            drag: None,
            shifts: Vec::new(),
            animating: false,
            incoming: None,
        }
    }

    pub fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    pub fn dpi(&self) -> u32 {
        self.dpi
    }

    pub fn is_dark(&self) -> bool {
        self.dark
    }

    pub fn palette(&self) -> Palette {
        palette(self.dark)
    }

    /// The height of the strip in physical pixels: the list and the bars
    /// start below it.
    pub fn strip_height(&self) -> i32 {
        (STRIP_H * self.scale()).round() as i32
    }

    /// Call once the window exists (`WM_CREATE`): reads the DPI, tells Windows
    /// about the theme, and makes it compute the non-client area again now
    /// that we handle it.
    pub fn attach(&mut self, hwnd: HWND) {
        // SAFETY: our own window.
        self.dpi = unsafe { GetDpiForWindow(hwnd) };
        self.apply_theme(hwnd);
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
    }

    /// The dark or light look of what Windows draws for us (borders, the
    /// system menu).
    fn apply_theme(&self, hwnd: HWND) {
        let dark = i32::from(self.dark);
        // SAFETY: an attribute of our own window, with its documented size.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as _,
                4,
            )
        };
    }

    fn layout(&self, hwnd: HWND) -> Layout {
        self.layout_at(
            client_size(hwnd).0 as f32,
            self.labels.len(),
            self.pinned_count(),
        )
    }

    fn pinned_count(&self) -> usize {
        self.labels.iter().take_while(|l| l.pinned).count()
    }

    fn layout_at(&self, width: f32, count: usize, pinned: usize) -> Layout {
        // A pinned tab with a second pane is a little wider (two icons).
        let pins: Vec<bool> = (0..pinned)
            .map(|i| self.labels.get(i).is_some_and(|l| l.second.is_some()))
            .collect();
        Layout::with_pins(
            width,
            self.scale(),
            count,
            &pins,
            Opts {
                scroll: self.scroll,
                fixed_w: self.frozen,
            },
        )
    }

    /// The tabs to show, and the active one; repaints if they changed. A
    /// scrolled row brings the active tab into view.
    pub fn set_tabs(&mut self, hwnd: HWND, labels: Vec<TabLabel>, active: usize) {
        if self.labels != labels || self.active_tab != active {
            self.labels = labels;
            self.shifts.resize(self.labels.len(), 0.0);
            self.active_tab = active;
            let layout = self.layout(hwnd);
            self.scroll = layout.scroll_to_show(active);
            invalidate(hwnd);
        }
    }

    /// The wheel over the strip scrolls the row of tabs; `true` if it was
    /// over the strip (`delta` is the wheel's, 120 per notch; client
    /// coordinates).
    pub fn wheel(&mut self, hwnd: HWND, delta: i16, x: i32, y: i32) -> bool {
        let layout = self.layout(hwnd);
        if y < 0 || y as f32 >= layout.strip_h || x < 0 {
            return false;
        }
        if layout.scrollable {
            let step = f32::from(delta) / 120.0 * 80.0 * self.scale();
            self.scroll = (layout.scroll - step).clamp(0.0, layout.max_scroll);
            invalidate(hwnd);
        }
        true
    }

    /// The width a tab has now, in pixels.
    fn tab_width(&self, hwnd: HWND) -> f32 {
        self.layout(hwnd).tab_w
    }

    pub fn set_close_button(&mut self, mode: CloseButton) {
        self.close_button = mode;
    }

    /// The tab under the pointer, and its tooltip: the folder's path (a
    /// pinned tab shows no title, so its name comes first).
    pub fn hovered_tab(&self) -> Option<(usize, String)> {
        match self.hover {
            Hit::Tab(i) | Hit::TabClose(i) => self.labels.get(i).map(|l| {
                let tip = match (&l.second, l.pinned) {
                    (Some(second), true) => format!(
                        "{} | {}\nMain: {}\nSecond: {}",
                        l.title, second.title, l.path, second.path
                    ),
                    (Some(second), false) => {
                        format!("Main: {}\nSecond: {}", l.path, second.path)
                    }
                    (None, true) => format!("{}\n{}", l.title, l.path),
                    (None, false) => l.path.clone(),
                };
                (i, tip)
            }),
            _ => None,
        }
    }

    /// The part of the strip a tab tooltip covers (client coordinates): all
    /// of it up to the tools.
    /// Where a popup about tab `index` goes, in client pixels: under the tab's
    /// left edge, kept inside the tabs' area (a tab cut off by the scrolling
    /// is shown by its visible part).
    pub fn tab_anchor(&self, hwnd: HWND, index: usize) -> Option<POINT> {
        let layout = self.layout(hwnd);
        let tab = layout.tabs.get(index)?;
        let (left, right) = (layout.area.x, layout.area.x + layout.area.w);
        Some(POINT {
            x: tab.x.clamp(left, (right - 1.0).max(left)) as i32,
            y: layout.strip_h as i32,
        })
    }

    pub fn tabs_area(&self, hwnd: HWND) -> RECT {
        let layout = self.layout(hwnd);
        RECT {
            left: 0,
            top: 0,
            right: layout.search.x as i32,
            bottom: layout.strip_h as i32,
        }
    }

    /// What the strip wants done, once.
    pub fn take_event(&mut self) -> Option<StripEvent> {
        self.event.take()
    }

    /// The pointer moved in the client area (client coordinates): the tab
    /// under it is hovered, and so are, in a lighter way, the tabs showing the
    /// same folder.
    pub fn mouse_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        if self.drag.is_some() {
            self.drag_move(hwnd, x, y);
            return;
        }
        let hit = match self.layout(hwnd).hit(x as f32, y as f32) {
            Hit::Body | Hit::None => Hit::None,
            other => other,
        };
        // Out of the strip: the tabs may take their width again.
        if hit == Hit::None && self.frozen.take().is_some() {
            invalidate(hwnd);
        }
        if hit != Hit::None && !self.client_tracking {
            let mut event = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: a valid structure for our own window.
            let _ = unsafe { TrackMouseEvent(&mut event) };
            self.client_tracking = true;
        }
        self.set_hover(hwnd, hit);
    }

    /// The pointer left the client area.
    pub fn mouse_leave(&mut self, hwnd: HWND) {
        self.client_tracking = false;
        if self.frozen.take().is_some() {
            invalidate(hwnd);
        }
        self.pressed = Hit::None;
        self.set_hover(hwnd, Hit::None);
    }

    /// A left click went down at (`x`, `y`); `true` if the strip took it. A
    /// tab or `+` acts at once, a close button when the button comes up on it.
    pub fn button_down(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        match self.layout(hwnd).hit(x as f32, y as f32) {
            Hit::Tab(index) => {
                self.event = Some(StripEvent::Activate(index));
                self.begin_drag(hwnd, index, x, y);
                true
            }
            Hit::NewTab => {
                self.event = Some(StripEvent::NewTab);
                true
            }
            Hit::Tool(Tool::TabList) => {
                let tool = self.layout(hwnd).tool;
                self.event = Some(StripEvent::ListTabs(tool.x as i32, tool.h as i32));
                true
            }
            Hit::Tool(Tool::QuickJump) => {
                self.event = Some(StripEvent::QuickJump);
                true
            }
            Hit::Arrow(arrow) => {
                self.scroll = self.layout(hwnd).scroll_by_arrow(arrow);
                invalidate(hwnd);
                true
            }
            hit @ Hit::TabClose(_) => {
                self.pressed = hit;
                true
            }
            _ => false,
        }
    }

    /// What is under the client point `x`, `y`.
    pub fn hit_at(&self, hwnd: HWND, x: i32, y: i32) -> Hit {
        self.layout(hwnd).hit(x as f32, y as f32)
    }

    /// Files are dragged over tab `index` (shown hovered, as is the folder
    /// it shares with other tabs), or over no tab.
    pub fn file_drag_over(&mut self, hwnd: HWND, index: Option<usize>) {
        self.set_hover(hwnd, index.map_or(Hit::None, Hit::Tab));
    }

    /// A left click came up: a close button pressed and released on the same
    /// tab closes it.
    pub fn button_up(&mut self, hwnd: HWND, x: i32, y: i32) {
        if self.drag.is_some() {
            self.end_drag(hwnd, true);
            return;
        }
        let was = std::mem::replace(&mut self.pressed, Hit::None);
        if let Hit::TabClose(index) = was
            && self.layout(hwnd).hit(x as f32, y as f32) == was
        {
            // The tabs keep their width until the pointer leaves, so the
            // next close button is under it.
            self.frozen = Some(self.tab_width(hwnd));
            self.event = Some(StripEvent::Close(index));
        }
    }

    /// A right click came up: on a tab, it asks for the tab's menu.
    pub fn right_up(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        if let Hit::Tab(index) | Hit::TabClose(index) = self.layout(hwnd).hit(x as f32, y as f32) {
            self.event = Some(StripEvent::TabMenu(index, x, y));
            return true;
        }
        false
    }

    /// A middle click came up: on a tab, it closes it (as in browsers).
    pub fn middle_up(&mut self, hwnd: HWND, x: i32, y: i32) {
        if let Hit::Tab(index) | Hit::TabClose(index) = self.layout(hwnd).hit(x as f32, y as f32)
            && !self.labels.get(index).is_some_and(|l| l.pinned)
        {
            self.frozen = Some(self.tab_width(hwnd));
            self.event = Some(StripEvent::Close(index));
        }
    }

    fn set_hover(&mut self, hwnd: HWND, hit: Hit) {
        if self.hover != hit {
            self.hover = hit;
            invalidate(hwnd);
        }
    }
}
