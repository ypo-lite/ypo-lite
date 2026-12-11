//! S4 spike: a window that shows a Markdown file, laid out by `layout.rs`.
//!
//! `md-view <file.md>`. Reads at most 1 MB of the file (cut at a blank line),
//! lays it all out for the window's width (again when the width changes), and
//! paints only the blocks in view. The title bar says what it cost: layout
//! time, items, and the process's private bytes.

#![windows_subsystem = "windows"]

mod layout;

use std::io::Read;
use std::time::Instant;

use layout::{BG, Item, Layout};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_NEXT, VK_PRIOR, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, DispatchMessageW, GetMessageW, MSG, PostQuitMessage, SW_SHOW, TranslateMessage,
    WINDOW_EX_STYLE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SIZE, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use y_core::paint::{Align, Gdi, Rect, Rgba};
use y_core::window::{self, WindowHandler, WindowSpec, client_size, hiword, lparam_point};

const LIMIT: usize = 1 << 20;
/// The text column's widest, and the scrollbar's width, at 100%.
const COLUMN: f32 = 860.0;
const BAR: f32 = 14.0;
const MARGIN: f32 = 24.0;

fn private_mb() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: a valid out pointer and the size of its type.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) }.ok();
    c.PagefileUsage as f64 / 1_048_576.0
}

/// The first megabyte of the file, cut at a blank line when there is more.
fn load(path: &str) -> (String, bool) {
    let Ok(file) = std::fs::File::open(path) else {
        return (format!("# Cannot open\n\n`{path}`"), false);
    };
    let mut bytes = Vec::new();
    let _ = file.take(LIMIT as u64 + 1).read_to_end(&mut bytes);
    let cut = bytes.len() > LIMIT;
    if cut {
        bytes.truncate(LIMIT);
        if let Some(at) = bytes.windows(2).rposition(|w| w == b"\n\n") {
            bytes.truncate(at + 2);
        }
    }
    (String::from_utf8_lossy(&bytes).into_owned(), cut)
}

struct App {
    name: String,
    text: String,
    cut: bool,
    gdi: Gdi,
    layout: Option<Layout>,
    /// The width (pixels) and scale the layout was made for.
    laid_for: (i32, u32),
    layout_ms: f64,
    scroll: f32,
    dragging: bool,
    title: String,
}

impl App {
    fn new() -> Self {
        let path = std::env::args().nth(1).unwrap_or_default();
        let (text, cut) = load(&path);
        Self {
            name: path.rsplit(['\\', '/']).next().unwrap_or("").to_string(),
            text,
            cut,
            gdi: Gdi::new(),
            layout: None,
            laid_for: (0, 0),
            layout_ms: 0.0,
            scroll: 0.0,
            dragging: false,
            title: String::new(),
        }
    }

    fn column(&self, width: i32, scale: f32) -> (f32, f32) {
        let room = (width as f32 - (BAR + 2.0 * MARGIN) * scale).max(120.0);
        let w = room.min(COLUMN * scale);
        let x = ((width as f32 - BAR * scale - w) / 2.0).max(MARGIN * scale);
        (x, w)
    }

    fn ensure_layout(&mut self, width: i32, scale: f32) {
        let key = (width, scale.to_bits());
        if self.layout.is_some() && self.laid_for == key {
            return;
        }
        let (_, w) = self.column(width, scale);
        let start = Instant::now();
        self.layout = Some(layout::build(&mut self.gdi, &self.text, w, scale));
        self.layout_ms = start.elapsed().as_secs_f64() * 1000.0;
        self.laid_for = key;
    }

    fn max_scroll(&self, height: i32) -> f32 {
        let total = self.layout.as_ref().map_or(0.0, |l| l.height);
        (total + 40.0 - height as f32).max(0.0)
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: the paint of this window, ended below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let (w, h) = client_size(hwnd);
        let scale = window::dpi_scale(hwnd);
        self.ensure_layout(w, scale);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll(h));

