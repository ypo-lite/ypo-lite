//! The split address bar (`<second-pane address-bar="split">`): the address
//! box is shared by the two panes' paths. The acting pane's path keeps the
//! breadcrumb and takes the room it needs; the other pane's path is a small
//! field beside it, shortened (`C:\…\src\ui`), which a click brings the focus
//! to. Which is which follows the focus, so the widths swap with it.

use super::*;
use std::cell::RefCell;
use y_explorer::pathfit::fit_path;
use y_plore::model::is_start;

/// What the bar shows of the pane that is not the acting one.
pub(super) struct Split {
    /// Its folder (or the start page's marker).
    pub(super) path: String,
    /// Whether it is the left pane (the main one), so its field is at the left.
    pub(super) left: bool,
}

impl NavBar {
    /// The other pane's path is shown beside the acting one (`None`: one
    /// path). `left`: it is the left pane.
    pub fn set_split(&mut self, other: Option<(&str, bool)>) {
        let same = match (&self.split, other) {
            (None, None) => true,
            (Some(s), Some((path, left))) => s.path == path && s.left == left,
            _ => false,
        };
        if same {
            return;
        }
        self.split = other.map(|(path, left)| Split {
            path: path.to_string(),
            left,
        });
        self.relayout();
    }

    /// The least share of the address box (in %) the other path keeps
    /// (`<second-pane address-min>`).
    pub fn set_least_share(&mut self, percent: u8) {
        if self.least_share != percent {
            self.least_share = percent;
            self.relayout();
        }
    }

    /// The other pane's whole path, and the field it is in (client
    /// coordinates), for a tooltip: none when it is not shortened or is the
    /// start page.
    pub fn other_path_tip(&mut self, x: i32, y: i32) -> Option<(RECT, String)> {
        let field = self.other_box()?;
        let shown = self.other_text()?;
        let path = display_path(&self.split.as_ref()?.path);
        if shown == path || is_start(&self.split.as_ref()?.path) {
            return None;
        }
        let area = RECT {
            left: field.x as i32,
            top: self.top + field.y as i32,
            right: (field.x + field.w) as i32,
            bottom: self.top + (field.y + field.h) as i32,
        };
        let inside = x >= area.left && x < area.right && y >= area.top && y < area.bottom;
        inside.then_some((area, path))
    }

    /// The widths again, after the paths or the bar changed; the box over the
    /// breadcrumb follows.
    pub(super) fn relayout(&mut self) {
        let before = self.other_w;
        self.other_w = self.other_width();
        if before != self.other_w || self.split.is_some() {
            let (top, width) = (self.top, self.width);
            self.place(top, width);
        }
        self.invalidate();
    }

    /// How wide the other pane's field is: what its whole path needs if the
    /// acting path leaves the room, else less, never under its least share.
    pub(super) fn other_width(&mut self) -> f32 {
        let Some(other) = self.split.as_ref().map(|s| display_path(&s.path)) else {
            return 0.0;
        };
        let (pad, size) = (self.s(7.0), self.s(12.0));
        let total = self.whole_box().w;
        let chevron = self.s(18.0);
        let widths: Vec<f32> = segments(&self.location)
            .iter()
            .map(|s| self.painter.text_width(&s.label, Font::Ui, size) + 2.0 * pad + chevron)
            .collect();
        let needed = widths.iter().sum::<f32>() + self.s(60.0);
        let wanted = self.painter.text_width(&other, Font::Ui, size) + self.s(24.0);
        let gap = self.s(6.0);
        wanted
            .min(total - gap - needed)
            .max(total * f32::from(self.least_share) / 100.0)
            .min(total * 0.5)
    }

    /// The other pane's field (bar-local), if there is one.
    pub(super) fn other_box(&self) -> Option<Rect> {
        let split = self.split.as_ref()?;
        let whole = self.whole_box();
        let w = self.other_w.min(whole.w);
        let x = if split.left {
            whole.x
        } else {
            whole.x + whole.w - w
        };
        Some(Rect::new(x, whole.y, w, whole.h))
    }

    /// The other pane's path as it fits its field.
    pub(super) fn other_text(&mut self) -> Option<String> {
        let path = display_path(&self.split.as_ref()?.path);
        let room = self.other_box()?.w - self.s(16.0);
        let size = self.s(12.0);
        let painter = RefCell::new(&mut self.painter);
        Some(fit_path(&path, room, |text| {
            painter.borrow_mut().text_width(text, Font::Ui, size)
        }))
    }
}

/// What a pane's folder is called in its field.
fn display_path(path: &str) -> String {
    if is_start(path) {
        "Start page".to_string()
    } else {
        path.trim_end_matches('\\').to_string()
    }
}
