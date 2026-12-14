//! A window that shows a Markdown file through the preview control
//! ([`View`]): the smallest host of it.
//!
//! `md-view <file.md>`; `--dark` for the dark colours. Drag to select, Ctrl+C
//! copies the text, Ctrl+Shift+C the Markdown; a link is opened by the system,
//! and a right click on one copies its address. A click on a picture shows it
//! larger; a right click on a picture copies it. The file is cut into segments (`doc.rs`); the ones
//! near the view are laid out for the window's width and painted in bands.
//! `--renderer=gdi|directwrite|auto` (default auto: GDI, and DirectWrite only
//! for emoji). The title bar
//! says what it costs: segments, items held, the last layout's
//! time, and the process's private bytes.

#![windows_subsystem = "windows"]

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, DispatchMessageW, GetMessageW, MSG, PostQuitMessage, SW_SHOW, TranslateMessage,
    WINDOW_EX_STYLE, WM_CAPTURECHANGED, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_TIMER,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use y_core::paint::Gdi;
use y_core::window::{self, WindowHandler, WindowSpec, client_size, hiword, lparam_point};
use y_markdown::render::{AutoSurface, GdiSurface, Surface};
use y_markdown::{Ctx, Place, Theme, View, dw};
use y_text::source::Source;

fn private_mb() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: a valid out pointer and the size of its type.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) }.ok();
    c.PagefileUsage as f64 / 1_048_576.0
}

/// The timer that gives the renderer's memory back when nothing is painted.
const IDLE_TIMER: usize = 1;

struct App {
    name: String,
    /// The text, lent to the view at each call: it is the file here, it is
    /// the editor's buffer in y-dit.
    source: Option<Source>,
    view: Option<View>,
    surface: Box<dyn Surface>,
    title: String,
    backdrop: Gdi,
}

/// Runs `$body` with the view and what it needs for one call.
macro_rules! with_view {
    ($app:ident, |$view:ident, $ctx:ident| $body:expr) => {
        if let (Some($view), Some(source)) = ($app.view.as_mut(), $app.source.as_mut()) {
            let $ctx = &mut Ctx {
                surface: &mut *$app.surface,
                source,
            };
            $body;
        }
    };
}

impl App {
    fn new() -> Self {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let path = args
            .iter()
            .find(|a| !a.starts_with("--"))
            .cloned()
            .unwrap_or_default();
        let has = |flag: &str| args.iter().any(|a| a == flag);
        let surface: Box<dyn Surface> = if has("--renderer=gdi") {
            Box::new(GdiSurface(Gdi::new()))
        } else if has("--renderer=directwrite") {
            match dw::Dw::new() {
                Some(dw) => Box::new(dw),
                None => Box::new(GdiSurface(Gdi::new())),
            }
        } else {
            Box::new(AutoSurface::new())
        };
        let mut source = Source::open(Path::new(&path)).ok();
        let view = source.as_mut().map(|s| {
            let mut view = View::new(s);
            let file = std::path::absolute(&path).ok();
            view.doc_mut()
                .set_base(file.and_then(|f| f.parent().map(Into::into)));
            if has("--dark") {
                view.doc_mut().set_theme(Theme::dark());
            }
            view
        });
        Self {
            name: path.rsplit(['\\', '/']).next().unwrap_or("").to_string(),
            view,
            source,
            surface,
            title: String::new(),
            backdrop: Gdi::new(),
        }
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: the paint of this window, ended below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let (w, h) = client_size(hwnd);
        let scale = window::dpi_scale(hwnd);
        let place = Place::whole(w, h);
        with_view!(self, |view, ctx| if view.enlarged().is_some() {
            // The page and the picture over it, in one buffer.
            self.backdrop.begin(w, h, view.doc().theme().bg);
            view.paint(ctx, self.backdrop.dc(), place, scale);
            view.paint_picture(ctx, self.backdrop.dc(), place);
            self.backdrop.end_at(hdc, 0, 0);
        } else {
            view.paint(ctx, hdc, place, scale);
        });
        // SAFETY: closes the paint begun above.
        let _ = unsafe { EndPaint(hwnd, &ps) };
        if let Some(ms) = self.surface.idle_after_ms() {
            window::set_timer(hwnd, IDLE_TIMER, ms);
        }
        self.update_title(hwnd);
    }

