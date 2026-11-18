//! y-plore, the light file explorer of the suite. Phase 1, milestone M0: an
//! empty window on a folder; the frame, the list and the navigation come in
//! the next milestones. See `docs/design/phase-1-plan.md`.
//!
//! ```text
//! y-plore [folder]
//! ```

#![windows_subsystem = "windows"]

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, SW_SHOW, ShowWindow, WINDOW_EX_STYLE, WM_DESTROY, WS_OVERLAPPEDWINDOW,
};
use windows::core::Result;
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::model::Tab;

/// The window and what it shows. Grows, milestone by milestone, from the tab
/// to the frame, the navigation bar, the list and the status bar.
struct App {
    #[allow(dead_code)] // read from M1 on
    tab: Tab,
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        _hwnd: HWND,
        msg: u32,
        _wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_DESTROY => {
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The folder to open: the first argument, else the user's profile.
fn start_folder() -> String {
    let given = std::env::args().skip(1).find(|a| !a.starts_with("--"));
    let folder = given
        .or_else(|| std::env::var("USERPROFILE").ok())
        .unwrap_or_else(|| "C:\\".into());
    std::path::absolute(&folder).map_or(folder, |p| p.display().to_string())
}

fn main() -> Result<()> {
    let tab = Tab::new(&start_folder());
    let title = format!("{} — y-plore", tab.title());
    let spec = WindowSpec::new("YpoLite.YPlore.Main", &title)
        .with_style(WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0))
        .with_bounds(
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (CW_USEDEFAULT, CW_USEDEFAULT),
        );
    let hwnd = window::create(&spec, Box::new(App { tab }))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    window::run_message_loop()
}
