//! Y-Dit — a small text editor with a very small memory footprint.
//!
//! Plan: `docs/design/plan.md`. A window with the shared title bar and tabs
//! of `y_core::frame`, one `y-editor` per document, and the Markdown preview
//! beside it (`app`).

#![windows_subsystem = "windows"]

mod app;
#[cfg(feature = "bookmarks")]
mod bookmarks;
mod clipboard;
mod commands;
mod config;
mod contextmenu;
mod findbar;
mod identity;
mod instance;
mod location;
mod palette;
#[cfg(feature = "preview")]
mod preview;
#[cfg(not(feature = "preview"))]
#[path = "preview_none.rs"]
mod preview;
mod recent;
mod search;
mod session;
mod split;
mod tablepicker;
mod tablist;
mod zoompanel;

use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, WS_CLIPCHILDREN, WS_EX_ACCEPTFILES, WS_OVERLAPPEDWINDOW,
};
use y_core::resources::{IconSize, app_icon_or_stock};
use y_core::window::{self, WindowIcons, WindowSpec};

/// The class of a y-dit window.
pub const CLASS: &str = "YpoLite.YDit.Main";

fn main() -> windows::core::Result<()> {
    identity::init();
    let argument = std::env::args_os().nth(1);
    let own_window = std::fs::read_to_string(config::path())
        .ok()
        .and_then(|text| config::Config::parse(&text).ok())
        .is_some_and(|(config, _)| config.new_window);
    // The guard lives as long as the window: it is what makes us the first.
    let first = match instance::start(CLASS, argument.as_ref(), own_window) {
        instance::Start::First(guard) => Some(guard),
        instance::Start::Other => None,
        instance::Start::Done => return Ok(()),
    };
    let spec = WindowSpec::new(CLASS, "y-dit")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WS_EX_ACCEPTFILES)
        .with_icons(WindowIcons {
            large: Some(app_icon_or_stock(IconSize::Large)),
            small: Some(app_icon_or_stock(IconSize::Small)),
        })
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 720));
    let hwnd = window::create(&spec, Box::new(app::App::new(first.is_some(), argument)))?;
    window::show(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_SHOW);

    window::run_message_loop()
}
