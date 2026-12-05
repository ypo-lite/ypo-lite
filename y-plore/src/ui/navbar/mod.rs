//! The navigation bar (phase 1, milestone M3; ported from spike S8 without
//! the tree): back, forward and up buttons, the breadcrumb, and the go-to
//! box, an edit control that takes the breadcrumb's place with the
//! terminal-style completion of [`GoBox`] and a suggestion popup under it.
//!
//! The bar is drawn on the main window (GDI, in a buffer of its own size);
//! the edit control is a child shown over it while the box is open. The UI
//! thread never reads a folder: the subfolders to suggest and the check that
//! Enter's target is a folder run on short-lived threads that post their
//! result back ([`WM_NAV_RESULT`]).

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, InvalidateRect, SetBkColor,
    SetTextColor,
};
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, SetWindowTheme};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_ESCAPE, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, ES_AUTOHSCROLL, GetWindowTextLengthW, GetWindowTextW, HMENU, PostMessageW,
    SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos, SetWindowTextW,
    ShowWindow, WINDOW_EX_STYLE, WM_CHAR, WM_KEYDOWN, WM_SETFONT, WM_SYSKEYDOWN, WM_THEMECHANGED,
    WS_CHILD, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result, w};
use y_core::menu::PopupMenu;

use y_plore::controls::dark::UxDark;
use y_plore::controls::text::{message_font, wide};
use y_plore::model::complete::{self, Folder};
use y_plore::model::gobox::{GoBox, TabAction};
use y_plore::model::segments;
use y_plore::quickjump::{Hit as JumpHit, Item as JumpItem, Jump, QuickJump, Source};

use crate::ui::frame::Palette;
use crate::ui::popup::{Colors, Popup, Row, VISIBLE};
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba};

mod crumbs;
mod shortcut;
mod worker;

use shortcut::key_down;
pub use shortcut::{
    FAVOURITE_BASE, Shortcut, favourite_for, key_text, set_favourite_keys, set_key_table,
    shortcut_for, with_key,
};

use crumbs::{Hit, crumb_parts};
use worker::Job;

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
    Back,
    Forward,
    Up,
    GoTo(String),
    /// A middle click on a segment: that folder in a background tab.
    OpenInTab(String),
    /// A right click on a segment: its menu, at this screen point.
    Menu(String, (i32, i32)),
}

fn colorref(c: Rgba) -> COLORREF {
    COLORREF(u32::from(c.0) | u32::from(c.1) << 8 | u32::from(c.2) << 16)
}

