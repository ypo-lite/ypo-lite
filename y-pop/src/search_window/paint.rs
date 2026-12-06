//! Drawing the whole window: fills, text and icons, corners last.

use windows::Win32::Foundation::RECT;

use y_core::{
    Result,
    overlay::{Canvas, TextAlign},
};

use y_pop::model::{ActionId, ConfigTree};
use y_pop::search::columns::PaneView;
use y_pop::search::display::{self, LineContext};
use y_pop::search::index::Index;
use y_pop::search::layout::{Layout, MenuLayout, Rect};
use y_pop::search::look::{self, Fonts, GLYPH_SEARCH, Palette, blend, rect};
use y_pop::search::state::{ActionMenu, Row, State};

mod rows;

use rows::{ItemPainter, scrollbar};

pub(super) use rows::chip_label;

use super::{GLYPH_CHEVRON, Open, PLACEHOLDER, PLACEHOLDER_UNFOCUSED};

/// What the steps of painting read, borrowed from the window.
struct Scene<'a> {
    palette: Palette,
    fonts: &'a Fonts,
    layout: &'a Layout,
    tree: &'a ConfigTree,
    /// Physical pixels per logical one.
    scale: f32,
}

impl Scene<'_> {
    fn scaled(&self, logical: i32) -> i32 {
        (logical as f32 * self.scale).round() as i32
    }
}

impl Open {
    /// Draws the whole window, in the order the canvas needs: fills, text and
    /// icons, corners last.
    pub(super) fn paint(&mut self, tree: &ConfigTree) -> Result<()> {
        let Self {
            overlay,
            layout,
            palette,
            fonts,
            state,
            index,
            icons,
            icon_size,
            pixels,
            big_icons,
            sized_pixels,
            panes,
            items,
            details,
            files,
            tracks_files,
            radius,
            border,
            caret_width,
            focused,
            spec,
            hover,
            startup,
            search_hotkey,
            check,
            ..
        } = self;
        let scene = Scene {
            palette: *palette,
            fonts,
            layout,
            tree,
            scale: spec.scale,
        };
        let window = RECT {
            left: 0,
            top: 0,
            right: layout.size.0,
            bottom: layout.size.1,
        };
        let canvas = overlay.canvas_mut();
        canvas.clear(scene.palette.back);

        input_row(canvas, &scene, state, *caret_width, *focused)?;

        let check_text = state.check().map(str::to_owned);
        let context = LineContext {
            startup: *startup,
            search_hotkey: search_hotkey.as_deref(),
            check: check_text.as_deref().map(|typed| {
                let answer = check
                    .as_ref()
                    .filter(|(done, _)| done == typed)
                    .map(|(_, availability)| *availability);
                (typed, answer)
            }),
            scan: files.progress(),
        };
        let mut painter = ItemPainter {
            palette,
            fonts,
            layout,
            tree,
            index,
            icons,
            pixels,
            big_icons,
            sized_pixels,
            items,
            details,
            files,
            tracks_files: *tracks_files,
            icon_size: *icon_size,
            scale: spec.scale,
            hover: *hover,
            menu_open: state.menu().is_some(),
        };
        list(canvas, &scene, state, &mut painter, &context, panes)?;

        if let Some(footer) = layout.footer {
            draw_footer(canvas, &scene, state, footer)?;
        }
        if let (Some(menu_layout), Some(menu)) = (&layout.menu, state.menu()) {
            action_menu(canvas, &scene, state, menu_layout, menu, index)?;
        }

        look::draw_frame(canvas, window, *radius, *border, scene.palette.border);
        Ok(())
    }
}

/// The group chips in front of the text field, as the input row lays them out.
struct Chips {
    /// The name of each group entered, and the width of its chip.
    items: Vec<(String, i32)>,
    pad_y: i32,
    gap: i32,
    text_height: i32,
}

impl Chips {
    fn of(scene: &Scene<'_>, state: &State) -> Self {
        let fonts = scene.fonts;
        let (pad_x, pad_y, gap) = (scene.scaled(8), scene.scaled(3), scene.scaled(6));
        let items = state
            .scopes()
            .iter()
            .map(|&place| {
                let name = place.name(scene.tree);
                let width = fonts.title.measure(&name).0 + 2 * pad_x;
                (name, width)
            })
            .collect();
        Self {
            items,
            pad_y,
            gap,
            text_height: fonts.title.measure("Ag").1,
        }
    }

    /// Where the text field starts: after the chips.
    fn field_left(&self, field: Rect) -> i32 {
        field.left + self.items.iter().map(|(_, w)| w + self.gap).sum::<i32>()
    }

