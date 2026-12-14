//! The Markdown toolbar: a row of buttons under the tabs (or over the status
//! bar) while the document is Markdown. A button runs the command its key
//! would: the writing ones, then those of the preview, which stay when it is
//! alone on the screen.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use y_core::frame::tip::TabTip;
use y_core::paint::{Align, Font, Gdi, Rect};
use y_core::popmenu;
use y_core::window::{self, client_size};
use y_textedit::{Command as Editing, Markup};

use super::{App, Document};
use crate::app::contextmenu;
use crate::commands::{self, Command};
use crate::config::Toolbar;
use crate::preview::split::Mode;

/// Sizes in device-independent pixels: the row, a button, the room of a
/// divider, the margin at the left.
const HEIGHT: f32 = 32.0;
const BUTTON_W: f32 = 30.0;
const GAP_W: f32 = 9.0;
const MARGIN: f32 = 8.0;
/// A button's lit background, inside its place.
const LIT_W: f32 = 26.0;
const LIT_H: f32 = 24.0;
const GLYPH: f32 = 14.0;

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Write(Markup),
    /// Opens the menu of the levels.
    Headings,
    /// Shows the preview, or leaves it.
    View(Mode),
}

/// The buttons from the left, with their glyphs; `None`: a divider.
const BUTTONS: &[Option<(Action, &str)>] = &[
    Some((Action::Write(Markup::Bold), "\u{E8DD}")),
    Some((Action::Write(Markup::Italic), "\u{E8DB}")),
    Some((Action::Write(Markup::Strike), "\u{EDE0}")),
    Some((Action::Write(Markup::Code), "\u{E943}")),
    None,
    Some((Action::Headings, "\u{E8E9}")),
    Some((Action::Write(Markup::List), "\u{E8FD}")),
    Some((Action::Write(Markup::Numbered), "\u{E9D5}")),
    Some((Action::Write(Markup::Task), "\u{E73A}")),
    Some((Action::Write(Markup::Quote), "\u{E9B2}")),
    None,
    Some((Action::Write(Markup::Link), "\u{E71B}")),
    Some((Action::Write(Markup::Image), "\u{EB9F}")),
    Some((Action::Write(Markup::Table), "\u{E80A}")),
    // Those of the preview are last: a build without it ends before them.
    None,
    Some((Action::View(Mode::Split), "\u{E90D}")),
    Some((Action::View(Mode::Preview), "\u{E890}")),
];

