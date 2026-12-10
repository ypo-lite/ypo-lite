//! What the HUD looks like, drawn: the colours, the shapes, the geometry of each
//! style and the one function that paints a reading into a canvas.
//!
//! Nothing here needs a window. The tray application draws into a layered window's
//! canvas, the mixer reuses the shapes and colours, and the settings app draws the
//! same pictures into a canvas of its own to show a preview ([`render`]), so
//! what it shows is what y-coustic draws and not a second copy of the rules.
//!
//! Draw order is fill, then text, then the vector shapes, with the corners rounded
//! last: GDI text zeroes alpha wherever it touches, and the corner cut has to see
//! the finished image.

use windows::Win32::Foundation::RECT;
use windows::core::Result;

use y_core::overlay::{Canvas, Color, Font, TextAlign, alpha_of_percent};
use y_core::theme;

use crate::config::{self, Style};
use crate::look::Look;
use crate::model::{self, Kind, Level, State};

pub mod layout;

use layout::{Geometry, PADDING};

/// How the HUD looks, from the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    /// The HUD's style.
    pub style: Style,
    /// Size in percent of the design size.
    pub scale: u32,
    /// Corner radius, in design pixels.
    pub radius: i32,
    /// Border width, in design pixels; `0` for none.
    pub border: i32,
    /// Opacity of the window, from 0 to 255.
    pub opacity: u8,
    /// The font's name.
    pub font: String,
    /// The colours the settings override.
    pub colors: config::Colors,
    /// Whether the pointer can use the HUD.
    pub interactive: bool,
    /// Light (`Some(false)`) or dark (`Some(true)`), or the system's (`None`).
    pub dark: Option<bool>,
}

impl Skin {
    /// The skin the HUD settings describe.
    pub fn of(settings: &config::HudConfig) -> Self {
        Self {
            style: settings.style,
            scale: settings.scale,
            radius: settings.radius as i32,
            border: settings.border as i32,
            opacity: alpha_of_percent(settings.opacity),
            font: settings.font.clone(),
            colors: settings.colors,
            interactive: settings.interactive,
            dark: None,
        }
    }

    /// Whether a window built for `other` serves this skin: its size, font and
    /// whether it takes the pointer are fixed at creation, the rest is drawn.
    pub fn same_window(&self, other: &Skin) -> bool {
        self.style == other.style
            && self.scale == other.scale
            && self.font == other.font
            && self.interactive == other.interactive
    }

    /// A design length in real pixels: the size setting, then the DPI.
    pub fn px(&self, dpi: u32, length: i32) -> i32 {
        length * self.scale as i32 * dpi as i32 / (100 * 96)
    }
}

/// The colours one picture is drawn with: the theme's, with what the settings override.
pub struct Palette {
    /// The background.
    pub panel: Color,
    /// The text and the application's name.
    pub text: Color,
    /// The empty part of the bar or ring.
    pub track: Color,
    /// The part of it the level fills.
    pub fill: Color,
    /// The glyph of the kind.
    pub glyph: Color,
}

impl Palette {
    /// The theme's colours, then what `<colors>` says: for everything, then for
    /// this kind. The microphone's bar is red while it is live, the state worth
    /// noticing, so the general `accent` does not reach it: only its own does.
    pub fn current(kind: Kind, muted: bool, colors: &config::Colors) -> Self {
        Self::for_theme(theme::is_dark(), kind, muted, colors)
    }

    /// [`Palette::current`] for a theme chosen by the caller: a preview shows light
    /// and dark whatever Windows is set to.
    pub fn for_theme(dark: bool, kind: Kind, muted: bool, colors: &config::Colors) -> Self {
        let mut palette = Self::base(dark, muted);
        let own = match kind {
            Kind::Master => &colors.master,
            Kind::Mic => &colors.microphone,
            Kind::App => &colors.application,
        };
        if kind == Kind::Mic && !muted {
            palette.fill = if dark {
                Color::rgb(0xE5, 0x6B, 0x66)
            } else {
                Color::rgb(0xC4, 0x2B, 0x1C)
            };
        }
        for tint in [&colors.all, own] {
            let is_own = std::ptr::eq(tint, own);
            palette.panel = tint.panel.unwrap_or(palette.panel);
            if let Some(text) = tint.text {
                palette.text = text;
                palette.glyph = text;
            }
            palette.track = tint.track.unwrap_or(palette.track);
            let accent = if kind == Kind::Mic && !is_own {
                None
            } else {
                tint.accent
            };
            if muted {
                palette.fill = tint.muted.unwrap_or(palette.fill);
            } else {
                palette.fill = accent.unwrap_or(palette.fill);
            }
        }
        palette
    }

