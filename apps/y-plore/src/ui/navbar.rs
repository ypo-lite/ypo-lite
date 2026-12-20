//! The navigation bar (phase 1, milestone M3; ported from spike S8 without
//! the tree): back, forward and up buttons, the breadcrumb, and the go-to
//! box, which takes the breadcrumb's place.
//!
//! The bar is drawn on the main window (GDI, in a buffer of its own size);
//! the box's edit control is a child shown over it while it is open.
//!
//! Files: `paint.rs` (the parts' places and painting), `mouse.rs`, `gobox.rs`
//! (the go-to box), `jump.rs` (quick jump's popup), `shortcut.rs`. The
//! breadcrumb's layout and painting are `y_explorer::pathbar`, the box with
//! its completion and suggestions `y_explorer::pathbox`, shared with y-view.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, HDC, InvalidateRect};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DELETE, VK_DOWN, VK_ESCAPE, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::core::Result;
use y_core::menu::PopupMenu;
use y_core::window::track_mouse_leave;

use y_explorer::filterbox::FilterBox;
use y_explorer::pathbar::{Hit, Sizes, crumb_parts, field, paint_buttons, paint_crumbs};
use y_explorer::pathbox::{PathBox, Reply};
use y_explorer::suggest::{Row, VISIBLE};
use y_plore::controls::dark::UxDark;
use y_plore::model::complete::Folder;
use y_plore::model::segments;
use y_plore::quickjump::{Hit as JumpHit, Item as JumpItem, Jump, QuickJump, Source};

use crate::ui::frame::Palette;
use y_plore::controls::paint::{Align, Font, Gdi, Rect};

mod gobox;
mod jump;
mod mouse;
mod paint;
mod shortcut;
mod split;

use shortcut::key_down;
pub use shortcut::{
    FAVOURITE_BASE, Shortcut, favourite_for, key_text, set_favourite_keys, set_key_table,
    shortcut_for, with_key,
};

pub use y_plore::msgs::{
    WM_FILTER_CHANGED, WM_FILTER_KEY, WM_NAV_CHANGED, WM_NAV_JUMP, WM_NAV_KEY, WM_NAV_RESULT,
    WM_NAV_SHORTCUT,
};
pub const EDIT_ID: i32 = 200;
/// The filter box (type-to-filter, slice 10): its notifications reach the
/// window as `WM_COMMAND`.
pub const FILTER_ID: i32 = 201;

/// Height of the bar, in device-independent pixels.
const BAR_H: f32 = 40.0;

/// What the bar asks the app to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The sidebar shown or hidden.
    Sidebar,
    /// The second pane shown or hidden (dual pane).
    SecondPane,
    /// The settings button.
    Settings,
    /// The button of the other commands: their menu, at this screen point.
    More((i32, i32)),
    Back,
    Forward,
    Up,
    GoTo(String),
    /// A middle click on a segment: that folder in a background tab.
    OpenInTab(String),
    /// A right click on a segment: its menu, at this screen point.
    Menu(String, (i32, i32)),
    /// A click on the other pane's path (split bar): that pane gets the focus
    /// and its path is edited.
    OtherPane,
}

pub struct NavBar {
    parent: HWND,
    painter: Gdi,
    /// The go-to box, whose edit and popup quick jump borrows.
    path: PathBox,
    /// The filter box at the right of the bar, and whether it has the focus.
    filter: FilterBox,
    filter_focused: bool,
    hover: Hit,
    tracking: bool,
    dpi: u32,
    /// The bar's top row and the client's width.
    top: i32,
    width: i32,
    colors: Palette,
    /// What the tab says, kept for painting and hit-testing.
    location: String,
    can_back: bool,
    can_forward: bool,
    can_up: bool,
    /// The tab has a second pane: its button shows.
    pair: bool,
    /// The listings the go-to box made on the way to where it last went,
    /// until the window takes them.
    listings: Vec<(String, Vec<Folder>)>,
    /// Where the focus goes when the box closes (the list).
    refocus: HWND,
    /// Quick jump (slice 9), instead of the go-to box, which is closed then.
    jump: Option<JumpBox>,
    /// What quick jump chose, until the window takes it.
    chosen: Option<(JumpItem, bool)>,
    /// The other pane's path beside the acting one (split bar), and how wide
    /// its field is.
    split: Option<split::Split>,
    other_w: f32,
    /// The least share (in %) of the address box the other path keeps.
    least_share: u8,
}

/// An open quick-jump box.
struct JumpBox {
    jump: Jump,
    query: String,
    hits: Vec<JumpHit>,
    selected: usize,
    max: usize,
    /// A picker's own header over the rows (keys plan, step 6), else quick
    /// jump's.
    header: Option<String>,
}

