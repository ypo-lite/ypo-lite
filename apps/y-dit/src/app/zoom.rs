//! The zoom: the text of every document at a percentage of the settings'
//! size, and the panel that chooses it. The settings file is not changed.

use windows::Win32::Foundation::HWND;
use y_core::window;

use super::App;
use crate::zoompanel::{self, Look};

impl App {
    /// A step larger or smaller (`steps` of them), or with 0 back to 100 %.
    pub(super) fn zoom_by(&mut self, hwnd: HWND, steps: i32) {
        let percent = match steps {
            0 => 100,
            _ => zoompanel::step(self.zoom, steps),
        };
        self.zoom_to(hwnd, percent);
    }

    pub(super) fn zoom_to(&mut self, hwnd: HWND, percent: u32) {
        self.zoom = percent.clamp(zoompanel::MIN, zoompanel::MAX);
        self.apply_options();
        if let Some(panel) = self.zoom_panel {
            zoompanel::show_value(panel, self.zoom);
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
        match zoompanel::open(hwnd, self.zoom, look) {
            Ok(panel) => {
                self.zoom_panel = Some(panel);
                self.zoom_over = Some(area);
            }
            Err(error) => self.notice = Some(format!("Cannot open the zoom: {error}")),
        }
    }

    /// `false` if it was not open.
    pub(super) fn close_zoom(&mut self, hwnd: HWND) -> bool {
        let Some(panel) = self.zoom_panel.take() else {
            return false;
        };
        self.dismiss_card(hwnd, panel);
        true
    }

    /// The panel asks to be closed: `panel` says which, one closed already
    /// may still have had something to say.
    pub(super) fn on_zoom_close(&mut self, hwnd: HWND, panel: usize) {
        if self.zoom_panel.is_some_and(|p| p.0 as usize == panel) {
            self.close_zoom(hwnd);
        }
    }

    /// Closes the panel if the window is no longer what it was put over.
    pub(super) fn check_zoom(&mut self, hwnd: HWND) {
        if self.zoom_over != Some(self.area(hwnd)) {
            self.close_zoom(hwnd);
        }
    }
}
