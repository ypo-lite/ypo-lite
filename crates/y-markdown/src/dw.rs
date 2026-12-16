//! S4b: the DirectWrite renderer, for colour emoji and finer text.
//!
//! What it costs is the point of the spike, so it follows what the suite
//! already measured (`y_core::overlay::color_text`): a **software** render
//! target (the default one loads the GPU driver), the libraries mapped by
//! hand when first needed and unmapped by [`Surface::idle`], so that GDI mode
//! never loads them and a window left alone gives them back. The factories
//! loader below is a copy of `core`'s private one: if this renderer stays,
//! the loader moves to `core` and is shared.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{FreeLibrary, HMODULE, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE,
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory, IDWriteFontCollection,
    IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::core::{Error, GUID, HRESULT, Interface, PCSTR, PCWSTR, Result, w};
use y_core::paint::{Font, Rect, Rgba};

use crate::layout::Measure;
use crate::render::{Band, Surface};

type CreateD2d = unsafe extern "system" fn(
    D2D1_FACTORY_TYPE,
    *const GUID,
    *const c_void,
    *mut *mut c_void,
) -> HRESULT;
type CreateDwrite =
    unsafe extern "system" fn(DWRITE_FACTORY_TYPE, *const GUID, *mut *mut c_void) -> HRESULT;

/// The two libraries, unmapped when dropped.
struct Mapped {
    d2d1: HMODULE,
    dwrite: HMODULE,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: the handles came from `LoadLibraryW`, freed once.
        unsafe {
            let _ = FreeLibrary(self.dwrite);
            let _ = FreeLibrary(self.d2d1);
        }
    }
}

/// Everything alive while the renderer is. Fields drop in order: the
/// interfaces go before the libraries they come from.
struct Live {
    formats: HashMap<(Font, i32), IDWriteTextFormat>,
    brush: ID2D1SolidColorBrush,
    target: ID2D1DCRenderTarget,
    dwrite: IDWriteFactory,
    _d2d: ID2D1Factory,
    _mapped: Mapped,
}

impl Live {
    fn load(overlay: bool) -> Result<Self> {
        // SAFETY: both functions are looked up by their documented names and
        // have the signatures declared above; the libraries stay mapped as
        // long as `Live` does, which is past every use of the pointers.
        unsafe {
            let d2d1 = LoadLibraryW(w!("d2d1.dll"))?;
            let dwrite_lib = match LoadLibraryW(w!("dwrite.dll")) {
                Ok(lib) => lib,
                Err(error) => {
                    let _ = FreeLibrary(d2d1);
                    return Err(error);
                }
            };
            let mapped = Mapped {
                d2d1,
                dwrite: dwrite_lib,
            };
            let create_d2d: CreateD2d = std::mem::transmute(
                GetProcAddress(d2d1, PCSTR(c"D2D1CreateFactory".as_ptr().cast()))
                    .ok_or_else(Error::from_thread)?,
            );
            let create_dwrite: CreateDwrite = std::mem::transmute(
                GetProcAddress(dwrite_lib, PCSTR(c"DWriteCreateFactory".as_ptr().cast()))
                    .ok_or_else(Error::from_thread)?,
            );
            let mut raw = std::ptr::null_mut();
            create_d2d(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                &ID2D1Factory::IID,
                std::ptr::null(),
                &mut raw,
            )
            .ok()?;
            let d2d = ID2D1Factory::from_raw(raw);
            let mut raw = std::ptr::null_mut();
            create_dwrite(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory::IID, &mut raw).ok()?;
            let dwrite = IDWriteFactory::from_raw(raw);

            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    // An overlay is drawn over what is there, so it keeps its
                    // alpha (and its text is grayscale: ClearType needs an
                    // opaque backdrop); the full renderer owns its pixels.
                    alphaMode: if overlay {
                        D2D1_ALPHA_MODE_PREMULTIPLIED
                    } else {
                        D2D1_ALPHA_MODE_IGNORE
                    },
                },
                // 96: a DIP is a pixel, so sizes are in pixels like GDI's.
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let target = d2d.CreateDCRenderTarget(&properties)?;
            target.SetTextAntialiasMode(if overlay {
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
            } else {
                D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
            });
            let brush = target.CreateSolidColorBrush(&color(Rgba(0, 0, 0, 255)), None)?;
            Ok(Self {
                formats: HashMap::new(),
                brush,
                target,
                dwrite,
                _d2d: d2d,
                _mapped: mapped,
            })
        }
    }

    fn format(&mut self, font: Font, size: f32) -> Result<IDWriteTextFormat> {
        let key = (font, size.round() as i32);
        if let Some(format) = self.formats.get(&key) {
            return Ok(format.clone());
        }
        let (family, bold, italic) = match font {
            Font::Mono => (w!("Consolas"), false, false),
            Font::MonoStyled { weight, italic } => (w!("Consolas"), weight >= 600, italic),
            Font::UiBold => (w!("Segoe UI"), true, false),
            Font::UiItalic => (w!("Segoe UI"), false, true),
            Font::UiBoldItalic => (w!("Segoe UI"), true, true),
            Font::Ui => (w!("Segoe UI"), false, false),
            Font::Icon if y_core::paint::icon_face() == "Segoe Fluent Icons" => {
                (w!("Segoe Fluent Icons"), false, false)
            }
            Font::Icon => (w!("Segoe MDL2 Assets"), false, false),
        };
        let style: DWRITE_FONT_STYLE = if italic {
            DWRITE_FONT_STYLE_ITALIC
        } else {
            DWRITE_FONT_STYLE_NORMAL
        };
        // SAFETY: a family name that is a NUL-terminated constant.
        let format = unsafe {
            let format = self.dwrite.CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None::<&IDWriteFontCollection>,
                if bold {
                    DWRITE_FONT_WEIGHT_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                key.1 as f32,
                w!(""),
            )?;
            // One line, centred vertically in its rectangle like the GDI path.
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format
        };
        self.formats.insert(key, format.clone());
        Ok(format)
    }
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(c.0) / 255.0,
        g: f32::from(c.1) / 255.0,
        b: f32::from(c.2) / 255.0,
        a: f32::from(c.3) / 255.0,
    }
}

