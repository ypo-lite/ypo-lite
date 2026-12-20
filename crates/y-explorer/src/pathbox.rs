//! "Type a path": the go-to box of a toolbar, an edit control that takes the
//! breadcrumb's place with the terminal-style completion of [`GoBox`] and the
//! suggestions of [`crate::suggest`] under it. The bar, what opens the box and
//! where its answer leads are the application's.
//!
//! The owner window passes on what the box says: its `WM_COMMAND`
//! (`EN_CHANGE`, to be posted back as [`WM_NAV_CHANGED`], as it also arrives
//! while the text is set; `EN_KILLFOCUS`, to close), [`WM_NAV_KEY`]
//! ([`PathBox::on_key`]), [`WM_NAV_PICK`](crate::suggest::WM_NAV_PICK)
//! ([`PathBox::pick`]), [`WM_NAV_RESULT`] ([`PathBox::on_result`]) and
//! `WM_CTLCOLOREDIT` ([`PathBox::ctl_color`]).
//!
//! The UI thread never reads a folder: the subfolders to suggest and the
//! check that Enter's target is a folder run on short-lived threads that post
//! their result back (`worker.rs`).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, SetWindowTheme};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    ES_AUTOHSCROLL, GetWindowTextLengthW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageW, SetWindowPos, WINDOW_STYLE, WM_CHAR, WM_KEYDOWN, WM_SETFONT, WM_SYSKEYDOWN,
    WM_THEMECHANGED,
};
use windows::core::{PCWSTR, Result, w};
use y_core::frame::Palette;

use crate::controls::dark::UxDark;
use crate::controls::paint::{Rect, colorref};
use crate::controls::text::{message_font, wide};
use crate::look::looks;
use crate::suggest::{Colors, LookFor, Popup, Row, VISIBLE};
use crate::tab::complete::{self, Folder};
use crate::tab::gobox::{GoBox, TabAction};
use crate::tab::is_start;
pub use crate::win_msgs::{WM_NAV_CHANGED, WM_NAV_KEY, WM_NAV_RESULT};

mod worker;

use worker::Job;

/// The widest the go-to box's suggestions are, at 96 DPI.
const SUGGESTIONS: f32 = 520.0;

/// What a key from the box came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Not the box's: the edit control does its own.
    Ignored,
    Handled,
    /// Handled, and the box is to be closed.
    Close,
}

/// Enter's target turned out to be a folder.
pub struct Answer {
    pub path: String,
    /// What the box listed on the way there, for a folder tree's cache.
    pub listings: Vec<(String, Vec<Folder>)>,
}

pub struct PathBox {
    parent: HWND,
    edit: HWND,
    font: HFONT,
    brush: HBRUSH,
    colors: Palette,
    dpi: u32,
    popup: Option<Popup>,
    /// The field the box is in, in the owner's client pixels.
    field: Rect,
    go: Option<GoBox>,
    /// The folder of the tab, or the start page's location.
    location: String,
    /// Counts the box's openings: a late result of an older one is ignored.
    session: u64,
    pending_check: Option<String>,
}

impl PathBox {
    /// A hidden box, child of `parent`, whose notifications carry `id`;
    /// `look_for` gives a suggested folder its look.
    ///
    /// # Errors
    ///
    /// The control cannot be made.
    pub fn new(
        parent: HWND,
        id: i32,
        dpi: u32,
        colors: Palette,
        look_for: LookFor,
    ) -> Result<Self> {
        let edit = y_core::window::Control::child(w!("EDIT"), parent)
            .style(WINDOW_STYLE(ES_AUTOHSCROLL as u32))
            .id(id as isize)
            .create()?;
        // SAFETY: our own child and a procedure that outlives it.
        let _ = unsafe { SetWindowSubclass(edit, Some(subclass), 1, parent.0 as usize) };
        let path_box = Self {
            parent,
            edit,
            font: message_font(dpi),
            // SAFETY: a brush of ours, deleted on drop.
            brush: unsafe { CreateSolidBrush(colorref(colors.field)) },
            colors,
            dpi,
            popup: Popup::create(parent, look_for).ok(),
            field: Rect::new(0.0, 0.0, 0.0, 0.0),
            go: None,
            location: String::new(),
            session: 0,
            pending_check: None,
        };
        path_box.send_font();
        path_box.colour_popup();
        Ok(path_box)
    }