    fn draw(&self, canvas: &mut Canvas, scene: &Scene<'_>, field: Rect) -> Result<()> {
        let palette = &scene.palette;
        let chip_back = blend(palette.text, palette.back, 0.9);
        let middle = (field.top + field.bottom) / 2;
        let mut chip_left = field.left;
        for (name, width) in &self.items {
            let chip = RECT {
                left: chip_left,
                top: middle - self.text_height / 2 - self.pad_y,
                right: chip_left + width,
                bottom: middle + self.text_height / 2 + self.pad_y,
            };
            canvas.fill_rect(chip, chip_back);
            canvas.draw_text(
                name,
                chip,
                &scene.fonts.title,
                palette.text,
                TextAlign::Centre,
            )?;
            canvas.round_rect_corners(chip, scene.scaled(5), palette.back);
            chip_left += width + self.gap;
        }
        Ok(())
    }
}

/// The input row: the search glyph, the chips, the text and its caret.
fn input_row(
    canvas: &mut Canvas,
    scene: &Scene<'_>,
    state: &State,
    caret_width: i32,
    focused: bool,
) -> Result<()> {
    let Scene {
        palette,
        fonts,
        layout,
        tree,
        ..
    } = scene;
    let Palette {
        back,
        text,
        dim,
        selection,
        ..
    } = *palette;
    let parts = layout.input_parts();
    let field = parts.field;
    let typed = state.input().text();
    let (_, text_height) = fonts.input.measure("Ag");
    let text_top = field.top + (field.height() - text_height) / 2;

    let chips = Chips::of(scene, state);
    let field_left = chips.field_left(field);

    // Scrolled left just enough to keep the caret in view.
    let offsets = fonts.input.caret_offsets(typed);
    let caret_x = offsets[state.input().caret().min(offsets.len() - 1)];
    let room = field.right - field_left;
    let origin = field_left - (caret_x + caret_width - room).max(0);

    let selected = state.input().selection();
    if !selected.is_empty() {
        canvas.fill_rect(
            RECT {
                left: origin + offsets[selected.start],
                top: text_top,
                right: origin + offsets[selected.end],
                bottom: text_top + text_height,
            },
            selection,
        );
    }
    if typed.is_empty() {
        let placeholder = match (focused, state.scopes().last()) {
            (false, _) => PLACEHOLDER_UNFOCUSED.to_owned(),
            (true, Some(&place)) => format!("Search in {}…", place.name(tree)),
            (true, None) => PLACEHOLDER.to_owned(),
        };
        canvas.draw_text_ellipsis(
            &placeholder,
            RECT {
                left: field_left,
                ..rect(field)
            },
            &fonts.input,
            if focused { dim } else { text },
            TextAlign::Left,
        )?;
    } else {
        canvas.draw_text(
            typed,
            RECT {
                left: origin,
                top: field.top,
                right: field.right,
                bottom: field.bottom,
            },
            &fonts.input,
            text,
            TextAlign::Left,
        )?;
    }

    // Text scrolled out of the field ran under the glyph and the chips:
    // cover that, then draw them.
    canvas.fill_rect(
        RECT {
            left: 0,
            top: layout.input.top,
            right: field_left,
            bottom: layout.input.bottom - 1,
        },
        back,
    );
    canvas.draw_text(
        GLYPH_SEARCH,
        rect(parts.icon),
        &fonts.glyph,
        dim,
        TextAlign::Centre,
    )?;
    chips.draw(canvas, scene, field)?;

    if let Some(chevron) = layout.chevron {
        canvas.draw_text(
            GLYPH_CHEVRON,
            rect(chevron),
            &fonts.glyph,
            dim,
            TextAlign::Centre,
        )?;
    }

    if focused {
        canvas.draw_caret(origin + caret_x, text_top, text_height, caret_width, text);
    }
    Ok(())
}