    fn base(dark: bool, muted: bool) -> Self {
        if dark {
            Self {
                panel: Color::rgb(0x2B, 0x2B, 0x2B),
                text: Color::rgb(0xF2, 0xF2, 0xF2),
                track: Color::rgb(0x55, 0x55, 0x55),
                fill: if muted {
                    Color::rgb(0x8A, 0x8A, 0x8A)
                } else {
                    Color::rgb(0x60, 0xA5, 0xFA)
                },
                glyph: Color::rgb(0xF2, 0xF2, 0xF2),
            }
        } else {
            Self {
                panel: Color::rgb(0xF3, 0xF3, 0xF3),
                text: Color::rgb(0x1B, 0x1B, 0x1B),
                track: Color::rgb(0xC8, 0xC8, 0xC8),
                fill: if muted {
                    Color::rgb(0x9A, 0x9A, 0x9A)
                } else {
                    Color::rgb(0x00, 0x67, 0xC0)
                },
                glyph: Color::rgb(0x1B, 0x1B, 0x1B),
            }
        }
    }
}

/// Draws what the HUD shows into `canvas`: the volume of a `kind` (`None` when there
/// is no such device), with `look` for an application's name and icon, in `skin`
/// at `dpi`. The canvas is the size the style asks for at that scale; draw order
/// is fill, text, shapes, then the corners.
///
/// # Errors
///
/// When the text cannot be drawn into the canvas.
pub fn draw(
    canvas: &mut Canvas,
    font: &Font,
    skin: &Skin,
    dpi: u32,
    kind: Kind,
    state: Option<State>,
    look: Option<&Look>,
) -> Result<()> {
    let level = state.map_or(0.0, |state| state.level);
    let muted = state.is_none_or(|state| state.muted);
    let dark = skin.dark.unwrap_or_else(theme::is_dark);
    let palette = Palette::for_theme(dark, kind, muted, &skin.colors);
    let (width, height) = canvas.size();
    let px = |length: i32| skin.px(dpi, length);

    // In the `bar` style an application names itself on an upper row; the bar
    // and the percentage then share the lower one. Everything else is one row.
    let named = skin.style == Style::Bar && look.is_some() && state.is_some();
    let g = Geometry::new(skin.style, width, height, named, px);

    // Panel: opaque, so the text below has a uniform alpha to restore.
    canvas.clear(palette.panel);

    if let (Some(state), Some(rect)) = (state, g.text) {
        draw_percentage(canvas, font, skin.style, &palette, state, rect)?;
    }
    draw_glyph(canvas, &g, &palette, kind, (level, muted), look);

    if let (true, Some(look), Some(track)) = (named, look, g.track) {
        let name_rect = RECT {
            left: track.left,
            top: px(4),
            right: width - px(PADDING),
            bottom: g.row_top,
        };
        canvas.draw_text_ellipsis(&look.name, name_rect, font, palette.text, TextAlign::Left)?;
    }
    if state.is_none() {
        draw_missing(canvas, font, skin.style, &palette, &g, kind, &px)?;
    } else if let Some(track) = g.track {
        draw_track(canvas, &g, &palette, track, level);
    }

    finish(canvas, skin, &px, palette.track);
    Ok(())
}

/// The percentage (or "Muted"), in the place the style gives it.
fn draw_percentage(
    canvas: &mut Canvas,
    font: &Font,
    style: Style,
    palette: &Palette,
    state: State,
    rect: RECT,
) -> Result<()> {
    let text = if state.muted {
        "Muted".to_owned()
    } else {
        format!("{}%", model::to_percent(state.level))
    };
    let align = match style {
        Style::Bar => TextAlign::Right,
        Style::Text => TextAlign::Left,
        _ => TextAlign::Centre,
    };
    canvas.draw_text(&text, rect, font, palette.text, align)
}

/// The glyph of the kind, or the application's own icon when it has one at
/// the glyph's size. The pair is the level and whether it is muted.
fn draw_glyph(
    canvas: &mut Canvas,
    g: &Geometry,
    palette: &Palette,
    kind: Kind,
    (level, muted): (Level, bool),
    look: Option<&Look>,
) {
    let glyph = g.glyph.right - g.glyph.left;
    let waves = waves(level, muted);
    let side = glyph as f32;
    match look.and_then(|look| look.pixels.as_deref().map(|pixels| (look.size, pixels))) {
        Some((size, pixels)) if size == glyph => {
            canvas.blit(g.glyph.left, g.glyph.top, size, size, pixels);
        }
        _ => paint(
            canvas,
            g.glyph.left,
            g.glyph.top,
            glyph,
            glyph,
            palette.glyph,
            |x, y| in_glyph(kind, x / side, y / side, waves, muted),
        ),
    }
}