fn rect_f(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

/// The DirectWrite surface: nothing is loaded until it is first used, and
/// [`Surface::idle`] puts everything back.
pub struct Dw {
    live: Option<Live>,
    /// Draws over the pixels there instead of owning the band.
    overlay: bool,
}

impl Dw {
    /// `None` when Direct2D or DirectWrite cannot be started here.
    pub fn new() -> Option<Dw> {
        let mut dw = Dw::lazy(false);
        dw.live().is_some().then_some(dw)
    }

    /// Nothing is loaded until something is drawn or measured.
    pub fn lazy(overlay: bool) -> Dw {
        Dw {
            live: None,
            overlay,
        }
    }

    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    fn live(&mut self) -> Option<&mut Live> {
        if self.live.is_none() {
            self.live = Live::load(self.overlay).ok();
        }
        self.live.as_mut()
    }
}

/// Whether Direct2D's library is mapped into this process.
pub fn d2d_mapped() -> bool {
    // SAFETY: a lookup by name, which maps nothing.
    unsafe { GetModuleHandleW(w!("d2d1.dll")) }.is_ok()
}

impl Measure for Dw {
    fn text_width(&mut self, text: &str, font: Font, size: f32) -> f32 {
        let guess = text.chars().count() as f32 * size * 0.55;
        let Some(live) = self.live() else {
            return guess;
        };
        let Ok(format) = live.format(font, size) else {
            return guess;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: a layout made and measured here, then dropped.
        unsafe {
            let Ok(layout) = live
                .dwrite
                .CreateTextLayout(&wide, &format, 100_000.0, 1_000.0)
            else {
                return guess;
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            match layout.GetMetrics(&mut metrics) {
                Ok(()) => metrics.widthIncludingTrailingWhitespace,
                Err(_) => guess,
            }
        }
    }
}

impl Surface for Dw {
    fn begin(&mut self, hdc: HDC, band: Band, background: Rgba) {
        let overlay = self.overlay;
        let Some(live) = self.live() else {
            return;
        };
        let bounds = RECT {
            left: band.left,
            top: band.top,
            right: band.left + band.w,
            bottom: band.top + band.h,
        };
        // SAFETY: `hdc` is the paint DC of the caller, valid for the band.
        unsafe {
            if live.target.BindDC(hdc, &bounds).is_ok() {
                live.target.BeginDraw();
                if !overlay {
                    live.target.Clear(Some(&color(background)));
                }
            }
        }
    }

    fn text(&mut self, rect: Rect, text: &str, font: Font, size: f32, c: Rgba) {
        let Some(live) = self.live() else {
            return;
        };
        let Ok(format) = live.format(font, size) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: drawing between `begin` and `end` on our own target.
        unsafe {
            live.brush.SetColor(&color(c));
            live.target.DrawText(
                &wide,
                &format,
                &rect_f(rect),
                &live.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn fill(&mut self, rect: Rect, radius: f32, c: Rgba) {
        let Some(live) = self.live() else {
            return;
        };
        // Whole pixels, as the GDI path: crisp edges.
        let (x, y) = (rect.x.round(), rect.y.round());
        let snapped = Rect::new(
            x,
            y,
            (rect.x + rect.w).round() - x,
            (rect.y + rect.h).round() - y,
        );
        // SAFETY: drawing between `begin` and `end` on our own target.
        unsafe {
            live.brush.SetColor(&color(c));
            if radius > 0.0 {
                let rounded = D2D1_ROUNDED_RECT {
                    rect: rect_f(snapped),
                    radiusX: radius,
                    radiusY: radius,
                };
                live.target.FillRoundedRectangle(&rounded, &live.brush);
            } else {
                live.target.FillRectangle(&rect_f(snapped), &live.brush);
            }
        }
    }

    fn end(&mut self, _hdc: HDC, _left: i32, _band_top: i32) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        // SAFETY: closes the `BeginDraw` of `begin`. A lost target is rebuilt
        // at the next band.
        if unsafe { live.target.EndDraw(None, None) }.is_err() {
            self.live = None;
        }
    }

    /// Its drawing reaches the window's DC in `end`: pictures come after.
    fn band_dc(&self) -> Option<HDC> {
        None
    }

    fn idle(&mut self) {
        self.live = None;
    }

    fn idle_after_ms(&self) -> Option<u32> {
        Some(3000)
    }

    fn name(&self) -> String {
        let state = if self.live.is_some() {
            "live"
        } else {
            "released"
        };
        format!("DirectWrite {state}")
    }
}
