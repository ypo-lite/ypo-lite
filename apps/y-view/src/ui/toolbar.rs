//! The browser's toolbar, under the title bar while the grid or the start page
//! is shown: the sidebar, back, forward and up, the breadcrumb (or the box a
//! path is typed in, `typing.rs`), and the filter box. Its parts are
//! y-explorer's, as y-plore's bar is made of.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
};
use y_core::ids::WM_APP_FIRST;
use y_core::window;
use y_explorer::controls::paint::{Align, Font, Gdi, Rect};
use y_explorer::filterbox::FilterBox;
use y_explorer::pathbar::{Hit, Sizes, crumb_parts, field, paint_buttons, paint_crumbs};
use y_explorer::pathbox::PathBox;
use y_explorer::tab::{Segment, segments};
use y_view::command::Command;

use super::menu;
use super::window::App;

/// A folder of the breadcrumb's overflow menu: a boxed `PathBuf` in `lParam`.
pub(super) const WM_GO_FOLDER: u32 = WM_APP_FIRST + 10;

/// Sizes at 96 DPI.
const HEIGHT: f32 = 40.0;
const BUTTON: f32 = 34.0;
const FILTER: f32 = 190.0;
/// The narrowest bar with room for the box beside the address.
const ROOMY: f32 = 520.0;
const PAD: f32 = 6.0;

#[derive(Default)]
pub(super) struct Toolbar {
    hovered: Option<Hit>,
    pressed: Option<Hit>,
    /// Made when the bar first has room for it.
    pub filter: Option<FilterBox>,
    /// Made when a path is first typed.
    pub path: Option<PathBox>,
}

/// Where the parts are, from the bar's own top left.
struct Parts {
    buttons: Vec<(Hit, Rect)>,
    states: Vec<bool>,
    boxed: Rect,
    /// The filter box's field; no width when there is no room.
    filter: Rect,
    crumbs: Vec<(Hit, Rect)>,
    path: Vec<Segment>,
}

impl App {
    /// The height of the toolbar, 0 when there is none.
    pub(super) fn toolbar_height(&self) -> i32 {
        let shown = self.full.is_none() && (self.gallery.browsing || self.start_wanted());
        if shown {
            (HEIGHT * self.frame.scale()).round() as i32
        } else {
            0
        }
    }

    fn toolbar_area(&self, hwnd: HWND) -> RECT {
        let top = self.frame.chrome_height();
        RECT {
            left: 0,
            top,
            right: window::client_size(hwnd).0,
            bottom: top + self.toolbar_height(),
        }
    }

    fn toolbar_parts(&self, hwnd: HWND, p: &mut Gdi) -> Parts {
        let scale = self.frame.scale();
        let s = |v: f32| (v * scale).round();
        let area = self.toolbar_area(hwnd);
        let height = (area.bottom - area.top) as f32;
        let (y, h) = (s(PAD) - 2.0, height - 2.0 * (s(PAD) - 2.0));
        let mut x = s(PAD);
        let mut buttons = Vec::new();
        for hit in [Hit::Sidebar, Hit::Back, Hit::Forward, Hit::Up] {
            buttons.push((hit, Rect::new(x, y, s(BUTTON), h)));
            x += s(BUTTON);
        }
        let states = vec![
            true,
            self.trail.can_go_back(),
            self.trail.can_go_forward(),
            self.walk.dir().is_some(),
        ];
        let width = area.right as f32;
        let room = width >= s(ROOMY) && self.walk.dir().is_some();
        let taken = if room { s(FILTER) } else { 0.0 };
        let filter = Rect::new(width - s(PAD) - taken, y, taken, h);
        x += s(PAD);
        let boxed = Rect::new(x, y, (filter.x - s(PAD) - x).max(0.0), h);
        let dir = self
            .walk
            .dir()
            .map(|dir| dir.to_string_lossy().into_owned());
        let path = dir.map_or_else(Vec::new, |dir| segments(&dir));
        let widths: Vec<f32> = path
            .iter()
            .map(|part| p.text_width(&part.label, Font::Ui, s(13.0)) + s(12.0))
            .collect();
        let crumbs = if widths.is_empty() {
            Vec::new()
        } else {
            crumb_parts(&widths, boxed, scale)
        };
        Parts {
            buttons,
            states,
            boxed,
            filter,
            crumbs,
            path,
        }
    }