/// Nothing to set: says why, where the bar would be (a narrow style gets what
/// fits of it).
fn draw_missing(
    canvas: &mut Canvas,
    font: &Font,
    style: Style,
    palette: &Palette,
    g: &Geometry,
    kind: Kind,
    px: &impl Fn(i32) -> i32,
) -> Result<()> {
    let message = match style {
        Style::Bar | Style::Compact | Style::Text => RECT {
            left: g.glyph.right + px(PADDING * 3 / 4),
            top: 0,
            right: g.width - px(PADDING),
            bottom: g.height,
        },
        Style::VBar | Style::Ring => g.text.unwrap_or(RECT {
            left: 0,
            top: 0,
            right: g.width,
            bottom: g.height,
        }),
    };
    let align = match style {
        Style::VBar | Style::Ring => TextAlign::Centre,
        _ => TextAlign::Left,
    };
    canvas.draw_text_ellipsis(missing_text(kind), message, font, palette.text, align)
}

/// The track of the bar or ring and what of it the level fills.
fn draw_track(canvas: &mut Canvas, g: &Geometry, palette: &Palette, track: RECT, level: Level) {
    let (w, h) = (track.right - track.left, track.bottom - track.top);
    if g.ring() {
        let (outer, thickness) = (g.outer as f32, g.thickness as f32);
        paint(
            canvas,
            track.left,
            track.top,
            w,
            h,
            palette.track,
            |x, y| in_ring(x - outer, y - outer, outer, thickness),
        );
        if level > 0.0 {
            paint(canvas, track.left, track.top, w, h, palette.fill, |x, y| {
                in_arc(x - outer, y - outer, outer, thickness, level)
            });
        }
    } else if g.vertical() {
        paint(
            canvas,
            track.left,
            track.top,
            w,
            h,
            palette.track,
            |x, y| in_capsule(y, x, h as f32, w as f32),
        );
        let filled = fill_width(level, h, w);
        if filled > 0 {
            paint(
                canvas,
                track.left,
                track.bottom - filled,
                w,
                filled,
                palette.fill,
                |x, y| in_capsule(y, x, filled as f32, w as f32),
            );
        }
    } else {
        paint(
            canvas,
            track.left,
            track.top,
            w,
            h,
            palette.track,
            |x, y| in_capsule(x, y, w as f32, h as f32),
        );
        let filled = fill_width(level, w, h);
        if filled > 0 {
            paint(
                canvas,
                track.left,
                track.top,
                filled,
                h,
                palette.fill,
                |x, y| in_capsule(x, y, filled as f32, h as f32),
            );
        }
    }
}

/// The last step: the border, then the corners, which see the finished image.
fn finish(canvas: &mut Canvas, skin: &Skin, px: &impl Fn(i32) -> i32, border_color: Color) {
    let radius = px(skin.radius);
    let border = if skin.border > 0 {
        px(skin.border).max(1)
    } else {
        0
    };
    if border == 0 {
        canvas.round_corners(radius);
        return;
    }
    let (width, height) = canvas.size();
    for inset in 0..border {
        canvas.stroke_rect(
            RECT {
                left: inset,
                top: inset,
                right: width - inset,
                bottom: height - inset,
            },
            border_color,
        );
    }
    canvas.round_corners_with_border(radius, border, border_color);
}

/// Is (`dx`, `dy`), relative to the middle of a ring of outer radius `outer`
/// and band `thickness`, on the band?
fn in_ring(dx: f32, dy: f32, outer: f32, thickness: f32) -> bool {
    let distance = (dx * dx + dy * dy).sqrt();
    distance <= outer && distance >= outer - thickness
}

/// The part of the ring from the top, clockwise, as far as `level` (0 to 1),
/// with a round end at both ends of the arc.
fn in_arc(dx: f32, dy: f32, outer: f32, thickness: f32, level: Level) -> bool {
    let level = level.clamp(0.0, 1.0);
    let cap = thickness / 2.0;
    let middle = outer - cap;
    let angle_end = level * std::f32::consts::TAU;
    let at = |angle: f32| (middle * angle.sin(), -middle * angle.cos());
    let in_cap = |(cx, cy): (f32, f32)| (dx - cx).powi(2) + (dy - cy).powi(2) <= cap * cap;
    if in_cap(at(0.0)) || in_cap(at(angle_end)) {
        return true;
    }
    if !in_ring(dx, dy, outer, thickness) {
        return false;
    }
    let mut angle = dx.atan2(-dy);
    if angle < 0.0 {
        angle += std::f32::consts::TAU;
    }
    angle <= angle_end
}

