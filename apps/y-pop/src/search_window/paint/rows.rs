//! The rows of the list: one result, one column pane, the scroll bar.

use std::collections::HashMap;
use std::ops::Range;

use windows::Win32::Foundation::RECT;

use y_core::scrollbar::Scroll;
use y_core::{
    Result,
    icon::IconCache,
    overlay::{Canvas, Color, TextAlign},
};

use y_pop::model::ConfigTree;
use y_pop::search::columns::{Columns, PaneView};
use y_pop::search::commands::{Line, PREFIXES};
use y_pop::search::display::{self, LineContext};
use y_pop::search::files::Files;
use y_pop::search::history::{self, Item};
use y_pop::search::index::{Entry, Index, Target};
use y_pop::search::keycheck::Availability;
use y_pop::search::layout::{self, ColumnsLayout, Hit, Layout, Placed};
use y_pop::search::look::{self, Fonts, GLYPH_MORE, Palette, ROW_MARGIN, ROW_RADIUS, blend, rect};
use y_pop::search::matcher::plain;
use y_pop::search::query;
use y_pop::search::sections::{Place, SectionRow};
use y_pop::search::state::State;

use crate::search_window::{
    GLYPH_ENTER, GLYPH_FOLDER, GLYPH_HISTORY, SCROLLBAR_WIDTH, SECTION_ICON_BASE, SECTIONS_ICON,
};

/// What painting a result row needs, borrowed from the window.
pub(super) struct ItemPainter<'a> {
    pub(super) palette: &'a Palette,
    pub(super) fonts: &'a Fonts,
    pub(super) layout: &'a Layout,
    pub(super) tree: &'a ConfigTree,
    pub(super) index: &'a Index,
    pub(super) icons: &'a mut IconCache,
    pub(super) pixels: &'a mut HashMap<u32, Option<Vec<u32>>>,
    pub(super) big_icons: &'a mut IconCache,
    pub(super) sized_pixels: &'a mut HashMap<(u32, i32), Option<Vec<u32>>>,
    pub(super) items: &'a [Item],
    pub(super) details: &'a mut HashMap<u32, String>,
    pub(super) files: &'a Files,
    pub(super) tracks_files: bool,
    pub(super) icon_size: i32,
    pub(super) scale: f32,
    /// The row button under the pointer.
    pub(super) hover: Option<Hit>,
    /// While the action menu is open the buttons are shown but do not light.
    pub(super) menu_open: bool,
}

/// The colours of one result row, which differ when it is selected.
#[derive(Clone, Copy)]
struct ItemColors {
    title: Color,
    /// The letters the query matched.
    matched: Color,
    detail: Color,
}

