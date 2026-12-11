//! Painting the window: the strip, the editor and the preview, the divider
//! and the status bar; and where each of them is.

use crate::config::theme::{Chosen, Window, choose, editor_theme};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HDC;
use y_core::paint::fill_dc;
use y_core::window::{self, client_size};
use y_editor::{Area, Language};

use super::{App, IDLE_TIMER, STATUS_H};
use crate::split::Mode;

impl App {
    /// Where the status bar starts.
    pub(super) fn status_top(&self, hwnd: HWND) -> i32 {
        let (_, height) = client_size(hwnd);
        height - (STATUS_H * self.frame.scale()).round() as i32
    }

    /// Where the editor is: between the strip and the status bar, less the
    /// toolbar's row.
    pub(super) fn area(&self, hwnd: HWND) -> Area {
        let (width, _) = client_size(hwnd);
        let mut top = self.frame.strip_height();
        let mut bottom = self.status_top(hwnd);
        if let Some((at, high)) = self.toolbar_place(hwnd) {
            if at == top {
                top += high;
            } else {
                bottom = at;
            }
        }
        Area {
            left: 0,
            top,
            right: width - self.panel_width(width),
            bottom: bottom.max(top),
        }
    }

    /// Paints the caret's cell again, and nothing else.
    pub(super) fn invalidate_caret(&mut self, hwnd: HWND) {
        let scale = self.frame.scale();
        if let Some((x, y, height)) = self.editor().and_then(|e| e.caret_point()) {
            let width = (scale * 1.5).round().max(1.0) as i32 + 2;
            let cell = RECT { left: x - 1, top: y, right: x + width, bottom: y + height };
            window::invalidate(hwnd, Some(&cell));
        }
    }

    pub(super) fn paint(&mut self, hwnd: HWND) {
        window::paint(hwnd, |hdc| {
            if self.enlarged() {
                self.paint_with_picture(hwnd, hdc);
            } else {
                self.backdrop = None;
                self.paint_to(hwnd, hdc);
            }
        });
        self.check_palette(hwnd);
        self.check_zoom(hwnd);
        self.check_table_picker(hwnd);
        // The search's card follows the editor.
        self.place_findbar(hwnd);
        // The input method (the emoji panel, Win+.) opens at the caret,
        // unless a box of the card has the keys.
        let elsewhere = self.preview_focused() || !self.focused || self.clip.panel.keys;
        if let Some((x, y, h)) = self.editor().filter(|_| !elsewhere).and_then(|e| e.caret_point()) {
            window::set_caret_position(hwnd, x, y, h);
        }
        if let Some(ms) = self.preview.idle_after_ms() {
            window::set_timer(hwnd, IDLE_TIMER, ms);
        }
    }

    /// The window with the enlarged picture over it, composed in a buffer:
    /// dimmed on the window itself it would darken at each paint, and flicker.
    fn paint_with_picture(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = client_size(hwnd);
        let mut buffer = self.backdrop.take().unwrap_or_default();
        buffer.begin(width, height, self.frame.palette().body);
        self.paint_to(hwnd, buffer.dc());
        let area = self.overlay_area(hwnd);
        if let Some(document) = self.documents.get_mut(self.active) {
            self.preview
                .paint_picture(&mut document.page, &mut document.view, buffer.dc(), area);
        }
        buffer.end_at(hdc, 0, 0);
        self.backdrop = Some(buffer);
    }

    /// Paints the strip, the editor and the preview, the divider, the status
    /// bar.
    pub(super) fn paint_to(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, _) = client_size(hwnd);
        let colors = self.frame.palette();
        let scale = self.frame.scale();
        self.frame.paint_strip(hwnd, hdc, width);
        let area = self.area(hwnd);
        let window = Window {
            dark: colors.dark,
            body: colors.body,
            text: colors.text,
            track: colors.strip,
            thumb: colors.border,
            accent: colors.accent,
        };
        let theme = self.config.themes[usize::from(colors.dark)].as_ref();
        let mode = self.mode();
        let places = self.split.places(mode, area, scale);
        let caret = self.focused
            && self.caret_on
            && !self.preview_focused()
            && !self.clip.panel.keys;
        match self.documents.get_mut(self.active) {
            Some(document) => {
                let language = document.view.view().language();
                let (dark, chosen) = choose(theme, &self.config.colors, window, language);
                if let Some(editor_area) = places.editor
                    && mode != Mode::Preview
                {
                    document.view.set_caret_visible(caret);
                    let painted = editor_theme(&chosen, dark, window);
                    document.view.paint(hdc, editor_area, scale, &painted);
                }
                if let Some(preview_area) = places.preview {
                    // The page keeps the window's side: a theme of the other
                    // one has nothing to say of it.
                    let (side, chosen) = choose(theme, &self.config.colors, window, Language::PLAIN);
                    let chosen = if side == colors.dark { chosen } else { Chosen::default() };
                    self.preview.paint(
                        &mut document.page,
                        &mut document.view,
                        hdc,
                        preview_area,
                        scale,
                        colors.dark,
                        &chosen,
                        self.config.sync_scroll,
                    );
                }
            }
            None => fill_dc(hdc, area.left, area.top, area.right, area.bottom, colors.body),
        }
        if let Some((from, to)) = places.divider {
            fill_dc(hdc, from, area.top, to, area.bottom, colors.border);
        }
        self.paint_clipboard_panel(hwnd, hdc);
        self.paint_toolbar(hwnd, hdc);
        self.paint_status(hwnd, hdc, self.status_top(hwnd));
    }

    /// Where the editor is while it is shown, for the mouse.
    pub(super) fn editor_area(&self, hwnd: HWND) -> Option<Area> {
        let mode = self.mode();
        let places = self.split.places(mode, self.area(hwnd), self.frame.scale());
        places.editor.filter(|_| mode != Mode::Preview)
    }
}
