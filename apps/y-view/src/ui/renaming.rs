//! F2: a box over the name of a cell of the grid, or at the foot of the
//! picture, where the new name is typed. Its keys, the rules of a name and
//! the tip that refuses one are y-explorer's, as in y-plore.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, ES_AUTOHSCROLL, ES_CENTER, HWND_TOP, SW_HIDE, SWP_SHOWWINDOW, SendMessageW,
    SetWindowPos, WINDOW_STYLE, WM_COMMAND, WM_CTLCOLOREDIT, WM_LBUTTONDOWN, WM_MOUSEWHEEL,
    WM_SETFONT, WM_SIZE, WS_BORDER,
};
use windows::core::w;
use y_core::{font, window};
use y_explorer::controls::paint::colorref;
use y_explorer::list::name_box::{self, WM_RENAME_KEY};
use y_explorer::tab::names::{self, NameError};

use super::messages::RENAME_ID;
use super::paint;
use super::window::App;

const EN_KILLFOCUS: u16 = 0x0200;
const ESCAPE: u32 = 0x1B;
const TAB: u32 = 0x09;
const ENTER: u32 = 0x0D;
/// Sizes at 96 DPI: the box's height, and its width under a picture.
const HEIGHT: i32 = 24;
const WIDTH: i32 = 420;

pub(super) struct Renaming {
    edit: HWND,
    file: PathBuf,
    font: HFONT,
    brush: HBRUSH,
}

impl Drop for Renaming {
    fn drop(&mut self) {
        // Gone from sight now; destroyed once this message is over, as it may
        // be the box's own.
        window::show(self.edit, SW_HIDE);
        let (edit, font) = (self.edit.0 as isize, self.font.0 as isize);
        window::defer(move || {
            // SAFETY: our own child and its font, used by it alone.
            unsafe {
                let _ = DestroyWindow(HWND(edit as _));
                let _ = DeleteObject(HFONT(font as _).into());
            }
        });
        // SAFETY: a brush of ours, selected nowhere between paints.
        let _ = unsafe { DeleteObject(self.brush.into()) };
    }
}

impl App {
    /// Where the box goes for the current entry.
    fn rename_area(&mut self, hwnd: HWND) -> RECT {
        let dpi = window::dpi(hwnd);
        let height = font::scale(HEIGHT, dpi);
        // On the grid, the line of the name at the foot of its cell.
        if let Some((left, top, right, bottom)) = self.current_cell(hwnd) {
            let (side, under) = (self.side_width(hwnd), self.top());
            return RECT {
                left: left + side,
                // Not above the cell, however small the grid's.
                top: (bottom - height).max(top) + under,
                right: right + side,
                bottom: bottom + under,
            };
        }
        let (width, client) = window::client_size(hwnd);
        let bottom = client - paint::status_height(hwnd, self.bar()) - height;
        let wide = font::scale(WIDTH, dpi).min(width);
        RECT {
            left: (width - wide) / 2,
            top: bottom - height,
            right: (width + wide) / 2,
            bottom,
        }
    }