/// What the HUD says when the device it was asked about does not exist.
fn missing_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Mic => "No microphone",
        Kind::Master => "No audio output",
        Kind::App => "No audio",
    }
}

/// Width of the filled part of the bar: nothing at silence, and never less
/// than the bar's height otherwise, so the rounded end stays a circle.
pub fn fill_width(level: Level, bar_width: i32, bar_height: i32) -> i32 {
    if level <= 0.0 {
        return 0;
    }
    ((bar_width as f32 * level.min(1.0)).round() as i32).clamp(bar_height, bar_width)
}

/// How many sound waves the speaker glyph shows.
pub fn waves(level: Level, muted: bool) -> u8 {
    if muted || level <= 0.0 {
        0
    } else if level < 0.5 {
        1
    } else {
        2
    }
}

/// The glyph of `kind`: a microphone for the microphone, a speaker otherwise.
pub fn in_glyph(kind: Kind, u: f32, v: f32, waves: u8, muted: bool) -> bool {
    match kind {
        Kind::Mic => in_microphone(u, v, muted),
        Kind::Master | Kind::App => in_speaker(u, v, waves, muted),
    }
}

/// Is the point in the unit square inside the microphone glyph? A capsule, the
/// cradle under it, a stem and a base; slashed through when muted.
fn in_microphone(u: f32, v: f32, muted: bool) -> bool {
    // Capsule: a vertical segment with a radius.
    if distance_to_segment((u, v), (0.5, 0.26), (0.5, 0.44)) <= 0.13 {
        return true;
    }
    // Cradle: the lower half of a ring around the capsule's lower centre.
    let (dx, dy) = (u - 0.5, v - 0.44);
    let radius = (dx * dx + dy * dy).sqrt();
    if dy >= 0.0 && (radius - 0.22).abs() <= 0.03 {
        return true;
    }
    // Stem and base.
    if (0.485..0.515).contains(&u) && (0.64..0.84).contains(&v) {
        return true;
    }
    if (0.34..0.66).contains(&u) && (0.82..0.87).contains(&v) {
        return true;
    }
    // The slash of the muted glyph.
    muted && distance_to_segment((u, v), (0.18, 0.12), (0.82, 0.92)) <= 0.045
}

/// Is the point (`u`, `v`) in the unit square inside the speaker glyph? The
/// cone and body at the left; waves as arcs on the right; when muted, a cross
/// where the waves would be.
fn in_speaker(u: f32, v: f32, waves: u8, muted: bool) -> bool {
    // Body.
    if (0.08..0.28).contains(&u) && (0.38..0.62).contains(&v) {
        return true;
    }
    // Cone, widening to the right.
    if (0.28..0.5).contains(&u) {
        let half = 0.12 + (u - 0.28) / 0.22 * 0.20;
        if (v - 0.5).abs() <= half {
            return true;
        }
    }
    // Waves: arcs of rings around the cone's mouth, within 50 degrees of the
    // axis.
    let (dx, dy) = (u - 0.5, v - 0.5);
    if dx > 0.0 {
        let radius = (dx * dx + dy * dy).sqrt();
        let within_angle = dy.abs() <= dx * 1.19; // tan(50 degrees)
        if within_angle {
            if waves >= 1 && (radius - 0.24).abs() <= 0.035 {
                return true;
            }
            if waves >= 2 && (radius - 0.38).abs() <= 0.035 {
                return true;
            }
        }
    }
    // The cross of the muted glyph.
    if muted {
        let thickness = 0.045;
        return distance_to_segment((u, v), (0.62, 0.36), (0.9, 0.64)) <= thickness
            || distance_to_segment((u, v), (0.62, 0.64), (0.9, 0.36)) <= thickness;
    }
    false
}

fn distance_to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let (apx, apy) = (p.0 - a.0, p.1 - a.1);
    let t = ((apx * abx + apy * aby) / (abx * abx + aby * aby)).clamp(0.0, 1.0);
    let (cx, cy) = (a.0 + t * abx, a.1 + t * aby);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