pub struct NavBar {
    parent: HWND,
    painter: Gdi,
    edit: HWND,
    /// The filter box at the right of the bar, and whether it has the focus.
    filter: HWND,
    filter_focused: bool,
    popup: Option<Popup>,
    font: HFONT,
    field_brush: HBRUSH,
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
    go: Option<GoBox>,
    /// Counts the box's openings: a late result of an older one is ignored.
    session: u64,
    pending_check: Option<String>,
    /// The listings the go-to box made on the way to where it last went,
    /// until the window takes them.
    listings: Vec<(String, Vec<Folder>)>,
    /// Where the focus goes when the box closes (the list).
    refocus: HWND,
    /// Quick jump (slice 9), instead of the go-to box: `go` is `None` then.
    jump: Option<JumpBox>,
    /// What quick jump chose, until the window takes it.
    chosen: Option<(JumpItem, bool)>,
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
        // SAFETY: plain child creation; hidden until the box opens.
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(parent),
                Some(HMENU(EDIT_ID as _)),
                None,
                None,
            )?
        };
        // The filter box: shown all the time (at the right of the bar), with
        // a cue in it while it is empty.
        // SAFETY: plain child creation.
        let filter = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(parent),
                Some(HMENU(FILTER_ID as _)),
                None,
                None,
            )?
        };
        // SAFETY: our own children and procedures that outlive them.
        unsafe {
            let _ = SetWindowSubclass(edit, Some(edit_subclass), 1, parent.0 as usize);
            let _ = SetWindowSubclass(filter, Some(filter_subclass), 2, parent.0 as usize);
        }
        let font = message_font(dpi);
        let cue = wide("Filter");
        // SAFETY: our own children; the font outlives them, the cue the call.
        unsafe {
            for control in [edit, filter] {
                SendMessageW(
                    control,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
            SendMessageW(
                filter,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
        }
        Ok(Self {
            parent,
            painter: Gdi::new(),
            edit,
            filter,
            filter_focused: false,
            popup: Popup::create(parent).ok(),
            font,
            field_brush: HBRUSH::default(),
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
            go: None,
            session: 0,
            pending_check: None,
            listings: Vec::new(),
            refocus: HWND::default(),
            jump: None,
            chosen: None,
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
        self.go.is_some() || self.jump.is_some()
    }

    /// Where the focus goes when the box closes.
    pub fn set_refocus(&mut self, hwnd: HWND) {
        self.refocus = hwnd;
    }

    /// The tab's state: what the bar shows and what its buttons can do.
    pub fn sync(&mut self, location: &str, back: bool, forward: bool, up: bool) {
        if self.location != location
            || (self.can_back, self.can_forward, self.can_up) != (back, forward, up)
        {
            self.location = location.to_string();
            (self.can_back, self.can_forward, self.can_up) = (back, forward, up);
            self.invalidate();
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
        let boxed = self.crumb_box();
        let h = self.s(20.0);
        // SAFETY: our own child.
        let _ = unsafe {
            SetWindowPos(
                self.edit,
                None,
                (boxed.x + self.s(8.0)) as i32,
                top + (boxed.y + (boxed.h - h) / 2.0) as i32,
                (boxed.w - self.s(16.0)) as i32,
                h as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        // The filter box, if the bar is wide enough for it.
        let filter = self.filter_box();
        // SAFETY: our own child.
        unsafe {
            if filter.w <= 0.0 {
                let _ = ShowWindow(self.filter, SW_HIDE);
            } else {
                let _ = SetWindowPos(
                    self.filter,
                    None,
                    (filter.x + self.s(28.0)) as i32,
                    top + (filter.y + (filter.h - h) / 2.0) as i32,
                    (filter.w - self.s(28.0) - self.s(8.0)) as i32,
                    h as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = ShowWindow(self.filter, SW_SHOW);
            }
        }
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        let old = self.font;
        self.font = message_font(dpi);
        // SAFETY: our own child; the old font is no longer selected anywhere.
        unsafe {
            for control in [self.edit, self.filter] {
                SendMessageW(
                    control,
                    WM_SETFONT,
                    Some(WPARAM(self.font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
            let _ = DeleteObject(old.into());
        }
    }

    /// The dark or light look: the edit's theme and colours, the popup's.
    pub fn set_theme(&mut self, ux: &UxDark, dark: bool, colors: Palette) {
        self.colors = colors;
        let name = wide("DarkMode_CFD");
        for control in [self.edit, self.filter] {
            ux.allow_for_window(control, dark);
            // SAFETY: our own control; a NUL-terminated name, or null for the default.
            unsafe {
                let _ = SetWindowTheme(
                    control,
                    if dark {
                        PCWSTR(name.as_ptr())
                    } else {
                        PCWSTR::null()
                    },
                    PCWSTR::null(),
                );
                SendMessageW(control, WM_THEMECHANGED, None, None);
            }
        }
        // SAFETY: a brush made and freed here.
        unsafe {
            if !self.field_brush.is_invalid() {
                let _ = DeleteObject(self.field_brush.into());
            }
            self.field_brush = CreateSolidBrush(colorref(colors.field));
        }
        if let Some(popup) = &self.popup {
            popup.rows.borrow_mut().colors = Colors {
                background: colors.field,
                text: colors.text,
                dim: colors.dim,
                selected: colors.selection,
                hover: colors.hover,
                accent: colors.accent,
            };
        }
        self.invalidate();
    }

    /// `WM_CTLCOLOREDIT` for the box: our colours, whatever the theme does.
    pub fn ctl_color(&self, hdc: HDC) -> LRESULT {
        // SAFETY: the DC the edit control is painting with.
        unsafe {
            SetTextColor(hdc, colorref(self.colors.text));
            SetBkColor(hdc, colorref(self.colors.field));
        }
        LRESULT(self.field_brush.0 as isize)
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

    // --- Geometry (bar-local coordinates: the bar's top-left is 0, 0) ----------

    fn buttons(&self) -> Vec<(Hit, Rect)> {
        let size = self.s(32.0);
        let y = (self.bar_h() - size) / 2.0;
        let at = |i: usize| Rect::new(self.s(6.0) + i as f32 * self.s(34.0), y, size, size);
        let mut hits = vec![Hit::Sidebar];
        if self.pair {
            hits.push(Hit::SecondPane);
        }
        hits.extend([Hit::Back, Hit::Forward, Hit::Up]);
        hits.into_iter()
            .enumerate()
            .map(|(i, hit)| (hit, at(i)))
            .collect()
    }

    /// The address box: everything right of the buttons.
    fn crumb_box(&self) -> Rect {
        let count = if self.pair { 5.0 } else { 4.0 };
        let x = self.s(6.0) + count * self.s(34.0) + self.s(6.0);
        // The filter box takes the right end, and a gap, when there is one.
        let filter = self.filter_width();
        let taken = if filter > 0.0 {
            filter + self.s(8.0)
        } else {
            0.0
        };
        Rect::new(
            x,
            self.s(5.0),
            (self.width as f32 - x - self.s(8.0) - taken).max(0.0),
            self.bar_h() - self.s(10.0),
        )
    }

    /// How wide the filter box is: none when the bar is too narrow for it
    /// and the address.
    fn filter_width(&self) -> f32 {
        if self.width as f32 >= self.s(560.0) {
            self.s(190.0)
        } else {
            0.0
        }
    }

    /// The filter box (bar-local): the right end of the bar; empty when
    /// there is no room.
    fn filter_box(&self) -> Rect {
        let crumbs = self.crumb_box();
        let w = self.filter_width();
        Rect::new(self.width as f32 - self.s(8.0) - w, crumbs.y, w, crumbs.h)
    }

    fn crumbs(&mut self) -> Vec<(Hit, Rect)> {
        let pad = self.s(7.0);
        let size = self.s(12.0);
        let widths: Vec<f32> = segments(&self.location)
            .iter()
            .map(|s| self.painter.text_width(&s.label, Font::Ui, size) + 2.0 * pad)
            .collect();
        crumb_parts(&widths, self.crumb_box(), self.dpi as f32 / 96.0)
    }

    fn hit(&mut self, x: f32, y: f32) -> Hit {
        if y < 0.0 || y >= self.bar_h() {
            return Hit::None;
        }
        if let Some((hit, _)) = self.buttons().into_iter().find(|(_, r)| r.contains(x, y)) {
            return hit;
        }
        if self.is_open() {
            return Hit::None;
        }
        if let Some((hit, _)) = self.crumbs().into_iter().find(|(_, r)| r.contains(x, y)) {
            return hit;
        }
        if self.crumb_box().contains(x, y) {
            return Hit::Empty;
        }
        Hit::None
    }

    // --- Painting ---------------------------------------------------------------

    /// Paints the bar at its place on `hdc`.
    pub fn paint(&mut self, hdc: HDC) {
        let colors = self.colors;
        let scale = self.dpi as f32 / 96.0;
        let bar_h = self.bar_h();
        let crumbs = self.crumbs();
        let boxed = self.crumb_box();
        let buttons = self.buttons();
        let labels: Vec<String> = segments(&self.location)
            .into_iter()
            .map(|s| s.label)
            .collect();
        let (s4, s5) = (self.s(4.0), self.s(5.0));
        let ui = self.s(12.0);
        let icon = self.s(11.0);
        let chevron_size = self.s(8.0);
        let disabled = colors.text.with_alpha(90);
        let enabled = |hit: Hit| match hit {
            Hit::Back => self.can_back,
            Hit::Forward => self.can_forward,
            Hit::Up => self.can_up,
            _ => true,
        };
        let states: Vec<bool> = buttons.iter().map(|(hit, _)| enabled(*hit)).collect();
        let hovered = self.hover;
        let editing = self.is_open();
        let filter = self.filter_box();
        let filter_focused = self.filter_focused;
        let (s6, s10, s20) = (self.s(6.0), self.s(10.0), self.s(20.0));
        let width = self.width;
        let _ = scale;

        let p = &mut self.painter;
        p.begin(width, bar_h as i32, colors.body);
        p.clear(colors.body);
        for ((hit, rect), on) in buttons.iter().zip(&states) {
            if *hit == hovered && *on {
                p.fill(*rect, s4, colors.hover);
            }
            let glyph = match hit {
                Hit::Sidebar => "\u{E8A0}",
                Hit::SecondPane => "\u{E8A1}",
                Hit::Back => "\u{E72B}",
                Hit::Forward => "\u{E72A}",
                _ => "\u{E74A}",
            };
            p.text(
                *rect,
                glyph,
                Font::Icon,
                icon,
                if *on { colors.text } else { disabled },
                Align::Center,
            );
        }
        p.fill(boxed, s5, colors.border);
        p.fill(
            Rect::new(boxed.x + 1.0, boxed.y + 1.0, boxed.w - 2.0, boxed.h - 2.0),
            s5 - 1.0,
            colors.field,
        );
        // The filter box: a field with a magnifier, lit when it has the focus.
        if filter.w > 0.0 {
            let edge = if filter_focused {
                colors.accent
            } else {
                colors.border
            };
            p.fill(filter, s5, edge);
            p.fill(
                Rect::new(
                    filter.x + 1.0,
                    filter.y + 1.0,
                    filter.w - 2.0,
                    filter.h - 2.0,
                ),
                s5 - 1.0,
                colors.field,
            );
            p.text(
                Rect::new(filter.x + s6, filter.y, s20, filter.h),
                "\u{E71C}",
                Font::Icon,
                s10,
                colors.dim,
                Align::Center,
            );
        }
        if !editing {
            for (hit, rect) in &crumbs {
                if *hit == hovered {
                    p.fill(*rect, s4, colors.hover);
                }
                match hit {
                    Hit::Overflow => {
                        p.text(*rect, "\u{00AB}", Font::Ui, ui, colors.text, Align::Center)
                    }
                    Hit::Segment(i) => {
                        p.text(*rect, &labels[*i], Font::Ui, ui, colors.text, Align::Center)
                    }
                    Hit::Chevron(_) => p.text(
                        *rect,
                        "\u{E76C}",
                        Font::Icon,
                        chevron_size,
                        colors.text,
                        Align::Center,
                    ),
                    _ => {}
                }
            }
        }
        p.end_at(hdc, 0, self.top);
    }

    // --- Mouse ------------------------------------------------------------------

    fn track(&mut self) {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.parent,
            dwHoverTime: 0,
        };
        // SAFETY: a valid structure for our own window.
        let _ = unsafe { TrackMouseEvent(&mut event) };
        self.tracking = true;
    }

    /// The pointer moved over the client area at (`x`, `y`).
    pub fn mouse_move(&mut self, x: i32, y: i32) {
        if !self.tracking {
            self.track();
        }
        let hit = self.hit(x as f32, (y - self.top) as f32);
        if hit != self.hover {
            self.hover = hit;
            self.invalidate();
        }
    }

    /// `WM_MOUSELEAVE` of the client area.
    pub fn mouse_leave(&mut self) {
        self.tracking = false;
        if self.hover != Hit::None {
            self.hover = Hit::None;
            self.invalidate();
        }
    }

    /// A click at (`x`, `y`) of the client area.
    pub fn click(&mut self, x: i32, y: i32) -> Option<Event> {
        let hit = self.hit(x as f32, (y - self.top) as f32);
        match hit {
            Hit::Sidebar => Some(Event::Sidebar),
            Hit::SecondPane => Some(Event::SecondPane),
            Hit::Back => Some(Event::Back),
            Hit::Forward => Some(Event::Forward),
            Hit::Up => Some(Event::Up),
            Hit::Segment(i) => segments(&self.location)
                .get(i)
                .map(|s| Event::GoTo(s.path.clone())),
            Hit::Chevron(i) => {
                if let Some(segment) = segments(&self.location).get(i) {
                    let text = format!("{}\\", segment.path.trim_end_matches('\\'));
                    self.open_box(&text);
                }
                None
            }
            Hit::Overflow => self.overflow_menu(),
            Hit::Empty => {
                self.open_from_location();
                None
            }
            Hit::None => None,
        }
    }

    /// A middle click at (`x`, `y`) of the client area: a segment opens in a
    /// background tab, as in the sidebar.
    pub fn middle_up(&mut self, x: i32, y: i32) -> Option<Event> {
        match self.hit(x as f32, (y - self.top) as f32) {
            Hit::Segment(i) => segments(&self.location)
                .get(i)
                .map(|s| Event::OpenInTab(s.path.clone())),
            _ => None,
        }
    }

    /// A right click at (`x`, `y`) of the client area: a segment's menu.
    pub fn right_up(&mut self, x: i32, y: i32) -> Option<Event> {
        let Hit::Segment(i) = self.hit(x as f32, (y - self.top) as f32) else {
            return None;
        };
        let segment = segments(&self.location).into_iter().nth(i)?;
        let mut at = POINT { x, y };
        // SAFETY: converts for our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut at) };
        Some(Event::Menu(segment.path, (at.x, at.y)))
    }

    /// The folded segments, as a small menu.
    fn overflow_menu(&mut self) -> Option<Event> {
        let first = self
            .crumbs()
            .iter()
            .find_map(|(hit, _)| match hit {
                Hit::Segment(i) => Some(*i),
                _ => None,
            })
            .unwrap_or(0);
        let all = segments(&self.location);
        let menu = PopupMenu::new().ok()?;
        for (index, segment) in all.iter().enumerate().take(first) {
            let _ = menu.add_item(index as u32 + 1, &segment.path);
        }
        let mut at = POINT {
            x: self.crumb_box().x as i32,
            y: self.top + self.bar_h() as i32,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut at) };
        let id = menu.track_below(self.parent, at)?;
        all.get(id as usize - 1)
            .map(|segment| Event::GoTo(segment.path.clone()))
    }

    // --- The filter box (slice 10) --------------------------------------------

    /// `Ctrl+F`: the focus goes to the filter box, its text selected. False if
    /// the bar is too narrow to have one.
    pub fn focus_filter(&mut self) -> bool {
        if self.filter_width() <= 0.0 {
            return false;
        }
        // SAFETY: our own child.
        unsafe {
            let _ = SetFocus(Some(self.filter));
            SendMessageW(self.filter, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        true
    }

    /// What is typed in the filter box.
    pub fn filter_text(&self) -> String {
        text_of(self.filter)
    }

    /// The filter box shows `text` (a tab brought its own, a folder dropped
    /// the filter). Nothing happens if it already does.
    pub fn set_filter_text(&mut self, text: &str) {
        if self.filter_text() == text {
            return;
        }
        let wide_text = wide(text);
        // SAFETY: our own child; a NUL-terminated text.
        let _ = unsafe { SetWindowTextW(self.filter, PCWSTR(wide_text.as_ptr())) };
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
        if let Some(popup) = &self.popup {
            popup
                .rows
                .borrow_mut()
                .scroll(if delta > 0 { -3 } else { 3 });
            popup.repaint();
        }
    }

    // --- Quick jump (slice 9) -----------------------------------------------------

    /// Opens quick jump over `items` (the box takes the go-to box's place):
    /// the first rows are shown for an empty query.
    /// `words`: a picker's own (the cue in the empty box, the header over
    /// the rows), instead of quick jump's.
    pub fn open_jump(
        &mut self,
        items: Vec<JumpItem>,
        settings: QuickJump,
        words: Option<(&str, &str)>,
    ) {
        self.session += 1;
        self.go = None;
        self.pending_check = None;
        let mut jump = Jump::new(items);
        let hits = jump.search("", settings.max);
        self.jump = Some(JumpBox {
            jump,
            query: String::new(),
            hits,
            selected: 0,
            max: settings.max,
            header: words.map(|(_, header)| header.to_string()),
        });
        let cue = wide(words.map_or("Jump to a tab, a folder, a favourite…", |(cue, _)| cue));
        // SAFETY: our own child; a NUL-terminated text that outlives the call.
        unsafe {
            let _ = ShowWindow(self.edit, SW_SHOW);
            let _ = SetFocus(Some(self.edit));
            SendMessageW(
                self.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
        }
        self.set_text("");
        self.update_jump_popup(true);
        self.invalidate();
    }

    /// What quick jump chose (and whether Alt was held), once.
    pub fn take_choice(&mut self) -> Option<(JumpItem, bool)> {
        self.chosen.take()
    }

    /// What the open suggestions draw may have changed (an icon arrived).
    pub fn repaint_popup(&self) {
        if let Some(popup) = &self.popup {
            popup.repaint();
        }
    }

    /// The glyph a row of `source` has when nothing else draws it.
    fn source_glyph(source: Source) -> &'static str {
        match source {
            Source::Tab => "\u{E8B7}",
            Source::Favourite => "\u{E734}",
            Source::Shelf => "\u{E838}",
            Source::Recent => "\u{E823}",
            Source::Drive => "\u{EDA2}",
            Source::ClosedTab | Source::ClosedWindow => "\u{E7A7}",
            Source::Session => "\u{E81C}",
        }
    }

    fn update_jump_popup(&mut self, reset_scroll: bool) {
        let boxed = self.crumb_box();
        let dark = self.colors.dark;
        let (Some(jump), Some(popup)) = (&self.jump, &self.popup) else {
            return;
        };
        {
            let mut rows = popup.rows.borrow_mut();
            rows.dpi = self.dpi;
            rows.dark = dark;
            rows.style = crate::ui::looks::folder_icons().jump;
            rows.rows = jump
                .hits
                .iter()
                .map(|hit| {
                    let item = &jump.jump.items()[hit.item];
                    // A closed window's and a session's `folder` is a
                    // summary, not one.
                    let folder = !matches!(item.source, Source::ClosedWindow | Source::Session);
                    Row {
                        name: item.name.clone(),
                        glyph: Self::source_glyph(item.source).to_string(),
                        folder: folder.then(|| item.folder.clone()),
                        detail: item.folder.clone(),
                        tag: item.source.tag().to_string(),
                        marks: hit.name_positions.clone(),
                        ..Row::default()
                    }
                })
                .collect();
            rows.selected = (!jump.hits.is_empty()).then_some(jump.selected);
            if reset_scroll {
                rows.top = 0;
            }
            rows.follow_selection();
            rows.header = if jump.hits.is_empty() {
                "No match".to_string()
            } else {
                let recent = jump
                    .hits
                    .get(jump.selected)
                    .is_some_and(|hit| jump.jump.items()[hit.item].source == Source::Recent);
                if let Some(header) = &jump.header {
                    header.clone()
                } else if recent {
                    "Jump to   ·   Enter: go   ·   Shift+Del: remove from recent".to_string()
                } else {
                    "Jump to   ·   Enter: go   ·   Alt+Enter: in a new tab".to_string()
                }
            };
        }
        let mut origin = POINT {
            x: boxed.x as i32,
            y: self.top + (boxed.y + boxed.h) as i32 + 2,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut origin) };
        popup.show(
            origin.x,
            origin.y,
            (boxed.w as i32).min(self.s(760.0) as i32),
        );
    }

    /// The box's text changed while jumping: the rows are searched again.
    fn retype_jump(&mut self) {
        let text = self.box_text();
        if let Some(jump) = &mut self.jump
            && jump.query != text
        {
            jump.hits = jump.jump.search(&text, jump.max);
            jump.query = text;
            jump.selected = 0;
        }
        self.update_jump_popup(true);
    }

    fn step_jump(&mut self, step: isize) {
        if let Some(jump) = &mut self.jump
            && !jump.hits.is_empty()
        {
            jump.selected = jump
                .selected
                .saturating_add_signed(step)
                .min(jump.hits.len() - 1);
        }
        self.update_jump_popup(false);
    }

    /// Enter (or a click on a row): the selected row is chosen, the box
    /// closes and the window is told. Nothing selected: the box stays.
    fn confirm_jump(&mut self, alt: bool) {
        let Some(jump) = &self.jump else { return };
        let Some(hit) = jump.hits.get(jump.selected) else {
            return;
        };
        self.chosen = Some((jump.jump.items()[hit.item].clone(), alt));
        self.close_box(false);
        // SAFETY: posting to our own window.
        let _ = unsafe { PostMessageW(Some(self.parent), WM_NAV_JUMP, WPARAM(0), LPARAM(0)) };
    }

    /// A key from the edit while jumping; whether it was handled here.
    fn on_jump_key(&mut self, key: usize, is_char: bool) -> bool {
        if is_char {
            // Tab, Enter and Esc are commands here, never text.
            return matches!(char::from_u32(key as u32), Some('\t' | '\r' | '\u{1b}'));
        }
        match key as u16 {
            k if k == VK_TAB.0 => {}
            k if k == VK_DOWN.0 => self.step_jump(1),
            k if k == VK_UP.0 => self.step_jump(-1),
            k if k == VK_NEXT.0 => self.step_jump(VISIBLE as isize),
            k if k == VK_PRIOR.0 => self.step_jump(-(VISIBLE as isize)),
            k if k == VK_RETURN.0 => self.confirm_jump(key_down(VK_MENU.0)),
            k if k == VK_ESCAPE.0 => self.close_box(true),
            // A recent folder taken away (as in a browser's address bar);
            // plain Delete stays the edit's.
            k if k == VK_DELETE.0 && key_down(VK_SHIFT.0) => return self.forget_jump_row(),
            _ => return false,
        }
        true
    }

    /// `Shift+Delete` on a recent folder's row: it leaves the recent folders
    /// (every window's) and the box. Whether that was such a row.
    fn forget_jump_row(&mut self) -> bool {
        let Some(jump) = &mut self.jump else {
            return false;
        };
        let Some(hit) = jump.hits.get(jump.selected) else {
            return false;
        };
        let item = hit.item;
        if jump.jump.items()[item].source != Source::Recent {
            return false;
        }
        let Some(removed) = jump.jump.remove(item) else {
            return false;
        };
        crate::ui::toplevel::forget_recent(&removed.folder);
        jump.hits = jump.jump.search(&jump.query, jump.max);
        jump.selected = jump.selected.min(jump.hits.len().saturating_sub(1));
        self.update_jump_popup(false);
        true
    }

    // --- The go-to box --------------------------------------------------------

    /// Opens the box on the tab's folder.
    pub fn open_from_location(&mut self) {
        // The start page has no path: the box opens empty.
        if y_plore::model::is_start(&self.location) {
            self.open_box("");
            return;
        }
        let text = format!("{}\\", self.location.trim_end_matches('\\'));
        self.open_box(&text);
    }

    /// Opens the box on `text` (a folder ending with `\`).
    fn open_box(&mut self, text: &str) {
        self.session += 1;
        self.jump = None;
        self.go = Some(GoBox::new());
        self.pending_check = None;
        // SAFETY: our own child.
        unsafe {
            let _ = ShowWindow(self.edit, SW_SHOW);
            let _ = SetFocus(Some(self.edit));
            // No cue: the box shows the folder.
            SendMessageW(
                self.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(w!("").as_ptr() as isize)),
            );
        }
        self.set_text(text);
        self.retype(text);
        self.invalidate();
    }

    /// Closes the box; `refocus` gives the focus back to the list (not when
    /// the focus already went elsewhere).
    pub fn close_box(&mut self, refocus: bool) {
        let (was_go, was_jump) = (self.go.take().is_some(), self.jump.take().is_some());
        if !was_go && !was_jump {
            return;
        }
        self.pending_check = None;
        if let Some(popup) = &self.popup {
            popup.hide();
        }
        // SAFETY: our own children.
        unsafe {
            let _ = ShowWindow(self.edit, SW_HIDE);
            if refocus && !self.refocus.is_invalid() {
                let _ = SetFocus(Some(self.refocus));
            }
        }
        self.invalidate();
    }

    fn set_text(&self, text: &str) {
        let wide_text = wide(text);
        // SAFETY: our own child; a NUL-terminated text.
        unsafe {
            let _ = SetWindowTextW(self.edit, PCWSTR(wide_text.as_ptr()));
            let length = GetWindowTextLengthW(self.edit) as usize;
            SendMessageW(
                self.edit,
                EM_SETSEL,
                Some(WPARAM(length)),
                Some(LPARAM(length as isize)),
            );
        }
    }

    fn box_text(&self) -> String {
        text_of(self.edit)
    }

    /// `text` is the box's text, now to be taken as typed: filter, and list
    /// its folder if that is new.
    fn retype(&mut self, text: &str) {
        let current = self.location.clone();
        let Some(go) = &mut self.go else { return };
        if let Some(base) = go.type_text(text, &current) {
            self.spawn(Job::List(base));
        }
        self.update_popup(true);
    }

    /// The edit notified a change (posted as [`WM_NAV_CHANGED`]).
    pub fn on_changed(&mut self) {
        if self.jump.is_some() {
            self.retype_jump();
            return;
        }
        let text = self.box_text();
        if self.go.as_ref().is_some_and(|go| go.shown() != text) {
            self.retype(&text);
        }
    }

    fn update_popup(&mut self, reset_scroll: bool) {
        let boxed = self.crumb_box();
        let dark = self.colors.dark;
        let (Some(go), Some(popup)) = (&self.go, &self.popup) else {
            return;
        };
        {
            let mut rows = popup.rows.borrow_mut();
            rows.dpi = self.dpi;
            rows.dark = dark;
            rows.style = crate::ui::looks::folder_icons().path_bar;
            let base = go.base();
            rows.rows = go
                .rows()
                .into_iter()
                .map(|(name, hidden)| Row {
                    name: name.to_string(),
                    hidden,
                    folder: Some(y_plore::model::join(base, name)),
                    ..Row::default()
                })
                .collect();
            rows.selected = go.selected();
            if reset_scroll {
                rows.top = 0;
            }
            rows.follow_selection();
            rows.header = go.header();
        }
        let mut origin = POINT {
            x: boxed.x as i32,
            y: self.top + (boxed.y + boxed.h) as i32 + 2,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut origin) };
        popup.show(
            origin.x,
            origin.y,
            (boxed.w as i32).min(self.s(520.0) as i32),
        );
    }

    /// A click on a suggestion goes into that folder.
    pub fn on_pick(&mut self, row: usize) {
        if let Some(jump) = &mut self.jump {
            jump.selected = row.min(jump.hits.len().saturating_sub(1));
            self.confirm_jump(false);
            return;
        }
        if let Some(text) = self.go.as_ref().and_then(|go| go.accept(Some(row))) {
            self.set_text(&text);
            self.retype(&text);
            // SAFETY: our own child.
            let _ = unsafe { SetFocus(Some(self.edit)) };
        }
    }

    fn step(&mut self, step: isize) {
        let Some(go) = &mut self.go else { return };
        if let Some(text) = go.select(step) {
            self.set_text(&text);
        }
        self.update_popup(false);
    }

    fn accept(&mut self) -> bool {
        let Some(text) = self.go.as_ref().and_then(|go| go.accept(None)) else {
            return false;
        };
        self.set_text(&text);
        self.retype(&text);
        true
    }

    fn drop_selection(&mut self) {
        let Some(go) = &mut self.go else { return };
        let text = go.drop_selection();
        self.set_text(&text);
        self.update_popup(false);
    }

    fn tab(&mut self, back: bool) {
        let Some(go) = &mut self.go else { return };
        match go.tab(back) {
            TabAction::Nothing => {}
            TabAction::Show(text) => {
                self.set_text(&text);
                self.update_popup(false);
            }
            TabAction::Complete(text) => {
                self.set_text(&text);
                self.retype(&text);
            }
        }
    }

    /// Enter: ask a worker whether the target is a folder; the answer comes
    /// back as [`WM_NAV_RESULT`].
    fn confirm(&mut self) {
        let text = self.box_text();
        let Some(go) = &self.go else { return };
        let target = go.target(&text, &self.location);
        self.pending_check = Some(target.clone());
        self.spawn(Job::Check(target));
    }

    /// A key from the box ([`WM_NAV_KEY`]); whether it was handled here.
    pub fn on_key(&mut self, key: usize, is_char: bool) -> bool {
        if self.jump.is_some() {
            return self.on_jump_key(key, is_char);
        }
        let Some(go) = &self.go else { return false };
        let selected = go.is_selected();
        if is_char {
            // Space is never a command: folder names contain spaces.
            return match char::from_u32(key as u32) {
                Some('\t' | '\r' | '\u{1b}') => true,
                Some('\\' | '/') if selected => self.accept(),
                _ => false,
            };
        }
        // Alt with a key is not the box's (Alt+Enter is quick jump's).
        if key_down(VK_MENU.0) {
            return false;
        }
        let shift = key_down(VK_SHIFT.0);
        match key as u16 {
            k if k == VK_TAB.0 => self.tab(shift),
            k if k == VK_DOWN.0 => self.step(1),
            k if k == VK_UP.0 => self.step(-1),
            k if k == VK_NEXT.0 => self.step(VISIBLE as isize),
            k if k == VK_PRIOR.0 => self.step(-(VISIBLE as isize)),
            k if k == VK_RIGHT.0 && selected => {
                self.accept();
            }
            k if k == VK_RETURN.0 => self.confirm(),
            k if k == VK_ESCAPE.0 => {
                if selected {
                    self.drop_selection();
                } else {
                    self.close_box(true);
                }
            }
            // Ctrl+Backspace goes up a folder, keeping the `\` it lands on.
            // Backspace is a character: on a selected suggestion the
            // suggestion first becomes the typed text.
            k if k == VK_BACK.0 => {
                let ctrl = key_down(VK_CONTROL.0);
                if !ctrl && !selected {
                    return false;
                }
                let mut text = self.box_text();
                let new = if ctrl {
                    let unified = text.replace('/', "\\");
                    match complete::parent(&unified) {
                        Some(parent) => parent,
                        // A root: nowhere to go. Text with no `\` at all goes.
                        None if !unified.contains('\\') => String::new(),
                        None => return true,
                    }
                } else {
                    text.pop();
                    text
                };
                self.set_text(&new);
                self.retype(&new);
            }
            _ => return false,
        }
        true
    }
}

/// The text of the edit `edit`.
fn text_of(edit: HWND) -> String {
    // SAFETY: one of our own children.
    let length = unsafe { GetWindowTextLengthW(edit) } as usize;
    let mut buffer = vec![0u16; length + 1];
    // SAFETY: a buffer of the right size.
    let copied = unsafe { GetWindowTextW(edit, &mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..copied])
}

impl Drop for NavBar {
    fn drop(&mut self) {
        // SAFETY: GDI objects of ours, no longer selected anywhere.
        unsafe {
            let _ = DeleteObject(self.font.into());
            if !self.field_brush.is_invalid() {
                let _ = DeleteObject(self.field_brush.into());
            }
        }
    }
}

/// The go-to box's subclass: hands the keys of the completion to the window.
unsafe extern "system" fn edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    let parent = HWND(parent as _);
    if msg == WM_KEYDOWN || msg == WM_CHAR || msg == WM_SYSKEYDOWN {
        let is_char = LPARAM(isize::from(msg == WM_CHAR));
        // SAFETY: sent to our own top-level window, same thread.
        let handled = unsafe { SendMessageW(parent, WM_NAV_KEY, Some(wparam), Some(is_char)) };
        if handled.0 != 0 {
            return LRESULT(0);
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// The filter box's subclass: Esc, Enter, Down and Tab are the window's to
/// decide on (it clears the text or gives the focus back to the list), and
/// are never typed.
unsafe extern "system" fn filter_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        let key = wparam.0 as u16;
        if key == VK_ESCAPE.0 || key == VK_RETURN.0 || key == VK_DOWN.0 || key == VK_TAB.0 {
            // SAFETY: posted to our own top-level window.
            let _ =
                unsafe { PostMessageW(Some(HWND(parent as _)), WM_FILTER_KEY, wparam, LPARAM(0)) };
            return LRESULT(0);
        }
    }
    if msg == WM_CHAR && matches!(wparam.0, 0x09 | 0x0D | 0x1B) {
        return LRESULT(0);
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
