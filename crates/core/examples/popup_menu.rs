//! A window with a right-click menu: a row of icon buttons, rows and a
//! sub-menu. The window's title shows what was chosen.
//!
//! ```text
//! cargo run -p y-core --example popup_menu
//! ```

#![windows_subsystem = "windows"]

use windows::Win32::UI::WindowsAndMessaging::{SW_SHOW, WM_APP, WM_DESTROY, WM_RBUTTONUP};
use y_core::popmenu::{self, Button, Close, Controller, Entry, Item, Submenu};
use y_core::prelude::*;
use y_core::window::{self, WindowSpec, lparam_point};

/// The menu was closed: `wparam` is the id chosen, 0 for none.
const WM_MENU_DONE: u32 = WM_APP + 1;

const ID_COPY: u32 = 1;
const ID_PASTE: u32 = 2;
const ID_OPEN: u32 = 3;
const ID_UPPER: u32 = 4;

/// Nothing to watch while the menu is open.
struct Plain;
impl Controller for Plain {}

fn button(id: u32, glyph: char, tip: &'static str) -> Button {
    Button {
        id,
        glyph,
        tip,
        enabled: true,
    }
}

fn entry(id: u32, label: &str, hint: &str) -> Item {
    Item::Entry(Entry {
        id,
        label: label.into(),
        hint: hint.into(),
        glyph: None,
        enabled: true,
        chevron: false,
    })
}

fn items() -> Vec<Item> {
    vec![
        // Glyphs of the "Segoe MDL2 Assets" font.
        Item::Icons(vec![
            button(ID_COPY, '\u{E8C8}', "Copy"),
            button(ID_PASTE, '\u{E77F}', "Paste"),
        ]),
        Item::Separator,
        entry(ID_OPEN, "Open", "Enter"),
        Item::Submenu(Submenu {
            label: "Convert".into(),
            glyph: None,
            items: vec![entry(ID_UPPER, "Upper case", "")],
        }),
    ]
}

/// Shows the menu once the current message is handled, since the menu runs
/// its own message loop.
fn show_menu(hwnd: HWND, at: POINT) {
    let owner = hwnd.0 as isize;
    window::defer(move || {
        let hwnd = HWND(owner as _);
        let dark = y_core::theme::is_dark();
        let id = match popmenu::track(hwnd, &items(), at, dark, &mut Plain) {
            Ok(outcome) => match outcome.close {
                Close::Chose(id) => id,
                Close::Dismissed(_) => 0,
            },
            Err(_) => 0,
        };
        window::post(hwnd, WM_MENU_DONE, WPARAM(id as usize), LPARAM(0));
    });
}

struct Example;

impl WindowHandler for Example {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_RBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                show_menu(hwnd, window::to_screen(hwnd, POINT { x, y }));
            }
            WM_MENU_DONE => {
                let chosen = match wparam.0 as u32 {
                    ID_COPY => "Copy",
                    ID_PASTE => "Paste",
                    ID_OPEN => "Open",
                    ID_UPPER => "Upper case",
                    _ => "Nothing",
                };
                window::set_text(hwnd, &format!("{chosen} chosen"));
            }
            WM_DESTROY => window::quit(0),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

fn main() -> Result<()> {
    let spec = WindowSpec::new("YpoLite.Example.PopupMenu", "Right-click in the window")
        .with_bounds((200, 200), (640, 400));
    let hwnd = window::create(&spec, Box::new(Example))?;
    window::show(hwnd, SW_SHOW);
    window::run_message_loop()
}
