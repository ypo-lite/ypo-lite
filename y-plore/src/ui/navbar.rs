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
//!
//! Files: `paint.rs` (the parts' places and painting), `mouse.rs`, `gobox.rs`
//! (the go-to box), `jump.rs` (quick jump's popup), `crumbs.rs`,
//! `shortcut.rs`, `worker.rs`.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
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
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba, colorref};

mod crumbs;
mod gobox;
mod jump;
mod mouse;
mod paint;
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
