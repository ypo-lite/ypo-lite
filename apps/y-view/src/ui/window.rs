//! The main window: its state and its messages. No codec is loaded before a
//! picture is asked for, so that an empty window stays small.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, DestroyWindow, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_ENTERSIZEMOVE,
    WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WS_EX_ACCEPTFILES, WS_OVERLAPPEDWINDOW,
};
use y_core::dialog::{self, OpenOptions};
use y_core::ids::WM_APP_FIRST;
use y_core::resources::{IconSize, app_icon_or_stock};
use y_core::window::{self, WindowHandler, WindowIcons, WindowSpec};
use y_core::{clipboard, font, memory, shell, theme};
use y_view::backdrop::Backdrop;
use y_view::config::{self, Background, Config, Transparency};
use y_view::decode::{Reply, Setting};
use y_view::folder::{Entry, Sort};
use y_view::lister::Lister;
use y_view::orientation::Orientation;
use y_view::view::{Part, View};
use y_view::walk::{Step, Walk};
use y_view::{formats, status};

use super::fullscreen::Before;
use super::gallery::Gallery;
use super::looking::Pointer;
use super::menu::{self, Checked, Command};
use super::paint::{self, Placed, Scene};
use super::shown::Shown;

pub(super) const TITLE: &str = "Y-View";
const CLASS: &str = "YpoLite.YView";
/// Side of a square of the checkerboard, at 96 DPI.
const SQUARE: i32 = 8;
/// A file chosen in the Open dialog: a boxed `PathBuf` in `lParam`.
const WM_OPEN_PICKED: u32 = WM_APP_FIRST;
/// The command chosen in the context menu, in `wParam`.
const WM_CHOSEN: u32 = WM_APP_FIRST + 1;
/// The decoder's answer: a boxed [`Reply`] in `lParam`.
pub(super) const WM_DECODED: u32 = WM_APP_FIRST + 2;
/// A folder's pictures: a boxed `(PathBuf, Vec<Entry>)` in `lParam`.
pub(super) const WM_LISTED: u32 = WM_APP_FIRST + 3;
/// A thumbnail: a boxed [`Reply`] in `lParam`.
pub(super) const WM_THUMB: u32 = WM_APP_FIRST + 4;

pub(super) struct App {
    pub(super) config: Config,
    dark: bool,
    pub(super) shown: Shown,
    pub(super) walk: Walk,
    /// Follows the folder of the current file.
    pub(super) lister: Option<Lister>,
    /// What went wrong with the settings.
    pub(super) warnings: Vec<String>,
    /// The window is being moved or resized by hand.
    sizing: bool,
    /// How the current picture is looked at.
    pub(super) view: View,
    /// The turn asked for it.
    pub(super) turn: Orientation,
    /// The part last asked of it, when it does not fit.
    pub(super) part: Option<Part>,
    pub(super) pointer: Pointer,
    /// While the window covers the screen: where it was.
    pub(super) full: Option<Before>,
    pub(super) gallery: Gallery,
}

/// Opens the window, with `file` if one was given, until it is closed.
///
/// # Errors
///
/// The window cannot be made, or its message loop fails.
pub fn run(file: Option<PathBuf>) -> windows::core::Result<()> {
    let (config, warnings) = config::load();
    let app = App {
        walk: Walk::new(config.sort),
        lister: None,
        dark: is_dark(config.background),
        config,
        shown: Shown::default(),
        warnings,
        sizing: false,
        view: View::default(),
        turn: Orientation::default(),
        part: None,
        pointer: Pointer::default(),
        full: None,
        gallery: Gallery::default(),
    };
    let dark = app.dark;
    let spec = WindowSpec::new(CLASS, TITLE)
        .with_style(WS_OVERLAPPEDWINDOW, WS_EX_ACCEPTFILES)
        .with_icons(WindowIcons {
            large: Some(app_icon_or_stock(IconSize::Large)),
            small: Some(app_icon_or_stock(IconSize::Small)),
        })
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 720));
    let hwnd = window::create(&spec, Box::new(app))?;
    set_title_bar(hwnd, dark);
    window::show(hwnd, SW_SHOW);
    if let Some(file) = file {
        // As if picked in the dialog, once the window has its size.
        let _ = window::post_box(hwnd, WM_OPEN_PICKED, WPARAM(0), file);
    }
    // Once, as `y_core::app` does: the pages of start-up are not read again.
    // A failure only leaves them resident.
    let _ = memory::trim_working_set();
    window::run_message_loop()
}