    pub(super) fn paint_toolbar(&self, hwnd: HWND, hdc: HDC) {
        if self.toolbar_height() == 0 {
            return;
        }
        let colors = self.frame.palette();
        let scale = self.frame.scale();
        let s = |v: f32| (v * scale).round();
        let area = self.toolbar_area(hwnd);
        // Made for this painting only: no buffer is kept.
        let mut p = Gdi::new();
        p.begin(area.right, area.bottom - area.top, colors.body);
        p.clear(colors.body);
        let parts = self.toolbar_parts(hwnd, &mut p);
        let hovered = self.toolbar.hovered.unwrap_or(Hit::None);
        let sizes = Sizes {
            radius: s(5.0),
            ui: s(13.0),
            icon: s(13.0),
            chevron: s(9.0),
        };
        paint_buttons(
            &mut p,
            &parts.buttons,
            &parts.states,
            hovered,
            &colors,
            &sizes,
        );
        field(
            &mut p,
            parts.boxed,
            sizes.radius,
            colors.border,
            colors.field,
        );
        let labels: Vec<String> = parts.path.iter().map(|part| part.label.clone()).collect();
        // The box being typed in covers the address.
        let editing = self.typing_path();
        if labels.is_empty() && !editing {
            let inside = Rect::new(
                parts.boxed.x + s(10.0),
                parts.boxed.y,
                (parts.boxed.w - s(20.0)).max(0.0),
                parts.boxed.h,
            );
            p.text(
                inside,
                "Start",
                Font::Ui,
                sizes.ui,
                colors.text,
                Align::Left,
            );
        }
        if !editing {
            paint_crumbs(&mut p, &parts.crumbs, &labels, hovered, &colors, &sizes);
        }
        if parts.filter.w > 0.0 {
            let box_ = &self.toolbar.filter;
            let focused = box_.as_ref().is_some_and(FilterBox::has_focus);
            FilterBox::paint(&mut p, parts.filter, focused, scale, &colors);
        }
        p.end_at(hdc, 0, area.top);
    }

    /// The filter box's field in the window, if the bar has one.
    pub(super) fn filter_field(&self, hwnd: HWND) -> Option<Rect> {
        if self.toolbar_height() == 0 {
            return None;
        }
        let field = self.toolbar_parts(hwnd, &mut Gdi::new()).filter;
        let top = self.toolbar_area(hwnd).top as f32;
        (field.w > 0.0).then(|| Rect::new(field.x, field.y + top, field.w, field.h))
    }

    /// The address's field in the window, where a path is typed.
    pub(super) fn address_field(&self, hwnd: HWND) -> Option<Rect> {
        if self.toolbar_height() == 0 {
            return None;
        }
        let field = self.toolbar_parts(hwnd, &mut Gdi::new()).boxed;
        let top = self.toolbar_area(hwnd).top as f32;
        (field.w > 0.0).then(|| Rect::new(field.x, field.y + top, field.w, field.h))
    }

    /// What is under a point of the window: `Hit::More` is the filter's field,
    /// `Hit::Empty` the address beside its crumbs.
    fn toolbar_hit(&self, hwnd: HWND, (x, y): (i32, i32)) -> Option<Hit> {
        let area = self.toolbar_area(hwnd);
        if y < area.top || y >= area.bottom {
            return None;
        }
        let parts = self.toolbar_parts(hwnd, &mut Gdi::new());
        let (x, y) = (x as f32, (y - area.top) as f32);
        if parts.filter.contains(x, y) {
            return Some(Hit::More);
        }
        // No crumb is shown while a path is typed.
        let crumbs: &[(Hit, Rect)] = if self.typing_path() {
            &[]
        } else {
            &parts.crumbs
        };
        let mut all = parts.buttons.iter().chain(crumbs);
        let hit = all.find(|(_, part)| part.contains(x, y));
        Some(hit.map_or_else(
            || {
                if parts.boxed.contains(x, y) {
                    Hit::Empty
                } else {
                    Hit::None
                }
            },
            |&(hit, _)| hit,
        ))
    }