impl ItemPainter<'_> {
    pub(super) fn item(
        &mut self,
        canvas: &mut Canvas,
        state: &mut State,
        placed: &Placed,
        hit: query::Hit,
        selected: bool,
        number: Option<usize>,
    ) -> Result<()> {
        let palette = self.palette;
        // A copy of the reference, so `entry` does not borrow `self`.
        let index = self.index;
        let entry = &index.entries()[hit.entry as usize];
        let row = placed.rect;
        let mut parts = self.layout.item_parts(row);
        let scale = self.scale;
        let scaled = |logical: i32| (logical as f32 * scale).round() as i32;

        // The buttons of the selected row take the room at its right end; the
        // texts end before them.
        let buttons = self
            .layout
            .buttons
            .as_ref()
            .filter(|buttons| selected && buttons.row == placed.index);
        if let Some(buttons) = buttons {
            let limit = buttons.left - scaled(12);
            parts.title.right = parts.title.right.min(limit);
            parts.subtitle.right = parts.subtitle.right.min(limit);
        }

        // On the selected row the name is a little dimmer than its matched
        // letters, which keep the full text colour.
        let (colors, background) = if selected {
            (
                ItemColors {
                    title: palette.selected_title(),
                    matched: palette.selected_text,
                    detail: palette.selected_detail(),
                },
                Some(palette.selected_back),
            )
        } else {
            (
                ItemColors {
                    title: palette.text,
                    matched: palette.matched,
                    detail: palette.dim,
                },
                None,
            )
        };
        let plate = look::plate(row, self.scale);
        if let Some(background) = background {
            canvas.fill_rect(plate, background);
        }

        self.item_icon(canvas, hit.entry, entry, parts.icon);
        let right = self.item_shortcut(canvas, entry, number, row, parts.title.right, colors)?;
        let title_box = RECT {
            left: parts.title.left,
            top: parts.title.top,
            right,
            bottom: parts.title.bottom,
        };
        self.item_title(canvas, state, entry, hit, title_box, colors)?;
        self.item_subtitle(canvas, state, entry, hit, &parts, colors)?;
        if let Some(buttons) = buttons {
            self.item_buttons(canvas, state, buttons)?;
        }

        // After the text: the plate's corners, toward the panel behind it.
        if background.is_some() {
            canvas.round_rect_corners(plate, scaled(ROW_RADIUS), palette.back);
        }
        Ok(())
    }

    /// The icon, loaded the first time its row is shown.
    fn item_icon(&mut self, canvas: &mut Canvas, key: u32, entry: &Entry, icon: layout::Rect) {
        let size = self.icon_size;
        let (icons, tree, items, files) = (&mut *self.icons, self.tree, self.items, self.files);
        let pixels = self.pixels.entry(key).or_insert_with(|| {
            load_icon(icons, entry, tree, items, files).and_then(|icon| icon.to_pixels(size))
        });
        if let Some(pixels) = pixels {
            canvas.blit(icon.left, icon.top, size, size, pixels);
        }
    }

    /// The hotkey, right aligned; the texts end before it. Returns where the
    /// title box ends.
    fn item_shortcut(
        &self,
        canvas: &mut Canvas,
        entry: &Entry,
        number: Option<usize>,
        row: layout::Rect,
        mut right: i32,
        colors: ItemColors,
    ) -> Result<i32> {
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;
        let node = entry.node().map(|id| self.tree.node(id));
        // The hotkey that opens it or, failing one, the key that picks it.
        let trailing = node
            .and_then(|node| crate::menu::shortcut_text(&self.tree.defaults, node))
            .or_else(|| number.filter(|&n| n <= 9).map(|n| format!("Alt+{n}")));
        if let Some(shortcut) = trailing {
            let (width, _) = self.fonts.small.measure(&shortcut);
            canvas.draw_text(
                &shortcut,
                RECT {
                    left: right - width,
                    top: row.top,
                    right,
                    bottom: row.bottom,
                },
                &self.fonts.small,
                colors.detail,
                TextAlign::Right,
            )?;
            right -= width + scaled(12);
        }
        Ok(right)
    }

    /// The name, the letters the query matched emphasized. A name too long
    /// for its box is cut with an ellipsis instead, unemphasized.
    fn item_title(
        &self,
        canvas: &mut Canvas,
        state: &mut State,
        entry: &Entry,
        hit: query::Hit,
        title_box: RECT,
        colors: ItemColors,
    ) -> Result<()> {
        let label = entry_name(entry, self.tree, self.items, self.files);
        let label = label.as_str();
        let offsets = self.fonts.title.caret_offsets(label);
        let fits = offsets.last().copied().unwrap_or(0) <= title_box.right - title_box.left;
        if fits {
            let mut positions = Vec::new();
            state.highlight(self.index, hit, &mut positions);
            for run in display::runs(label, &positions) {
                canvas.draw_text(
                    &unit_slice(label, &run.units),
                    RECT {
                        left: title_box.left + offsets[run.units.start],
                        ..title_box
                    },
                    &self.fonts.title,
                    if run.matched {
                        colors.matched
                    } else {
                        colors.title
                    },
                    TextAlign::Left,
                )?;
            }
        } else {
            canvas.draw_text_ellipsis(
                label,
                title_box,
                &self.fonts.title,
                colors.title,
                TextAlign::Left,
            )?;
        }
        Ok(())
    }

    /// The second line; under Recent, led by when it was launched.
    fn item_subtitle(
        &mut self,
        canvas: &mut Canvas,
        state: &mut State,
        entry: &Entry,
        hit: query::Hit,
        parts: &layout::ItemParts,
        colors: ItemColors,
    ) -> Result<()> {
        let mut subtitle = match entry.target {
            Target::History(number) => {
                let item = &self.items[number as usize];
                self.details
                    .entry(number)
                    .or_insert_with(|| item.detail())
                    .clone()
            }
            Target::File(number) => self.files.detail(number),
            Target::Node(_) => display::subtitle(self.tree, entry, hit.matched),
        };
        if let Some(row) = state.recent_row(hit) {
            let since = history::now().saturating_sub(row.last);
            subtitle = format!("{} · {subtitle}", display::ago(since));
        }
        canvas.draw_text_ellipsis(
            &subtitle,
            RECT {
                left: parts.subtitle.left,
                top: parts.subtitle.top,
                right: parts.title.right,
                bottom: parts.subtitle.bottom,
            },
            &self.fonts.small,
            colors.detail,
            TextAlign::Left,
        )
    }

    /// The buttons of the selected row: a pill for each action, then the ⋯
    /// that opens the menu.
    fn item_buttons(
        &self,
        canvas: &mut Canvas,
        state: &mut State,
        buttons: &layout::RowButtons,
    ) -> Result<()> {
        let palette = self.palette;
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;
        let (back, text) = (palette.selected_back, palette.selected_text);
        let lit = |button: Hit| !self.menu_open && self.hover == Some(button);
        let pill = |hovered: bool| palette.pill(hovered);
        let radius = scaled(4);
        let ids = state.row_buttons(self.index);
        for (n, (cell, id)) in buttons.items.iter().zip(&ids).enumerate() {
            let cell = rect(*cell);
            canvas.fill_rect(cell, pill(lit(Hit::Button(n))));
            canvas.draw_text(
                state.action_short_label(self.index, *id),
                cell,
                &self.fonts.small,
                text,
                TextAlign::Centre,
            )?;
            canvas.round_rect_corners(cell, radius, back);
        }
        let cell = rect(buttons.more);
        canvas.fill_rect(cell, pill(lit(Hit::More)));
        canvas.draw_text(GLYPH_MORE, cell, &self.fonts.glyph, text, TextAlign::Centre)?;
        canvas.round_rect_corners(cell, radius, back);
        Ok(())
    }
}