    fn update_title(&mut self, hwnd: HWND) {
        let title = match self.view.as_ref().map(View::doc) {
            Some(doc) => format!(
                "{} ({:.1} MB) - {} segments, {} items, layout {:.1} ms - {}, d2d1 {} - private {:.1} MB",
                self.name,
                doc.size() as f64 / 1_048_576.0,
                doc.segments(),
                doc.items_held(),
                doc.layout_ms,
                self.surface.name(),
                if dw::d2d_mapped() {
                    "mapped"
                } else {
                    "not mapped"
                },
                private_mb()
            ),
            None => "md-view: give a Markdown file".to_string(),
        };
        if title != self.title {
            window::set_text(hwnd, &title);
            self.title = title;
        }
    }

    fn key(&mut self, hwnd: HWND, vk: u16) {
        let ctrl = y_core::keyboard::is_down(VK_CONTROL);
        if ctrl && vk == u16::from(b'C') {
            let source_wanted = y_core::keyboard::is_down(VK_SHIFT);
            let mut text = None;
            with_view!(self, |view, ctx| text = if source_wanted {
                view.selected_source(ctx)
            } else {
                view.selected_text(ctx)
            });
            if let Some(text) = text {
                y_core::clipboard::set_text(hwnd, &text);
            }
            return;
        }
        with_view!(self, |view, ctx| if view.key(ctx, vk, ctrl) {
            window::invalidate(hwnd, None);
        });
    }

    fn mouse(&mut self, hwnd: HWND, msg: u32, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_LBUTTONDOWN => {
                window::capture_mouse(hwnd);
                let shift = y_core::keyboard::is_down(VK_SHIFT);
                with_view!(self, |view, ctx| view.mouse_down(ctx, x, y, shift));
                window::invalidate(hwnd, None);
            }
            WM_MOUSEMOVE => with_view!(self, |view, ctx| if view.dragging() {
                view.drag_to(ctx, x, y);
                window::invalidate(hwnd, None);
            } else {
                window::track_mouse_leave(hwnd);
                if view.hover(ctx, x, y) {
                    window::invalidate(hwnd, None);
                }
            }),
            WM_RBUTTONUP => with_view!(self, |view, ctx| if let Some(src) =
                view.picture_at(ctx, x, y)
            {
                if let Some((w, h, pixels)) = view.picture_pixels(&src) {
                    let png = view.picture_png(&src);
                    y_core::clipboard::set_image(hwnd, w, h, &pixels, png.as_deref());
                }
            } else if let Some(link) = view.link_at(ctx, x, y) {
                y_core::clipboard::set_text(hwnd, &link);
            }),
            _ => {
                let mut link = None;
                with_view!(self, |view, ctx| link = view.mouse_up(ctx));
                window::release_capture();
                window::invalidate(hwnd, None);
                if let Some(link) = link.filter(|l| l.starts_with("http")) {
                    y_core::shell::open(Path::new(&link));
                }
            }
        }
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
            WM_PAINT => self.paint(hwnd),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_SIZE => window::invalidate(hwnd, None),
            WM_MOUSEWHEEL => {
                let delta = hiword(wparam.0) as i16;
                with_view!(self, |view, ctx| if view.wheel(ctx, delta) {
                    window::invalidate(hwnd, None);
                });
            }
            WM_KEYDOWN => self.key(hwnd, wparam.0 as u16),
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP => {
                self.mouse(hwnd, msg, lparam);
            }
            WM_MOUSELEAVE => {
                if self.view.as_mut().is_some_and(View::leave) {
                    window::invalidate(hwnd, None);
                }
            }
            WM_CAPTURECHANGED => {
                if let Some(view) = self.view.as_mut() {
                    view.let_go();
                }
            }
            WM_TIMER if wparam.0 == IDLE_TIMER => {
                window::kill_timer(hwnd, IDLE_TIMER);
                self.surface.idle();
                self.update_title(hwnd);
            }
            WM_DESTROY => {
                // Torn down while live, Direct2D can take seconds to exit.
                self.surface.idle();
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
            }
            _ => return None,
        }
        Some(LRESULT(0))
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
