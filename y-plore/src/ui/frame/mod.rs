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

pub mod carry;
mod layout;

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

/// A tab held by the left button.
struct Drag {
    /// Out of the strip (past a margin): the floating copy follows the
    /// pointer, and a release drops the tab elsewhere.
    out: bool,
    ghost: Option<Overlay>,
    /// The other y-plore window whose strip the pointer is over, while out.
    target: Option<HWND>,
    /// Its current index (it changes as it is reordered).
    index: usize,
    /// Its index when grabbed (where a Ctrl+drop leaves a copy).
    origin: usize,
    /// Past the click threshold: a click on a tab is not a drag.
    moved: bool,
    start: (f32, f32),
    /// Where the tab was grabbed, from its left edge.
    grab_dx: f32,
    /// The pointer's client x.
    pointer_x: f32,
}

impl Drop for Drag {
    /// However the drag ends (a drop, Esc, the window closing), the strip it
    /// was over stops showing the marker; the floating copy goes with the
    /// overlay.
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            carry::post_hover(target, 0, 0);
        }
    }
}

/// Whether a tab is being dragged: the message loop then takes Esc as the
/// cancelling of it (see `navbar::shortcut`).
static DRAGGING: AtomicBool = AtomicBool::new(false);

pub fn dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

/// The timer of the slide after a reorder: the window routes its `WM_TIMER`
/// to [`Frame::animation_step`].
pub const ANIM_TIMER: usize = 5;
const ANIM_MS: u32 = 15;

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

/// The title of a tab with a second pane: *a | b* in `room` as `width`
/// measures it, each half cut with "…" where needed; the two share the room
/// equally, a half that needs less giving the rest to the other.
pub fn pair_title(a: &str, b: &str, room: f32, mut width: impl FnMut(&str) -> f32) -> String {
    const BAR: &str = " | ";
    let room = (room - width(BAR)).max(0.0);
    let (wa, wb) = (width(a), width(b));
    let half = room / 2.0;
    let (ra, rb) = if wa + wb <= room {
        (wa, wb)
    } else if wa <= half {
        (wa, room - wa)
    } else if wb <= half {
        (room - wb, wb)
    } else {
        (half, half)
    };
    let a = cut(a, ra, &mut width);
    let b = cut(b, rb, &mut width);
    format!("{a}{BAR}{b}")
}