fn is_dark(background: Background) -> bool {
    match background {
        Background::System => theme::is_dark(),
        Background::Dark => true,
        Background::Light => false,
    }
}

fn set_title_bar(hwnd: HWND, dark: bool) {
    let dark = windows::core::BOOL::from(dark);
    // A Windows without the attribute keeps its light title bar.
    // SAFETY: our own window, a value of the size given.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of_val(&dark) as u32,
        )
    };
}

impl App {
    /// The status bar is part of the frame a full screen is without.
    pub(super) fn bar(&self) -> bool {
        self.config.status_bar && self.full.is_none()
    }

    /// The pixels there are for a picture.
    pub(super) fn room(&self, hwnd: HWND) -> (u32, u32) {
        let (width, height) = paint::room(hwnd, self.bar());
        let strip = self.strip_height(hwnd) as u32;
        (width, height.saturating_sub(strip))
    }

    /// What a picture fitted in the window is decoded for.
    pub(super) fn setting(&self, hwnd: HWND) -> Setting {
        let backdrop = match self.config.transparency {
            Transparency::Checkerboard => {
                Backdrop::Checkerboard(font::scale(SQUARE, window::dpi(hwnd)) as u32)
            }
            Transparency::Plain => Backdrop::Plain(paint::greys(self.dark).back),
        };
        Setting {
            room: self.room(hwnd),
            backdrop,
            depth: self.config.depth,
            turn: Orientation::default(),
            part: None,
        }
    }

