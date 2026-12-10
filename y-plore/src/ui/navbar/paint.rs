//! Where the bar's parts are (bar-local coordinates: the bar's top-left is
//! 0, 0) and painting them: the buttons, the breadcrumb, the filter box's
//! frame.

use super::*;

impl NavBar {
    pub(super) fn buttons(&self) -> Vec<(Hit, Rect)> {
        let size = self.s(32.0);
        let y = (self.bar_h() - size) / 2.0;
        let at = |i: usize| Rect::new(self.s(6.0) + i as f32 * self.s(34.0), y, size, size);
        let mut hits = vec![Hit::Sidebar];
        if self.pair {
            hits.push(Hit::SecondPane);
        }
        hits.extend([Hit::Back, Hit::Forward, Hit::Up]);
        hits.into_iter()
            .enumerate()
            .map(|(i, hit)| (hit, at(i)))
            .collect()
    }

    /// The address box: everything right of the buttons.
    pub(super) fn crumb_box(&self) -> Rect {
        let count = if self.pair { 5.0 } else { 4.0 };
        let x = self.s(6.0) + count * self.s(34.0) + self.s(6.0);
        // The filter box takes the right end, and a gap, when there is one.
        let filter = self.filter_width();
        let taken = if filter > 0.0 {
            filter + self.s(8.0)
        } else {
            0.0
        };
        Rect::new(
            x,
            self.s(5.0),
            (self.width as f32 - x - self.s(8.0) - taken).max(0.0),
            self.bar_h() - self.s(10.0),
        )
    }

    /// How wide the filter box is: none when the bar is too narrow for it
    /// and the address.
    pub(super) fn filter_width(&self) -> f32 {
        if self.width as f32 >= self.s(560.0) {
            self.s(190.0)
        } else {
            0.0
        }
    }

    /// The filter box (bar-local): the right end of the bar; empty when
    /// there is no room.
    pub(super) fn filter_box(&self) -> Rect {
        let crumbs = self.crumb_box();
        let w = self.filter_width();
        Rect::new(self.width as f32 - self.s(8.0) - w, crumbs.y, w, crumbs.h)
    }

    pub(super) fn crumbs(&mut self) -> Vec<(Hit, Rect)> {
        let pad = self.s(7.0);
        let size = self.s(12.0);
        let widths: Vec<f32> = segments(&self.location)
            .iter()
            .map(|s| self.painter.text_width(&s.label, Font::Ui, size) + 2.0 * pad)
            .collect();
        crumb_parts(&widths, self.crumb_box(), self.dpi as f32 / 96.0)
    }

    pub(super) fn hit(&mut self, x: f32, y: f32) -> Hit {
        if y < 0.0 || y >= self.bar_h() {
            return Hit::None;
        }
        if let Some((hit, _)) = self.buttons().into_iter().find(|(_, r)| r.contains(x, y)) {
            return hit;
        }
        if self.is_open() {
            return Hit::None;
        }
        if let Some((hit, _)) = self.crumbs().into_iter().find(|(_, r)| r.contains(x, y)) {
            return hit;
        }
        if self.crumb_box().contains(x, y) {
            return Hit::Empty;
        }
        Hit::None
    }

    // --- Painting ---------------------------------------------------------------

