//! Layered overlay windows: what these applications show instead of a GUI.
//!
//! A snapping guide, a volume bar, a launcher popup — all of them are the same
//! thing: a borderless, always-on-top window that appears where the user is
//! looking, does not steal focus, and disappears again.
//!
//! The window is `WS_EX_LAYERED` and drawn with `UpdateLayeredWindow` from a
//! pixel buffer we own. That is the one path in Win32 that gives real
//! per-pixel alpha — soft shadows, rounded corners, translucency — with no
//! `WM_PAINT`, no flicker, and no compositing work of our own. The cost is
//! that we draw every pixel ourselves; [`Canvas`] is the brush.
//!
//! ```no_run
//! use y_core::monitor::Monitor;
//! use y_core::overlay::{Color, Font, Overlay, OverlaySpec, TextAlign};
//! # fn main() -> y_core::Result<()> {
//! let mut overlay = Overlay::new(&OverlaySpec::new("YpoLite.YCoustic.Volume", (240, 72)))?;
//!
//! let rect = overlay.bounds();
//! overlay.canvas_mut().clear(Color::rgba(24, 24, 28, 235));
//! let font = Font::new("Segoe UI", 20, false)?;
//! overlay.canvas_mut().draw_text("Volume 42%", rect, &font, Color::WHITE, TextAlign::Centre)?;
//! overlay.canvas_mut().round_corners(8);
//!
//! let monitor = Monitor::from_cursor()?;
//! overlay.show_at(monitor.centre(overlay.size()))?;
//! # Ok(())
//! # }
//! ```
//!
//! Nothing here is on a timer: an overlay that must fade out again is the
//! application's business (`SetTimer`, then [`Overlay::hide`]).

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GWL_EXSTYLE, GetWindowLongPtrW, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WINDOW_EX_STYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::Result;

use crate::window::{self, WindowHandler, WindowSpec};

mod canvas;
mod corners;

pub use crate::color::Color;
pub use crate::font::Font;
pub use canvas::Canvas;

// Colour text (DirectWrite, so emoji keep their colours) sits behind the
// `color-text` feature: it pulls Direct2D and DirectWrite into the process.
// Without the feature `ColorFont`/`draw_text_color` fall back to GDI, so
// callers need no `cfg` of their own.
#[cfg(feature = "color-text")]
mod color_text;
#[cfg(feature = "color-text")]
pub use color_text::{ColorFont, forget as forget_color_text, release as release_color_text};

/// Nothing to release without the `color-text` feature.
#[cfg(not(feature = "color-text"))]
pub fn release_color_text() -> bool {
    false
}

/// Nothing to forget without the `color-text` feature.
#[cfg(not(feature = "color-text"))]
pub fn forget_color_text() {}

/// Colour text drawn by a second copy of the application, so that DirectX is
/// never loaded in the application itself. The application [`request`]s it at
/// start-up; the copy, recognised by an argument the application chooses,
/// [`prerender`]s what the application will draw and ends in [`serve`].
///
/// Without the `color-text` feature there is no colour text and so nothing to
/// ask for: [`request`] fails, and the others do nothing.
pub mod color_helper {
    #[cfg(feature = "color-text")]
    pub use super::color_text::{prerender, request, serve};

    #[cfg(not(feature = "color-text"))]
    mod off {
        use crate::overlay::{Color, ColorFont, TextAlign};
        use windows::core::Result;

        pub fn request(_argument: &str) -> std::result::Result<usize, String> {
            Err("built without the color-text feature".to_owned())
        }

        pub fn serve(_prepare: impl FnOnce() -> Result<()>) -> ! {
            std::process::exit(0)
        }

        pub fn prerender(
            _text: &str,
            _size: (i32, i32),
            _font: &ColorFont,
            _color: Color,
            _align: TextAlign,
        ) -> Result<()> {
            Ok(())
        }
    }
    #[cfg(not(feature = "color-text"))]
    pub use off::{prerender, request, serve};
}
/// GDI stand-in for the DirectWrite `ColorFont`: same API, monochrome emoji.
#[cfg(not(feature = "color-text"))]
pub struct ColorFont(Font);

#[cfg(not(feature = "color-text"))]
impl ColorFont {
    pub fn new(family: &str, height: i32, bold: bool) -> Result<Self> {
        Font::new(family, height, bold).map(Self)
    }
}

#[cfg(not(feature = "color-text"))]
impl Canvas {
    /// See [`Canvas::draw_text`]; this is it, the `color-text` feature being off.
    pub fn draw_text_color(
        &mut self,
        text: &str,
        rect: RECT,
        font: &ColorFont,
        color: Color,
        align: TextAlign,
    ) -> Result<()> {
        self.draw_text(text, rect, &font.0, color, align)
    }
}

