//! The zoom: the text of every document at a percentage of the settings'
//! size, and the panel that chooses it. The settings file is not changed.

use super::Popup;
use windows::Win32::Foundation::HWND;
use y_core::window;

use super::App;
use crate::zoom::{self, Look};

/// The text's size, and the panel that sets it.
pub(super) struct Zoom {
    /// In percent of the settings'.
    pub(super) percent: u32,
    /// What the wheel has turned short of a step.
    pub(super) wheel: i32,
    /// The panel while it is open.
    pub(super) panel: Option<Popup>,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            percent: 100,
            wheel: 0,
            panel: None,
        }
    }
}

impl App {
    /// A step larger or smaller (`steps` of them), or with 0 back to 100 %.
    pub(super) fn zoom_by(&mut self, hwnd: HWND, steps: i32) {
        let percent = match steps {
            0 => 100,
            _ => zoom::step(self.zoom.percent, steps),
        };
        self.zoom_to(hwnd, percent);
    }

    pub(super) fn zoom_to(&mut self, hwnd: HWND, percent: u32) {
        self.zoom.percent = percent.clamp(zoom::MIN, zoom::MAX);
        self.apply_options();
        if let Some(popup) = self.zoom.panel {
            zoom::show_value(popup.window, self.zoom.percent);
        }
        window::invalidate(hwnd, None);
    }

    pub(super) fn open_zoom(&mut self, hwnd: HWND) {
        let area = self.area(hwnd);
        let look = Look {
            right: area.right,
            bottom: area.bottom,
            dpi: window::dpi(hwnd),
            colors: self.frame.palette(),
        };
        match zoom::open(hwnd, self.zoom.percent, look) {
            Ok(panel) => {
                self.zoom.panel = Some(Popup {
                    window: panel,
                    over: area,
                });
            }
            Err(error) => self.notice = Some(format!("Cannot open the zoom: {error}")),
        }
    }

    /// `false` if it was not open.
    pub(super) fn close_zoom(&mut self, hwnd: HWND) -> bool {
        let Some(Popup { window: panel, .. }) = self.zoom.panel.take() else {
            return false;
        };
        self.dismiss_card(hwnd, panel);
        true
    }

    /// The panel asks to be closed: `panel` says which, one closed already
    /// may still have had something to say.
    pub(super) fn on_zoom_close(&mut self, hwnd: HWND, panel: usize) {
        if self
            .zoom
            .panel
            .is_some_and(|p| p.window.0 as usize == panel)
        {
            self.close_zoom(hwnd);
        }
    }

    /// Closes the panel if the window is no longer what it was put over.
    pub(super) fn check_zoom(&mut self, hwnd: HWND) {
        if self.zoom.panel.is_some_and(|p| p.over != self.area(hwnd)) {
            self.close_zoom(hwnd);
        }
    }
}