    /// Paints the bar at its place on `hdc`.
    pub fn paint(&mut self, hdc: HDC) {
        let colors = self.colors;
        let bar_h = self.bar_h();
        let crumbs = self.crumbs();
        let boxed = self.crumb_box();
        let buttons = self.buttons();
        let labels: Vec<String> = segments(&self.location)
            .into_iter()
            .map(|s| s.label)
            .collect();
        let sizes = Sizes {
            radius: self.s(4.0),
            ui: self.s(12.0),
            icon: self.s(11.0),
            chevron: self.s(8.0),
        };
        let s5 = self.s(5.0);
        let states: Vec<bool> = buttons.iter().map(|(hit, _)| self.enabled(*hit)).collect();
        let hovered = self.hover;
        let editing = self.is_open();
        let filter = self.filter_box();
        let filter_edge = if self.filter_focused {
            colors.accent
        } else {
            colors.border
        };
        let (s6, s10, s20) = (self.s(6.0), self.s(10.0), self.s(20.0));
        let width = self.width;

        let p = &mut self.painter;
        p.begin(width, bar_h as i32, colors.body);
        p.clear(colors.body);
        paint_buttons(p, &buttons, &states, hovered, &colors, &sizes);
        field(p, boxed, s5, colors.border, colors.field);
        // The filter box: a field with a magnifier, lit when it has the focus.
        if filter.w > 0.0 {
            field(p, filter, s5, filter_edge, colors.field);
            p.text(
                Rect::new(filter.x + s6, filter.y, s20, filter.h),
                "\u{E71C}",
                Font::Icon,
                s10,
                colors.dim,
                Align::Center,
            );
        }
        if !editing {
            paint_crumbs(p, &crumbs, &labels, hovered, &colors, &sizes);
        }
        p.end_at(hdc, 0, self.top);
    }

    /// Whether a button can be pressed now (back, forward and up may not).
    fn enabled(&self, hit: Hit) -> bool {
        match hit {
            Hit::Back => self.can_back,
            Hit::Forward => self.can_forward,
            Hit::Up => self.can_up,
            _ => true,
        }
    }
}

/// The sizes the bar is painted with, scaled.
struct Sizes {
    /// A lit button's or crumb's corners.
    radius: f32,
    ui: f32,
    icon: f32,
    chevron: f32,
}

/// The buttons at the bar's left, `states` saying which are enabled.
fn paint_buttons(
    p: &mut Gdi,
    buttons: &[(Hit, Rect)],
    states: &[bool],
    hovered: Hit,
    colors: &Palette,
    sizes: &Sizes,
) {
    let disabled = colors.text.with_alpha(90);
    for ((hit, rect), on) in buttons.iter().zip(states) {
        if *hit == hovered && *on {
            p.fill(*rect, sizes.radius, colors.hover);
        }
        let glyph = match hit {
            Hit::Sidebar => "\u{E8A0}",
            Hit::SecondPane => "\u{E8A1}",
            Hit::Back => "\u{E72B}",
            Hit::Forward => "\u{E72A}",
            _ => "\u{E74A}",
        };
        p.text(
            *rect,
            glyph,
            Font::Icon,
            sizes.icon,
            if *on { colors.text } else { disabled },
            Align::Center,
        );
    }
}

/// A text field's look: its border `edge`, `fill` inside.
fn field(p: &mut Gdi, rect: Rect, radius: f32, edge: Rgba, fill: Rgba) {
    p.fill(rect, radius, edge);
    p.fill(
        Rect::new(rect.x + 1.0, rect.y + 1.0, rect.w - 2.0, rect.h - 2.0),
        radius - 1.0,
        fill,
    );
}

/// The breadcrumb: the overflow mark, the folders' names and the chevrons
/// between them.
fn paint_crumbs(
    p: &mut Gdi,
    crumbs: &[(Hit, Rect)],
    labels: &[String],
    hovered: Hit,
    colors: &Palette,
    sizes: &Sizes,
) {
    for (hit, rect) in crumbs {
        if *hit == hovered {
            p.fill(*rect, sizes.radius, colors.hover);
        }
        match hit {
            Hit::Overflow => p.text(
                *rect,
                "\u{00AB}",
                Font::Ui,
                sizes.ui,
                colors.text,
                Align::Center,
            ),
            Hit::Segment(i) => p.text(
                *rect,
                &labels[*i],
                Font::Ui,
                sizes.ui,
                colors.text,
                Align::Center,
            ),
            Hit::Chevron(_) => p.text(
                *rect,
                "\u{E76C}",
                Font::Icon,
                sizes.chevron,
                colors.text,
                Align::Center,
            ),
            _ => {}
        }
    }
}
