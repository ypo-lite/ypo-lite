//! Painting the window: the strip, the editor and the preview, the divider
//! and the status bar; and where each of them is.

use crate::config::theme::{Chosen, Window, choose, editor_theme};
use crate::preview::Pane;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{ExcludeClipRect, HDC, RectVisible, RestoreDC, SaveDC};
use y_core::paint::fill_dc;
use y_core::window::{self, client_size};
use y_textedit::{Area, Language};

use super::content::text_at_mut;
use super::focus::Focus;
use super::{App, IDLE_TIMER, STATUS_H, host_window as host};
use crate::preview::split::Mode;

impl App {
    /// Where the status bar starts.
    pub(super) fn status_top(&self, hwnd: HWND) -> i32 {
        let (_, height) = client_size(hwnd);
        height - (STATUS_H * self.frame.scale()).round() as i32
    }

    /// Where the host's panel is across a window `width` pixels wide.
    pub(super) fn panel_span(&self, width: i32) -> (i32, i32) {
        self.split(width).0
    }

    /// What the host's panel leaves of the width to all that is the editor's.
    pub(super) fn content_span(&self, width: i32) -> (i32, i32) {
        self.split(width).1
    }

    fn split(&self, width: i32) -> ((i32, i32), (i32, i32)) {
        let room = &self.host.room;
        host::split(room.panel, room.side, self.frame.scale(), width)
    }

