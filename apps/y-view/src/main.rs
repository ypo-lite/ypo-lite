//! Y-View — a light image viewer with a small memory footprint.
//!
//! Specification and plan: `docs/design/`.

#![windows_subsystem = "windows"]

mod ui;

fn main() -> windows::core::Result<()> {
    ui::run(ui::Start::from_args(std::env::args_os().skip(1)))
}