impl ItemPainter<'_> {
    /// A section of the empty box: its icon (a folder, unless the group has one
    /// of its own), its name, how many apps it holds, and a › — Enter, → or a
    /// click goes inside.
    pub(super) fn section(
        &mut self,
        canvas: &mut Canvas,
        placed: &Placed,
        section: &SectionRow,
        selected: bool,
    ) -> Result<()> {
        let palette = self.palette;
        let row = placed.rect;
        let parts = self.layout.item_parts(row);
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;

        let (title, detail, background) = if selected {
            (
                palette.selected_title(),
                palette.selected_detail(),
                Some(palette.selected_back),
            )
        } else {
            (palette.text, palette.dim, None)
        };
        let plate = look::plate(row, self.scale);
        if let Some(background) = background {
            canvas.fill_rect(plate, background);
        }

        // The same icon a group has in the tray menu, loaded once per opening;
        // the folder glyph only if the system gives none.
        let (key, node) = match section.place {
            Place::Menus | Place::Recent => (SECTIONS_ICON, None),
            Place::Group(group) => (SECTION_ICON_BASE | group.as_u32(), Some(group)),
        };
        let size = self.icon_size;
        let (icons, tree) = (&mut *self.icons, self.tree);
        let is_recent = section.place == Place::Recent;
        let pixels = if is_recent {
            &None
        } else {
            &*self.pixels.entry(key).or_insert_with(|| {
                let icon = match node {
                    Some(group) => crate::menu::resolve_icon(icons, tree.node(group)),
                    None => icons.for_directory(),
                };
                icon.and_then(|icon| icon.to_pixels(size))
            })
        };
        match pixels {
            Some(pixels) => canvas.blit(parts.icon.left, parts.icon.top, size, size, pixels),
            None => canvas.draw_text(
                if is_recent {
                    GLYPH_HISTORY
                } else {
                    GLYPH_FOLDER
                },
                rect(parts.icon),
                &self.fonts.glyph,
                detail,
                TextAlign::Centre,
            )?,
        }
        // The › at the right end; the texts stop before it.
        let (arrow_width, _) = self.fonts.glyph.measure(GLYPH_ENTER);
        let right = parts.title.right;
        canvas.draw_text(
            GLYPH_ENTER,
            RECT {
                left: right - arrow_width,
                top: row.top,
                right,
                bottom: row.bottom,
            },
            &self.fonts.glyph,
            detail,
            TextAlign::Right,
        )?;
        let text_right = right - arrow_width - scaled(12);
        canvas.draw_text_ellipsis(
            &section.place.name(self.tree),
            RECT {
                right: text_right,
                ..rect(parts.title)
            },
            &self.fonts.title,
            title,
            TextAlign::Left,
        )?;
        let noun = match (is_recent, section.apps) {
            (true, _) => "items",
            (false, 1) => "app",
            (false, _) => "apps",
        };
        let mut line = format!("{} {noun}", section.apps);
        if is_recent && !self.tracks_files {
            line.push_str(" · Windows is not keeping recent files");
        }
        canvas.draw_text_ellipsis(
            &line,
            RECT {
                right: text_right,
                ..rect(parts.subtitle)
            },
            &self.fonts.small,
            detail,
            TextAlign::Left,
        )?;

        if background.is_some() {
            canvas.round_rect_corners(plate, scaled(ROW_RADIUS), palette.back);
        }
        Ok(())
    }
}

