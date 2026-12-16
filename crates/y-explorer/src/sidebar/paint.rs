//! Painting the sidebar: the header with the two views, then a row at a
//! time through the one-row back buffer ([`RowPainter`]), then the drop hint,
//! the empty room below and the scroll bar (flat fills, no buffer).

use super::rows::NodeRow;
use super::*;
use crate::controls::paint::Rgba;
use crate::sidebar::layout::BAR_W;

impl Sidebar {
    /// Paints it at its place on `hdc`, a row at a time.
    pub fn paint(&mut self, hdc: HDC) {
        if !self.is_visible() || self.width <= 0 {
            return;
        }
        let geometry = self.geometry();
        let row_h = geometry.row_h();
        // The rows stop short of the scroll bar.
        let lane = geometry.lane() as i32;
        // Built if they must be, then borrowed by field (the painter is
        // borrowed mutably beside it).
        drop(self.screen());
        if self.head > 0 {
            self.paint_header(hdc);
        }
        let mut bottom = self.top;
        {
            let screen = self.screen.borrow();
            let mut rows = RowPainter {
                p: &mut self.painter,
                colors: self.colors,
                scale: self.scale,
                width: self.width - lane,
                edge: lane == 0,
                row_h,
                current: &self.current,
            };
            for (offset, row) in screen.rows.iter().enumerate() {
                let index = self.first + offset;
                let y = self.top + offset as i32 * row_h as i32;
                let state = RowState {
                    hovered: self.hover == Hit::Row(index),
                    marked: self.active && self.focused && index == self.cursor,
                    drop_target: self.drop_row == Some(index),
                    shelf_lit: self.shelf_drop,
                    reorder_line: self
                        .press
                        .filter(|p| p.dragging && p.over == index)
                        .map(|press| press.over > press.index),
                };
                rows.row(hdc, row, state, self.left, y);
                bottom = y + row_h as i32;
            }
        }
        bottom = self.paint_drop_hint(hdc, bottom, row_h);
        // Below the rows: the body, and the edge.
        let end = self.top + self.height;
        let right = self.left + self.width;
        if lane == 0 {
            fill_dc(hdc, self.left, bottom, right - 1, end, self.colors.body);
            fill_dc(hdc, right - 1, bottom, right, end, self.colors.border);
        } else {
            fill_dc(hdc, self.left, bottom, right - lane, end, self.colors.body);
            self.paint_bar(hdc, geometry);
        }
    }

    /// The scroll bar and the edge right of the rows. Each pixel is filled
    /// once, so it does not flicker.
    fn paint_bar(&self, hdc: HDC, geometry: Geometry) {
        let Some(bar) = geometry.thumb() else {
            return;
        };
        let s = |v: f32| (v * self.scale).round() as i32;
        let body = self.colors.body;
        let lit = self.hover == Hit::Bar || matches!(self.bar, Some(BarPress::Thumb(_)));
        let thumb = Rgba::rgb(match (self.colors.dark, lit) {
            (true, false) => 0x5A5A5A,
            (true, true) => 0x8A8A8A,
            (false, false) => 0xC4C4C4,
            (false, true) => 0x909090,
        });
        let right = self.left + self.width;
        let lane = self.left + geometry.bar_left() as i32;
        let (from, to) = (lane + s(1.0), lane + s(BAR_W - 1.0));
        let start = self.top + bar.start as i32;
        let stop = start + bar.length as i32;
        let end = self.top + self.height;
        fill_dc(hdc, lane, self.top, from, end, body);
        fill_dc(hdc, from, self.top, to, start, body);
        fill_dc(hdc, from, start, to, stop, thumb);
        fill_dc(hdc, from, stop, to, end, body);
        fill_dc(hdc, to, self.top, right - 1, end, body);
        fill_dc(hdc, right - 1, self.top, right, end, self.colors.border);
    }

    /// The header: the two views' names, the shown one underlined.
    fn paint_header(&mut self, hdc: HDC) {
        let colors = self.colors;
        let s = |v: f32| (v * self.scale).round();
        let p = &mut self.painter;
        p.begin(self.width, self.head, colors.body);
        p.clear(colors.body);
        let half = (self.width as f32 - 1.0) / 2.0;
        for (index, (label, on)) in [
            ("Places", !self.pane.folders),
            ("Folders", self.pane.folders),
        ]
        .into_iter()
        .enumerate()
        {
            let area = Rect::new(index as f32 * half, 0.0, half, self.head as f32);
            p.text(
                area,
                label,
                Font::Ui,
                s(11.5),
                if on { colors.text } else { colors.dim },
                Align::Center,
            );
            if on {
                p.fill(
                    Rect::new(
                        area.x + s(14.0),
                        self.head as f32 - s(4.0),
                        area.w - s(28.0),
                        s(2.0),
                    ),
                    s(1.0),
                    colors.accent,
                );
            }
        }
        p.fill(
            Rect::new(0.0, self.head as f32 - 1.0, self.width as f32, 1.0),
            0.0,
            colors.border,
        );
        p.fill(
            Rect::new(self.width as f32 - 1.0, 0.0, 1.0, self.head as f32),
            0.0,
            colors.border,
        );
        p.end_at(hdc, self.left, self.top - self.head);
    }

