//! The popup of a picture's zoom, over the status bar's button: a slider with
//! the sizes of a step at its ends, and the sizes asked for by name.

use windows::Win32::Foundation::{HWND, WPARAM};
use y_core::window;
use y_explorer::viewpop::{Choices, Row, Segment};
use y_view::command::Command;
use y_view::view::Mode;
use y_view::zoom;

use super::messages::WM_ZOOM_CHOSEN;
use super::window::App;

#[derive(Clone, PartialEq)]
pub(super) struct ZoomChoices {
    natural: (u32, u32),
    room: (u32, u32),
    percents: Vec<f64>,
    mode: Mode,
    keep: bool,
}

const LESS: u32 = 1;
const MORE: u32 = 2;
const KEEP: u32 = 3;
const NAMED: u32 = 100;
const NAMES: [(Mode, &str); 4] = [
    (Mode::Whole, "Fit"),
    (Mode::Width, "Width"),
    (Mode::Fill, "Fill"),
    (Mode::Zoom(1.0), "100 %"),
];

impl ZoomChoices {
    fn scale(&self) -> f64 {
        self.mode.scale(self.natural, self.room)
    }

    fn chosen(mut self, id: u32) -> Self {
        match id {
            LESS | MORE => {
                let next = zoom::next(
                    &self.percents,
                    self.scale(),
                    id == MORE,
                    self.natural,
                    self.room,
                );
                self.mode = next.unwrap_or(self.mode);
            }
            KEEP => self.keep = !self.keep,
            _ => {
                if let Some(&(mode, _)) = NAMES.get(id.wrapping_sub(NAMED) as usize) {
                    self.mode = mode;
                }
            }
        }
        self
    }

    fn become_and_tell(&mut self, owner: HWND, chosen: Self) {
        if chosen != *self {
            self.clone_from(&chosen);
            // Undelivered, it is dropped: the window is gone.
            let _ = window::post_box(owner, WM_ZOOM_CHOSEN, WPARAM(0), chosen);
        }
    }
}

impl Choices for ZoomChoices {
    fn rows(&self) -> Vec<Row> {
        let marks = zoom::computed(self.natural, self.room)
            .into_iter()
            .map(|(scale, _)| scale)
            .chain([1.0])
            .map(|scale| zoom::position(scale) as f32);
        // Every name of the size shown is lit: two can give the same one.
        let names = NAMES
            .iter()
            .zip(NAMED..)
            .map(|(&(mode, word), id)| Segment {
                id,
                word: word.to_string(),
                on: zoom::same(mode.scale(self.natural, self.room), self.scale()),
            });
        vec![
            Row::Slider {
                value: format!("Zoom  {} %", (self.scale() * 100.0).round()),
                less: LESS,
                more: MORE,
                at: zoom::position(self.scale()) as f32,
                marks: marks.collect(),
            },
            Row::Gap,
            Row::Segments {
                label: "Size",
                segments: names.collect(),
                arrow: None,
            },
            Row::Gap,
            Row::Check {
                id: KEEP,
                label: "Keep for the next picture",
                keys: String::new(),
                on: self.keep,
            },
        ]
    }

    fn choose(&mut self, owner: HWND, id: u32) {
        let chosen = self.clone().chosen(id);
        self.become_and_tell(owner, chosen);
    }

    fn slide(&mut self, owner: HWND, at: f32) {
        let mode = zoom::at_position(f64::from(at), self.natural, self.room);
        let chosen = ZoomChoices {
            mode,
            ..self.clone()
        };
        self.become_and_tell(owner, chosen);
    }

    fn wheel(&self, up: bool) -> Option<u32> {
        Some(if up { MORE } else { LESS })
    }

    fn wheel_needs_ctrl(&self) -> bool {
        false
    }
}

impl App {
    /// What the popup offers for the picture shown, once it is decoded.
    pub(super) fn zoom_choices(&self, hwnd: HWND) -> Option<ZoomChoices> {
        Some(ZoomChoices {
            natural: self.natural()?,
            room: self.room(hwnd),
            percents: self.config.zoom_stops.clone(),
            mode: self.tab.view.mode,
            keep: self.config.keep_zoom,
        })
    }

    /// Applies what the popup now shows.
    pub(super) fn apply_zoom(&mut self, hwnd: HWND, chosen: ZoomChoices) {
        if chosen.keep != self.config.keep_zoom {
            self.run_command(hwnd, Command::KeepZoom);
        }
        if chosen.mode != self.tab.view.mode {
            self.zoom_to(hwnd, chosen.mode, None);
        }
    }
}
