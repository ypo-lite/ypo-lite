//! Y-Dit — a small text editor with a very small memory footprint.
//!
//! Plan: `docs/design/plan.md`. It is the editor of `y-editor` alone.

#![windows_subsystem = "windows"]

fn main() -> windows::core::Result<()> {
    y_editor::run(&y_dit::names::NAMES, Box::new(y_editor::NoHost))
}