/// The icon of `entry`, whatever it stands for, at the size of `icons`.
fn load_icon(
    icons: &mut IconCache,
    entry: &Entry,
    tree: &ConfigTree,
    items: &[Item],
    files: &Files,
) -> Option<y_core::icon::Icon> {
    match entry.target {
        Target::Node(id) => crate::menu::resolve_icon(icons, tree.node(id)),
        Target::History(number) => items[number as usize].icon(icons),
        Target::File(number) => files.icon(number, icons),
    }
}

/// The name of `entry` as written, whatever it stands for.
fn entry_name(entry: &Entry, tree: &ConfigTree, items: &[Item], files: &Files) -> String {
    match entry.target {
        Target::Node(id) => plain(&tree.node(id).name),
        Target::History(number) => items[number as usize].name.clone(),
        Target::File(number) => files.get(number).name.clone(),
    }
}

impl ItemPainter<'_> {
    /// The letters of an A–Z list, across their band: a click jumps to one.
    pub(super) fn letters(&self, canvas: &mut Canvas, state: &State) -> Result<()> {
        let palette = self.palette;
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;
        for (n, (cell, letter)) in self.layout.letters.iter().zip(state.letters()).enumerate() {
            let lit = !self.menu_open && self.hover == Some(Hit::Letter(n));
            let cell = rect(*cell);
            canvas.fill_rect(
                cell,
                blend(palette.back, palette.text, if lit { 0.16 } else { 0.07 }),
            );
            canvas.draw_text(
                &letter.to_string(),
                cell,
                &self.fonts.small,
                if lit { palette.text } else { palette.dim },
                TextAlign::Centre,
            )?;
            canvas.round_rect_corners(cell, scaled(4), palette.back);
        }
        Ok(())
    }

    /// The Miller columns: the breadcrumb, then each pane on screen, split by a
    /// thin line.
    pub(super) fn columns(
        &mut self,
        canvas: &mut Canvas,
        state: &State,
        columns: &ColumnsLayout,
        panes: &[PaneView],
    ) -> Result<()> {
        let palette = self.palette;
        let scale = self.scale;
        let scaled = |logical: i32| (logical as f32 * scale).round() as i32;

        let mut crumbs = vec![Place::Menus.name(self.tree)];
        crumbs.extend(state.column_crumbs().iter().map(|&entry| {
            let entry = &self.index.entries()[entry as usize];
            entry_name(entry, self.tree, self.items, self.files)
        }));
        canvas.draw_text_ellipsis(
            &crumbs.join(" › "),
            rect(columns.crumb.inset(scaled(16), 0)),
            &self.fonts.small,
            palette.dim,
            TextAlign::Left,
        )?;
        canvas.fill_rect(
            RECT {
                top: columns.crumb.bottom - 1,
                ..rect(columns.crumb)
            },
            palette.line,
        );

        for pane in &columns.panes {
            if pane.rect.left > 0 {
                canvas.fill_rect(
                    RECT {
                        right: pane.rect.left + 1,
                        ..rect(pane.rect)
                    },
                    palette.line,
                );
            }
            let Some(view) = panes.get(pane.pane) else {
                continue;
            };
            if let Some(entry) = view.details {
                self.details(canvas, state, columns, pane.rect, entry)?;
                continue;
            }
            for (n, row) in pane.rows.iter().enumerate() {
                let number = pane.first + n;
                let lit = (view.selected == Some(number)).then_some(pane.pane == columns.focus);
                self.column_row(canvas, *row, view.items[number], lit)?;
            }
            if pane.rows.is_empty() && (pane.pane <= columns.focus || state.selected().is_some()) {
                let note = if view.waiting { "Listing…" } else { "Empty" };
                canvas.draw_text_ellipsis(
                    note,
                    rect(pane.rect.inset(scaled(14), scaled(12))),
                    &self.fonts.small,
                    palette.dim,
                    TextAlign::Left,
                )?;
            }
            if pane.total > pane.rows.len() {
                let shown = pane.first..pane.first + pane.rows.len();
                scrollbar(
                    canvas,
                    pane.rect,
                    shown,
                    pane.total,
                    palette.line,
                    self.scale,
                );
            }
        }
        Ok(())
    }

    /// A row of a column. `lit`: it is the selection of its column, `true` when
    /// that column has the keys.
    fn column_row(
        &mut self,
        canvas: &mut Canvas,
        row: layout::Rect,
        position: u32,
        lit: Option<bool>,
    ) -> Result<()> {
        let palette = self.palette;
        let entry = &self.index.entries()[position as usize];
        let parts = self.layout.compact_parts(row);
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;
        let (title, detail, back) = match lit {
            Some(true) => {
                let (back, text) = (palette.selected_back, palette.selected_text);
                (text, blend(text, back, 0.35), Some(back))
            }
            Some(false) => (
                palette.text,
                palette.dim,
                Some(blend(palette.back, palette.text, 0.1)),
            ),
            None => (palette.text, palette.dim, None),
        };
        let plate = RECT {
            left: row.left + scaled(ROW_MARGIN),
            top: row.top + 1,
            right: row.right - scaled(ROW_MARGIN),
            bottom: row.bottom - 1,
        };
        if let Some(back) = back {
            canvas.fill_rect(plate, back);
        }

        let size = parts.icon.width();
        let (icons, tree, items, files) = (&mut *self.icons, self.tree, self.items, self.files);
        let pixels = self
            .sized_pixels
            .entry((position, size))
            .or_insert_with(|| {
                load_icon(icons, entry, tree, items, files).and_then(|icon| icon.to_pixels(size))
            });
        if let Some(pixels) = pixels {
            canvas.blit(parts.icon.left, parts.icon.top, size, size, pixels);
        }

        // A › where something opens from it; otherwise the hotkey, if any.
        let mut right = parts.title.right;
        if Columns::opens(entry) {
            let (width, _) = self.fonts.glyph.measure(GLYPH_ENTER);
            canvas.draw_text(
                GLYPH_ENTER,
                RECT {
                    left: right - width,
                    right,
                    ..rect(parts.trailing)
                },
                &self.fonts.glyph,
                detail,
                TextAlign::Right,
            )?;
            right -= width + scaled(6);
        } else if let Some(shortcut) = entry
            .node()
            .and_then(|id| crate::menu::shortcut_text(&self.tree.defaults, self.tree.node(id)))
        {
            let (width, _) = self.fonts.small.measure(&shortcut);
            // Rather the name than the hotkey, in so narrow a column.
            if width * 2 < parts.title.width() {
                canvas.draw_text(
                    &shortcut,
                    RECT {
                        left: right - width,
                        right,
                        ..rect(parts.trailing)
                    },
                    &self.fonts.small,
                    detail,
                    TextAlign::Right,
                )?;
                right -= width + scaled(6);
            }
        }
        canvas.draw_text_ellipsis(
            &entry_name(entry, self.tree, self.items, self.files),
            RECT {
                right,
                ..rect(parts.title)
            },
            &self.fonts.title,
            title,
            TextAlign::Left,
        )?;
        if back.is_some() {
            canvas.round_rect_corners(plate, scaled(ROW_RADIUS), palette.back);
        }
        Ok(())
    }

    /// The details pane: a big icon, the name, what is known of it, and the
    /// buttons along its bottom.
    fn details(
        &mut self,
        canvas: &mut Canvas,
        state: &State,
        columns: &ColumnsLayout,
        pane: layout::Rect,
        position: u32,
    ) -> Result<()> {
        let palette = self.palette;
        let entry = &self.index.entries()[position as usize];
        let parts = self.layout.details_parts(pane);
        let size = parts.icon.width();
        let (icons, tree, items, files) = (&mut *self.big_icons, self.tree, self.items, self.files);
        let pixels = self
            .sized_pixels
            .entry((position, size))
            .or_insert_with(|| {
                load_icon(icons, entry, tree, items, files).and_then(|icon| icon.to_pixels(size))
            });
        if let Some(pixels) = pixels {
            canvas.blit(parts.icon.left, parts.icon.top, size, size, pixels);
        }
        canvas.draw_text_ellipsis(
            &entry_name(entry, self.tree, self.items, self.files),
            rect(parts.title),
            &self.fonts.title,
            palette.text,
            TextAlign::Left,
        )?;

        let mut lines = display::details(self.tree, entry);
        if let Target::File(number) = entry.target {
            lines.push(self.files.detail(number));
            if entry.facts.browsable {
                lines.push(display::FOLDER_HINT.to_owned());
            }
        }
        let mut cell = parts.first_line;
        for line in &lines {
            if cell.bottom > parts.bottom {
                break;
            }
            canvas.draw_text_ellipsis(
                line,
                rect(cell),
                &self.fonts.small,
                palette.dim,
                TextAlign::Left,
            )?;
            cell.top += parts.line;
            cell.bottom += parts.line;
        }

        let ids = state.details_buttons(self.index);
        let radius = (4.0 * self.scale).round() as i32;
        for (n, (button, id)) in columns.buttons.iter().zip(&ids).enumerate() {
            let lit = !self.menu_open && self.hover == Some(Hit::Details(n));
            let cell = rect(*button);
            canvas.fill_rect(
                cell,
                blend(palette.back, palette.text, if lit { 0.2 } else { 0.1 }),
            );
            canvas.draw_text(
                state.action_short_label(self.index, *id),
                cell,
                &self.fonts.small,
                palette.text,
                TextAlign::Centre,
            )?;
            canvas.round_rect_corners(cell, radius, palette.back);
        }
        Ok(())
    }
}

