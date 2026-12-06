//! The panel's drawing: the rows, the scroll bar and the selection, painted into
//! the overlay's canvas. Nothing here changes what the panel holds.

use super::*;

impl Open {
    pub(super) fn paint(&mut self) -> Result<()> {
        let layout = self.layout();
        self.resolve_looks();

        let dark = theme::is_dark();
        let palette = Palette::current(Kind::Master, false, &self.colors);
        let panel = palette.panel;
        let highlight = if dark {
            Color::rgb(0x3A, 0x3A, 0x3A)
        } else {
            Color::rgb(0xE2, 0xE2, 0xE2)
        };
        let looks = &self.looks;
        let canvas = self.overlay.canvas_mut();
        canvas.clear(panel);

        let first = layout.scroll;
        let last = layout.scroll + layout.visible();

        // The selection first: the text over it needs an opaque ground.
        if let Some(rect) = self
            .rows
            .iter()
            .position(|row| row.id == self.selected)
            .and_then(|index| layout.row_rect(index))
        {
            let inset = RECT {
                left: self.metrics.pad / 2,
                right: rect.right - self.metrics.pad / 2,
                ..rect
            };
            canvas.fill_rect(inset, highlight);
        }

        // The line between the microphone and the applications.
        if first <= 1
            && last > 2
            && let Some(rect) = layout.row_rect(1)
        {
            let y = rect.bottom + self.metrics.separator / 2;
            let line = if dark {
                Color::rgb(0x55, 0x55, 0x55)
            } else {
                Color::rgb(0xC8, 0xC8, 0xC8)
            };
            canvas.fill_rect(
                RECT {
                    left: self.metrics.pad,
                    top: y,
                    right: self.metrics.width - self.metrics.pad,
                    bottom: y + 1,
                },
                line,
            );
        }

        for index in first..last {
            let Some(row) = self.rows.get(index) else {
                break;
            };
            draw_row(
                canvas,
                &RowStyle {
                    font: &self.font,
                    bar_height: self.bar_height,
                    colors: &self.colors,
                },
                &layout,
                index,
                row,
                row.app.as_ref().and_then(|app| looks.get(&look_key(app))),
            )?;
        }

        // The scrollbar, when there is more than the rows shown: the thumb says
        // how much, and where. Vertical capsules, as the bars are horizontal.
        if let (Some(track), Some((thumb_top, thumb_bottom))) =
            (layout.track_rect(), layout.thumb())
        {
            let (width, height) = (track.right - track.left, track.bottom - track.top);
            hud::paint(
                canvas,
                track.left,
                track.top,
                width,
                height,
                palette.track,
                |x, y| hud::in_capsule(y, x, height as f32, width as f32),
            );
            let length = thumb_bottom - thumb_top;
            hud::paint(
                canvas,
                track.left,
                thumb_top,
                width,
                length,
                palette.fill,
                |x, y| hud::in_capsule(y, x, length as f32, width as f32),
            );
        }

        canvas.round_corners(self.radius);
        Ok(())
    }

    /// Resolves the names and icons of the application rows that have none.
    fn resolve_looks(&mut self) {
        for row in &self.rows {
            if let Some(app) = row.app.as_ref() {
                self.looks
                    .entry(look_key(app))
                    .or_insert_with(|| Look::resolve(app, self.metrics.icon));
            }
        }
    }
}

fn look_key(app: &AppRef) -> String {
    app.exe
        .clone()
        .unwrap_or_else(|| format!("name:{}", app.name))
}

/// The text of the row's name.
fn row_name<'a>(row: &'a Row, look: Option<&'a Look>) -> &'a str {
    match row.id {
        RowId::Master => "Master",
        RowId::Mic => "Microphone",
        RowId::App(_) => look.map_or("Application", |look| look.name.as_str()),
    }
}

/// The colour of a muted row's text: the text's, a half of the way to the
/// panel's.
pub(super) fn dimmed(text: Color, panel: Color) -> Color {
    let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
    Color::rgb(
        half(text.r, panel.r),
        half(text.g, panel.g),
        half(text.b, panel.b),
    )
}

/// What every row is drawn with.
#[derive(Clone, Copy)]
struct RowStyle<'a> {
    font: &'a Font,
    bar_height: i32,
    colors: &'a Colors,
}

fn draw_row(
    canvas: &mut Canvas,
    style: &RowStyle<'_>,
    layout: &Layout,
    index: usize,
    row: &Row,
    look: Option<&Look>,
) -> Result<()> {
    let (Some(row_rect), Some(icon), Some(name), Some(percent)) = (
        layout.row_rect(index),
        layout.icon_rect(index),
        layout.name_rect(index),
        layout.percent_rect(index),
    ) else {
        return Ok(());
    };

    let state = row.state;
    let muted = state.is_none_or(|state| state.muted);
    let level = state.map_or(0.0, |state: State| state.level);
    let RowStyle {
        font,
        bar_height,
        colors,
    } = *style;
    let palette = Palette::current(row.kind, muted, colors);
    let text_colour = if muted {
        dimmed(palette.text, palette.panel)
    } else {
        palette.text
    };

    // Name.
    canvas.draw_text_ellipsis(
        row_name(row, look),
        name,
        font,
        text_colour,
        TextAlign::Left,
    )?;

    // Icon: the application's own, else the glyph of its kind.
    let side = icon.right - icon.left;
    match look.and_then(|look| look.pixels.as_deref().map(|pixels| (look.size, pixels))) {
        Some((size, pixels)) if size == side => {
            canvas.blit(icon.left, icon.top, size, size, pixels);
        }
        _ => {
            let waves = hud::waves(level, muted);
            let kind = row.kind;
            let edge = side as f32;
            hud::paint(
                canvas,
                icon.left,
                icon.top,
                side,
                side,
                palette.glyph,
                |x, y| hud::in_glyph(kind, x / edge, y / edge, waves, muted),
            );
        }
    }

    // The bar and the percentage, or what is missing.
    let (bar_left, bar_right) = layout.bar_span();
    let Some(state) = state else {
        let missing = RECT {
            left: bar_left,
            right: percent.right,
            ..row_rect
        };
        let text = match row.kind {
            Kind::Mic => "No microphone",
            Kind::Master => "No audio output",
            Kind::App => "No audio",
        };
        return canvas.draw_text(text, missing, font, text_colour, TextAlign::Left);
    };

    let bar_width = bar_right - bar_left;
    let top = row_rect.top + (row_rect.bottom - row_rect.top - bar_height) / 2;
    hud::paint(
        canvas,
        bar_left,
        top,
        bar_width,
        bar_height,
        palette.track,
        |x, y| hud::in_capsule(x, y, bar_width as f32, bar_height as f32),
    );
    let filled = hud::fill_width(level, bar_width, bar_height);
    if filled > 0 {
        hud::paint(
            canvas,
            bar_left,
            top,
            filled,
            bar_height,
            palette.fill,
            |x, y| hud::in_capsule(x, y, filled as f32, bar_height as f32),
        );
    }

    let text = if state.muted {
        "Muted".to_owned()
    } else {
        format!("{}%", model::to_percent(state.level))
    };
    canvas.draw_text(&text, percent, font, text_colour, TextAlign::Right)
}