    pub(super) fn begin_rename(&mut self, hwnd: HWND) {
        let Some(file) = self.target() else {
            return;
        };
        let Some(name) = file.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return;
        };
        self.renaming = None;
        self.follow(hwnd);
        let area = self.rename_area(hwnd);
        let style = WS_BORDER | WINDOW_STYLE((ES_AUTOHSCROLL | ES_CENTER) as u32);
        let Ok(edit) = window::Control::child(w!("EDIT"), hwnd)
            .style(style)
            .id(RENAME_ID as isize)
            .create()
        else {
            return;
        };
        let font = font::message_font(window::dpi(hwnd));
        let colors = self.frame.palette();
        window::set_text(edit, &name);
        name_box::install(edit, hwnd);
        // The name without its extension, as Explorer selects it.
        let dot = self.walk.kind() != Some(y_view::folder::Kind::Folder);
        let end = name
            .rfind('.')
            .filter(|&at| dot && at > 0)
            .unwrap_or(name.len());
        let end = name[..end].encode_utf16().count();
        // SAFETY: our own new child; the font lives as long as it does.
        unsafe {
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
            let _ = SetWindowPos(
                edit,
                Some(HWND_TOP),
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                SWP_SHOWWINDOW,
            );
        }
        // SAFETY: a brush of ours, deleted when the box goes.
        let brush = unsafe { CreateSolidBrush(colorref(colors.field)) };
        self.renaming = Some(Renaming {
            edit,
            file,
            font,
            brush,
        });
        window::focus(edit);
        // SAFETY: our own child.
        unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(end as isize))) };
    }

    /// What the typed name would be, or why it cannot be one.
    fn typed_name(&self) -> Option<Result<(PathBuf, String), NameError>> {
        let renaming = self.renaming.as_ref()?;
        let file = renaming.file.clone();
        let old = file.file_name()?.to_string_lossy().to_lowercase();
        let taken = |new: &str| new.to_lowercase() != old && file.with_file_name(new).exists();
        let text = window::text(renaming.edit);
        Some(names::clean_name(&text, &taken).map(|name| (file, name)))
    }

    /// The box goes; the file is renamed if `apply` and the name will do.
    pub(super) fn end_rename(&mut self, hwnd: HWND, apply: bool) {
        let typed = self.typed_name();
        if self.renaming.take().is_none() {
            return;
        }
        if apply
            && let Some(Ok((file, name))) = typed
            && file.file_name().is_some_and(|old| old != name.as_str())
        {
            self.rename(hwnd, &file, name);
        }
    }

    /// A key typed in the box; true if it is not to be typed.
    fn rename_key(&mut self, hwnd: HWND, key: usize, is_char: bool) -> bool {
        let Some(edit) = self.renaming.as_ref().map(|r| r.edit) else {
            return false;
        };
        if is_char {
            match key as u32 {
                ESCAPE => {
                    self.end_rename(hwnd, false);
                    window::focus(hwnd);
                }
                TAB => {
                    self.end_rename(hwnd, true);
                    window::focus(hwnd);
                }
                ENTER => {}
                code if char::from_u32(code).is_some_and(names::is_invalid_char) => {
                    let why = NameError::InvalidChar.message();
                    name_box::show_tip(edit, "Can't use that name", &why);
                }
                _ => return false,
            }
            return true;
        }
        if key != usize::from(VK_RETURN.0) {
            return false;
        }
        match self.typed_name() {
            // An empty name ends it: nothing is renamed.
            Some(Ok(_)) | Some(Err(NameError::Empty)) | None => {
                self.end_rename(hwnd, true);
                window::focus(hwnd);
            }
            Some(Err(error)) => name_box::show_tip(edit, "Can't use that name", &error.message()),
        }
        true
    }

    /// What the box sends, and what ends it; `None` leaves the message to the
    /// window.
    pub(super) fn rename_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let renaming = self.renaming.as_ref()?;
        match msg {
            WM_RENAME_KEY => {
                let swallowed = self.rename_key(hwnd, wparam.0, lparam.0 != 0);
                return Some(LRESULT(isize::from(swallowed)));
            }
            WM_CTLCOLOREDIT if lparam.0 == renaming.edit.0 as isize => {
                let colors = self.frame.palette();
                let hdc = HDC(wparam.0 as _);
                // SAFETY: the DC the box is painting with.
                unsafe {
                    SetTextColor(hdc, colorref(colors.text));
                    SetBkColor(hdc, colorref(colors.field));
                }
                return Some(LRESULT(renaming.brush.0 as isize));
            }
            // The keys went elsewhere: as Explorer, the name is taken.
            WM_COMMAND
                if i32::from(window::loword(wparam.0)) == RENAME_ID
                    && window::hiword(wparam.0) == EN_KILLFOCUS =>
            {
                self.end_rename(hwnd, true);
                return Some(LRESULT(0));
            }
            WM_LBUTTONDOWN => {
                self.end_rename(hwnd, true);
                window::focus(hwnd);
            }
            // The cell moves from under the box.
            WM_MOUSEWHEEL | WM_SIZE => {
                self.end_rename(hwnd, false);
                window::focus(hwnd);
            }
            _ => {}
        }
        None
    }
}