    /// Folders held over the empty room below the rows, with no Shelf
    /// heading to light up: a row of hint at `bottom`, so the zone can be
    /// found. Where the rows end now.
    fn paint_drop_hint(&mut self, hdc: HDC, bottom: i32, row_h: f32) -> i32 {
        let end = self.top + self.height;
        let has_heading = !self.pane.folders
            && SHARED.with_borrow(|shared| shared.sections.iter().any(|s| s.title == SHELF));
        if !self.shelf_drop || has_heading || end - bottom < row_h as i32 {
            return bottom;
        }
        let colors = self.colors;
        let s = |v: f32| (v * self.scale).round();
        let edge = Rect::new(self.width as f32 - 1.0, 0.0, 1.0, row_h);
        let inner = Rect::new(s(4.0), s(2.0), self.width as f32 - s(10.0), row_h - s(4.0));
        let p = &mut self.painter;
        p.begin(self.width, row_h as i32, colors.body);
        p.clear(colors.body);
        p.fill(inner, s(4.0), colors.accent.with_alpha(90));
        p.text(
            Rect::new(s(14.0), 0.0, self.width as f32 - s(28.0), row_h),
            "Drop here to put on the shelf",
            Font::Ui,
            s(12.0),
            colors.dim,
            Align::Left,
        );
        p.fill(edge, 0.0, colors.border);
        p.end_at(hdc, self.left, bottom);
        bottom + row_h as i32
    }
}

/// How one row is shown, from the sidebar's state.
#[derive(Clone, Copy)]
struct RowState {
    hovered: bool,
    /// The keyboard's mark is on it (the sidebar has the keyboard).
    marked: bool,
    /// Files are held over it.
    drop_target: bool,
    /// Folders are held over the shelf's drop zone: its heading lights up.
    shelf_lit: bool,
    /// A shelf entry being dragged would land here: below the row (true) if
    /// it moves down, above it if it moves up.
    reorder_line: Option<bool>,
}

/// What painting a row reads of the sidebar, borrowed field by field beside
/// the rows on screen.
struct RowPainter<'a> {
    p: &'a mut Gdi,
    colors: Palette,
    scale: f32,
    width: i32,
    /// The rows reach the sidebar's right side: they draw its edge line.
    edge: bool,
    row_h: f32,
    /// The folder the tab shows: its row is selected.
    current: &'a str,
}