    /// The picture on screen and where it goes: as it is looked at once it
    /// is the one asked for, else fitted.
    fn placed(&self, hwnd: HWND) -> Option<Placed<'_>> {
        let picture = self.shown.ahead.picture.as_deref()?;
        let current = self.walk.current() == Some(picture.file.as_path());
        let view = if current && picture.turn == self.turn {
            self.view
        } else {
            View::default()
        };
        // Only a zoomed picture has one: the current one, with a part asked.
        let under = self
            .part
            .filter(|_| current)
            .and_then(|_| self.under(self.setting(hwnd)))
            .and_then(|under| self.shown.ahead.held(&picture.file, under));
        Some(Placed {
            picture,
            under,
            layout: view.layout(picture.natural, self.room(hwnd)),
            smooth: self.config.smooth,
        })
    }

    fn draw(&self, hwnd: HWND, hdc: HDC) {
        let mut lines = vec![match &self.shown.ahead.error {
            Some(error) => error.clone(),
            None if self.gallery.browsing => "No pictures in this folder".to_string(),
            None if self.walk.current().is_some() => "Reading\u{2026}".to_string(),
            None => "Open a picture: Ctrl+O, or drop one here".to_string(),
        }];
        lines.extend(self.warnings.iter().cloned());
        let status = self.bar().then(|| self.status(hwnd));
        let scene = Scene {
            dark: self.dark,
            picture: self.placed(hwnd),
            shelf: self.shelf(hwnd),
            lines: &lines,
            status: status.as_deref(),
        };
        paint::draw(hwnd, hdc, &scene);
    }

    fn status(&self, hwnd: HWND) -> String {
        let place = self.walk.position();
        if self.gallery.browsing {
            let name = self.walk.current().and_then(|file| file.file_name());
            let name = name.unwrap_or_default().to_string_lossy();
            return place.map_or_else(String::new, |(at, of)| {
                format!("{name}  \u{b7}  {at} / {of}")
            });
        }
        let Some(placed) = self.placed(hwnd) else {
            return place.map_or_else(String::new, |(at, of)| format!("{at} / {of}"));
        };
        let picture = placed.picture;
        let name = picture.file.file_name().unwrap_or_default();
        let mut line = status::line(
            &name.to_string_lossy(),
            picture.natural,
            picture.bytes,
            placed.layout.scale,
            place,
        );
        if let Some(warning) = self.warnings.first() {
            line = format!("{line}  \u{b7}  {warning}");
        }
        line
    }

    fn run_command(&mut self, hwnd: HWND, command: Command) {
        match command {
            Command::Open => ask_for_file(hwnd),
            Command::Go(step) => self.go(hwnd, step),
            Command::Arrow(dx, dy) => self.arrow(hwnd, (dx, dy)),
            Command::ZoomIn => self.zoom_step(hwnd, true),
            Command::ZoomOut => self.zoom_step(hwnd, false),
            Command::Look(mode) => self.set_mode(hwnd, mode),
            Command::KeepZoom => {
                self.config.keep_zoom = !self.config.keep_zoom;
                let value = if self.config.keep_zoom {
                    "keep"
                } else {
                    "reset"
                };
                self.remember(hwnd, "picture", "zoom", value);
            }
            Command::Smooth => {
                self.config.smooth = !self.config.smooth;
                let value = if self.config.smooth {
                    "smooth"
                } else {
                    "pixels"
                };
                self.remember(hwnd, "picture", "enlarge", value);
            }
            Command::Turn(by) => self.turn(hwnd, by),
            Command::FullScreen => self.toggle_full_screen(hwnd),
            Command::Browse => self.toggle_browse(hwnd),
            Command::Strip => {
                self.config.strip = !self.config.strip;
                let value = if self.config.strip { "yes" } else { "no" };
                self.remember(hwnd, "window", "strip", value);
                self.follow(hwnd);
                self.request_thumbs(hwnd);
            }
            Command::Page(by) if self.gallery.browsing => self.select_page(hwnd, by),
            Command::Page(by) => {
                let step = if by < 0 { Step::Previous } else { Step::Next };
                self.go(hwnd, step);
            }
            Command::Escape if self.gallery.browsing && self.walk.current().is_some() => {
                self.toggle_browse(hwnd);
            }
            Command::Escape if self.full.is_some() => self.toggle_full_screen(hwnd),
            Command::SortBy(key) => {
                let sort = self.walk.sort();
                self.resort(hwnd, Sort { key, ..sort });
            }
            Command::Descending => {
                let mut sort = self.walk.sort();
                sort.descending = !sort.descending;
                self.resort(hwnd, sort);
            }
            Command::ReadAhead(ahead) => self.set_read_ahead(hwnd, ahead),
            Command::Depth(depth) => self.set_depth(hwnd, depth),
            Command::Underlay(underlay) => self.set_underlay(hwnd, underlay),
            Command::StatusBar => {
                self.config.status_bar = !self.config.status_bar;
                let value = if self.config.status_bar { "yes" } else { "no" };
                self.remember(hwnd, "window", "status-bar", value);
            }
            Command::Settings => self.open_settings(hwnd),
            // SAFETY: our own window.
            Command::Close | Command::Escape => window::defer(move || unsafe {
                let _ = DestroyWindow(hwnd);
            }),
        }
    }

    /// Opens `y-view.xml` in whatever edits it, written first if absent.
    fn open_settings(&mut self, hwnd: HWND) {
        let path = config::path();
        if !path.exists() {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, config::SAMPLE));
            if let Err(error) = written {
                self.warnings.push(format!("Settings not written: {error}"));
                window::invalidate(hwnd, None);
                return;
            }
        }
        shell::open(&path);
    }

    fn context_menu(&self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = window::lparam_point(lparam);
        // (-1, -1) is the menu key: no pointer to open at.
        let at = if (x, y) == (-1, -1) {
            window::to_screen(hwnd, POINT::default())
        } else {
            POINT { x, y }
        };
        let checked = Checked {
            sort: self.walk.sort(),
            ahead: self.config.ahead,
            depth: self.config.depth,
            mode: self.view.mode,
            keep_zoom: self.config.keep_zoom,
            smooth: self.config.smooth,
            underlay: self.config.underlay,
            full: self.full.is_some(),
            status_bar: self.config.status_bar,
            strip: self.config.strip,
            browsing: self.gallery.browsing,
        };
        window::defer(move || {
            if let Some(command) = menu::track(hwnd, at, checked) {
                let id = command.id() as usize;
                window::post(hwnd, WM_CHOSEN, WPARAM(id), LPARAM(0));
            }
        });
    }

    fn follow_system_theme(&mut self, hwnd: HWND) {
        let dark = is_dark(self.config.background);
        if dark != self.dark {
            self.dark = dark;
            set_title_bar(hwnd, dark);
            // What shows through a picture may have changed with it.
            self.request(hwnd);
            window::invalidate(hwnd, None);
        }
    }
}