/// One thing of the row: its left edge and width, and the button it is
/// (`None`: a divider).
type Place = (f32, f32, Option<(Action, &'static str)>);

fn places(scale: f32) -> impl Iterator<Item = Place> {
    let count = BUTTONS.len() - if crate::preview::BUILT { 0 } else { 3 };
    BUTTONS
        .iter()
        .take(count)
        .scan((MARGIN * scale).round(), move |x, &button| {
            let width = (if button.is_some() { BUTTON_W } else { GAP_W } * scale).round();
            let place = (*x, width, button);
            *x += width;
            Some(place)
        })
}

/// Where the Table button starts.
pub(super) fn table_left(scale: f32) -> i32 {
    places(scale)
        .find(|(_, _, b)| b.is_some_and(|(a, _)| a == Action::Write(Markup::Table)))
        .map_or(0, |(x, _, _)| x as i32)
}

/// The button at `x`: which it is, its place in the row, its left edge.
fn button_at(scale: f32, x: f32) -> Option<(Action, usize, f32)> {
    places(scale)
        .enumerate()
        .find(|&(_, (left, width, _))| x >= left && x < left + width)
        .and_then(|(index, (left, _, button))| button.map(|(action, _)| (action, index, left)))
}

#[derive(Default)]
pub(super) struct Row {
    gdi: Gdi,
    /// The button under the pointer: its place in [`BUTTONS`].
    hover: Option<usize>,
    /// The buttons' tooltip, once the window exists.
    pub(super) tip: Option<TabTip>,
}

impl App {
    /// Where the toolbar is: its top and height. `None` while there is none:
    /// turned off, or another kind of document.
    pub(super) fn toolbar_place(&self, hwnd: HWND) -> Option<(i32, i32)> {
        let view = self.documents.get(self.active).and_then(Document::view);
        let shown = view.is_some_and(|view| view.is_markdown() && !view.is_binary());
        let height = (HEIGHT * self.frame.scale()).round() as i32;
        match self.config.toolbar {
            Toolbar::Off => None,
            _ if !shown => None,
            Toolbar::Top => Some((self.frame.strip_height(), height)),
            Toolbar::Bottom => Some((self.status_top(hwnd) - height, height)),
        }
    }

    pub(super) fn paint_toolbar(&mut self, hwnd: HWND, hdc: HDC) {
        let Some((top, high)) = self.toolbar_place(hwnd) else {
            return;
        };
        let (width, _) = client_size(hwnd);
        let (left, right) = self.content_span(width);
        let width = right - left;
        let colors = self.frame.palette();
        let scale = self.frame.scale();
        let mode = self.mode();
        // With the preview alone there is nothing to write in.
        let writes = mode != Mode::Preview && self.editor().is_some_and(|e| e.view().can_edit());
        let at_top = self.config.toolbar == Toolbar::Top;
        let row = &mut self.toolbar;
        let gdi = &mut row.gdi;
        gdi.begin(width, high, colors.body);
        gdi.clear(colors.body);
        let middle = (high as f32 / 2.0).round();
        for (index, (x, wide, button)) in places(scale).enumerate() {
            let Some((action, glyph)) = button else {
                let line = Rect::new(
                    (x + wide / 2.0).round(),
                    middle - 8.0 * scale,
                    scale.round().max(1.0),
                    16.0 * scale,
                );
                gdi.fill(line, 0.0, colors.border);
                continue;
            };
            let enabled = writes || matches!(action, Action::View(_));
            let on = action == Action::View(mode);
            if on || enabled && row.hover == Some(index) {
                let lit = Rect::new(
                    x + (wide - LIT_W * scale) / 2.0,
                    middle - LIT_H * scale / 2.0,
                    LIT_W * scale,
                    LIT_H * scale,
                );
                gdi.fill(lit, 4.0 * scale, colors.hover);
            }
            let area = Rect::new(x, 0.0, wide, high as f32);
            let ink = if enabled { colors.text } else { colors.dim };
            gdi.text(area, glyph, Font::Icon, GLYPH * scale, ink, Align::Center);
        }
        // The line that parts it from the text.
        let thick = scale.round().max(1.0);
        let edge = if at_top { high as f32 - thick } else { 0.0 };
        gdi.fill(
            Rect::new(0.0, edge, width as f32, thick),
            0.0,
            colors.border,
        );
        gdi.end_at(hdc, left, top);
        // A window's width of pixels, not worth keeping for so small a row.
        gdi.discard();
    }

    /// The button under (`x`, `y`), if the point is in the row.
    fn toolbar_at(&self, hwnd: HWND, x: i32, y: i32) -> Option<(Action, usize, f32)> {
        let (top, high) = self.toolbar_place(hwnd)?;
        let (left, right) = self.content_span(client_size(hwnd).0);
        if x < left || x >= right || y < top || y >= top + high {
            return None;
        }
        button_at(self.frame.scale(), (x - left) as f32)
    }

    /// Lights the button under (`x`, `y`), or none.
    pub(super) fn hover_toolbar(&mut self, hwnd: HWND, x: i32, y: i32) {
        // Under an enlarged picture, nothing is.
        let over = self
            .toolbar_at(hwnd, x, y)
            .filter(|_| !self.enlarged())
            .map(|(_, index, _)| index);
        if self.toolbar.hover != over {
            self.toolbar.hover = over;
            window::invalidate(hwnd, None);
        }
    }

    pub(super) fn leave_toolbar(&mut self, hwnd: HWND) {
        if self.toolbar.hover.take().is_some() {
            window::invalidate(hwnd, None);
        }
    }

    /// The button went down at (`x`, `y`). `false` if that is not in the row.
    /// A second click on Table closes its grid (`grid_was_open`).
    pub(super) fn click_toolbar(
        &mut self,
        hwnd: HWND,
        x: i32,
        y: i32,
        grid_was_open: bool,
    ) -> bool {
        let Some((top, high)) = self.toolbar_place(hwnd) else {
            return false;
        };
        let (edge, right) = self.content_span(client_size(hwnd).0);
        if x < edge || x >= right || y < top || y >= top + high {
            return false;
        }
        let Some((action, _, left)) = button_at(self.frame.scale(), (x - edge) as f32) else {
            return true;
        };
        let left = edge + left as i32;
        self.notice = None;
        if let Action::View(to) = action {
            let toggle = if to == Mode::Split {
                Command::Preview
            } else {
                Command::PreviewOnly
            };
            self.run_command(hwnd, toggle);
            return true;
        }
        if self.mode() == Mode::Preview {
            return true;
        }
        // The keys go back to the text the button writes in.
        self.preview_pane.clicked_last = false;
        match action {
            Action::Write(Markup::Table) => {
                if !grid_was_open {
                    self.on_table_button(hwnd, left, top, high);
                }
            }
            Action::Write(markup) => {
                self.run_command(hwnd, Command::Edit(Editing::Markdown(markup)));
            }
            Action::Headings => self.open_headings(hwnd, left, top, high),
            Action::View(_) => {}
        }
        true
    }

    /// The menu of the heading levels, under its button (over it at the
    /// bottom of the window).
    fn open_headings(&mut self, hwnd: HWND, left: i32, top: i32, high: i32) {
        let context = self.command_context();
        let items = contextmenu::heading_items(context, &self.config.keys);
        let y = if self.config.toolbar == Toolbar::Top {
            window::to_screen(
                hwnd,
                POINT {
                    x: left,
                    y: top + high,
                },
            )
        } else {
            let above = window::to_screen(hwnd, POINT { x: left, y: top });
            let tall = popmenu::size(&items, window::dpi(hwnd)).1;
            POINT {
                x: above.x,
                y: above.y - tall,
            }
        };
        self.show_menu(hwnd, items, y);
    }

    /// A mouse message of the window, for the buttons' tooltip.
    pub(super) fn relay_toolbar_tip(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) {
        let place = self.toolbar_place(hwnd);
        let text = self.toolbar.hover.and_then(|index| {
            let (action, _) = BUTTONS.get(index).copied().flatten()?;
            Some((index, self.button_tip(action)))
        });
        let dark = self.frame.is_dark();
        let (width, _) = client_size(hwnd);
        let (left, right) = self.content_span(width);
        let Some(tip) = &mut self.toolbar.tip else {
            return;
        };
        let area = place.map_or_else(RECT::default, |(top, high)| RECT {
            left,
            top,
            right,
            bottom: top + high,
        });
        let (index, text) = text.map_or((None, String::new()), |(i, t)| (Some(i), t));
        tip.set_dark(dark);
        tip.set_area(area);
        tip.hover(index, &text);
        tip.relay(msg, wparam, lparam);
    }

    /// A button's name and its key.
    fn button_tip(&self, action: Action) -> String {
        let command = match action {
            Action::Write(markup) => commands::markdown(markup),
            Action::View(Mode::Split) => Command::Preview,
            Action::View(_) => Command::PreviewOnly,
            Action::Headings => return "Heading".to_string(),
        };
        let name = command.title().1.trim_end_matches('\u{2026}');
        let key = commands::hint(&self.config.keys, command);
        if key.is_empty() {
            name.to_string()
        } else {
            format!("{name} ({key})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_is_hit_where_it_is_drawn_and_dividers_are_not() {
        for scale in [1.0, 1.5] {
            let mut end = 0.0;
            for (index, (x, width, button)) in places(scale).enumerate() {
                assert!(x >= end, "side by side");
                end = x + width;
                let found = button_at(scale, x + width / 2.0).map(|(a, i, _)| (a, i));
                assert_eq!(found, button.map(|(a, _)| (a, index)));
            }
            assert_eq!(button_at(scale, end + 1.0), None);
        }
    }
}
