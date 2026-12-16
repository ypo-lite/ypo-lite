//! The status bar: what it says, in parts, and what a click on one does.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::HDC;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba};
use y_core::popmenu;
use y_core::window::{self, client_size};
use y_textedit::{Outside, Status};

use super::App;
use crate::app::contextmenu;
use crate::commands::{self, Command};

/// The room around a part's text, and the bar's left margin, in
/// device-independent pixels.
const PADDING: f32 = 9.0;
const MARGIN: f32 = 4.0;
/// The room of the zoom's magnifier, left of its value.
const ICON: f32 = 18.0;

/// What a part of the bar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// One of the host's, by its place in [`super::Room::parts`].
    Host(usize),
    Document(Status),
    Zoom,
    /// What happened to the file, what the last command says.
    Note,
}

impl Slot {
    fn clickable(self) -> bool {
        !matches!(
            self,
            Self::Note | Self::Document(Status::Size | Status::State)
        )
    }
}

#[derive(Default)]
pub(super) struct Bar {
    gdi: Gdi,
    /// Where each part was painted: its left and right edges.
    places: Vec<(Slot, i32, i32)>,
    /// The part under the pointer, if it can be clicked.
    hover: Option<Slot>,
}

impl Bar {
    /// The part at `x` that a click does something with.
    fn at(&self, x: i32) -> Option<(Slot, i32)> {
        self.places
            .iter()
            .find(|&&(slot, left, right)| slot.clickable() && x >= left && x < right)
            .map(|&(slot, left, _)| (slot, left))
    }
}

impl App {
    fn status_parts(&mut self) -> Vec<(Slot, String)> {
        let outside = self.outside_text();
        let host = self.host.room.parts.iter().cloned().enumerate();
        let mut parts: Vec<(Slot, String)> = host
            .map(|(place, text)| (Slot::Host(place), text))
            .collect();
        let document = self
            .editor()
            .map(|e| e.view_mut().status())
            .unwrap_or_default();
        parts.extend(
            document
                .into_iter()
                .map(|(kind, text)| (Slot::Document(kind), text)),
        );
        for note in [outside, self.notice.clone()].into_iter().flatten() {
            parts.push((Slot::Note, note));
        }
        parts
    }

    /// Paints the bar from `top` to the bottom of the window.
    pub(super) fn paint_status(&mut self, hwnd: HWND, hdc: HDC, top: i32) {
        let (width, height) = client_size(hwnd);
        let colors = self.frame.palette();
        let scale = self.frame.scale();
        let parts = self.status_parts();
        let zoom = format!("{}%", self.zoom.percent);
        let high = height - top;
        let size = 12.0 * scale;
        let ink = Rgba(colors.text.0, colors.text.1, colors.text.2, 255);
        let bar = &mut self.bar;
        bar.gdi.begin(width, high, colors.strip);
        bar.gdi.clear(colors.strip);
        bar.places.clear();
        let mut x = MARGIN * scale;
        for (slot, text) in parts {
            let wide = bar.gdi.text_width(&text, Font::Ui, size) + 2.0 * PADDING * scale;
            let area = Rect::new(x.round(), 0.0, wide.round(), high as f32);
            if bar.hover == Some(slot) {
                bar.gdi.fill(area, 0.0, colors.hover);
            }
            bar.gdi
                .text(area, &text, Font::Ui, size, ink, Align::Center);
            bar.places
                .push((slot, area.x as i32, (area.x + area.w) as i32));
            x = area.x + area.w;
        }
        // The zoom, at the right end, over whatever a long bar put there.
        let icon = ICON * scale;
        let wide = bar.gdi.text_width(&zoom, Font::Ui, size) + icon + 2.0 * PADDING * scale;
        let area = Rect::new(
            (width as f32 - MARGIN * scale - wide).round(),
            0.0,
            wide.round(),
            high as f32,
        );
        bar.gdi.fill(area, 0.0, colors.strip);
        if bar.hover == Some(Slot::Zoom) {
            bar.gdi.fill(area, 0.0, colors.hover);
        }
        let glass = Rect::new(area.x + PADDING * scale, 0.0, icon, area.h);
        bar.gdi
            .text(glass, "\u{E71E}", Font::Icon, size, ink, Align::Left);
        let value = Rect::new(
            glass.x + icon,
            0.0,
            area.w - icon - 2.0 * PADDING * scale,
            area.h,
        );
        bar.gdi.text(value, &zoom, Font::Ui, size, ink, Align::Left);
        // First: it is the one on top.
        bar.places
            .insert(0, (Slot::Zoom, area.x as i32, (area.x + area.w) as i32));
        bar.gdi.end_at(hdc, 0, top);
    }

