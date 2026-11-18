//! Renderer 3, Direct2D + DirectWrite on an HWND render target: the easiest
//! to write (anti-aliasing, alpha, text layout all built in), at the cost
//! of a Direct3D device and the GPU driver's user-mode DLLs in the process.
//! The target is premultiplied BGRA so a transparent strip can let Mica
//! through; whether DWM honours that alpha for an HWND target is one of the
//! things this spike shows.

use std::collections::HashMap;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows::core::{HSTRING, w};

use crate::painter::{Align, Font, Painter, Rect, Rgba, icon_face};

pub struct D2d {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: Option<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)>,
    size: (u32, u32),
    formats: HashMap<(Font, i32, bool), IDWriteTextFormat>,
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.0 as f32 / 255.0,
        g: c.1 as f32 / 255.0,
        b: c.2 as f32 / 255.0,
        a: c.3 as f32 / 255.0,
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

impl D2d {
    pub fn new() -> windows::core::Result<Self> {
        // SAFETY: plain factory creation.
        unsafe {
            Ok(Self {
                factory: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                target: None,
                size: (0, 0),
                formats: HashMap::new(),
            })
        }
    }

    fn format(&mut self, font: Font, size: f32, center: bool) -> Option<IDWriteTextFormat> {
        let key = (font, size.round() as i32, center);
        if let Some(format) = self.formats.get(&key) {
            return Some(format.clone());
        }
        let face = HSTRING::from(match font {
            Font::Ui => "Segoe UI",
            Font::Icon => icon_face(),
        });
        // SAFETY: a text format from our factory, configured once.
        let format = unsafe {
            let format = self
                .write
                .CreateTextFormat(
                    &face,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    key.1 as f32,
                    w!("en-us"),
                )
                .ok()?;
            let _ = format.SetTextAlignment(if center {
                DWRITE_TEXT_ALIGNMENT_CENTER
            } else {
                DWRITE_TEXT_ALIGNMENT_LEADING
            });
            let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            if let Ok(sign) = self.write.CreateEllipsisTrimmingSign(&format) {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = format.SetTrimming(&trimming, &sign);
            }
            format
        };
        self.formats.insert(key, format.clone());
        Some(format)
    }
}

impl Painter for D2d {
    fn name(&self) -> &'static str {
        "Direct2D"
    }

    fn has_alpha(&self) -> bool {
        true
    }

    fn begin(&mut self, hwnd: HWND, width: i32, height: i32, _base: Rgba) {
        let size = (width.max(1) as u32, height.max(1) as u32);
        if self.target.is_none() {
            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                // 96: one unit is one physical pixel, like the other renderers.
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: size.0,
                    height: size.1,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: a render target for our own window.
            self.target = unsafe {
                self.factory
                    .CreateHwndRenderTarget(&properties, &window)
                    .ok()
                    .and_then(|target| {
                        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                        let brush = target
                            .CreateSolidColorBrush(&color(Rgba::rgb(0)), None)
                            .ok()?;
                        Some((target, brush))
                    })
            };
            self.size = size;
        } else if self.size != size {
            if let Some((target, _)) = &self.target {
                // SAFETY: our own target.
                let _ = unsafe {
                    target.Resize(&D2D_SIZE_U {
                        width: size.0,
                        height: size.1,
                    })
                };
            }
            self.size = size;
        }
        if let Some((target, _)) = &self.target {
            // SAFETY: our own target; ended in `end`.
            unsafe { target.BeginDraw() };
        }
    }

    fn clear(&mut self, c: Rgba) {
        if let Some((target, _)) = &self.target {
            // SAFETY: inside BeginDraw/EndDraw.
            unsafe { target.Clear(Some(&color(c))) };
        }
    }

    fn fill(&mut self, r: Rect, radius: f32, c: Rgba) {
        let Some((target, brush)) = &self.target else {
            return;
        };
        // SAFETY: inside BeginDraw/EndDraw.
        unsafe {
            brush.SetColor(&color(c));
            if radius <= 0.0 {
                target.FillRectangle(&rect_f(r), brush);
            } else {
                let rounded = D2D1_ROUNDED_RECT {
                    rect: rect_f(r),
                    radiusX: radius,
                    radiusY: radius,
                };
                target.FillRoundedRectangle(&rounded, brush);
            }
        }
    }

    fn text(&mut self, r: Rect, text: &str, font: Font, size: f32, c: Rgba, align: Align) {
        let Some(format) = self.format(font, size, align == Align::Center) else {
            return;
        };
        let Some((target, brush)) = &self.target else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: inside BeginDraw/EndDraw.
        unsafe {
            brush.SetColor(&color(c));
            target.DrawText(
                &wide,
                &format,
                &rect_f(r),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn end(&mut self, _hdc: HDC) {
        let Some((target, _)) = &self.target else {
            return;
        };
        // SAFETY: ends the BeginDraw of `begin`.
        if unsafe { target.EndDraw(None, None) }.is_err() {
            // Device lost (D2DERR_RECREATE_TARGET) or similar: start over.
            self.target = None;
        }
    }
}