/// The text of a chip of the line of prefixes: `> commands`.
pub(in crate::search_window) fn chip_label(prefix: char, name: &str) -> String {
    format!("{prefix}  {name}")
}

impl ItemPainter<'_> {
    /// A row of a prefixed list: a glyph, the title, the second line and, at
    /// the right end, a state or a hotkey.
    pub(super) fn line(
        &self,
        canvas: &mut Canvas,
        placed: &Placed,
        line: Line,
        context: &LineContext,
        selected: bool,
    ) -> Result<()> {
        let palette = self.palette;
        let row = placed.rect;
        let parts = self.layout.item_parts(row);
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;
        let words = display::line_text(line, context);
        let glyph = match line {
            Line::Command(_) => "\u{E756}",
            Line::Prefix(_) => "\u{E8D5}",
            Line::SearchHotkey => "\u{E765}",
            // "Sync" while it runs, then "Info".
            Line::Scan if context.scan.listing => "\u{E895}",
            Line::Scan => "\u{E946}",
            Line::Check => match context.check {
                Some((_, Some(Availability::Free))) => "\u{E73E}",
                Some((_, Some(_))) => "\u{E711}",
                _ => "\u{E946}",
            },
        };

        let (title, detail, background) = if selected {
            (
                palette.selected_title(),
                palette.selected_detail(),
                Some(palette.selected_back),
            )
        } else {
            (palette.text, palette.dim, None)
        };
        let plate = look::plate(row, self.scale);
        if let Some(background) = background {
            canvas.fill_rect(plate, background);
        }

        canvas.draw_text(
            glyph,
            rect(parts.icon),
            &self.fonts.glyph,
            detail,
            TextAlign::Centre,
        )?;
        let mut right = parts.title.right;
        if let Some(trailing) = &words.trailing {
            let (width, _) = self.fonts.small.measure(trailing);
            canvas.draw_text(
                trailing,
                RECT {
                    left: right - width,
                    top: row.top,
                    right,
                    bottom: row.bottom,
                },
                &self.fonts.small,
                detail,
                TextAlign::Right,
            )?;
            right -= width + scaled(12);
        }
        canvas.draw_text_ellipsis(
            &words.title,
            RECT {
                right,
                ..rect(parts.title)
            },
            &self.fonts.title,
            title,
            TextAlign::Left,
        )?;
        canvas.draw_text_ellipsis(
            &words.subtitle,
            RECT {
                right: parts.subtitle.right,
                ..rect(parts.subtitle)
            },
            &self.fonts.small,
            detail,
            TextAlign::Left,
        )?;
        if background.is_some() {
            canvas.round_rect_corners(plate, scaled(ROW_RADIUS), palette.back);
        }
        Ok(())
    }

    /// The line of prefixes under the sections: a chip for each, clickable.
    pub(super) fn prefixes(&self, canvas: &mut Canvas) -> Result<()> {
        let palette = self.palette;
        let scaled = |logical: i32| (logical as f32 * self.scale).round() as i32;
        for (n, (chip, info)) in self.layout.prefix_chips.iter().zip(PREFIXES).enumerate() {
            let lit = !self.menu_open && self.hover == Some(Hit::Prefix(n));
            let cell = rect(*chip);
            canvas.fill_rect(
                cell,
                blend(palette.back, palette.text, if lit { 0.16 } else { 0.07 }),
            );
            canvas.draw_text(
                &chip_label(info.prefix, info.name),
                cell,
                &self.fonts.small,
                if lit { palette.text } else { palette.dim },
                TextAlign::Centre,
            )?;
            canvas.round_rect_corners(cell, scaled(4), palette.back);
        }
        Ok(())
    }
}

/// A thin thumb on the right edge of `list`: where the rows `visible` sit among
/// all of them.
pub(super) fn scrollbar(
    canvas: &mut Canvas,
    list: layout::Rect,
    visible: Range<usize>,
    total: usize,
    color: Color,
    scale: f32,
) {
    let width = ((SCROLLBAR_WIDTH as f32 * scale).round() as i32).max(2);
    let scroll = Scroll {
        total,
        visible: visible.len(),
        first: visible.start,
    };
    let Some(thumb) = scroll.thumb(list.height() as f32, (width * 4) as f32) else {
        return;
    };
    let top = list.top + thumb.start as i32;
    canvas.fill_rect(
        RECT {
            left: list.right - width - 2,
            top,
            right: list.right - 2,
            bottom: top + thumb.length as i32,
        },
        color,
    );
}

/// The part of `text` covering the UTF-16 units `units`.
fn unit_slice(text: &str, units: &Range<usize>) -> String {
    let mut unit = 0;
    let mut slice = String::new();
    for c in text.chars() {
        if unit >= units.start && unit < units.end {
            slice.push(c);
        }
        unit += c.len_utf16();
    }
    slice
}