/// The list under the input row: its separator, the rows (or the columns),
/// and the scroll bar.
fn list(
    canvas: &mut Canvas,
    scene: &Scene<'_>,
    state: &mut State,
    painter: &mut ItemPainter<'_>,
    context: &LineContext<'_>,
    panes: &[PaneView],
) -> Result<()> {
    let Scene {
        palette,
        fonts,
        layout,
        ..
    } = scene;
    let (dim, line) = (palette.dim, palette.line);
    let padding = layout.input_parts().icon.left;

    if let Some(list) = layout.list {
        canvas.fill_rect(
            RECT {
                left: 0,
                top: list.top - 1,
                right: list.right,
                bottom: list.top,
            },
            line,
        );
    }
    let rows = state.rows().to_vec();
    for placed in &layout.rows {
        match rows[placed.index] {
            Row::Header(heading) => {
                canvas.draw_text_ellipsis(
                    display::heading(heading),
                    RECT {
                        left: placed.rect.left + padding,
                        top: placed.rect.top,
                        right: placed.rect.right - padding,
                        bottom: placed.rect.bottom,
                    },
                    &fonts.heading,
                    dim,
                    TextAlign::Left,
                )?;
            }
            Row::Letter(letter) => {
                canvas.draw_text_ellipsis(
                    &letter.to_string(),
                    rect(placed.rect.inset(padding, 0)),
                    &fonts.heading,
                    dim,
                    TextAlign::Left,
                )?;
            }
            Row::Result(_) if layout.columns.is_some() => {}
            Row::Result(hit) => {
                let is_selected = state.selected() == Some(placed.index);
                let number = state
                    .quick_pick()
                    .then(|| state.result_number(placed.index))
                    .flatten();
                painter.item(canvas, &mut *state, placed, hit, is_selected, number)?;
            }
            Row::Section(section) => {
                let is_selected = state.selected() == Some(placed.index);
                painter.section(canvas, placed, &section, is_selected)?;
            }
            Row::Line(line_kind) => {
                let is_selected = state.selected() == Some(placed.index);
                painter.line(canvas, placed, line_kind, context, is_selected)?;
            }
            Row::Prefixes => painter.prefixes(canvas)?,
        }
    }
    painter.letters(canvas, state)?;
    if let Some(columns) = &layout.columns {
        painter.columns(canvas, state, columns, panes)?;
    } else if let Some(list) = layout.list
        && (layout.more_above || layout.more_below)
    {
        scrollbar(
            canvas,
            list,
            layout.first..layout.end,
            rows.len(),
            line,
            scene.scale,
        );
    }
    Ok(())
}

/// The key hints under the list, which depend on what the box is showing.
fn footer_hints(state: &State) -> String {
    if state.menu().is_some() {
        "↑↓  Choose        ↵  Do it        Esc  Close the menu".to_owned()
    } else if state.column_depth().is_some() {
        let mut hints = "↑↓  Move      ←→  Columns      ↵  Open".to_owned();
        for id in [ActionId::Reveal, ActionId::Edit] {
            if let Some(key) = state.key_of(id) {
                hints.push_str(&format!("      {key}  {}", id.short_label()));
            }
        }
        hints.push_str("      Esc  Back");
        hints
    } else {
        format!(
            "↑↓  Move      ↵  Open      {}  Actions      Tab  Into group      Esc  Back",
            state.menu_key()
        )
    }
}

fn draw_footer(canvas: &mut Canvas, scene: &Scene<'_>, state: &State, footer: Rect) -> Result<()> {
    let palette = &scene.palette;
    let padding = scene.layout.input_parts().icon.left;
    canvas.fill_rect(
        RECT {
            top: footer.top,
            bottom: footer.top + 1,
            ..rect(footer)
        },
        palette.line,
    );
    canvas.draw_text_ellipsis(
        &footer_hints(state),
        rect(footer.inset(padding, 0)),
        &scene.fonts.small,
        palette.dim,
        TextAlign::Left,
    )
}

/// The action menu, over the rest.
fn action_menu(
    canvas: &mut Canvas,
    scene: &Scene<'_>,
    state: &State,
    menu_layout: &MenuLayout,
    menu: &ActionMenu,
    index: &Index,
) -> Result<()> {
    let Scene { palette, fonts, .. } = scene;
    let (back, text, dim, line) = (palette.back, palette.text, palette.dim, palette.line);
    let panel = blend(back, text, 0.06);
    canvas.fill_rect(rect(menu_layout.rect), panel);
    canvas.stroke_rect(rect(menu_layout.rect), line);

    let pad = scene.scaled(10);
    for (n, (item_rect, item)) in menu_layout.items.iter().zip(&menu.items).enumerate() {
        let lit = n == menu.selected;
        let (name_color, hint_color, plate) = if lit {
            (
                palette.selected_text,
                blend(palette.selected_text, palette.selected_back, 0.35),
                Some(palette.selected_back),
            )
        } else {
            (text, dim, None)
        };
        let cell = rect(*item_rect);
        if let Some(plate) = plate {
            canvas.fill_rect(cell, plate);
        }

        // The shortcut, right aligned; the name ends before it.
        let mut name_right = cell.right - pad;
        if let Some(chord) = item.key {
            let hint = chord.to_string();
            let (width, _) = fonts.small.measure(&hint);
            canvas.draw_text(
                &hint,
                RECT {
                    left: name_right - width,
                    right: name_right,
                    ..cell
                },
                &fonts.small,
                hint_color,
                TextAlign::Right,
            )?;
            name_right -= width + pad;
        }
        canvas.draw_text_ellipsis(
            state.action_label(index, item.id),
            RECT {
                left: cell.left + pad,
                right: name_right,
                ..cell
            },
            &fonts.title,
            name_color,
            TextAlign::Left,
        )?;
        if lit {
            canvas.round_rect_corners(cell, scene.scaled(4), panel);
        }
    }
    Ok(())
}
