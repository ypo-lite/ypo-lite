//! Where the bar's parts are (bar-local coordinates: the bar's top-left is
//! 0, 0) and painting them: the buttons, the breadcrumb, the filter box's
//! frame.

use super::*;
use y_plore::model::is_start;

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
        let mut buttons: Vec<(Hit, Rect)> = hits
            .into_iter()
            .enumerate()
            .map(|(i, hit)| (hit, at(i)))
            .collect();
        // Apart, at the right end: they are not about the folder shown.
        let right = self.width as f32 - self.s(6.0) - size;
        let more = right - self.s(34.0);
        buttons.push((Hit::More, Rect::new(more, y, size, size)));
        buttons.push((Hit::Settings, Rect::new(right, y, size, size)));
        buttons
    }

    /// The room the two buttons take at the right end, with their gap.
    fn end_width(&self) -> f32 {
        self.s(6.0 + 32.0 + 2.0 + 32.0 + 6.0)
    }

    /// The address box: the acting pane's path, with the other pane's field
    /// beside it when the bar is split.
    pub(super) fn crumb_box(&self) -> Rect {
        let whole = self.whole_box();
        let Some(other) = self.other_box() else {
            return whole;
        };
        let taken = other.w + self.s(6.0);
        let left = self.split.as_ref().is_some_and(|s| s.left);
        Rect::new(
            if left { whole.x + taken } else { whole.x },
            whole.y,
            (whole.w - taken).max(0.0),
            whole.h,
        )
    }

    /// Everything right of the buttons and left of the filter box.
    pub(super) fn whole_box(&self) -> Rect {
        let count = if self.pair { 5.0 } else { 4.0 };
        let x = self.s(6.0) + count * self.s(34.0) + self.s(6.0);
        // The filter box takes the right end, and a gap, when there is one.
        let filter = self.filter_width();
        let taken = if filter > 0.0 {
            filter + self.s(8.0)
        } else {
            0.0
        };
        let taken = taken + self.end_width() - self.s(8.0);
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
        if self.width as f32 >= self.s(640.0) {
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
        Rect::new(
            self.width as f32 - self.end_width() - w,
            crumbs.y,
            w,
            crumbs.h,
        )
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
        if self.other_box().is_some_and(|r| r.contains(x, y)) {
            return Hit::OtherPane;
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
        let other = self.other_box().zip(self.other_text());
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
        // The other pane's path: a field of the same look, its text dim.
        if let Some((rect, text)) = other {
            field(p, rect, s5, colors.border, colors.field);
            if hovered == Hit::OtherPane {
                p.fill(rect, s5, colors.hover);
            }
            p.text(
                Rect::new(rect.x + s6, rect.y, rect.w - 2.0 * s6, rect.h),
                &text,
                Font::Ui,
                sizes.ui,
                if hovered == Hit::OtherPane {
                    colors.text
                } else {
                    colors.dim
                },
                Align::Left,
            );
        }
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
        // The start page has no path to cut into crumbs: its name.
        if !editing && is_start(&self.location) {
            p.text(
                Rect::new(boxed.x + s6, boxed.y, s20, boxed.h),
                "\u{E80F}",
                Font::Icon,
                sizes.icon,
                colors.dim,
                Align::Center,
            );
            let at = boxed.x + s6 + s20 + s5;
            p.text(
                Rect::new(at, boxed.y, boxed.x + boxed.w - at, boxed.h),
                "Start page",
                Font::Ui,
                sizes.ui,
                colors.text,
                Align::Left,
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
