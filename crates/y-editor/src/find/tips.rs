//! The tooltips of the card's buttons: one native tooltip control, which
//! watches the card's mouse by itself, with a tool per button shown.

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    SetWindowTheme, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTS_ALWAYSTIP, TTS_NOPREFIX,
    TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use windows::core::{PCWSTR, PWSTR, w};
use y_core::window::Control;

use super::layout::{Box, Part};

/// The keys, as the user set them, of the commands a button stands for;
/// empty if a command has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hints {
    pub next: String,
    pub previous: String,
    pub replace: String,
}

pub(super) struct Tips {
    tip: HWND,
    card: HWND,
    /// The tools the control has.
    tools: Vec<usize>,
}

impl Tips {
    pub(super) fn new(card: HWND) -> Option<Self> {
        let tip = Control::tooltip(card, TTS_ALWAYSTIP | TTS_NOPREFIX)
            .create()
            .ok()?;
        Some(Self {
            tip,
            card,
            tools: Vec::new(),
        })
    }

    pub(super) fn set_dark(&self, dark: bool) {
        let name = if dark {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        };
        // SAFETY: our own control; static names.
        // Refused, the tooltip keeps the system's look.
        let _ = unsafe { SetWindowTheme(self.tip, name, PCWSTR::null()) };
    }

    /// Gives the buttons among `parts` their tooltips, in place of the former
    /// ones. `replace` is whether the row of *Replace* shows.
    pub(super) fn set(&mut self, parts: &[(Part, Box)], replace: bool, hints: &Hints) {
        for id in std::mem::take(&mut self.tools) {
            self.send(TTM_DELTOOLW, id, RECT::default(), &mut []);
        }
        for &(part, b) in parts {
            let Some(text) = text(part, replace, hints) else {
                continue;
            };
            let mut text: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let rect = RECT {
                left: b.x,
                top: b.y,
                right: b.x + b.w,
                bottom: b.y + b.h,
            };
            self.send(TTM_ADDTOOLW, part as usize, rect, &mut text);
            self.tools.push(part as usize);
        }
    }

    fn send(&self, message: u32, id: usize, rect: RECT, text: &mut [u16]) {
        let info = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: self.card,
            uId: id,
            rect,
            lpszText: if text.is_empty() {
                PWSTR::null()
            } else {
                PWSTR(text.as_mut_ptr())
            },
            ..Default::default()
        };
        // SAFETY: a valid TTTOOLINFOW; the control copies the text.
        unsafe {
            SendMessageW(
                self.tip,
                message,
                Some(WPARAM(0)),
                Some(LPARAM(&info as *const _ as isize)),
            )
        };
    }
}

/// What a button's tooltip says; `None` for what is no button.
fn text(part: Part, replace: bool, hints: &Hints) -> Option<String> {
    let with_keys = |words: &str, keys: &str| {
        if keys.is_empty() {
            words.to_string()
        } else {
            format!("{words} ({keys})")
        }
    };
    Some(match part {
        Part::Expand if replace => "Hide replace".to_string(),
        Part::Expand => with_keys("Show replace", &hints.replace),
        Part::Case => "Match case".to_string(),
        Part::Word => "Whole words only".to_string(),
        Part::Regex => "Regular expression".to_string(),
        Part::InSelection => "Search in the selection only".to_string(),
        Part::Previous => with_keys("Previous match", &hints.previous),
        Part::Next => with_keys("Next match", &hints.next),
        Part::Close => with_keys("Close", "Esc"),
        Part::ReplaceOne => with_keys("Replace this match", "Enter"),
        Part::ReplaceAll => with_keys("Replace all matches", "Ctrl+Alt+Enter"),
        Part::Label | Part::Field | Part::With | Part::Status => return None,
    })
}