/// The Open dialog, outside the message that asked for it.
fn ask_for_file(hwnd: HWND) {
    window::defer(move || {
        let pattern = formats::dialog_pattern();
        let options = OpenOptions {
            filters: &[("Pictures", &pattern), ("All files", "*.*")],
            ..Default::default()
        };
        // A dialog that cannot be shown leaves the window as it is.
        let picked = dialog::open_files(Some(hwnd), &options).unwrap_or_default();
        if let Some(file) = picked.into_iter().next() {
            // Undelivered, it is dropped: the window is gone.
            let _ = window::post_box(hwnd, WM_OPEN_PICKED, WPARAM(0), file);
        }
    });
}

/// Moves to the place Windows proposes on a monitor of another DPI.
fn move_to(hwnd: HWND, lparam: LPARAM) {
    // SAFETY: `WM_DPICHANGED` gives a RECT in `lparam`, valid for the message.
    unsafe {
        let area = *(lparam.0 as *const RECT);
        let _ = SetWindowPos(
            hwnd,
            None,
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_PAINT => window::paint(hwnd, |hdc| self.draw(hwnd, hdc)),
            // All of it is painted: erasing first would blink.
            WM_ERASEBKGND => return Some(LRESULT(1)),
            // While sized by hand the picture is only stretched.
            WM_SIZE if self.sizing => window::invalidate(hwnd, None),
            WM_SIZE => {
                self.request(hwnd);
                window::invalidate(hwnd, None);
            }
            WM_ENTERSIZEMOVE => self.sizing = true,
            WM_EXITSIZEMOVE => {
                self.sizing = false;
                self.request(hwnd);
            }
            WM_DPICHANGED => move_to(hwnd, lparam),
            WM_SETTINGCHANGE => self.follow_system_theme(hwnd),
            WM_KEYDOWN => self.run_command(hwnd, Command::of_key(wparam.0 as u16)?),
            WM_CONTEXTMENU => self.context_menu(hwnd, lparam),
            WM_MOUSEWHEEL => self.wheel(hwnd, wparam, lparam),
            WM_LBUTTONDOWN => self.button_down(hwnd, lparam),
            WM_MOUSEMOVE => self.mouse_move(hwnd, lparam),
            WM_LBUTTONUP => self.button_up(),
            WM_CAPTURECHANGED => self.capture_lost(),
            WM_CHOSEN => {
                self.run_command(hwnd, Command::of_id(wparam.0 as u32)?);
            }
            WM_DROPFILES => {
                if let Some(file) = clipboard::dropped_files(wparam.0).first() {
                    self.open(hwnd, file);
                }
            }
            WM_OPEN_PICKED => {
                // SAFETY: posted by `ask_for_file` with a `PathBuf`, taken once.
                let file = unsafe { window::take_box::<PathBuf>(lparam) };
                self.open(hwnd, &file);
            }
            WM_DECODED => {
                // SAFETY: posted by the decoder with a `Reply`, taken once.
                let reply = unsafe { window::take_box::<Reply>(lparam) };
                if self.shown.ahead.receive(*reply) {
                    // Its size is known now: a kept zoom can be asked for.
                    self.request(hwnd);
                }
            }
            WM_THUMB => {
                // SAFETY: posted by the thumbnails' decoder, taken once.
                let reply = unsafe { window::take_box::<Reply>(lparam) };
                self.thumb_read(hwnd, *reply);
            }
            WM_LISTED => {
                // SAFETY: posted by the lister with a listing, taken once.
                let listing = unsafe { window::take_box::<(PathBuf, Vec<Entry>)>(lparam) };
                self.listed(hwnd, *listing);
            }
            WM_DESTROY => window::quit(0),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
