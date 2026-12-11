//! Keys, characters and the mouse: what each does to the window, the strip,
//! the divider and the editor.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_CONTROL, VK_DELETE, VK_MENU, VK_RMENU, VK_SHIFT, VK_TAB,
};
use y_core::keyboard;
use y_core::keys::Keys;
use y_core::window::{self, hiword, lparam_point};
use y_editor::{Editor, Held};

use super::{App, BLINK_TIMER};

/// What a notch of the wheel turns.
const NOTCH: i32 = 120;

/// Ctrl is down, and not as half of AltGr: on a keyboard with an AltGr key
/// (French AZERTY: `#`, `{`, `@`...) Windows reports Ctrl and Alt together,
/// and the character typed must not be taken for a Ctrl shortcut.
pub(super) fn ctrl_down() -> bool {
    keyboard::is_down(VK_CONTROL) && !keyboard::is_down(VK_MENU)
}

fn shift_down() -> bool {
    keyboard::is_down(VK_SHIFT)
}

impl App {
    /// The caret is shown at once and the blink starts over (a key, a click,
    /// the focus coming); no timer runs without the focus.
    pub(super) fn restart_blink(&mut self, hwnd: HWND) {
        self.caret_on = true;
        window::kill_timer(hwnd, BLINK_TIMER);
        if self.focused
            && let Some(ms) = window::caret_blink_ms()
        {
            window::set_timer(hwnd, BLINK_TIMER, ms);
        }
    }

    /// Runs the command of `key` with the modifiers held, if it has one.
    pub(super) fn on_command_key(&mut self, hwnd: HWND, key: u16) -> bool {
        let pressed = Keys {
            ctrl: keyboard::is_down(VK_CONTROL),
            alt: keyboard::is_down(VK_MENU),
            shift: shift_down(),
            key,
        };
        // The right Alt is AltGr: it types (`#`, `{`, `@` on AZERTY).
        if pressed.alt && keyboard::is_down(VK_RMENU) {
            return false;
        }
        let Some(command) = self.config.keys.find(pressed) else {
            return false;
        };
        self.notice = None;
        self.restart_blink(hwnd);
        self.swallow_char = true;
        self.run_command(hwnd, command);
        true
    }

    /// Alt+Shift+arrow over the editor: a column.
    pub(super) fn on_column_key(&mut self, hwnd: HWND, key: u16) -> bool {
        // The right Alt is AltGr.
        let alt_shift = shift_down() && keyboard::is_down(VK_MENU) && !keyboard::is_down(VK_RMENU);
        if !alt_shift || self.preview_focused() || self.enlarged() {
            return false;
        }
        if !self.editor().is_some_and(|e| e.column_key(key)) {
            return false;
        }
        self.notice = None;
        self.restart_blink(hwnd);
        self.changed(hwnd);
        true
    }

    pub(super) fn on_key(&mut self, hwnd: HWND, key: u16) -> bool {
        if self.on_command_key(hwnd, key) || self.clipboard_key(hwnd, key) {
            return true;
        }
        let ctrl = ctrl_down();
        self.notice = None;
        self.restart_blink(hwnd);
        // In the preview the keys read: those that edit are not used.
        if self.preview_focused() || self.enlarged() {
            let edits = key == VK_BACK.0 || key == VK_TAB.0 || key == VK_DELETE.0;
            return !edits && self.on_preview_key(hwnd, key, ctrl, shift_down());
        }
        if !self.editor().is_some_and(|e| e.key(key, ctrl, shift_down())) {
            return false;
        }
        self.changed(hwnd);
        true
    }

    pub(super) fn on_char(&mut self, hwnd: HWND, unit: u16) {
        if self.swallow_char {
            return;
        }
        let ctrl = ctrl_down();
        if !self.preview_focused()
            && !self.enlarged()
            && !self.clip.panel.keys
            && self.editor().is_some_and(|e| e.character(unit, ctrl))
        {
            self.notice = None;
            self.restart_blink(hwnd);
            self.changed(hwnd);
        }
    }

    /// The mouse moved: the divider, a selection or the thumb is followed
    /// while held, else the strip hovers.
    pub(super) fn on_mouse_move(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        let (whole, scale) = (self.area(hwnd), self.frame.scale());
        if self.drag_clipboard_panel(hwnd, x) {
        } else if self.split.dragging {
            self.split.drag_to(whole, scale, x);
            window::invalidate(hwnd, None);
        } else if self.preview_dragging() {
            if let Some(document) = self.documents.get_mut(self.active) {
                self.preview.drag_to(&mut document.page, &mut document.view, x, y);
                window::invalidate(hwnd, None);
            }
        } else if self.editor().is_some_and(|e| e.dragging()) {
            if let Some(area) = self.editor_area(hwnd)
                && let Some(editor) = self.editor()
            {
                editor.drag_to(area, scale, x, y);
            }
            window::invalidate(hwnd, None);
        } else {
            self.frame.mouse_move(hwnd, x, y);
            self.take_strip_event(hwnd);
            self.hover_preview(hwnd, x, y);
            self.hover_status(hwnd, x, y);
            self.hover_toolbar(hwnd, x, y);
            self.hover_clipboard_panel(hwnd, x, y);
        }
    }

