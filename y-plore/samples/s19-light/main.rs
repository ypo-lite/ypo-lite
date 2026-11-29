//! Spike S19 (`docs/design/display-modes.md`, "A light display"): can a list
//! of our own be **as light on memory as today's**? It decides whether one
//! list can serve every display (V26). See `docs/spikes.md`.
//!
//! ```text
//! s19-light <mode> [folder | --rows N] [--max] [--measure --out <file>]
//!   --none          no list: what the window and the listing cost alone
//!   --today         the app's list (the common control, owner data)
//!   --light         our own, compact details, painted one row at a time
//!   --light-window  our own, painted through a bitmap of the window's size
//!   --light-uia     S20: --light that also answers screen readers
//! ```
//!
//! All the measured runs: `samples/s19-light/run.ps1`. One mode per process,
//! the same program, listing, icons and window for all. A folder is **only
//! read**. `F9` trims the working set.

#![windows_subsystem = "windows"]

#[cfg(test)]
mod check;
mod light;
mod measure;
mod paint;
mod select;
mod today;
mod uia;

use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::{SB_SETTEXTW, STATUSCLASSNAMEW};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, GetWindowRect, MoveWindow, SW_SHOW, SW_SHOWMAXIMIZED,
    SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetTimer, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY,
    WM_SETFOCUS, WM_SIZE, WM_TIMER, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::icons::IconIndex;
use y_plore::listing::{Collation, Listing, Method, SortKey, describe, enumerate};
use y_plore::metrics;
use y_plore::ui::{scale, wide};

use crate::paint::Buffer;

/// A list to the window: what the status bar says has changed.
pub const WM_CHANGED: u32 = WM_APP + 21;
/// Interactive only: the memory in the status bar stays current.
const STATUS_TIMER: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    None,
    Today,
    Light,
    LightWindow,
    LightUia,
}

impl Mode {
    fn of_flag(flag: &str) -> Option<Self> {
        [
            Self::None,
            Self::Today,
            Self::Light,
            Self::LightWindow,
            Self::LightUia,
        ]
        .into_iter()
        .find(|mode| flag.strip_prefix("--") == Some(mode.name()))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Today => "today",
            Self::Light => "light",
            Self::LightWindow => "light-window",
            Self::LightUia => "light-uia",
        }
    }
}

/// The list there is, as the measuring asks things of it.
#[derive(Clone, Copy)]
pub enum List {
    None,
    Today(HWND),
    Light(HWND),
}

impl List {
    pub fn hwnd(self) -> HWND {
        match self {
            Self::None => HWND::default(),
            Self::Today(hwnd) | Self::Light(hwnd) => hwnd,
        }
    }

    pub fn is_none(self) -> bool {
        matches!(self, Self::None)
    }

    pub fn select_all(self) {
        match self {
            Self::None => {}
            Self::Today(hwnd) => today::select_all(hwnd),
            Self::Light(_) => {
                light::with(light::Light::select_all);
                light::repaint();
            }
        }
    }

    pub fn selected(self) -> usize {
        match self {
            Self::None => 0,
            Self::Today(hwnd) => today::selected(hwnd),
            Self::Light(_) => light::with(|l| l.selection.count()).unwrap_or(0),
        }
    }

    pub fn rows_per_page(self) -> usize {
        match self {
            Self::None => 0,
            Self::Today(hwnd) => today::rows_per_page(hwnd),
            Self::Light(_) => light::with(|l| l.rows_per_page()).unwrap_or(0),
        }
    }
}

struct Options {
    mode: Mode,
    folder: Option<String>,
    rows: Option<usize>,
    maximized: bool,
    /// S20: measure with a screen reader's client in place of S19's steps.
    reader: bool,
    /// Where the measured figures go; interactive without.
    out: Option<PathBuf>,
}

impl Options {
    /// What the results call the data.
    fn data(&self) -> &'static str {
        if self.rows.is_some() {
            "made-up"
        } else {
            "folder"
        }
    }
}

fn options(arguments: impl Iterator<Item = String>) -> std::result::Result<Options, String> {
    let mut arguments = arguments;
    let mut mode = None;
    let mut options = Options {
        mode: Mode::Light,
        folder: None,
        rows: None,
        maximized: false,
        reader: false,
        out: None,
    };
    let mut measure = false;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--rows" => {
                let count = arguments.next().and_then(|text| text.parse().ok());
                options.rows = Some(count.ok_or("--rows needs a number")?);
            }
            "--out" => {
                options.out = Some(arguments.next().ok_or("--out needs a file")?.into());
            }
            "--max" => options.maximized = true,
            "--measure" => measure = true,
            "--reader" => {
                measure = true;
                options.reader = true;
            }
            other => {
                if let Some(found) = Mode::of_flag(other) {
                    mode = Some(found);
                } else if other.starts_with("--") {
                    return Err(format!("unknown switch {other}"));
                } else {
                    options.folder = Some(other.to_string());
                }
            }
        }
    }
    options.mode = mode.ok_or("one of --none, --today, --light, --light-window, --light-uia")?;
    if measure != options.out.is_some() {
        return Err("--measure or --reader, and --out, go together".to_string());
    }
    Ok(options)
}

