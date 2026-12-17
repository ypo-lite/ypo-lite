//! The mouse over the bar: hover, clicks, the middle and right buttons,
//! the breadcrumb's overflow menu.

use super::*;

impl NavBar {
    pub(super) fn track(&mut self) {
        track_mouse_leave(self.parent);
        self.tracking = true;
    }

    /// The pointer moved over the client area at (`x`, `y`).
    pub fn mouse_move(&mut self, x: i32, y: i32) {
        if !self.tracking {
            self.track();
        }
        let hit = self.hit(x as f32, (y - self.top) as f32);
        if hit != self.hover {
            self.hover = hit;
            self.invalidate();
        }
    }

    /// `WM_MOUSELEAVE` of the client area.
    pub fn mouse_leave(&mut self) {
        self.tracking = false;
        if self.hover != Hit::None {
            self.hover = Hit::None;
            self.invalidate();
        }
    }

    /// A click at (`x`, `y`) of the client area.
    pub fn click(&mut self, x: i32, y: i32) -> Option<Event> {
        let hit = self.hit(x as f32, (y - self.top) as f32);
        match hit {
            Hit::Sidebar => Some(Event::Sidebar),
            Hit::SecondPane => Some(Event::SecondPane),
            Hit::Back => Some(Event::Back),
            Hit::Forward => Some(Event::Forward),
            Hit::Up => Some(Event::Up),
            Hit::Settings => Some(Event::Settings),
            Hit::More => {
                let (_, button) = self.buttons().into_iter().find(|(h, _)| *h == Hit::More)?;
                let mut at = POINT {
                    x: button.x as i32,
                    y: self.top + (button.y + button.h) as i32,
                };
                // SAFETY: converts for our own window.
                let _ = unsafe { ClientToScreen(self.parent, &mut at) };
                Some(Event::More((at.x, at.y)))
            }
            Hit::Segment(i) => segments(&self.location)
                .get(i)
                .map(|s| Event::GoTo(s.path.clone())),
            Hit::Chevron(i) => {
                if let Some(segment) = segments(&self.location).get(i) {
                    let text = format!("{}\\", segment.path.trim_end_matches('\\'));
                    self.open_box(&text);
                }
                None
            }
            Hit::Overflow => self.overflow_menu(),
            Hit::OtherPane => Some(Event::OtherPane),
            Hit::Empty => {
                self.open_from_location();
                None
            }
            Hit::None => None,
        }
    }

    /// A middle click at (`x`, `y`) of the client area: a segment opens in a
    /// background tab, as in the sidebar.
    pub fn middle_up(&mut self, x: i32, y: i32) -> Option<Event> {
        match self.hit(x as f32, (y - self.top) as f32) {
            Hit::Segment(i) => segments(&self.location)
                .get(i)
                .map(|s| Event::OpenInTab(s.path.clone())),
            _ => None,
        }
    }

    /// A right click at (`x`, `y`) of the client area: a segment's menu.
    pub fn right_up(&mut self, x: i32, y: i32) -> Option<Event> {
        let Hit::Segment(i) = self.hit(x as f32, (y - self.top) as f32) else {
            return None;
        };
        let segment = segments(&self.location).into_iter().nth(i)?;
        let mut at = POINT { x, y };
        // SAFETY: converts for our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut at) };
        Some(Event::Menu(segment.path, (at.x, at.y)))
    }

    /// The folded segments, as a small menu.
    pub(super) fn overflow_menu(&mut self) -> Option<Event> {
        let first = self
            .crumbs()
            .iter()
            .find_map(|(hit, _)| match hit {
                Hit::Segment(i) => Some(*i),
                _ => None,
            })
            .unwrap_or(0);
        let all = segments(&self.location);
        let menu = PopupMenu::new().ok()?;
        for (index, segment) in all.iter().enumerate().take(first) {
            let _ = menu.add_item(index as u32 + 1, &segment.path);
        }
        let mut at = POINT {
            x: self.crumb_box().x as i32,
            y: self.top + self.bar_h() as i32,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut at) };
        let id = menu.track_below(self.parent, at)?;
        all.get(id as usize - 1)
            .map(|segment| Event::GoTo(segment.path.clone()))
    }
}