impl RowPainter<'_> {
    fn s(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    /// Paints `row` at (`left`, `y`) of `hdc`.
    fn row(&mut self, hdc: HDC, row: &Row, state: RowState, left: i32, y: i32) {
        let (colors, row_h) = (self.colors, self.row_h);
        let inner = Rect::new(
            self.s(4.0),
            self.s(2.0),
            self.width as f32 - self.s(10.0),
            row_h - self.s(4.0),
        );
        self.p.begin(self.width, row_h as i32, colors.body);
        self.p.clear(colors.body);
        match row {
            Row::Heading { title, collapsed } => self.heading(title, *collapsed, inner, state),
            Row::Node(node) => self.node(node, inner, state),
            Row::Place(place) => self.place(place, inner, state),
        }
        if state.marked {
            let mark = Rect::new(self.s(4.0), self.s(7.0), self.s(3.0), row_h - self.s(14.0));
            let radius = self.s(1.5);
            self.p.fill(mark, radius, colors.accent);
        }
        if let Some(below) = state.reorder_line {
            let top = if below { row_h - self.s(2.0) } else { 0.0 };
            let line = Rect::new(
                self.s(8.0),
                top,
                self.width as f32 - self.s(18.0),
                self.s(2.0),
            );
            let radius = self.s(1.0);
            self.p.fill(line, radius, colors.accent);
        }
        if self.edge {
            let edge = Rect::new(self.width as f32 - 1.0, 0.0, 1.0, row_h);
            self.p.fill(edge, 0.0, colors.border);
        }
        self.p.end_at(hdc, left, y);
    }

    /// A section's heading: its chevron and its title.
    fn heading(&mut self, title: &str, collapsed: bool, inner: Rect, state: RowState) {
        let s = |v: f32| (v * self.scale).round();
        let (colors, row_h) = (self.colors, self.row_h);
        let p = &mut *self.p;
        if state.shelf_lit && title == SHELF {
            p.fill(inner, s(4.0), colors.accent.with_alpha(90));
        } else if state.hovered {
            p.fill(inner, s(4.0), colors.hover);
        }
        let chevron = if collapsed { "\u{E76C}" } else { "\u{E70D}" };
        p.text(
            Rect::new(s(8.0), 0.0, s(16.0), row_h),
            chevron,
            Font::Icon,
            s(8.0),
            colors.dim,
            Align::Center,
        );
        p.text(
            Rect::new(s(28.0), 0.0, self.width as f32 - s(36.0), row_h),
            title,
            Font::Ui,
            s(11.0),
            colors.dim,
            Align::Left,
        );
    }

    /// A folder of the tree, indented by depth: the expander, the glyph, the
    /// name (a note's text, dim and without a glyph).
    fn node(&mut self, node: &NodeRow, inner: Rect, state: RowState) {
        let s = |v: f32| (v * self.scale).round();
        let (colors, row_h, width) = (self.colors, self.row_h, self.width);
        let selected = node.note.is_none() && same_folder(&node.path, self.current);
        let p = &mut *self.p;
        if state.drop_target {
            p.fill(inner, s(4.0), colors.accent.with_alpha(90));
        } else if selected {
            p.fill(inner, s(4.0), colors.selection);
        } else if state.hovered && !matches!(node.note, Some(Note::More(_) | Note::MoreFiles(_))) {
            p.fill(inner, s(4.0), colors.hover);
        }
        let x = s(6.0) + f32::from(node.depth) * s(16.0);
        let chevron = match node.expander {
            Expander::Collapsed => "\u{E76C}",
            Expander::Expanded => "\u{E70D}",
            Expander::None => "",
        };
        if !chevron.is_empty() {
            p.text(
                Rect::new(x, 0.0, s(16.0), row_h),
                chevron,
                Font::Icon,
                s(8.0),
                colors.dim,
                Align::Center,
            );
        }
        let room = |from: f32| (width as f32 - from - s(10.0)).max(0.0);
        let is_file = matches!(node.note, Some(Note::File(_)));
        if node.note.is_some() && !is_file {
            let from = x + s(18.0);
            p.text(
                Rect::new(from, 0.0, room(from), row_h),
                &node.name,
                Font::Ui,
                s(12.0),
                colors.dim,
                Align::Left,
            );
            return;
        }
        let image_size = s(16.0).round() as i32;
        let drawn = if is_file {
            super::shared::file_icon(&node.name, looks::folder_icons().tree, image_size)
        } else {
            row_icon(
                &node.path,
                node.kind,
                looks::folder_icons().tree,
                colors.dark,
                image_size,
            )
        };
        drawn.paint(
            p,
            Rect::new(x + s(16.0), 0.0, s(20.0), row_h),
            s(13.0),
            image_size,
            drawn.color.unwrap_or(colors.text),
        );
        let from = x + s(40.0);
        p.text(
            Rect::new(from, 0.0, room(from), row_h),
            &node.name,
            Font::Ui,
            s(12.0),
            colors.text,
            Align::Left,
        );
    }

    /// A place: its icon, its name, and its detail (a drive's space) if the
    /// name still fits beside it.
    fn place(&mut self, place: &Place, inner: Rect, state: RowState) {
        let s = |v: f32| (v * self.scale).round();
        let (colors, row_h) = (self.colors, self.row_h);
        // On the start page the tab has no folder.
        let selected = same_folder(&place.path, self.current)
            || (place.kind == Kind::Start && self.current.is_empty());
        let p = &mut *self.p;
        if state.drop_target {
            p.fill(inner, s(4.0), colors.accent.with_alpha(90));
        } else if selected {
            p.fill(inner, s(4.0), colors.selection);
        } else if state.hovered {
            p.fill(inner, s(4.0), colors.hover);
        }
        let text = if place.greyed {
            colors.text.with_alpha(110)
        } else {
            colors.text
        };
        // The folder's own look (D11), else the Windows icon or its kind's
        // glyph.
        let image_size = s(16.0).round() as i32;
        let drawn = row_icon(
            &place.path,
            place.kind,
            looks::folder_icons().places,
            colors.dark,
            image_size,
        );
        let glyph_color = match drawn.color {
            Some(tint) if place.greyed => tint.with_alpha(110),
            Some(tint) => tint,
            None => text,
        };
        drawn.paint(
            p,
            Rect::new(s(14.0), 0.0, s(20.0), row_h),
            s(13.0),
            image_size,
            glyph_color,
        );
        let name_x = s(42.0);
        let mut name_w = self.width as f32 - name_x - s(14.0);
        if !place.detail.is_empty() {
            let detail_w = p.text_width(&place.detail, Font::Ui, s(11.0));
            let name_needs = p.text_width(&place.name, Font::Ui, s(12.0));
            // The detail only if the name still fits beside it.
            if name_needs + detail_w + s(12.0) <= name_w {
                p.text(
                    Rect::new(name_x + name_w - detail_w, 0.0, detail_w + 1.0, row_h),
                    &place.detail,
                    Font::Ui,
                    s(11.0),
                    colors.dim,
                    Align::Left,
                );
                name_w -= detail_w + s(12.0);
            }
        }
        p.text(
            Rect::new(name_x, 0.0, name_w, row_h),
            &place.name,
            Font::Ui,
            s(12.0),
            text,
            Align::Left,
        );
    }
}