    fn set_toolbar_hover(&mut self, hwnd: HWND, hovered: Option<Hit>) {
        if hovered != self.toolbar.hovered {
            self.toolbar.hovered = hovered;
            window::invalidate(hwnd, Some(&self.toolbar_area(hwnd)));
        }
    }

    pub(super) fn leave_toolbar(&mut self, hwnd: HWND) {
        self.set_toolbar_hover(hwnd, None);
    }

    /// The mouse on the toolbar; `None` leaves the message to the window.
    pub(super) fn toolbar_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if self.toolbar_height() == 0 || y_core::frame::dragging() {
            return None;
        }
        let done = Some(LRESULT(0));
        match msg {
            WM_MOUSEMOVE => {
                let hit = self.toolbar_hit(hwnd, window::lparam_point(lparam));
                if hit.is_some() {
                    window::track_mouse_leave(hwnd);
                }
                self.set_toolbar_hover(hwnd, hit);
                None
            }
            WM_LBUTTONDOWN => {
                self.toolbar.pressed = self.toolbar_hit(hwnd, window::lparam_point(lparam));
                self.toolbar.pressed.and(done)
            }
            WM_LBUTTONUP => {
                let pressed = self.toolbar.pressed.take()?;
                if self.toolbar_hit(hwnd, window::lparam_point(lparam)) == Some(pressed) {
                    self.press_toolbar(hwnd, pressed);
                }
                done
            }
            // Not a zoom: there is nothing under it to zoom.
            WM_MOUSEWHEEL => {
                let (x, y) = window::lparam_point(lparam);
                let at = window::to_client(hwnd, POINT { x, y });
                self.toolbar_hit(hwnd, (at.x, at.y)).and(done)
            }
            _ => None,
        }
    }

    fn press_toolbar(&mut self, hwnd: HWND, hit: Hit) {
        match hit {
            Hit::Sidebar => self.run_command(hwnd, Command::Sidebar),
            Hit::Back => self.go_back(hwnd),
            Hit::Forward => self.go_forward(hwnd),
            Hit::Up => self.go_up(hwnd),
            Hit::More => self.focus_filter(hwnd),
            Hit::Segment(index) => {
                let path = self.toolbar_parts(hwnd, &mut Gdi::new()).path;
                if let Some(part) = path.get(index) {
                    self.open(hwnd, &PathBuf::from(&part.path));
                }
            }
            Hit::Overflow => self.overflow_menu(hwnd),
            Hit::Chevron(index) => {
                let path = self.toolbar_parts(hwnd, &mut Gdi::new()).path;
                if let Some(part) = path.get(index) {
                    self.type_path_from(hwnd, &part.path);
                }
            }
            Hit::Empty if !self.typing_path() => self.type_path(hwnd),
            _ => {}
        }
    }

    /// The point of the screen under the toolbar, at `x`.
    fn under_toolbar(&self, hwnd: HWND, x: f32) -> POINT {
        let y = self.toolbar_area(hwnd).bottom;
        window::to_screen(hwnd, POINT { x: x as i32, y })
    }

    /// The folders that do not fit in the breadcrumb.
    fn overflow_menu(&self, hwnd: HWND) {
        let parts = self.toolbar_parts(hwnd, &mut Gdi::new());
        let shown = parts.crumbs.iter().find_map(|(hit, _)| match hit {
            Hit::Segment(index) => Some(*index),
            _ => None,
        });
        let mut hidden = parts.path;
        hidden.truncate(shown.unwrap_or_default());
        let at = self.under_toolbar(hwnd, parts.boxed.x);
        let dark = self.dark;
        window::defer(move || {
            let items: Vec<_> = hidden
                .iter()
                .enumerate()
                .map(|(at, part)| menu::item(at as u32 + 1, &part.label, String::new(), false))
                .collect();
            if let Some(id) = menu::choose_from(hwnd, &items, at, dark)
                && let Some(part) = hidden.get(id as usize - 1)
            {
                let folder = PathBuf::from(&part.path);
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(hwnd, WM_GO_FOLDER, WPARAM(0), folder);
            }
        });
    }
}