impl NavBar {
    pub fn new(parent: HWND, dpi: u32, colors: Palette) -> Result<Self> {
        // Hidden until the box opens.
        let path = PathBox::new(parent, EDIT_ID, dpi, colors, crate::ui::toplevel::look_for)?;
        // Shown all the time, at the right of the bar, when there is room.
        let filter = FilterBox::new(parent, FILTER_ID, dpi, colors)?;
        Ok(Self {
            parent,
            painter: Gdi::new(),
            path,
            filter,
            filter_focused: false,
            hover: Hit::None,
            tracking: false,
            dpi,
            top: 0,
            width: 0,
            colors,
            location: String::new(),
            can_back: false,
            can_forward: false,
            can_up: false,
            pair: false,
            listings: Vec::new(),
            refocus: HWND::default(),
            jump: None,
            chosen: None,
            split: None,
            other_w: 0.0,
            least_share: 20,
        })
    }

    fn s(&self, value: f32) -> f32 {
        value * self.dpi as f32 / 96.0
    }

    /// The height of the bar in physical pixels.
    pub fn height(scale: f32) -> i32 {
        (BAR_H * scale).round() as i32
    }

    fn bar_h(&self) -> f32 {
        self.s(BAR_H)
    }

    pub fn is_open(&self) -> bool {
        self.path.is_open() || self.jump.is_some()
    }

    /// Where the focus goes when the box closes.
    pub fn set_refocus(&mut self, hwnd: HWND) {
        self.refocus = hwnd;
    }

    /// The tab's state: what the bar shows and what its buttons can do.
    pub fn sync(&mut self, location: &str, back: bool, forward: bool, up: bool) {
        self.path.set_location(location);
        if self.location != location
            || (self.can_back, self.can_forward, self.can_up) != (back, forward, up)
        {
            self.location = location.to_string();
            (self.can_back, self.can_forward, self.can_up) = (back, forward, up);
            self.relayout();
        }
    }

    /// Whether the tab has a second pane (its button shows).
    pub fn set_pair(&mut self, pair: bool) {
        if self.pair != pair {
            self.pair = pair;
            let (top, width) = (self.top, self.width);
            self.place(top, width);
            self.invalidate();
        }
    }

    /// Places the bar: its top row and the client's width.
    pub fn place(&mut self, top: i32, width: i32) {
        self.top = top;
        self.width = width;
        self.other_w = self.other_width();
        let boxed = self.crumb_box();
        self.path
            .place(Rect::new(boxed.x, boxed.y + top as f32, boxed.w, boxed.h));
        // The filter box, if the bar is wide enough for it.
        let area = self.filter_box();
        let area = Rect::new(area.x, area.y + top as f32, area.w, area.h);
        self.filter.place(Some(area));
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        self.filter.set_dpi(dpi);
        self.path.set_dpi(dpi);
    }

    /// The dark or light look: the edit's theme and colours, the popup's.
    pub fn set_theme(&mut self, ux: &UxDark, dark: bool, colors: Palette) {
        self.colors = colors;
        self.filter.set_theme(ux, dark, colors);
        self.path.set_theme(ux, dark, colors);
        self.invalidate();
    }

    /// `WM_CTLCOLOREDIT` for a box: our colours, whatever the theme does.
    pub fn ctl_color(&self, hdc: HDC) -> LRESULT {
        self.path.ctl_color(hdc)
    }

    fn invalidate(&self) {
        let area = RECT {
            left: 0,
            top: self.top,
            right: self.width,
            bottom: self.top + self.bar_h() as i32,
        };
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.parent), Some(&area), false) };
    }

    // --- The filter box (slice 10) --------------------------------------------

    /// `Ctrl+F`: the focus goes to the filter box, its text selected. False if
    /// the bar is too narrow to have one.
    pub fn focus_filter(&mut self) -> bool {
        if self.filter_width() <= 0.0 {
            return false;
        }
        self.filter.focus();
        true
    }

    /// What is typed in the filter box.
    pub fn filter_text(&self) -> String {
        self.filter.text()
    }

    /// The filter box shows `text` (a tab brought its own, a folder dropped
    /// the filter). Nothing happens if it already does.
    pub fn set_filter_text(&mut self, text: &str) {
        self.filter.set_text(text);
    }

    /// The filter box got or lost the focus: its edge shows it.
    pub fn set_filter_focus(&mut self, focused: bool) {
        if self.filter_focused != focused {
            self.filter_focused = focused;
            self.invalidate();
        }
    }

    /// The wheel scrolls the suggestions while the box is open.
    pub fn scroll(&self, delta: i16) {
        self.path.scroll(delta);
    }
}
