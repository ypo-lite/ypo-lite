//! Y-View — a light image viewer with a small memory footprint.
//!
//! Specification and plan: `docs/design/`.

#![windows_subsystem = "windows"]

mod ui;

fn main() -> windows::core::Result<()> {
    let file = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    ui::run(file)
}