    /// What the status bar says of a file another program changed.
    fn outside_text(&self) -> Option<String> {
        let outside = self.documents.get(self.active)?.view()?.outside()?;
        Some(match outside {
            Outside::Deleted => "Deleted on disk".to_string(),
            Outside::Changed => {
                let key = commands::hint(&self.config.keys, Command::Reload);
                if key.is_empty() {
                    "Changed on disk".to_string()
                } else {
                    format!("Changed on disk ({key} reloads)")
                }
            }
        })
    }

    /// Whether height `y` of the window is in the bar.
    pub(super) fn over_status(&self, hwnd: HWND, y: i32) -> bool {
        y >= self.status_top(hwnd)
    }

    /// Lights the part under (`x`, `y`), or none.
    pub(super) fn hover_status(&mut self, hwnd: HWND, x: i32, y: i32) {
        let over = if self.over_status(hwnd, y) {
            self.bar.at(x).map(|(slot, _)| slot)
        } else {
            None
        };
        if self.bar.hover != over {
            self.bar.hover = over;
            window::invalidate(hwnd, None);
        }
    }

    pub(super) fn leave_status(&mut self, hwnd: HWND) {
        if self.bar.hover.take().is_some() {
            window::invalidate(hwnd, None);
        }
    }

    /// A click in the bar at `x`: what the part there is about.
    pub(super) fn click_status(&mut self, hwnd: HWND, x: i32, zoom_was_open: bool) {
        let Some((slot, left)) = self.bar.at(x) else {
            return;
        };
        self.notice = None;
        if slot == Slot::Zoom {
            // A second click on it closes the panel.
            if !zoom_was_open {
                self.open_zoom(hwnd);
            }
            return;
        }
        if let Slot::Host(place) = slot {
            self.with_host(hwnd, |host, cx| host.status_click(cx, place));
            return;
        }
        if slot == Slot::Document(Status::Position) {
            self.run_command(hwnd, Command::GoToLine);
            return;
        }
        let context = self.command_context();
        let Some(view) = self.editor().map(|e| e.view()) else {
            return;
        };
        let (format, language) = (view.target(), view.language());
        let (spaces, tab_width) = view.indentation();
        let binary_view = view.binary_view();
        let now = contextmenu::Now {
            encoding: (format.encoding, format.bom),
            line_ending: format.line_ending,
            language,
            spaces,
            tab_width,
        };
        let keys = &self.config.keys;
        let items = match slot {
            // A switch: the click turns it off.
            Slot::Document(Status::ReadOnly) => return self.run_command(hwnd, Command::ReadOnly),
            Slot::Document(Status::Follow) => return self.run_command(hwnd, Command::Follow),
            Slot::Document(Status::View) => match binary_view {
                Some(now) => contextmenu::view_items(now, keys),
                None => return,
            },
            Slot::Document(Status::Encoding) => contextmenu::encoding_items(context, now, keys),
            Slot::Document(Status::LineEnding) => {
                contextmenu::line_ending_items(context, now, keys)
            }
            Slot::Document(Status::Language) => contextmenu::language_items(now, keys),
            Slot::Document(Status::Indentation) => {
                contextmenu::indentation_items(context, now, keys)
            }
            _ => return,
        };
        // Above the part.
        let height = popmenu::size(&items, window::dpi(hwnd)).1;
        let corner = window::to_screen(
            hwnd,
            POINT {
                x: left,
                y: self.status_top(hwnd),
            },
        );
        self.show_menu(
            hwnd,
            items,
            POINT {
                x: corner.x,
                y: corner.y - height,
            },
        );
    }
}