        self.gdi.begin(w, h, BG);
        self.gdi.clear(BG);
        let (left, _) = self.column(w, scale);
        let scroll = self.scroll;
        if let Some(layout) = &self.layout {
            let first = layout.blocks.partition_point(|b| b.bottom < scroll);
            for block in &layout.blocks[first..] {
                if block.top > scroll + h as f32 {
                    break;
                }
                for item in &layout.items[block.first..block.end] {
                    if item.bottom() < scroll {
                        continue;
                    }
                    match item {
                        Item::Text {
                            x,
                            y,
                            w,
                            h,
                            text,
                            font,
                            size,
                            color,
                        } => {
                            let rect = Rect::new(left + x, y - scroll, *w, *h);
                            self.gdi.text(rect, text, *font, *size, *color, Align::Left);
                        }
                        Item::Fill {
                            x,
                            y,
                            w,
                            h,
                            radius,
                            color,
                        } => {
                            let rect = Rect::new(left + x, y - scroll, *w, *h);
                            self.gdi.fill(rect, *radius, *color);
                        }
                    }
                }
            }
        }
        // The scrollbar: a thumb only.
        let max = self.max_scroll(h);
        if max > 0.0 {
            let total = max + h as f32;
            let bar = BAR * scale;
            let thumb = (h as f32 * h as f32 / total).max(24.0 * scale);
            let at = (h as f32 - thumb) * scroll / max;
            let rect = Rect::new(w as f32 - bar + 3.0 * scale, at, bar - 6.0 * scale, thumb);
            self.gdi.fill(rect, 4.0 * scale, Rgba(0x80, 0x80, 0x80, 0x70));
        }
        self.gdi.end(hdc);
        // SAFETY: closes the paint begun above.
        let _ = unsafe { EndPaint(hwnd, &ps) };

        let (items, blocks) = self
            .layout
            .as_ref()
            .map_or((0, 0), |l| (l.items.len(), l.blocks.len()));
        let shown = if self.cut { " (first 1 MB)" } else { "" };
        let title = format!(
            "{}{shown} - layout {:.0} ms, {items} items, {blocks} blocks - private {:.1} MB",
            self.name,
            self.layout_ms,
            private_mb()
        );
        if title != self.title {
            window::set_text(hwnd, &title);
            self.title = title;
        }
    }

    fn scroll_by(&mut self, hwnd: HWND, delta: f32) {
        self.scroll_to(hwnd, self.scroll + delta);
    }

    fn scroll_to(&mut self, hwnd: HWND, to: f32) {
        let (_, h) = client_size(hwnd);
        self.scroll = to.clamp(0.0, self.max_scroll(h));
        window::invalidate(hwnd, None);
    }

    /// The thumb's position from a mouse `y`.
    fn drag_to(&mut self, hwnd: HWND, y: i32) {
        let (_, h) = client_size(hwnd);
        let max = self.max_scroll(h);
        let fraction = (y as f32 / h.max(1) as f32).clamp(0.0, 1.0);
        self.scroll_to(hwnd, fraction * max);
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
        let scale = window::dpi_scale(hwnd);
        match msg {
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_SIZE => {
                window::invalidate(hwnd, None);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let notches = f32::from(hiword(wparam.0) as i16) / 120.0;
                self.scroll_by(hwnd, -notches * 66.0 * scale);
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                let (_, h) = client_size(hwnd);
                let page = h as f32 * 0.9;
                match wparam.0 as u16 {
                    k if k == VK_UP.0 => self.scroll_by(hwnd, -44.0 * scale),
                    k if k == VK_DOWN.0 => self.scroll_by(hwnd, 44.0 * scale),
                    k if k == VK_PRIOR.0 => self.scroll_by(hwnd, -page),
                    k if k == VK_NEXT.0 => self.scroll_by(hwnd, page),
                    k if k == VK_HOME.0 => self.scroll_to(hwnd, 0.0),
                    k if k == VK_END.0 => self.scroll_to(hwnd, f32::MAX),
                    _ => return None,
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_point(lparam);
                let (w, _) = client_size(hwnd);
                if x as f32 >= w as f32 - BAR * scale {
                    self.dragging = true;
                    window::capture_mouse(hwnd);
                    self.drag_to(hwnd, y);
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE if self.dragging => {
                let (_, y) = lparam_point(lparam);
                self.drag_to(hwnd, y);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                if self.dragging {
                    self.dragging = false;
                    window::release_capture();
                }
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn main() -> windows::core::Result<()> {
    let spec = WindowSpec::new("YpoLite.YDit.MdView", "md-view")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1000, 760));
    let hwnd = window::create(&spec, Box::new(App::new()))?;
    window::show(hwnd, SW_SHOW);
    let mut msg = MSG::default();
    // SAFETY: the standard message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