    /// The left button went down: on the strip, the divider or the editor.
    pub(super) fn on_button_down(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        // A click outside the palette or the zoom panel closes it.
        self.close_palette(hwnd);
        let zoom_was_open = self.close_zoom(hwnd);
        let grid_was_open = self.close_table_picker(hwnd);
        // A click outside the search's card gives the keys back.
        if self.find_open() {
            let main = hwnd.0 as isize;
            window::defer(move || window::focus(HWND(main as _)));
        }
        self.restart_blink(hwnd);
        if self.over_status(hwnd, y) && !self.enlarged() {
            self.click_status(hwnd, x, zoom_was_open);
            return;
        }
        let taken = self.frame.button_down(hwnd, x, y);
        self.take_strip_event(hwnd);
        if taken {
            return;
        }
        if !self.enlarged() && self.click_clipboard_panel(hwnd, x, y) {
            return;
        }
        if !self.enlarged() && self.click_toolbar(hwnd, x, y, grid_was_open) {
            window::invalidate(hwnd, None);
            return;
        }
        if self.enlarged() {
            if let Some(document) = self.documents.get_mut(self.active) {
                self.preview
                    .mouse_down(&mut document.page, &mut document.view, x, y, false);
                window::capture_mouse(hwnd);
            }
            window::invalidate(hwnd, None);
            return;
        }
        let (whole, scale) = (self.area(hwnd), self.frame.scale());
        if self.split.on_divider(self.mode(), whole, scale, x, y) {
            self.split.dragging = true;
            window::capture_mouse(hwnd);
        } else if self.over_preview(hwnd, x, y) {
            self.preview_focus = true;
            if let Some(document) = self.documents.get_mut(self.active) {
                let shift = shift_down();
                self.preview
                    .mouse_down(&mut document.page, &mut document.view, x, y, shift);
            }
            // A double click selects a word and holds nothing.
            if self.preview_dragging() {
                window::capture_mouse(hwnd);
            }
        } else if let Some(area) = self.editor_area(hwnd) {
            self.preview_focus = false;
            let alt = keyboard::is_down(VK_MENU) && !keyboard::is_down(VK_CONTROL);
            let held = Held {
                shift: shift_down(),
                ctrl: ctrl_down(),
                alt,
            };
            let grabbed = self
                .editor()
                .is_some_and(|e| e.mouse_down(area, scale, x, y, held));
            if grabbed {
                window::capture_mouse(hwnd);
            }
        }
        window::invalidate(hwnd, None);
    }

    /// The left button went up: ends a drag, or clicks on the strip.
    pub(super) fn on_button_up(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        if self.drop_panel_edge() {
            window::release_capture();
            window::invalidate(hwnd, None);
        } else if self.preview_dragging() {
            self.preview_released(hwnd);
        } else if self.split.dragging || self.editor().is_some_and(|e| e.dragging()) {
            let dropped = !self.split.dragging && self.release_editor(hwnd, x, y);
            self.split.dragging = false;
            // Before the capture goes: losing it gives up what is dragged.
            window::release_capture();
            if dropped {
                self.changed(hwnd);
            } else {
                window::invalidate(hwnd, None);
            }
        } else {
            self.frame.button_up(hwnd, x, y);
            self.take_strip_event(hwnd);
        }
    }

    /// The button went up over the editor's drag. `true` if a dragged
    /// selection changed the text.
    fn release_editor(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let (area, scale) = (self.editor_area(hwnd), self.frame.scale());
        let copy = keyboard::is_down(VK_CONTROL);
        area.zip(self.editor())
            .is_some_and(|(area, editor)| editor.mouse_up(area, scale, x, y, copy))
    }

    /// Escape: what the mouse holds in the editor is given up, and the other
    /// carets.
    pub(super) fn cancel_drag(&mut self, hwnd: HWND) {
        if let Some(editor) = self.editor()
            && editor.dragging()
        {
            // Said here: the loss of the capture is not heard from within a
            // message.
            editor.let_go();
            window::release_capture();
            window::invalidate(hwnd, None);
        } else if self.editor().is_some_and(|e| e.leave_carets()) {
            window::invalidate(hwnd, None);
        }
    }