/// `text`, or as much of it as fits in `room` with "…" after it.
fn cut(text: &str, room: f32, width: &mut impl FnMut(&str) -> f32) -> String {
    if width(text) <= room {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keep = chars.len();
    while keep > 0 {
        keep -= 1;
        let tried: String = chars[..keep].iter().collect::<String>() + "…";
        if width(&tried) <= room {
            return tried;
        }
    }
    "…".to_string()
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

fn button_from_ht(code: usize) -> Option<Button> {
    match code as u32 {
        HTMINBUTTON => Some(Button::Min),
        HTMAXBUTTON => Some(Button::Max),
        HTCLOSE => Some(Button::Close),
        _ => None,
    }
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

    /// Starts holding tab `index`, grabbed at client `x`, `y`.
    fn begin_drag(&mut self, hwnd: HWND, index: usize, x: i32, y: i32) {
        let grabbed = self.layout(hwnd).tabs[index].x;
        self.drag = Some(Drag {
            out: false,
            ghost: None,
            target: None,
            index,
            origin: index,
            moved: false,
            start: (x as f32, y as f32),
            grab_dx: x as f32 - grabbed,
            pointer_x: x as f32,
        });
        DRAGGING.store(true, Ordering::Relaxed);
        // The tab keeps following the pointer outside the window too.
        // SAFETY: our own window.
        let _ = unsafe { SetCapture(hwnd) };
    }

    /// The pointer moved with a tab held: once past the click threshold the
    /// tab follows it, and swaps places with a neighbour as its middle passes
    /// the neighbour's, never out of its group.
    fn drag_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        let Some(drag) = &mut self.drag else { return };
        if !drag.moved
            && ((x as f32 - drag.start.0).abs() > 4.0 || (y as f32 - drag.start.1).abs() > 4.0)
        {
            drag.moved = true;
        }
        if !drag.moved {
            return;
        }
        drag.pointer_x = x as f32;
        let (index, grab_dx) = (drag.index, drag.grab_dx);
        let layout = self.layout(hwnd);
        // Out of the strip, past a margin: the tab leaves it.
        let slack = 20.0 * self.scale();
        let (fx, fy) = (x as f32, y as f32);
        let width = client_size(hwnd).0 as f32;
        let inside =
            fy >= -slack && fy < layout.strip_h + slack && fx >= -slack && fx < width + slack;
        if !inside {
            self.drag_out(hwnd, layout.tabs[index].w);
            return;
        }
        if let Some(drag) = &mut self.drag
            && drag.out
        {
            // Back in: a reorder again, no floating copy.
            drag.out = false;
            drag.ghost = None;
            if let Some(target) = drag.target.take() {
                carry::post_hover(target, 0, 0);
            }
        }
        let pinned: Vec<bool> = self.labels.iter().map(|l| l.pinned).collect();
        let middle = x as f32 - grab_dx + layout.tabs[index].w / 2.0;
        let to = layout::reorder_target(&layout.tabs, &pinned, index, middle);
        if to != index {
            self.move_label(hwnd, index, to);
            if let Some(drag) = &mut self.drag {
                drag.index = to;
            }
            // The dragged tab is drawn at the pointer, not slid.
            if let Some(shift) = self.shifts.get_mut(to) {
                *shift = 0.0;
            }
            self.event = Some(StripEvent::Moved(index, to));
        }
        invalidate(hwnd);
    }

    /// The held tab is out of the strip: its floating copy follows the
    /// pointer, and the y-plore strip under the pointer (another window's)
    /// is told, so it shows where the tab would land.
    fn drag_out(&mut self, hwnd: HWND, tab_w: f32) {
        let scale = self.scale();
        let colors = self.palette();
        let Some(drag) = &mut self.drag else { return };
        if !drag.out {
            drag.out = true;
            if let Some(label) = self.labels.get(drag.index) {
                drag.ghost = carry::ghost(label, tab_w.max(140.0 * scale), scale, &colors);
            }
            invalidate(hwnd);
        }
        let point = cursor_position().unwrap_or_default();
        let (dx, dy) = carry::ghost_offset(drag.grab_dx, scale);
        if let Some(ghost) = &drag.ghost {
            let _ = ghost.show_at(POINT {
                x: point.x - dx,
                y: point.y - dy,
            });
        }
        let target = carry::strip_under(point).filter(|&t| t != hwnd);
        if target != drag.target {
            if let Some(old) = drag.target {
                carry::post_hover(old, 0, 0);
            }
            drag.target = target;
        }
        if let Some(target) = target {
            let pinned = self.labels.get(drag.index).is_some_and(|l| l.pinned);
            carry::post_hover(target, 1 + usize::from(pinned), point.x);
        }
    }

    /// A tab of another window is over our strip at screen `x` (`state` 1,
    /// or 2 for a pinned tab), or left it (0): the marker shows where it
    /// would land.
    pub fn set_incoming(&mut self, hwnd: HWND, state: usize, x: i32) {
        self.incoming = (state != 0).then(|| {
            let mut at = POINT { x, y: 0 };
            // SAFETY: converts for our own window.
            let _ = unsafe { ScreenToClient(hwnd, &mut at) };
            (at.x as f32, state == 2)
        });
        invalidate(hwnd);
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

    /// Where a tab from another window dropped at screen `x` goes.
    pub fn drop_index(&self, hwnd: HWND, x: i32, pinned: bool) -> usize {
        let mut at = POINT { x, y: 0 };
        // SAFETY: converts for our own window.
        let _ = unsafe { ScreenToClient(hwnd, &mut at) };
        let flags: Vec<bool> = self.labels.iter().map(|l| l.pinned).collect();
        layout::insertion_index(&self.layout(hwnd).tabs, &flags, at.x as f32, pinned)
    }

    /// Moves a label from `from` to `to` here, the tabs in between sliding
    /// from where they were drawn.
    fn move_label(&mut self, hwnd: HWND, from: usize, to: usize) {
        let before = self.layout(hwnd);
        let label = self.labels.remove(from);
        self.labels.insert(to, label);
        if self.shifts.len() < self.labels.len() {
            self.shifts.resize(self.labels.len(), 0.0);
        }
        let after = self.layout(hwnd);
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
            self.shifts[index] += before.tabs[old].x - after.tabs[index].x;
        }
        if self.active_tab == from {
            self.active_tab = to;
        } else if from < self.active_tab && self.active_tab <= to {
            self.active_tab -= 1;
        } else if to <= self.active_tab && self.active_tab < from {
            self.active_tab += 1;
        }
        self.animate(hwnd);
    }

    fn animate(&mut self, hwnd: HWND) {
        if !self.animating {
            self.animating = true;
            // SAFETY: our own window.
            unsafe { SetTimer(Some(hwnd), ANIM_TIMER, ANIM_MS, None) };
        }
        invalidate(hwnd);
    }

    /// One step of the slide (`WM_TIMER` [`ANIM_TIMER`]): the shifts decay,
    /// and the timer ends with them.
    pub fn animation_step(&mut self, hwnd: HWND) {
        let mut moving = false;
        for shift in &mut self.shifts {
            *shift *= 0.55;
            if shift.abs() < 0.5 {
                *shift = 0.0;
            } else {
                moving = true;
            }
        }
        if !moving {
            self.animating = false;
            // SAFETY: our own window and timer.
            let _ = unsafe { KillTimer(Some(hwnd), ANIM_TIMER) };
        }
        invalidate(hwnd);
    }

    /// Ends a drag: `drop` false cancels it (Esc, the mouse taken by someone
    /// else). The tab stays where it was moved to, as in the spike; it slides
    /// from the pointer into its slot. With Ctrl held a dropped tab leaves a
    /// copy where it was grabbed (Firefox).
    fn end_drag(&mut self, hwnd: HWND, drop: bool) {
        // Taken first: releasing the capture sends `WM_CAPTURECHANGED`, which
        // must find no drag left.
        let Some(drag) = self.drag.take() else { return };
        DRAGGING.store(false, Ordering::Relaxed);
        // SAFETY: we hold the capture (or just lost it, which is harmless).
        let _ = unsafe { ReleaseCapture() };
        // SAFETY: reads the keyboard state of this thread.
        let copy = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        if drag.out {
            // Out of the strip: the app moves (or copies) the tab to the
            // window under the pointer, or to a new one. Dropping `drag`
            // takes the floating copy and the marker away.
            if drop {
                let at = cursor_position().unwrap_or_default();
                self.event = Some(StripEvent::DropOut {
                    index: drag.index,
                    target: drag.target,
                    at: (at.x, at.y),
                    grab_dx: drag.grab_dx as i32,
                    copy,
                });
            }
            invalidate(hwnd);
            return;
        }
        if drag.moved {
            let slot = self.layout(hwnd).tabs[drag.index].x;
            if self.shifts.len() < self.labels.len() {
                self.shifts.resize(self.labels.len(), 0.0);
            }
            self.shifts[drag.index] = drag.pointer_x - drag.grab_dx - slot;
            self.animate(hwnd);
            // SAFETY: reads the keyboard state of this thread.
            let copy = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
            if drop && copy {
                self.event = Some(StripEvent::CopyLeft(drag.index, drag.origin));
            }
        }
        invalidate(hwnd);
    }

    /// Esc while a tab is held: the drag ends where it is.
    pub fn cancel_drag(&mut self, hwnd: HWND) {
        self.end_drag(hwnd, false);
    }

    /// Someone else took the mouse (a menu, Alt+Tab): no drop.
    pub fn capture_lost(&mut self, hwnd: HWND, new_owner: isize) {
        if new_owner != hwnd.0 as isize {
            self.end_drag(hwnd, false);
        }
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

    fn top_resize_edge(&self) -> i32 {
        // SAFETY: plain metric queries.
        unsafe {
            GetSystemMetricsForDpi(SM_CYFRAME, self.dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, self.dpi)
        }
    }

    fn set_hover(&mut self, hwnd: HWND, hit: Hit) {
        if self.hover != hit {
            self.hover = hit;
            invalidate(hwnd);
        }
    }

    fn track(&mut self, hwnd: HWND) {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE | TME_NONCLIENT,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: a valid structure for our own window.
        let _ = unsafe { TrackMouseEvent(&mut event) };
        self.tracking = true;
    }

    fn press(hwnd: HWND, button: Button) {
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

    /// The system menu at screen point `at`, shown by us: `DefWindowProc`
    /// greys the items that do not apply before showing it, so do we.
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
            // Ours, after Close, added to the window's copy of the menu once;
            // their keys are the ones in use, which `<keys>` may change.
            let settings = wide(&with_key("Settings…", Shortcut::Settings));
            let text = wide(&with_key("Exit y-plore", Shortcut::Exit));
            if GetMenuState(menu, SC_EXIT, MF_BYCOMMAND) != u32::MAX {
                let by = MF_BYCOMMAND | MF_STRING;
                let ours = [(SC_SETTINGS, &settings), (SC_EXIT, &text)];
                for (command, text) in ours {
                    let _ = ModifyMenuW(menu, command, by, command as usize, PCWSTR(text.as_ptr()));
                }
            } else {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    SC_SETTINGS as usize,
                    PCWSTR(settings.as_ptr()),
                );
                let _ = AppendMenuW(menu, MF_STRING, SC_EXIT as usize, PCWSTR(text.as_ptr()));
            }
            // The menu closes by a click elsewhere only if its window is the
            // foreground one.
            let _ = SetForegroundWindow(hwnd);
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

    /// The messages of the frame; `Some` if one was handled here. Call it
    /// first in the window procedure.
    pub fn handle(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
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
                let (sx, sy) = lparam_point(lparam);
                let mut p = POINT { x: sx, y: sy };
                // SAFETY: our own window.
                let _ = unsafe { ScreenToClient(hwnd, &mut p) };
                // SAFETY: our own window.
                let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
                let edge = self.top_resize_edge();
                if !maximized && p.y < edge {
                    let (width, _) = client_size(hwnd);
                    let code = if p.x < edge * 2 {
                        HTTOPLEFT
                    } else if p.x >= width - edge * 2 {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    };
                    return Some(LRESULT(code as isize));
                }
                let code = match self.layout(hwnd).hit(p.x as f32, p.y as f32) {
                    Hit::Button(Button::Min) => HTMINBUTTON,
                    Hit::Button(Button::Max) => HTMAXBUTTON,
                    Hit::Button(Button::Close) => HTCLOSE,
                    // The empty part of the strip drags the window; the tabs and
                    // the `+` are ours: clicks reach the client area.
                    Hit::Caption => HTCAPTION,
                    Hit::Tab(_)
                    | Hit::TabClose(_)
                    | Hit::NewTab
                    | Hit::Tool(_)
                    | Hit::Arrow(_)
                    | Hit::Body
                    | Hit::None => HTCLIENT,
                };
                Some(LRESULT(code as isize))
            }
            WM_NCMOUSEMOVE => {
                let hit = button_from_ht(wparam.0).map_or(Hit::Caption, Hit::Button);
                if !self.tracking {
                    self.track(hwnd);
                }
                self.set_hover(hwnd, hit);
                // Our buttons are ours: Windows must not draw its own.
                button_from_ht(wparam.0).map(|_| LRESULT(0))
            }
            // The client area's own mouse-leave (the navigation bar tracks
            // it) is not ours.
            WM_NCMOUSELEAVE => {
                self.tracking = false;
                self.pressed = Hit::None;
                self.set_hover(hwnd, Hit::None);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                let button = button_from_ht(wparam.0)?;
                self.pressed = Hit::Button(button);
                invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP => {
                let button = button_from_ht(wparam.0)?;
                let was = std::mem::replace(&mut self.pressed, Hit::None);
                invalidate(hwnd);
                if was == Hit::Button(button) {
                    Self::press(hwnd, button);
                }
                Some(LRESULT(0))
            }
            WM_NCRBUTTONUP if wparam.0 as u32 == HTCAPTION => {
                let (x, y) = lparam_point(lparam);
                Self::system_menu(hwnd, POINT { x, y });
                Some(LRESULT(0))
            }
            // Alt+Space: shown below the strip's left end, not wherever
            // `DefWindowProc` would put it.
            WM_SYSCOMMAND
                if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU && lparam.0 == b' ' as isize =>
            {
                let mut at = POINT {
                    x: (8.0 * self.scale()) as i32,
                    y: self.strip_height(),
                };
                // SAFETY: our own window.
                let _ = unsafe { ClientToScreen(hwnd, &mut at) };
                Self::system_menu(hwnd, at);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_SIZE => {
                invalidate(hwnd);
                None
            }
            WM_ACTIVATE => {
                self.active = loword(wparam.0) != 0;
                invalidate(hwnd);
                None
            }
            WM_SETTINGCHANGE => {
                let dark = y_core::theme::is_dark();
                if dark != self.dark {
                    self.dark = dark;
                    self.apply_theme(hwnd);
                    invalidate(hwnd);
                }
                None
            }
            WM_DPICHANGED => {
                self.dpi = u32::from(loword(wparam.0));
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
                invalidate(hwnd);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    /// Paints the strip into `hdc` (inside a `WM_PAINT`); returns how many
    /// rows it covered, from the top of the client area. The back buffer is
    /// the strip's size only (plus the tab's foot): the body, and the
    /// controls over it, cost no buffer.
    pub fn paint_strip(&mut self, hwnd: HWND, hdc: HDC, width: i32) -> i32 {
        // The layout counts the tabs, so it comes before they are taken out.
        let layout = self.layout_at(width as f32, self.labels.len(), self.pinned_count());
        let labels = std::mem::take(&mut self.labels);
        let colors = palette(self.dark);
        // A narrower window may leave the row scrolled too far.
        self.scroll = layout.scroll;
        let scale = layout.scale;
        let foot = (TAB_RADIUS * scale).ceil() as i32 + 1;
        let buffer_h = layout.strip_h.round() as i32 + foot;
        let text = if self.active { colors.text } else { colors.dim };
        let ui = 12.0 * scale;
        let icon = 10.0 * scale;
        let radius = TAB_RADIUS * scale;

        let p = &mut self.painter;
        p.begin(width, buffer_h, colors.strip);
        p.clear(colors.strip);
        // The rows below the strip: body colour, where the tab's foot goes.
        p.fill(
            Rect::new(0.0, layout.strip_h, width as f32, foot as f32),
            0.0,
            colors.body,
        );

        let hovered_tab = match self.hover {
            Hit::Tab(i) | Hit::TabClose(i) => Some(i),
            _ => None,
        };
        let hovered_path = hovered_tab
            .and_then(|i| labels.get(i))
            .map(|l| l.path.to_lowercase());
        let pad = 12.0 * scale;
        // Where each tab is drawn: its slot, shifted while it slides after a
        // reorder; the dragged one follows the pointer (within its group)
        // and is drawn last, on top.
        // A tab dragged out of the strip stays in its slot, dimmed.
        let dragged = self
            .drag
            .as_ref()
            .filter(|d| d.moved && !d.out)
            .map(|d| (d.index, d.pointer_x - d.grab_dx));
        let gone = self.drag.as_ref().filter(|d| d.out).map(|d| d.index);
        let mut drawn: Vec<(usize, Rect, Rect)> = Vec::with_capacity(labels.len());
        for (index, (slot, close)) in layout.tabs.iter().zip(&layout.closes).enumerate() {
            let mut tab = *slot;
            if let Some((i, x)) = dragged
                && i == index
            {
                let pinned = labels[index].pinned;
                let group = |l: &&TabLabel| l.pinned == pinned;
                let first = labels.iter().position(|l| group(&l)).unwrap_or(index);
                let last = labels.iter().rposition(|l| group(&l)).unwrap_or(index);
                tab.x = x.clamp(
                    layout.tabs[first].x,
                    layout.tabs[last].x + layout.tabs[last].w - tab.w,
                );
            } else {
                tab.x += self.shifts.get(index).copied().unwrap_or(0.0);
            }
            let mut close = *close;
            close.x += tab.x - slot.x;
            drawn.push((index, tab, close));
        }
        if let Some((i, _)) = dragged {
            let at = drawn
                .iter()
                .position(|(index, ..)| *index == i)
                .unwrap_or(0);
            let last = drawn.remove(at);
            drawn.push(last);
        }
        for (index, tab, close) in drawn {
            let close = &close;
            // Scrolled out of view altogether.
            if tab.x + tab.w <= layout.area.x || tab.x >= layout.area.x + layout.area.w {
                continue;
            }
            let active = index == self.active_tab;
            let label = &labels[index];
            if active {
                // Drawn taller, its rounded bottom covered by a square of
                // body colour, so it merges into the body.
                p.fill(
                    Rect::new(tab.x, tab.y, tab.w, tab.h + radius),
                    radius,
                    colors.body,
                );
                p.fill(
                    Rect::new(tab.x, layout.strip_h, tab.w, radius + 1.0),
                    0.0,
                    colors.body,
                );
            } else {
                let inner = Rect::new(
                    tab.x + 1.0,
                    tab.y + 2.0 * scale,
                    tab.w - 2.0,
                    tab.h - 4.0 * scale,
                );
                // The pair's colour: a tint of the accent and a line along
                // the bottom, greyed while the window is not the active one.
                if label.paired {
                    let tint = if self.active {
                        colors.accent
                    } else {
                        colors.dim
                    };
                    p.fill(inner, 6.0 * scale, tint.with_alpha(45));
                    p.fill(
                        Rect::new(
                            inner.x + 6.0 * scale,
                            inner.y + inner.h - 2.0 * scale,
                            (inner.w - 12.0 * scale).max(0.0),
                            2.0 * scale,
                        ),
                        scale,
                        tint,
                    );
                }
                if hovered_tab == Some(index) {
                    p.fill(inner, 6.0 * scale, colors.hover);
                } else if hovered_path
                    .as_ref()
                    .is_some_and(|path| label.path.to_lowercase() == *path)
                {
                    // Another tab showing the folder under the pointer.
                    p.fill(inner, 6.0 * scale, colors.selection.with_alpha(110));
                }
            }
            let tab_text = if gone == Some(index) {
                colors.dim.with_alpha(colors.dim.3 / 2)
            } else if active {
                text
            } else {
                colors.dim
            };
            // The folder's own glyph and colour, if it was given a look (a
            // colour keeps the tab's dimming: dimmer when the tab is idle).
            let image_size = (16.0 * scale).round() as i32;
            let drawn = sidebar::folder_icon(
                &label.path,
                glyph::FOLDER,
                &label.look,
                looks::folder_icons().tabs,
                colors.dark,
                image_size,
            );
            let glyph_color = match drawn.color {
                Some(color) if gone == Some(index) => color.with_alpha(color.3 / 2),
                Some(color) if active || hovered_tab == Some(index) => color,
                Some(color) => color.with_alpha(color.3 / 10 * 8),
                None => tab_text,
            };
            // With a second pane: its icon too, a quarter down and right,
            // behind the main one's, or in front while it is the focus pane.
            let (shift, back) = match &label.second {
                Some(second) => {
                    let back = sidebar::folder_icon(
                        &second.path,
                        glyph::FOLDER,
                        &second.look,
                        looks::folder_icons().tabs,
                        colors.dark,
                        image_size,
                    );
                    let color = back.color.unwrap_or(tab_text);
                    (4.0 * scale, Some((back, color)))
                }
                None => (0.0, None),
            };
            let pair = |p: &mut Gdi, place: Rect| {
                let main = Rect::new(place.x - shift, place.y - shift, place.w, place.h);
                let other = Rect::new(place.x + shift, place.y + shift, place.w, place.h);
                match &back {
                    Some((second, color)) if label.second_front => {
                        drawn.paint(
                            p,
                            main,
                            icon * 1.3,
                            image_size,
                            glyph_color.with_alpha(glyph_color.3 / 10 * 6),
                        );
                        second.paint(p, other, icon * 1.3, image_size, *color);
                    }
                    Some((second, color)) => {
                        second.paint(
                            p,
                            other,
                            icon * 1.3,
                            image_size,
                            color.with_alpha(color.3 / 10 * 6),
                        );
                        drawn.paint(p, main, icon * 1.3, image_size, glyph_color);
                    }
                    None => drawn.paint(p, place, icon * 1.3, image_size, glyph_color),
                }
            };
            if label.pinned {
                // Just the icon (the two), in the middle.
                pair(p, tab);
                continue;
            }
            let glyph_box = Rect::new(tab.x + pad + shift, tab.y, 16.0 * scale, tab.h);
            pair(p, glyph_box);
            let show_close = match self.close_button {
                CloseButton::All => true,
                CloseButton::Active => active || hovered_tab == Some(index),
            };
            let text_x = glyph_box.x + glyph_box.w + shift + 8.0 * scale;
            let text_right = if show_close {
                close.x
            } else {
                tab.x + tab.w - pad
            };
            let room = (text_right - 4.0 * scale - text_x).max(0.0);
            let title = match &label.second {
                Some(second) => pair_title(&label.title, &second.title, room, |t| {
                    p.text_width(t, Font::Ui, ui)
                }),
                None => label.title.clone(),
            };
            p.text(
                Rect::new(text_x, tab.y, room, tab.h),
                &title,
                Font::Ui,
                ui,
                tab_text,
                Align::Left,
            );
            if show_close {
                if self.hover == Hit::TabClose(index) {
                    p.fill(
                        *close,
                        4.0 * scale,
                        colors.hover.with_alpha(colors.hover.3 * 2),
                    );
                }
                p.text(
                    *close,
                    glyph::CLOSE,
                    Font::Icon,
                    8.0 * scale,
                    tab_text,
                    Align::Center,
                );
            }
        }
        if layout.scrollable {
            // The row is cut where its area ends: what a scrolled tab shows
            // beyond it goes under the strip's colour again, up to the
            // window's edge (a tab cut at the right may reach past the tools
            // and under the caption buttons, all drawn after this).
            p.fill(
                Rect::new(0.0, 0.0, layout.area.x, layout.strip_h),
                0.0,
                colors.strip,
            );
            let right = layout.area.x + layout.area.w;
            p.fill(
                Rect::new(right, 0.0, width as f32 - right, layout.strip_h),
                0.0,
                colors.strip,
            );
            for (arrow, rect, glyph) in [
                (Arrow::Left, layout.arrows[0], glyph::CHEVRON_LEFT),
                (Arrow::Right, layout.arrows[1], glyph::CHEVRON_RIGHT),
            ] {
                let enabled = layout.arrow_enabled(arrow);
                if enabled && self.hover == Hit::Arrow(arrow) {
                    p.fill(rect, 6.0 * scale, colors.hover);
                }
                let color = if enabled {
                    text
                } else {
                    colors.dim.with_alpha(colors.dim.3 / 2)
                };
                p.text(rect, glyph, Font::Icon, icon * 0.9, color, Align::Center);
            }
        }
        if let Some((x, pinned)) = self.incoming {
            // Where a tab of another window would land if dropped now.
            let flags: Vec<bool> = labels.iter().map(|l| l.pinned).collect();
            let at = layout::insertion_index(&layout.tabs, &flags, x, pinned);
            let x = layout::gap_x(&layout.tabs, at, layout.area);
            let top = 10.0 * scale;
            p.fill(
                Rect::new(
                    x - 1.5 * scale,
                    top,
                    3.0 * scale,
                    layout.strip_h - top - 6.0 * scale,
                ),
                1.5 * scale,
                colors.accent,
            );
        }
        if self.hover == Hit::NewTab {
            p.fill(layout.plus, 6.0 * scale, colors.hover);
        }
        if self.hover == Hit::Tool(Tool::TabList) {
            p.fill(layout.tool, 0.0, colors.hover);
        }
        if self.hover == Hit::Tool(Tool::QuickJump) {
            p.fill(layout.search, 0.0, colors.hover);
        }
        p.text(
            layout.search,
            glyph::SEARCH,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );
        p.text(
            layout.tool,
            glyph::CHEVRON_DOWN,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );
        p.text(
            layout.plus,
            glyph::ADD,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );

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
        p.end(hdc);
        self.labels = labels;
        buffer_h
    }
}

#[cfg(test)]
mod pair_title_tests {
    use super::pair_title;

    fn width(text: &str) -> f32 {
        text.chars().count() as f32
    }

    #[test]
    fn the_halves_share_the_room_and_a_short_one_gives_the_rest() {
        // " | " is 3: 17 left for the names.
        assert_eq!(pair_title("src", "docs", 20.0, width), "src | docs");
        assert_eq!(
            pair_title("src", "documentation-long", 20.0, width),
            "src | documentation…"
        );
        // 15 left: "xyz" needs 3, the first half takes the other 12.
        assert_eq!(
            pair_title("abcdefghijklmn", "xyz", 18.0, width),
            "abcdefghijk… | xyz"
        );
        // Both too long: 8 each.
        assert_eq!(
            pair_title("abcdefghij", "klmnopqrst", 19.0, width),
            "abcdefg… | klmnopq…"
        );
    }
}
