//! Shared Win32 plumbing for the Ypo-Lite applications.
//!
//! The `unsafe` and the Win32 idioms live in this crate, the applications stay
//! plain Rust with a `match` on messages. Small applications to start from are
//! in `examples/`.
//!
//! # Shape of an application
//!
//! ```no_run
//! use y_core::prelude::*;
//!
//! const APP: AppInfo = AppInfo::new("Y-Snap", "YpoLite.YSnap").single_instance();
//!
//! struct App;
//!
//! impl WindowHandler for App {
//!     fn handle_message(
//!         &mut self,
//!         hwnd: HWND,
//!         msg: u32,
//!         wparam: WPARAM,
//!         lparam: LPARAM,
//!     ) -> Option<LRESULT> {
//!         let _ = (hwnd, msg, wparam, lparam);
//!         None
//!     }
//! }
//!
//! fn main() -> ! {
//!     y_core::app::start(&APP, || Box::new(App))
//! }
//! ```
//!
//! [`app::start`] owns the boring half of every application: the single
//! instance guard, the hidden message window, the start-up error box, the
//! working-set trim and the message loop. What an application adds on top is
//! picked à la carte:
//!
//! **The application**
//!
//! | Module | For |
//! | ------ | --- |
//! | [`app`] | start-up: single instance, message window, message loop, error reporting |
//! | [`prelude`] | what an application's `main.rs` and message handler almost always need |
//! | [`window`] | window classes and the message loop, for anything else |
//! | [`single_instance`] | one process per user, and a way for the second one to say hello |
//! | [`ids`] | identifiers reserved by the core, and the ranges left to applications |
//! | [`memory`] | working-set trimming |
//! | [`resources`] | icons embedded by `build.rs` |
//! | [`startup`] | run-at-logon registration |
//! | [`config`] | portable `.ini` settings next to the executable; where state files go |
//! | [`log`] | a tiny file logger, for a `windows_subsystem = "windows"` app with no console to print to |
//!
//! **Input**
//!
//! | Module | For |
//! | ------ | --- |
//! | [`hotkey`] | system-wide hotkeys, with a low-level-hook override |
//! | [`keyboard`] | cancelling the Start menu a lone Win tap would open; repairing key state a hook missed |
//! | [`keys`] | a window\'s shortcuts: key combinations, how files write them, the table of an app\'s keys |
//! | [`modifier_guard`] | keeps an Alt/Win-modified mouse gesture from opening the Start or window menu on release |
//!
//! **Windows on screen**
//!
//! | Module | For |
//! | ------ | --- |
//! | [`target`] | the window an action applies to: the focused one, or the one under the pointer, shell excluded |
//! | [`process`] | the process behind a window: its name, and whether UIPI lets us drive it |
//! | [`open_windows`] | the programs with a window open now, as the taskbar lists them |
//! | [`monitor`] | monitor geometry, work areas, per-monitor DPI |
//! | [`virtual_desktop`] | switch, create, move a window to, and pin to all virtual desktops |
//! | [`theme`] | whether Windows is asking for a dark palette |
//! | [`scrollbar`] | the arithmetic of a scroll bar an application draws itself |
//!
//! **Showing things**
//!
//! | Module | For |
//! | ------ | --- |
//! | [`tray`] | notification area icon, balloon tips |
//! | [`menu`] | popup menus, plain or owner-drawn, and a preview of one as a picture |
//! | [`overlay`] | layered, click-through windows drawn from a pixel buffer |
//! | [`color`] | the one colour type, for overlays and menus |
//! | [`font`] | a GDI font to draw and measure with; which characters a font has |
//! | [`icon`] | an icon and its pixels; which icon a file, folder or app gets, cached |
//! | [`frame`] | the window's own title bar: caption buttons, system menu, tabs (reorder, drag between windows), carried by `FrameIdentity` per app |
//! | [`gdi`] | GDI resources that free themselves: memory DC, selection, DIB section |
//! | [`paint`] | the GDI painter of the parts an app draws itself (back buffer, rounded fills, ClearType text, icons); `Rgba`, `Rect` |
//! | [`png`] | a minimal PNG writer |
//!
//! **The shell and the system**
//!
//! | Module | For |
//! | ------ | --- |
//! | [`shell`] | "open this file/folder/program" through `ShellExecute` |
//! | [`companion`] | start the program that ships beside the app (its settings app) with `CreateProcess`, not `ShellExecute` |
//! | [`dialog`] | the common "Open" file dialog, as one blocking call |
//! | [`clipboard`] | the clipboard: text, file lists, pictures |
//! | [`file`] | replacing a file so that a failure leaves the old one |
//! | [`time`] | the local time of day |
//! | [`scratch`] | temporary files removed when closed, however the process ends |
//! | [`home`] | a folder a window holds for what it must not lose, taken in by another once it is gone |
//! | [`known_folders`] | Win32 "known folder" paths, resolved lazily and cached |
//! | [`file_info`] | where a `.lnk` points; an executable's `FileDescription` |
//! | [`apps_folder`] | the apps in `shell:AppsFolder`, packaged (Store) ones apart |
//! | [`recent`] | what Windows remembers having opened: recent files, launched programs |
//! | [`registry`] | opening a key under `HKEY_CURRENT_USER`, closed on drop |
//! | [`com`] | the COM apartment the shell's interfaces need |
//!
//! **Text and data**
//!
//! | Module | For |
//! | ------ | --- |
//! | [`text`] | UTF-16 text for Win32 calls |
//! | [`xml`] | a small XML reader and writer (comments kept), for settings files that are not `.ini` |
//! | [`matcher`] | fuzzy matching of a typed word against a text: tiered scores, the matched positions, accents folded (y-pop search, y-plore quick jump) |
//!
//! # Features
//!
//! * `color-text` — colour emoji in overlays, through DirectWrite (see
//!   [`overlay`]).

#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod app;
pub mod apps_folder;
pub mod clipboard;
pub mod color;
pub mod com;
pub mod companion;
pub mod config;
pub mod dialog;
pub mod file;
pub mod file_info;
pub mod font;
pub mod frame;
pub mod gdi;
pub mod home;
pub mod hook;
pub mod hotkey;
pub mod icon;
pub mod ids;
pub mod keyboard;
pub mod keys;
pub mod known_folders;
pub mod memory;
pub mod menu;
pub mod modifier_guard;
pub mod monitor;
pub mod open_windows;
pub mod overlay;
pub mod paint;
pub mod png;
pub mod popmenu;
pub mod prelude;
pub mod process;
pub mod recent;
pub mod registry;
pub mod resources;
pub mod scratch;
pub mod shell;
pub mod single_instance;
pub mod startup;
pub mod symbols;
pub mod target;
pub mod theme;
pub mod time;
pub mod tray;
pub mod virtual_desktop;
pub mod window;

// Pure Rust, no Win32: useful to a build script and to a test on any host.
pub mod log;
pub mod matcher;
pub mod scrollbar;
pub mod text;
pub mod xml;

pub use windows::core::{Error, Result};
