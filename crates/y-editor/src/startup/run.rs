//! The start of the application: the command line, the running instance it may
//! hand over to, and the main window.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, DispatchMessageW, GA_ROOT, GetAncestor, GetMessageW, MSG, SendMessageW,
    TranslateMessage, WM_KEYDOWN, WM_SYSKEYDOWN, WS_CLIPCHILDREN, WS_EX_ACCEPTFILES,
    WS_OVERLAPPEDWINDOW,
};
use y_core::resources::{IconSize, app_icon_or_stock};
use y_core::window::{self, WindowIcons, WindowSpec};

use crate::app::App;
use crate::host::Host;
use crate::identity::names::{self, Names};
use crate::session::{transfer, workspace};
use crate::startup::instance;
use crate::{config, identity};

/// Starts the application `ours`, with what `host` adds to the editor, and
/// returns when its window is closed.
///
/// # Errors
///
/// The window cannot be made, or its message loop fails.
pub fn run(ours: &'static Names, mut host: Box<dyn Host>) -> windows::core::Result<()> {
    names::set(ours);
    identity::init();
    // Before anything reads or writes what is kept.
    let moved = config::move_old_state();
    // Temporary copies of the user's text go where they are swept.
    y_text::encoding::set_scratch_folder(config::state_path("tmp"));
    let class = ours.main_class;
    let mut arguments = std::env::args_os().skip(1);
    let mut argument = arguments.next();
    // A tab moved out of another window: `--take folder x y width height`.
    let take = argument.as_ref().is_some_and(|a| a == "--take");
    let folder = take.then(|| arguments.next()).flatten();
    let numbers: Vec<i32> = arguments.filter_map(|a| a.to_str()?.parse().ok()).collect();
    if take {
        argument = None;
    }
    // What the host takes is neither a file to open nor one to hand over.
    let taken_by_host = argument
        .as_ref()
        .is_some_and(|a| host.argument(Path::new(a)));
    if taken_by_host {
        argument = None;
    }
    // The window of a moved tab is nobody's folder.
    if !take && let Some(folder) = host.workspace() {
        workspace::set(&folder);
    }
    let ours_folder = workspace::get().map(|ours| ours.id.as_str());
    let own_window = taken_by_host
        || std::fs::read_to_string(config::path())
            .ok()
            .and_then(|text| config::Config::parse(&text).ok())
            .is_some_and(|(config, _)| config.new_window);
    // The guard lives as long as the window: it is what makes us the first.
    // A window made for a moved tab is never the one that keeps the session.
    let first = if take {
        None
    } else {
        match instance::start(class, ours_folder, argument.as_ref(), own_window) {
            instance::Start::First(guard) => Some(guard),
            instance::Start::Other => None,
            instance::Start::Done => return Ok(()),
        }
    };
    let (mut at, mut size) = ((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 720));
    if let [x, y, width, height] = numbers[..] {
        (at, size) = ((x, y), (width, height));
    }
    let first_of_folder = first.is_some();
    let mut app = App::new(first.is_some(), argument, host);
    if let Err(error) = moved {
        app.say(format!("Old state files were not moved: {error}"));
    }
    let taken = folder.filter(|folder| app.take_tab(folder.as_ref()));
    let spec = WindowSpec::new(class, ours.title)
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WS_EX_ACCEPTFILES)
        .with_icons(WindowIcons {
            large: Some(app_icon_or_stock(IconSize::Large)),
            small: Some(app_icon_or_stock(IconSize::Small)),
        })
        .with_bounds(at, size);
    let hwnd = window::create(&spec, Box::new(app))?;
    // A second start for the same folder finds it by this.
    if let Some(id) = ours_folder.filter(|_| first_of_folder) {
        window::mark(hwnd, id);
    }
    // Only now, with a window to show it: the one that gave the tab lets go.
    if let Some(folder) = taken {
        transfer::remove(folder.as_ref());
    }
    window::show(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_SHOW);

    message_loop(hwnd)
}

/// The messages of the window, until it closes. A key pressed in a child
/// window of ours is offered to the editor first, so that its commands work
/// wherever the keyboard is (`y_core`'s loop has no place for that).
fn message_loop(main: HWND) -> windows::core::Result<()> {
    let mut msg = MSG::default();
    loop {
        // SAFETY: the standard message loop, and a message to our own window.
        unsafe {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                0 => return Ok(()),
                -1 => return Err(windows::core::Error::from_thread()),
                _ => {}
            }
            let key = msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN;
            if key
                && msg.hwnd != main
                && GetAncestor(msg.hwnd, GA_ROOT) == main
                && SendMessageW(main, identity::WM_CHILD_KEY, Some(msg.wParam), None).0 == 1
            {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