/// How [`Canvas::draw_text`] places a line in its rectangle.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Centre,
    Right,
}

/// What [`Overlay::new`] needs to know.
#[derive(Clone, Copy)]
pub struct OverlaySpec<'a> {
    /// Window class, unique in the process.
    pub class: &'a str,
    /// Size in physical pixels. A layered window's surface is fixed at this
    /// size; a different size means a different [`Overlay`].
    pub size: (i32, i32),
    /// Let mouse input fall through to whatever is underneath. The right
    /// default for anything purely informative — a guide, a badge, a HUD.
    pub click_through: bool,
    /// Let the window take keyboard focus (drop `WS_EX_NOACTIVATE`) instead
    /// of staying behind whatever the user was working in. The right choice
    /// for a popup driven as much by the keyboard as the mouse — e.g. an
    /// action grid with a key bound to each tile — where routing `WM_KEYDOWN`
    /// straight to the window is simpler and cheaper than a scoped
    /// `WH_KEYBOARD_LL` hook, and losing focus (`WM_KILLFOCUS`) is exactly
    /// the signal that means "the user clicked outside, close this". See
    /// [`Overlay::activate`].
    pub focusable: bool,
    /// See [`crate::window::WindowSpec::owner`] — set this whenever more
    /// than one [`Overlay`] from the same app needs to stay reliably
    /// stacked and visible together (e.g. a target-window highlight shown
    /// alongside its own action popup): two independent, owner-less
    /// `WS_EX_TOPMOST` popups have no Z-order relationship for Windows to
    /// maintain between them, and in practice only the one whose
    /// `SetWindowPos` "wins" ends up visible — sharing an owner is what
    /// fixes that.
    pub owner: Option<HWND>,
}

impl<'a> OverlaySpec<'a> {
    pub const fn new(class: &'a str, size: (i32, i32)) -> Self {
        Self {
            class,
            size,
            click_through: true,
            focusable: false,
            owner: None,
        }
    }

    /// The overlay reacts to the mouse; its handler receives the messages.
    pub const fn interactive(mut self) -> Self {
        self.click_through = false;
        self
    }

    /// The overlay can take keyboard focus — see [`OverlaySpec::focusable`].
    pub const fn focusable(mut self) -> Self {
        self.focusable = true;
        self
    }

    pub const fn with_owner(mut self, owner: HWND) -> Self {
        self.owner = Some(owner);
        self
    }
}

/// A layered, topmost, non-activating window and the pixels behind it.
pub struct Overlay {
    hwnd: HWND,
    canvas: Canvas,
    /// The global alpha applied on top of the per-pixel one (255 = none).
    opacity: Cell<u8>,
}

/// The `0..=255` alpha for an opacity in percent (above 100 counts as 100).
pub fn alpha_of_percent(percent: u32) -> u8 {
    ((percent.min(100) * 255 + 50) / 100) as u8
}

impl Overlay {
    /// Creates a hidden overlay. Draw into [`Overlay::canvas_mut`], then call
    /// [`Overlay::show_at`].
    pub fn new(spec: &OverlaySpec<'_>) -> Result<Self> {
        Self::with_handler(spec, Box::new(NoHandler))
    }

    /// Same, with a handler for the mouse and keyboard messages an
    /// interactive overlay wants (see [`OverlaySpec::interactive`]).
    pub fn with_handler(spec: &OverlaySpec<'_>, handler: Box<dyn WindowHandler>) -> Result<Self> {
        let mut ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        if !spec.focusable {
            ex_style |= WS_EX_NOACTIVATE;
        }
        if spec.click_through {
            ex_style |= WS_EX_TRANSPARENT;
        }

        // WS_EX_TOOLWINDOW keeps it out of Alt+Tab and the taskbar;
        // WS_EX_NOACTIVATE keeps the window the user was working in focused
        // — dropped for a `focusable` overlay, which wants the opposite.
        let mut window = WindowSpec::new(spec.class, "")
            .with_style(WS_POPUP, ex_style)
            .with_bounds((0, 0), spec.size);
        if let Some(owner) = spec.owner {
            window = window.with_owner(owner);
        }

        let hwnd = window::create(&window, handler)?;
        let canvas = match Canvas::new(spec.size) {
            Ok(canvas) => canvas,
            Err(error) => {
                let _ = unsafe { DestroyWindow(hwnd) };
                return Err(error);
            }
        };

        Ok(Self {
            hwnd,
            canvas,
            opacity: Cell::new(255),
        })
    }