    /// Where the editor is: between the strip and the status bar, beside the
    /// host's panel, less the toolbar's row.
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
        let (left, right) = self.content_span(width);
        Area {
            left,
            top,
            right: right - self.panel_width(right - left),
            bottom: bottom.max(top),
        }
    }

    /// Paints the caret's cell again, and nothing else.
    pub(super) fn invalidate_caret(&mut self, hwnd: HWND) {
        // The preview alone shows no caret: its last place is in the page.
        if self.mode() == Mode::Preview {
            return;
        }
        let scale = self.frame.scale();
        if let Some((x, y, height)) = self.editor().and_then(|e| e.caret_point()) {
            let width = (scale * 1.5).round().max(1.0) as i32 + 2;
            let cell = RECT {
                left: x - 1,
                top: y,
                right: x + width,
                bottom: y + height,
            };
            window::invalidate(hwnd, Some(&cell));
        }
    }

    pub(super) fn paint(&mut self, hwnd: HWND) {
        window::paint(hwnd, |hdc| {
            if self.enlarged() {
                self.paint_with_picture(hwnd, hdc);
            } else {
                self.preview_pane.backdrop = None;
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
        let elsewhere =
            self.preview_focused() || !self.caret.focused || self.focus != Focus::Document;
        if let Some((x, y, h)) = self
            .editor()
            .filter(|_| !elsewhere)
            .and_then(|e| e.caret_point())
        {
            window::set_caret_position(hwnd, x, y, h);
        }
    }

    /// The window with the enlarged picture over it, composed in a buffer:
    /// dimmed on the window itself it would darken at each paint, and flicker.
    fn paint_with_picture(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = client_size(hwnd);
        let mut buffer = self.preview_pane.backdrop.take().unwrap_or_default();
        buffer.begin(width, height, self.frame.palette().body);
        self.paint_to(hwnd, buffer.dc());
        let area = self.overlay_area(hwnd);
        if let Some(text) = text_at_mut(&mut self.documents, self.active) {
            self.preview_pane.preview.paint_picture(
                &mut text.page,
                &mut text.view,
                buffer.dc(),
                area,
            );
        }
        buffer.end_at(hdc, 0, 0);
        self.preview_pane.backdrop = Some(buffer);
    }

    /// Paints the strip, the editor and the preview, the divider, the status
    /// bar.
    pub(super) fn paint_to(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, _) = client_size(hwnd);
        self.paint_strip(hwnd, hdc, width);
        self.paint_text(hwnd, hdc);
        self.paint_host_panel(hwnd, hdc, width);
        self.paint_clipboard_panel(hwnd, hdc);
        self.paint_toolbar(hwnd, hdc);
        self.paint_status(hwnd, hdc, self.status_top(hwnd));
    }

    /// The strip, kept off the host's panel and tab: it paints a few rows
    /// below itself (the foot of the active tab), and they would blink there
    /// each time it is painted.
    fn paint_strip(&mut self, hwnd: HWND, hdc: HDC, width: i32) {
        let (left, right) = self.panel_span(width);
        let (top, bottom) = (self.frame.strip_height(), self.status_top(hwnd));
        // SAFETY: the DC being painted, put back as it was right after.
        let saved = unsafe { SaveDC(hdc) };
        // SAFETY: as above.
        unsafe { ExcludeClipRect(hdc, left, top, right, bottom) };
        let tab = self.documents.get(self.active).and_then(|d| d.host_tab());
        if tab.is_some() {
            let area = self.area(hwnd);
            // SAFETY: as above.
            unsafe { ExcludeClipRect(hdc, area.left, area.top, area.right, area.bottom) };
        }
        self.frame.paint_strip(hwnd, hdc, width);
        // SAFETY: the state saved above.
        let _ = unsafe { RestoreDC(hdc, saved) };
    }

    /// The editor, the preview and the divider between them; or the host's tab.
    fn paint_text(&mut self, hwnd: HWND, hdc: HDC) {
        let colors = self.frame.palette();
        let scale = self.frame.scale();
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
        let places = self.preview_pane.split.places(mode, area, scale);
        let caret = self.caret.focused
            && self.caret.on
            && self.focus == Focus::Document
            && !self.preview_focused();
        let shown = self.documents.get(self.active).map_or(0, |d| d.id);
        if self.painted != shown {
            if let Some(left) = self.documents.iter_mut().find(|d| d.id == self.painted) {
                left.rest();
            }
            self.painted = shown;
        }
        match text_at_mut(&mut self.documents, self.active) {
            Some(text) => {
                if places.preview.is_none() {
                    text.page.release();
                }
                let language = text.view.view().language();
                let (dark, chosen) = choose(theme, &self.config.colors, window, language);
                if let Some(editor_area) = places.editor
                    && mode != Mode::Preview
                {
                    let path = text.view.view().path();
                    let changes = path.and_then(|path| self.host.app.line_changes(hwnd, path));
                    text.view
                        .set_changes(changes.unwrap_or_else(|| std::rc::Rc::from([])));
                    text.view.set_caret_visible(caret);
                    let painted = editor_theme(&chosen, dark, window);
                    text.view.paint(hdc, editor_area, scale, &painted);
                    let wanted = self.selecting.take_if(|(id, _)| *id == shown);
                    if let Some((_, (start, end))) = wanted {
                        // Painted again, now that it knows its height.
                        text.view.show_match(start, end, 0, scale);
                        text.view.paint(hdc, editor_area, scale, &painted);
                    }
                }
                // Not rendered to be clipped away: a caret's blink would
                // redo the whole page.
                if let Some(preview_area) = places.preview.filter(|&area| visible(hdc, area)) {
                    // The page keeps the window's side: a theme of the other
                    // one has nothing to say of it.
                    let (side, chosen) =
                        choose(theme, &self.config.colors, window, Language::PLAIN);
                    let chosen = if side == colors.dark {
                        chosen
                    } else {
                        Chosen::default()
                    };
                    let pane = Pane {
                        area: preview_area,
                        scale,
                        dark: colors.dark,
                        chosen: &chosen,
                        follow: self.config.sync_scroll,
                    };
                    self.preview_pane
                        .preview
                        .paint(&mut text.page, &mut text.view, hdc, pane);
                    // Counted from the last paint of the page: a caret's
                    // blink is none.
                    if let Some(ms) = self.preview_pane.preview.idle_after_ms() {
                        window::set_timer(hwnd, IDLE_TIMER, ms);
                    }
                }
            }
            // Nothing is filled under it first: it would flash.
            None => {
                self.with_host_tab(hwnd, |tab, cx| tab.paint(cx, hdc, area));
            }
        }
        if let Some((from, to)) = places.divider {
            fill_dc(hdc, from, area.top, to, area.bottom, colors.border);
        }
    }

    /// The host's panel, in a window `width` pixels wide.
    fn paint_host_panel(&mut self, hwnd: HWND, hdc: HDC, width: i32) {
        let (left, right) = self.panel_span(width);
        if right > left {
            let (top, bottom) = (self.frame.strip_height(), self.status_top(hwnd));
            let panel = Area {
                left,
                top,
                right,
                bottom,
            };
            self.with_host(hwnd, |host, cx| host.paint_panel(cx, hdc, panel));
        }
    }

    /// Where the editor is while it is shown, for the mouse.
    pub(super) fn editor_area(&self, hwnd: HWND) -> Option<Area> {
        let mode = self.mode();
        let places = self
            .preview_pane
            .split
            .places(mode, self.area(hwnd), self.frame.scale());
        places.editor.filter(|_| mode != Mode::Preview)
    }
}

/// Whether anything of `area` is to be painted on `hdc`.
fn visible(hdc: HDC, area: Area) -> bool {
    let rect = RECT {
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };
    // SAFETY: the DC being painted, and a rectangle of ours.
    unsafe { RectVisible(hdc, &rect) }.as_bool()
}