    /// The middle button went up: it closes a tab of the strip.
    pub(super) fn on_middle_up(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        self.frame.middle_up(hwnd, x, y);
        self.take_strip_event(hwnd);
    }

    /// The right button went up: the strip's menu. `false` over the text,
    /// which the system turns into `WM_CONTEXTMENU`.
    pub(super) fn on_right_up(&mut self, hwnd: HWND, lparam: LPARAM) -> bool {
        let (x, y) = lparam_point(lparam);
        let over_picture = self.enlarged() && y >= self.frame.strip_height();
        if over_picture || self.over_text(hwnd, x, y) || self.over_preview(hwnd, x, y) {
            return false;
        }
        // The panel has no menu.
        if self.over_panel(hwnd, x, y) {
            return true;
        }
        self.frame.right_up(hwnd, x, y);
        self.take_strip_event(hwnd);
        true
    }

    /// Another window took the mouse (or the button went up): nothing is
    /// held any more.
    pub(super) fn on_capture_lost(&mut self, hwnd: HWND, lparam: LPARAM) {
        self.split.dragging = false;
        self.drop_panel_edge();
        if let Some(document) = self.documents.get_mut(self.active) {
            document.view.let_go();
            self.preview.let_go(&mut document.page);
        }
        self.frame.capture_lost(hwnd, lparam.0);
    }

    /// The wheel turned: over the strip it scrolls the tabs, else the text
    /// (across with Shift held).
    pub(super) fn on_wheel(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        // The wheel's point is on the screen.
        let (x, y) = lparam_point(lparam);
        let at = window::to_client(hwnd, POINT { x, y });
        let delta = hiword(wparam.0) as i16;
        if self.frame.wheel(hwnd, delta, at.x, at.y)
            || self.wheel_clipboard_panel(hwnd, delta, at.x, at.y)
        {
            return;
        }
        let over_preview = self.enlarged() || self.over_preview(hwnd, at.x, at.y);
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        if over_preview {
            if self.preview.wheel(&mut document.page, &mut document.view, delta) {
                window::invalidate(hwnd, None);
            }
        } else if ctrl_down() {
            // A touchpad turns by less than a notch at a time.
            self.zoom_wheel += i32::from(delta);
            let steps = self.zoom_wheel / NOTCH;
            self.zoom_wheel -= steps * NOTCH;
            if steps != 0 {
                self.zoom_by(hwnd, steps);
            }
        } else if shift_down() {
            // Turned towards the user: to the right, as down is.
            document.view.wheel_across(delta.saturating_neg());
            window::invalidate(hwnd, None);
        } else {
            document.view.wheel(delta);
            window::invalidate(hwnd, None);
        }
    }

    /// The wheel was tilted: the text scrolls across. The preview does not.
    pub(super) fn on_tilt_wheel(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        let at = window::to_client(hwnd, POINT { x, y });
        if self.enlarged() || self.over_preview(hwnd, at.x, at.y) {
            return;
        }
        if let Some(editor) = self.editor() {
            editor.wheel_across(hiword(wparam.0) as i16);
            window::invalidate(hwnd, None);
        }
    }

    /// The pointer over the client area: the I-beam on the text, the arrow
    /// over the selection. `None`: the system decides.
    pub(super) fn on_set_cursor(&mut self, hwnd: HWND) -> Option<LRESULT> {
        let scale = self.frame.scale();
        if window::cursor_in_client(hwnd).is_some_and(|p| self.on_panel_edge(hwnd, p.x, p.y)) {
            window::set_width_cursor();
            return Some(LRESULT(1));
        }
        if let Some(p) = window::cursor_in_client(hwnd)
            && (self.over_preview(hwnd, p.x, p.y)
                || (self.enlarged() && p.y >= self.frame.strip_height()))
            && let Some(document) = self.documents.get_mut(self.active)
        {
            self.preview
                .set_cursor(&mut document.page, &mut document.view, p.x, p.y);
            return Some(LRESULT(1));
        }
        let area = self.editor_area(hwnd).zip(window::cursor_in_client(hwnd));
        let over_text = match (area, self.editor()) {
            (Some((area, p)), Some(editor)) => editor.wants_text_cursor(area, scale, p.x, p.y),
            _ => false,
        };
        if over_text {
            window::set_text_cursor();
            Some(LRESULT(1))
        } else if area.is_some_and(|(a, p)| Editor::is_over_text(a, scale, p.x, p.y)) {
            // Over the selection: the arrow.
            window::set_arrow_cursor();
            Some(LRESULT(1))
        } else {
            None
        }
    }
}