    /// Sets a global alpha, `0..=255`, applied to the whole surface by the
    /// next [`Overlay::show_at`] or refresh: a fade, or a see-through bar,
    /// without redrawing the pixels. It persists until set again.
    pub fn set_opacity(&self, alpha: u8) {
        self.opacity.set(alpha);
    }

    pub fn opacity(&self) -> u8 {
        self.opacity.get()
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn size(&self) -> (i32, i32) {
        self.canvas.size
    }

    /// The whole surface, as a rectangle to draw into.
    pub fn bounds(&self) -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: self.canvas.size.0,
            bottom: self.canvas.size.1,
        }
    }

    pub fn canvas_mut(&mut self) -> &mut Canvas {
        &mut self.canvas
    }

    /// Pushes the current pixels to the screen at `position` and shows the
    /// window without activating it.
    pub fn show_at(&self, position: POINT) -> Result<()> {
        self.show_at_size(position, self.canvas.size)
    }

    /// [`Overlay::show_at`], showing only the top left `size` of the surface
    /// (clamped to it). A layered window's surface is fixed at creation, so
    /// a window whose height changes — a list that grows as results come in
    /// — is created at the largest size it will need and shown at the size
    /// in use; [`Overlay::refresh_size`] changes it later.
    pub fn show_at_size(&self, position: POINT, size: (i32, i32)) -> Result<()> {
        self.update(Some(position), size)?;

        // ShowWindow's BOOL return is not a success/failure code — unlike
        // almost every other BOOL-returning Win32 call here, it reports
        // whether the window was *previously* visible (0 = was hidden, the
        // ordinary case for a popup nobody has shown yet). Treating that
        // like an error via `.ok()?` was a real bug: it aborted `show_at`
        // right here — before the topmost re-assertion below ever ran —
        // on what was actually a normal, successful first show. Windows had
        // already made the window visible by this point regardless; only
        // this function's own bookkeeping thought it had failed. Silently
        // showing a second, unrelated overlay (e.g. `y-snap`'s target-window
        // focus border next to its action popup) after the first looked
        // exactly like this: only the first one's `show_at` ever got called
        // (the false "error" made the caller bail before showing the
        // second), so the second simply never appeared.
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };

        // Topmost is not sticky: a full-screen application taking over resets
        // the Z order, so re-assert it every time the overlay comes up.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        }
    }

    /// Pushes the current pixels to an already visible overlay, leaving it
    /// where it is — the redraw path of a HUD that changes while shown.
    pub fn refresh(&self) -> Result<()> {
        self.update(None, self.canvas.size)
    }

    /// [`Overlay::refresh`] at a different size, the top left of the surface:
    /// the window grows or shrinks in place, its top left staying where it is.
    pub fn refresh_size(&self, size: (i32, i32)) -> Result<()> {
        self.update(None, size)
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Gives this overlay the keyboard focus — only meaningful for one
    /// created with [`OverlaySpec::focusable`]; call it right after
    /// [`Overlay::show_at`], which shows the window without activating it.
    /// `SetForegroundWindow` first, matching HulK's `ShowActionOverlay`: it
    /// is what actually moves the *foreground* window, which `SetFocus`
    /// alone does not reliably do across processes.
    pub fn activate(&self) {
        let _ = unsafe { SetForegroundWindow(self.hwnd) };
        let _ = unsafe { SetFocus(Some(self.hwnd)) };
    }

    /// Turns mouse transparency on or off after creation, for an overlay that
    /// is only interactive some of the time.
    pub fn set_click_through(&self, click_through: bool) {
        let current = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) } as u32);
        let updated = if click_through {
            current | WS_EX_TRANSPARENT
        } else {
            WINDOW_EX_STYLE(current.0 & !WS_EX_TRANSPARENT.0)
        };
        unsafe { SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, updated.0 as isize) };
    }

    fn update(&self, position: Option<POINT>, size: (i32, i32)) -> Result<()> {
        let size = SIZE {
            cx: size.0.clamp(1, self.canvas.size.0),
            cy: size.1.clamp(1, self.canvas.size.1),
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: self.opacity.get(),
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                position.as_ref().map(|p| p as *const POINT),
                Some(&size),
                Some(self.canvas.dc()),
                Some(&source),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// The handler of an overlay that only ever shows pixels.
struct NoHandler;

impl WindowHandler for NoHandler {
    fn handle_message(
        &mut self,
        _hwnd: HWND,
        _msg: u32,
        _wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Option<LRESULT> {
        None
    }
}

#[cfg(test)]
mod tests;