    fn send_font(&self) {
        // SAFETY: our own child; the font outlives its use.
        unsafe {
            SendMessageW(
                self.edit,
                WM_SETFONT,
                Some(WPARAM(self.font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    fn s(&self, value: f32) -> f32 {
        value * self.dpi as f32 / 96.0
    }

    /// The control, to tell its notifications from another's.
    #[must_use]
    pub fn edit(&self) -> HWND {
        self.edit
    }

    /// Whether the go-to box is open (not what [`show_bare`](Self::show_bare)
    /// shows).
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.go.is_some()
    }

    /// Puts the edit inside `field` (the owner's client pixels); the
    /// suggestions go under it.
    pub fn place(&mut self, field: Rect) {
        self.field = field;
        let height = self.s(20.0);
        // SAFETY: our own child.
        let _ = unsafe {
            SetWindowPos(
                self.edit,
                None,
                (field.x + self.s(8.0)) as i32,
                (field.y + (field.h - height) / 2.0) as i32,
                (field.w - self.s(16.0)) as i32,
                height as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }

    /// The folder relative names are taken from and [`open`](Self::open)
    /// shows: the tab's, or the start page's location.
    pub fn set_location(&mut self, location: &str) {
        if self.location != location {
            self.location = location.to_string();
        }
    }

    #[must_use]
    pub fn location(&self) -> &str {
        &self.location
    }

    /// The folder a name typed in the box is taken from: the tab's, or the
    /// home folder on the start page, which is none.
    fn typed_from(&self) -> String {
        if is_start(&self.location) {
            std::env::var("USERPROFILE").unwrap_or_default()
        } else {
            self.location.clone()
        }
    }

    /// Opens the box on the location; empty on the start page, which has no
    /// path.
    pub fn open(&mut self) {
        if is_start(&self.location) {
            self.open_at("");
            return;
        }
        let text = format!("{}\\", self.location.trim_end_matches('\\'));
        self.open_at(&text);
    }

    /// Opens the box on `text` (a folder ending with `\`).
    pub fn open_at(&mut self, text: &str) {
        // No cue: the box shows the folder.
        self.show_bare("");
        self.go = Some(GoBox::new());
        self.set_text(text);
        self.retype(text);
    }

    /// Shows the empty edit with `cue` in it and gives it the keys, without
    /// completion: for an application's own search in the same box.
    pub fn show_bare(&mut self, cue: &str) {
        self.session += 1;
        self.go = None;
        self.pending_check = None;
        let cue = wide(cue);
        y_core::window::show(self.edit, SW_SHOW);
        y_core::window::focus(self.edit);
        // SAFETY: our own child; a NUL-terminated text that outlives the call.
        unsafe {
            SendMessageW(
                self.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
        }
        self.set_text("");
    }

    /// Hides the box and its suggestions. Where the keys go is the owner's.
    pub fn close(&mut self) {
        self.go = None;
        self.pending_check = None;
        if let Some(popup) = &self.popup {
            popup.hide();
        }
        y_core::window::show(self.edit, SW_HIDE);
    }

    /// Puts `text` in the box, the caret at its end.
    pub fn set_text(&self, text: &str) {
        y_core::window::set_text(self.edit, text);
        // SAFETY: our own child.
        unsafe {
            let length = GetWindowTextLengthW(self.edit) as usize;
            SendMessageW(
                self.edit,
                EM_SETSEL,
                Some(WPARAM(length)),
                Some(LPARAM(length as isize)),
            );
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        y_core::window::text(self.edit)
    }

    /// The suggestions' popup, if it could be made.
    #[must_use]
    pub fn popup(&self) -> Option<&Popup> {
        self.popup.as_ref()
    }

    /// Shows the popup with its rows under the field, no wider than `widest`
    /// (at 96 DPI).
    pub fn show_popup(&self, widest: f32) {
        let Some(popup) = &self.popup else { return };
        let mut origin = POINT {
            x: self.field.x as i32,
            y: (self.field.y + self.field.h) as i32 + 2,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut origin) };
        popup.show(
            origin.x,
            origin.y,
            (self.field.w as i32).min(self.s(widest) as i32),
        );
    }

    /// `text` is the box's text, now to be taken as typed: filter, and list
    /// its folder if that is new.
    fn retype(&mut self, text: &str) {
        let current = self.typed_from();
        let Some(go) = &mut self.go else { return };
        if let Some(base) = go.type_text(text, &current) {
            self.spawn(Job::List(base));
        }
        self.update_popup(true);
    }

    /// The edit notified a change ([`WM_NAV_CHANGED`]).
    pub fn changed(&mut self) {
        let text = self.text();
        if self.go.as_ref().is_some_and(|go| go.shown() != text) {
            self.retype(&text);
        }
    }

    fn update_popup(&mut self, reset_scroll: bool) {
        let (Some(go), Some(popup)) = (&self.go, &self.popup) else {
            return;
        };
        {
            let mut rows = popup.rows.borrow_mut();
            rows.dpi = self.dpi;
            rows.dark = self.colors.dark;
            rows.style = looks::folder_icons().path_bar;
            let base = go.base();
            rows.rows = go
                .rows()
                .into_iter()
                .map(|(name, hidden)| Row {
                    name: name.to_string(),
                    hidden,
                    folder: Some(crate::tab::join(base, name)),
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
        self.show_popup(SUGGESTIONS);
    }

    /// A click on a suggestion goes into that folder.
    pub fn pick(&mut self, row: usize) {
        if let Some(text) = self.go.as_ref().and_then(|go| go.accept(Some(row))) {
            self.set_text(&text);
            self.retype(&text);
            y_core::window::focus(self.edit);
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
    fn confirm(&mut self) -> Reply {
        let text = self.text();
        // Nothing typed on the start page: there is nowhere to go.
        if text.trim().is_empty() && is_start(&self.location) {
            return Reply::Close;
        }
        let from = self.typed_from();
        let Some(go) = &self.go else {
            return Reply::Ignored;
        };
        let target = go.target(&text, &from);
        self.pending_check = Some(target.clone());
        self.spawn(Job::Check(target));
        Reply::Handled
    }

    /// A key from the box ([`WM_NAV_KEY`]; `is_char` for `WM_CHAR`).
    pub fn on_key(&mut self, key: usize, is_char: bool) -> Reply {
        let Some(go) = &self.go else {
            return Reply::Ignored;
        };
        let selected = go.is_selected();
        if is_char {
            // Space is never a command: folder names contain spaces.
            let taken = match char::from_u32(key as u32) {
                Some('\t' | '\r' | '\u{1b}') => true,
                Some('\\' | '/') if selected => self.accept(),
                _ => false,
            };
            return if taken {
                Reply::Handled
            } else {
                Reply::Ignored
            };
        }
        // Alt with a key is not the box's.
        if key_down(VK_MENU.0) {
            return Reply::Ignored;
        }
        match key as u16 {
            k if k == VK_TAB.0 => self.tab(key_down(VK_SHIFT.0)),
            k if k == VK_DOWN.0 => self.step(1),
            k if k == VK_UP.0 => self.step(-1),
            k if k == VK_NEXT.0 => self.step(VISIBLE as isize),
            k if k == VK_PRIOR.0 => self.step(-(VISIBLE as isize)),
            k if k == VK_RIGHT.0 && selected => {
                self.accept();
            }
            k if k == VK_RETURN.0 => return self.confirm(),
            k if k == VK_ESCAPE.0 => {
                if !selected {
                    return Reply::Close;
                }
                self.drop_selection();
            }
            // Ctrl+Backspace goes up a folder, keeping the `\` it lands on.
            // Backspace is a character: on a selected suggestion the
            // suggestion first becomes the typed text.
            k if k == VK_BACK.0 => {
                let ctrl = key_down(VK_CONTROL.0);
                if !ctrl && !selected {
                    return Reply::Ignored;
                }
                let mut text = self.text();
                let new = if ctrl {
                    let unified = text.replace('/', "\\");
                    match complete::parent(&unified) {
                        Some(parent) => parent,
                        // A root: nowhere to go. Text with no `\` at all goes.
                        None if !unified.contains('\\') => String::new(),
                        None => return Reply::Handled,
                    }
                } else {
                    text.pop();
                    text
                };
                self.set_text(&new);
                self.retype(&new);
            }
            _ => return Reply::Ignored,
        }
        Reply::Handled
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

    pub fn set_dpi(&mut self, dpi: u32) {
        if dpi == self.dpi {
            return;
        }
        self.dpi = dpi;
        let old = std::mem::replace(&mut self.font, message_font(dpi));
        self.send_font();
        // SAFETY: a font of ours, no longer selected anywhere.
        let _ = unsafe { DeleteObject(old.into()) };
    }

    /// The dark or light look: the edit's theme and colours, the popup's.
    pub fn set_theme(&mut self, ux: &UxDark, dark: bool, colors: Palette) {
        self.colors = colors;
        ux.allow_for_window(self.edit, dark);
        let name = wide("DarkMode_CFD");
        let name = if dark {
            PCWSTR(name.as_ptr())
        } else {
            PCWSTR::null()
        };
        // SAFETY: our own child and objects; the name is NUL-terminated.
        unsafe {
            let _ = SetWindowTheme(self.edit, name, PCWSTR::null());
            SendMessageW(self.edit, WM_THEMECHANGED, None, None);
            let _ = DeleteObject(self.brush.into());
            self.brush = CreateSolidBrush(colorref(colors.field));
        }
        self.colour_popup();
    }

    fn colour_popup(&self) {
        let colors = self.colors;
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
    }

    /// `WM_CTLCOLOREDIT` for the box: our colours, whatever the theme does.
    #[must_use]
    pub fn ctl_color(&self, hdc: HDC) -> LRESULT {
        // SAFETY: the DC the edit control is painting with.
        unsafe {
            SetTextColor(hdc, colorref(self.colors.text));
            SetBkColor(hdc, colorref(self.colors.field));
        }
        LRESULT(self.brush.0 as isize)
    }
}

impl Drop for PathBox {
    fn drop(&mut self) {
        // SAFETY: GDI objects of ours; the edit goes with its parent.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.brush.into());
        }
    }
}

fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// Hands the keys of the completion to the owner.
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN || msg == WM_CHAR || msg == WM_SYSKEYDOWN {
        let is_char = LPARAM(isize::from(msg == WM_CHAR));
        // SAFETY: sent to our own top-level window, same thread.
        let handled =
            unsafe { SendMessageW(HWND(parent as _), WM_NAV_KEY, Some(wparam), Some(is_char)) };
        if handled.0 != 0 {
            return LRESULT(0);
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