/// `count` made-up entries with a spread of names, types, sizes and ages; one
/// in twenty is a folder. Their icons are asked by extension: no file.
fn made_up(count: usize) -> Listing {
    const WORDS: [&str; 12] = [
        "alpha",
        "budget",
        "crate",
        "delta",
        "engine",
        "frame",
        "gamma",
        "holiday",
        "index",
        "journal",
        "kernel",
        "a much longer name that has to be cut somewhere in the column",
    ];
    const TYPES: [&str; 8] = ["rs", "md", "txt", "png", "jpg", "pdf", "zip", "exe"];
    const SIZES: [u64; 6] = [0, 900, 40_000, 3_000_000, 200_000_000, 2_000_000_000];
    /// 2026-01-01 as a `FILETIME`, and a day.
    const START: i64 = 134_116_992_000_000_000;
    const DAY: i64 = 864_000_000_000;
    let mut icons = IconIndex::new(false);
    let mut listing = Listing::default();
    for at in 0..count {
        let folder = at % 20 == 0;
        let word = WORDS[at % WORDS.len()];
        let name = if folder {
            format!("{word} {at:06}")
        } else {
            format!("{word} {at:06}.{}", TYPES[at / 3 % TYPES.len()])
        };
        let name: Vec<u16> = name.encode_utf16().collect();
        let attributes = if folder {
            FILE_ATTRIBUTE_DIRECTORY.0
        } else {
            FILE_ATTRIBUTE_NORMAL.0
        };
        let size = if folder {
            0
        } else {
            SIZES[at / 7 % SIZES.len()]
        };
        listing.push(&name, attributes, size, START + (at % 300) as i64 * DAY);
        let icon = icons.index(&[], &name, attributes);
        listing.entry_mut(at).icon = icon;
    }
    listing
}

/// What `folder` holds, read here and now. Nothing in it is opened.
fn of_folder(folder: &str) -> std::result::Result<Listing, String> {
    let path = std::path::absolute(folder).map_err(|error| error.to_string())?;
    let text = path.display().to_string();
    // A root keeps its separator (`C:\`).
    let trimmed = text.trim_end_matches('\\');
    let dir: Vec<u16> = trimmed.encode_utf16().collect();
    let mut icons = IconIndex::new(false);
    let mut listing = Listing::default();
    enumerate(
        &dir,
        Method::HandleInfo,
        &mut |name, attributes, size, modified| {
            listing.push(name, attributes, size, modified);
            let last = listing.len() - 1;
            listing.entry_mut(last).icon = icons.index(&dir, name, attributes);
            true
        },
    )
    .map_err(|error| format!("{folder}: {}", describe(&error)))?;
    Ok(listing)
}

fn load(options: &Options) -> std::result::Result<Listing, String> {
    let mut listing = match options.rows {
        Some(count) => made_up(count),
        None => of_folder(options.folder.as_deref().unwrap_or("."))?,
    };
    listing.sort(SortKey::Name, false, Collation::Fast);
    listing.shrink();
    Ok(listing)
}

struct App {
    listing: Rc<Listing>,
    mode: Mode,
    list: List,
    status: HWND,
    measured: bool,
}