/// Is the pixel-space point (`x`, `y`) inside a capsule (a rounded bar) of
/// `width` by `height` at the origin?
pub fn in_capsule(x: f32, y: f32, width: f32, height: f32) -> bool {
    let radius = height / 2.0;
    let centre = (x.clamp(radius, (width - radius).max(radius)), radius);
    (x - centre.0).powi(2) + (y - centre.1).powi(2) <= radius * radius
}

/// Paints `color` over the opaque pixels of a `width` by `height` box at
/// (`left`, `top`) wherever `inside` holds, antialiased by 4x4 supersampling.
///
/// `inside` takes pixel offsets from the box's top left.
pub fn paint(
    canvas: &mut Canvas,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    color: Color,
    inside: impl Fn(f32, f32) -> bool,
) {
    const N: i32 = 4;
    let (surface_width, surface_height) = canvas.size();
    let pixels = canvas.pixels_mut();

    for y in top.max(0)..(top + height).min(surface_height) {
        for x in left.max(0)..(left + width).min(surface_width) {
            let mut hits = 0;
            for sy in 0..N {
                for sx in 0..N {
                    let fx = (x - left) as f32 + (sx as f32 + 0.5) / N as f32;
                    let fy = (y - top) as f32 + (sy as f32 + 0.5) / N as f32;
                    hits += i32::from(inside(fx, fy));
                }
            }
            if hits == 0 {
                continue;
            }
            let index = (y * surface_width + x) as usize;
            pixels[index] = mix(pixels[index], color, hits as f32 / (N * N) as f32);
        }
    }
}

/// `color` over an opaque premultiplied `below`, with `coverage` in 0..=1.
pub fn mix(below: u32, color: Color, coverage: f32) -> u32 {
    let channel = |shift: u32, value: u8| -> u32 {
        let from = ((below >> shift) & 0xFF) as f32;
        (from + (f32::from(value) - from) * coverage).round() as u32
    };
    0xFF00_0000 | (channel(16, color.r) << 16) | (channel(8, color.g) << 8) | channel(0, color.b)
}

/// A HUD drawn into memory: its size in pixels, and the surface as
/// `0xAARRGGBB` premultiplied words, top row first.
pub struct Rendered {
    /// Width, in pixels.
    pub width: i32,
    /// Height, in pixels.
    pub height: i32,
    /// `width` by `height` words, top row first.
    pub pixels: Vec<u32>,
}

/// Draws the HUD the settings describe, for a reading of `kind` (a volume, or
/// `None` for a device that is not there), in the light or dark theme and at
/// `dpi`, into a canvas of its own: no window, no timer, nothing on the screen.
/// What a settings app shows as a preview.
///
/// # Errors
///
/// When the canvas or the font cannot be created, or the text cannot be drawn.
pub fn render(
    settings: &config::HudConfig,
    kind: Kind,
    state: Option<State>,
    look: Option<&Look>,
    dark: bool,
    dpi: u32,
) -> Result<Rendered> {
    let mut skin = Skin::of(settings);
    skin.dark = Some(dark);
    let (width, height) = layout::design_size(settings.style);
    let size = (skin.px(dpi, width).max(1), skin.px(dpi, height).max(1));
    let mut canvas = Canvas::new(size)?;
    let font = Font::new(&skin.font, skin.px(dpi, layout::FONT_HEIGHT), true)?;
    draw(&mut canvas, &font, &skin, dpi, kind, state, look)?;
    Ok(Rendered {
        width: size.0,
        height: size.1,
        pixels: canvas.pixels_mut().to_vec(),
    })
}

/// [`render`] as PNG bytes with straight alpha, which is what an image control
/// loads; `None` if anything fails.
pub fn render_png(
    settings: &config::HudConfig,
    kind: Kind,
    state: Option<State>,
    look: Option<&Look>,
    dark: bool,
    dpi: u32,
) -> Option<Vec<u8>> {
    let picture = render(settings, kind, state, look, dark, dpi).ok()?;
    let mut rgba = Vec::with_capacity(picture.pixels.len() * 4);
    for word in &picture.pixels {
        let alpha = word >> 24;
        let straight = |shift: u32| {
            (((word >> shift) & 0xFF) * 255)
                .checked_div(alpha)
                .map_or(0, |value| value.min(255) as u8)
        };
        rgba.extend_from_slice(&[straight(16), straight(8), straight(0), alpha as u8]);
    }
    let png = y_core::png::encode_rgba(picture.width as u32, picture.height as u32, &rgba);
    (!png.is_empty()).then_some(png)
}

#[cfg(test)]
mod tests;