impl App {
    fn create(&mut self, window: HWND) -> Result<()> {
        // SAFETY: plain child creation.
        self.status = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                STATUSCLASSNAMEW,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(window),
                None,
                None,
                None,
            )
        }?;
        let listing = self.listing.clone();
        self.list = match self.mode {
            Mode::None => List::None,
            Mode::Today => List::Today(today::create(window, listing)?),
            Mode::Light => List::Light(light::create(window, listing, Buffer::Row, false)?),
            Mode::LightUia => List::Light(light::create(window, listing, Buffer::Row, true)?),
            Mode::LightWindow => {
                List::Light(light::create(window, listing, Buffer::Window, false)?)
            }
        };
        if !self.measured {
            // SAFETY: our own window.
            unsafe { SetTimer(Some(window), STATUS_TIMER, 1000, None) };
        }
        Ok(())
    }

    fn layout(&self, window: HWND) {
        let (width, height) = window::client_size(window);
        let mut bar = RECT::default();
        // SAFETY: our own windows.
        unsafe {
            SendMessageW(self.status, WM_SIZE, None, None);
            let _ = GetWindowRect(self.status, &mut bar);
            if !self.list.is_none() {
                let height = height - (bar.bottom - bar.top);
                let _ = MoveWindow(self.list.hwnd(), 0, 0, width, height, true);
            }
        }
        if matches!(self.list, List::Light(_)) {
            light::place_header();
        }
    }

    /// Interactive only: while measuring, the bar keeps its first text.
    fn show_status(&self) {
        let text = if self.measured {
            format!("{} | measuring: please do not touch", self.mode.name())
        } else {
            format!(
                "{} | {} items | {} selected | private WS {} | F9 trim",
                self.mode.name(),
                self.listing.rows(),
                self.list.selected(),
                metrics::mb(metrics::memory().private_working_set),
            )
        };
        let text = wide(&text);
        // SAFETY: a NUL-terminated text for our own status bar.
        unsafe {
            SendMessageW(
                self.status,
                SB_SETTEXTW,
                Some(WPARAM(0)),
                Some(LPARAM(text.as_ptr() as isize)),
            )
        };
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        window: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CREATE => {
                if self.create(window).is_err() {
                    return Some(LRESULT(-1));
                }
                self.layout(window);
                self.show_status();
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.layout(window);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                if !self.list.is_none() {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(self.list.hwnd())) };
                }
                Some(LRESULT(0))
            }
            WM_NOTIFY => today::on_notify(window, lparam),
            WM_CHANGED => {
                if !self.measured {
                    self.show_status();
                }
                Some(LRESULT(0))
            }
            light::WM_TRIM => {
                metrics::trim();
                self.show_status();
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == STATUS_TIMER => {
                self.show_status();
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == measure::TIMER => {
                measure::on_timer(window);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == uia::run::TIMER => {
                uia::run::on_timer(window);
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        window,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The window, not yet shown: 880 by 900 at 100 %.
fn make_window(class: &str, mode: Mode, listing: Rc<Listing>, measured: bool) -> Result<HWND> {
    // SAFETY: once, on the thread that asks the shell for icons.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // SAFETY: a plain query.
    let dpi = unsafe { GetDpiForSystem() };
    let title = format!("s19-light — {}", mode.name());
    let spec = WindowSpec::new(class, &title)
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds(
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (scale(880, dpi), scale(900, dpi)),
        );
    let app = App {
        listing,
        mode,
        list: List::None,
        status: HWND::default(),
        measured,
    };
    window::create(&spec, Box::new(app))
}

fn run() -> std::result::Result<(), String> {
    let options = options(std::env::args().skip(1))?;
    // The icons of types are asked from the shell, which wants COM.
    // SAFETY: once more on this thread is harmless.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let listing = Rc::new(load(&options)?);
    let rows = listing.rows();
    let fail = |error: windows::core::Error| describe(&error);
    let window = make_window(
        "YpoLite.YPlore.S19",
        options.mode,
        listing,
        options.out.is_some(),
    )
    .map_err(fail)?;
    let show = if options.maximized {
        SW_SHOWMAXIMIZED
    } else {
        SW_SHOW
    };
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(window, show) };
    let list = list_of(window);
    if !list.is_none() {
        // SAFETY: our own child.
        let _ = unsafe { SetFocus(Some(list.hwnd())) };
    }
    let data = options.data().to_string();
    if options.reader
        && let Some(out) = options.out.clone()
    {
        uia::run::start(uia::run::Asked {
            window,
            list: list.hwnd(),
            mode: options.mode.name(),
            data,
            rows,
            out,
        });
    } else if let Some(out) = options.out {
        measure::start(measure::Asked {
            window,
            list,
            mode: options.mode,
            data,
            rows,
            maximized: options.maximized,
            out,
        });
    }
    window::run_message_loop().map_err(fail)
}

/// For the checks: the second row selected, whichever the list.
#[cfg(test)]
pub fn select_second(list: List) {
    match list {
        List::None => {}
        List::Today(hwnd) => today::select_row(hwnd, 1),
        List::Light(_) => light::pick(1, light::Pick::Only),
    }
}

/// The list in `window`, found by its class: the window's state is its own.
pub fn list_of(window: HWND) -> List {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::w;
    let child = |class: PCWSTR| {
        // SAFETY: a search among our own window's children.
        unsafe { FindWindowExW(Some(window), None, class, PCWSTR::null()) }.ok()
    };
    if let Some(hwnd) = child(w!("YpoLite.YPlore.S19.List")) {
        List::Light(hwnd)
    } else if let Some(hwnd) = child(windows::Win32::UI::Controls::WC_LISTVIEW) {
        List::Today(hwnd)
    } else {
        List::None
    }
}

/// `--client <window> read|walk <report>`: S20's client, which this program
/// starts itself. `None` when not asked for.
fn as_client() -> Option<std::result::Result<(), String>> {
    let mut arguments = std::env::args().skip(1);
    if arguments.next()? != "--client" {
        return None;
    }
    let asked = (|| {
        let hwnd: isize = arguments.next()?.parse().ok()?;
        let task = uia::client::Task::of_name(&arguments.next()?)?;
        Some((hwnd, task, PathBuf::from(arguments.next()?)))
    })();
    Some(match asked {
        Some((hwnd, task, report)) => {
            uia::client::run_process(hwnd, task, &report).map_err(|error| error.to_string())
        }
        None => Err("--client needs a window, a task and a file".to_string()),
    })
}

fn main() {
    if let Err(problem) = as_client().unwrap_or_else(run) {
        // There is no console: `run.ps1` reads the exit code.
        eprintln!("{problem}");
        std::process::exit(1);
    }
}
