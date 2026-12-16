//! Keys, characters and the mouse: what each does to the window, the strip,
//! the divider and the editor.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_MENU, VK_RMENU, VK_SHIFT, VK_TAB,
};
use y_core::keyboard;
use y_core::keys::Keys;
use y_core::window::{self, hiword, lparam_point};
use y_textedit::{Held, TextEdit};

use super::content::text_at_mut;
use super::focus::{Focus, Grab};
use super::{App, BLINK_TIMER};
use crate::commands::Command;
use crate::host::Mouse;

/// What a notch of the wheel turns.
const NOTCH: i32 = 120;

/// Ctrl is down, and not as half of AltGr: on a keyboard with an AltGr key
/// (French AZERTY: `#`, `{`, `@`...) Windows reports Ctrl and Alt together,
/// and the character typed must not be taken for a Ctrl shortcut.
pub(super) fn ctrl_down() -> bool {
    keyboard::is_down(VK_CONTROL) && !keyboard::is_down(VK_MENU)
}

/// Gives the window the keyboard once this message is done, from a box or a
/// card of its own.
pub(super) fn focus_later(hwnd: HWND) {
    let main = hwnd.0 as isize;
    window::defer(move || window::focus(HWND(main as _)));
}

fn shift_down() -> bool {
    keyboard::is_down(VK_SHIFT)
}

/// Whether the caret shows.
pub(super) struct Caret {
    /// The window has the focus: the caret shows and blinks.
    pub(super) focused: bool,
    /// The blink's phase: the caret is on.
    pub(super) on: bool,
}

impl Default for Caret {
    fn default() -> Self {
        Self {
            focused: false,
            on: true,
        }
    }
}

impl App {
    /// The caret is shown at once and the blink starts over (a key, a click,
    /// the focus coming); no timer runs without the focus.
    pub(super) fn restart_blink(&mut self, hwnd: HWND) {
        self.caret.on = true;
        window::kill_timer(hwnd, BLINK_TIMER);
        if self.caret.focused
            && let Some(ms) = window::caret_blink_ms()
        {
            window::set_timer(hwnd, BLINK_TIMER, ms);
        }
    }

    /// Runs the command of `key` with the modifiers held, if it has one.
    pub(super) fn on_command_key(&mut self, hwnd: HWND, key: u16) -> bool {
        let Some(command) = self.pressed_command(key) else {
            return false;
        };
        self.notice = None;
        self.restart_blink(hwnd);
        self.swallow_char = true;
        self.run_command(hwnd, command);
        true
    }

    /// A key pressed in a child window: only a command that needs no text is
    /// taken, the others are the child's (Ctrl+C on a list of files). With a
    /// text shown, or a card open, the child is one of the editor's own,
    /// which sees to its keys.
    pub(super) fn on_child_key(&mut self, hwnd: HWND, key: u16) -> bool {
        if self.cards.card.is_some() || self.zoom.panel.is_some() {
            return false;
        }
        // The host's commands work from any child: its panel may have one
        // beside a text.
        let tab = self.on_host_tab();
        let Some(command) = self
            .pressed_command(key)
            .filter(|c| !c.needs_text() && (tab || matches!(c, Command::Host(_))))
        else {
            return false;
        };
        self.notice = None;
        self.run_command(hwnd, command);
        true
    }

    /// The command of `key` with the modifiers held.
    fn pressed_command(&self, key: u16) -> Option<Command> {
        let pressed = Keys {
            ctrl: keyboard::is_down(VK_CONTROL),
            alt: keyboard::is_down(VK_MENU),
            shift: shift_down(),
            key,
        };
        // The right Alt is AltGr: it types (`#`, `{`, `@` on AZERTY).
        if pressed.alt && keyboard::is_down(VK_RMENU) {
            return None;
        }
        self.config.keys.find(pressed)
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
        if self.on_command_key(hwnd, key) {
            return true;
        }
        if self.focus == Focus::HostPanel {
            return self.with_host(hwnd, |host, cx| host.panel_key(cx, key));
        }
        if self.clipboard_key(hwnd, key) {
            return true;
        }
        if let Some(taken) = self.with_host_tab(hwnd, |tab, cx| tab.key(cx, key)) {
            return taken;
        }
        let ctrl = ctrl_down();
        self.notice = None;
        self.restart_blink(hwnd);
        // In the preview the keys read: those that edit are not used.
        if self.preview_focused() || self.enlarged() {
            let edits = key == VK_BACK.0 || key == VK_TAB.0 || key == VK_DELETE.0;
            return !edits && self.on_preview_key(hwnd, key, ctrl, shift_down());
        }
        if !self
            .editor()
            .is_some_and(|e| e.key(key, ctrl, shift_down()))
        {
            return false;
        }
        self.changed(hwnd);
        true
    }

    pub(super) fn on_char(&mut self, hwnd: HWND, unit: u16) {
        if self.swallow_char {
            return;
        }
        match self.focus {
            Focus::HostPanel => {
                self.with_host(hwnd, |host, cx| host.panel_character(cx, unit));
                return;
            }
            // The list takes no text.
            Focus::Clipboard => return,
            Focus::Document => {}
        }
        if self
            .with_host_tab(hwnd, |tab, cx| tab.character(cx, unit))
            .is_some()
        {
            return;
        }
        let ctrl = ctrl_down();
        if !self.preview_focused()
            && !self.enlarged()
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
        match self.grab {
            Some(Grab::Host(to)) => self.send(hwnd, to, Mouse::Move { x, y }),
            Some(Grab::ClipboardEdge) => self.drag_clipboard_panel(hwnd, x),
            Some(Grab::Divider) => {
                self.preview_pane.split.drag_to(whole, scale, x);
                window::invalidate(hwnd, None);
            }
            Some(Grab::Preview) => {
                if let Some(text) = text_at_mut(&mut self.documents, self.active) {
                    self.preview_pane
                        .preview
                        .drag_to(&mut text.page, &mut text.view, x, y);
                    window::invalidate(hwnd, None);
                }
            }
            Some(Grab::Editor) => {
                if let Some(area) = self.editor_area(hwnd)
                    && let Some(editor) = self.editor()
                {
                    editor.drag_to(area, scale, x, y);
                }
                window::invalidate(hwnd, None);
            }
            None => {
                self.frame.mouse_move(hwnd, x, y);
                self.take_strip_event(hwnd);
                self.hover_preview(hwnd, x, y);
                self.hover_status(hwnd, x, y);
                self.hover_toolbar(hwnd, x, y);
                self.hover_clipboard_panel(hwnd, x, y);
                self.hover_host(hwnd, x, y);
            }
        }
    }

    /// Escape gives up one thing at a time: a drag, the keys a panel has, a
    /// drag in the text or the other carets, then the picture or the search.
    pub(super) fn on_escape(&mut self, hwnd: HWND) {
        self.frame.cancel_drag(hwnd);
        if self.host_escape(hwnd) || self.leave_clipboard_keys(hwnd) {
            return;
        }
        self.cancel_drag(hwnd);
        if self.preview_focused() {
            self.on_preview_key(hwnd, VK_ESCAPE.0, false, false);
        } else {
            self.close_find(hwnd);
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
            focus_later(hwnd);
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
        if !self.enlarged() && self.press_host(hwnd, x, y) {
            return;
        }
        if !self.enlarged() && self.click_clipboard_panel(hwnd, x, y) {
            return;
        }
        if !self.enlarged() && self.click_toolbar(hwnd, x, y, grid_was_open) {
            window::invalidate(hwnd, None);
            return;
        }
        self.press_text(hwnd, x, y);
        window::invalidate(hwnd, None);
    }

    /// A press on what is between the strip and the status bar: the enlarged
    /// picture, the divider, the preview or the editor.
    fn press_text(&mut self, hwnd: HWND, x: i32, y: i32) {
        if self.enlarged() {
            if let Some(text) = text_at_mut(&mut self.documents, self.active) {
                self.preview_pane
                    .preview
                    .mouse_down(&mut text.page, &mut text.view, x, y, false);
                self.hold(hwnd, Grab::Preview);
            }
            return;
        }
        let (whole, scale) = (self.area(hwnd), self.frame.scale());
        if self
            .preview_pane
            .split
            .on_divider(self.mode(), whole, scale, x, y)
        {
            self.hold(hwnd, Grab::Divider);
        } else if self.over_preview(hwnd, x, y) {
            self.preview_pane.clicked_last = true;
            if let Some(text) = text_at_mut(&mut self.documents, self.active) {
                let shift = shift_down();
                self.preview_pane
                    .preview
                    .mouse_down(&mut text.page, &mut text.view, x, y, shift);
            }
            // A double click selects a word and holds nothing.
            if self.preview_dragging() {
                self.hold(hwnd, Grab::Preview);
            }
        } else if let Some(area) = self.editor_area(hwnd) {
            self.preview_pane.clicked_last = false;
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
                self.hold(hwnd, Grab::Editor);
            }
        }
    }

    /// The left button went up: ends a drag, or clicks on the strip.
    pub(super) fn on_button_up(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        match self.grab {
            Some(Grab::Host(to)) => {
                self.send(hwnd, to, Mouse::Up { x, y });
                self.release_grab();
            }
            Some(Grab::ClipboardEdge) => {
                self.release_grab();
                self.keep_panel_place();
                window::invalidate(hwnd, None);
            }
            Some(Grab::Preview) => {
                self.preview_released(hwnd);
                self.release_grab();
            }
            Some(Grab::Divider) => {
                self.release_grab();
                window::invalidate(hwnd, None);
            }
            Some(Grab::Editor) => {
                // Before the capture goes: losing it gives up what is dragged.
                let dropped = self.release_editor(hwnd, x, y);
                self.release_grab();
                if dropped {
                    self.changed(hwnd);
                } else {
                    window::invalidate(hwnd, None);
                }
            }
            None => {
                self.frame.button_up(hwnd, x, y);
                self.take_strip_event(hwnd);
            }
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
        if self.grab == Some(Grab::Editor)
            && let Some(editor) = self.editor()
        {
            // Said here: the loss of the capture is not heard from within a
            // message.
            editor.let_go();
            self.release_grab();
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
        if !over_picture && self.right_up_on_host(hwnd, x, y) {
            return true;
        }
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
        // Taken again by this window: the host's panel or tab captures for
        // itself after the press already did. Nothing is lost.
        if lparam.0 == hwnd.0 as isize {
            return;
        }
        // Let go after a button up, there is nothing left to say.
        match self.grab.take() {
            Some(Grab::ClipboardEdge) => self.keep_panel_place(),
            Some(Grab::Host(to)) => self.send(hwnd, to, Mouse::Lost),
            _ => {}
        }
        if let Some(text) = text_at_mut(&mut self.documents, self.active) {
            text.view.let_go();
            self.preview_pane.preview.let_go(&mut text.page);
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
            || self.wheel_on_host(hwnd, delta, at.x, at.y)
        {
            return;
        }
        let over_preview = self.enlarged() || self.over_preview(hwnd, at.x, at.y);
        let Some(text) = text_at_mut(&mut self.documents, self.active) else {
            return;
        };
        if over_preview {
            if self
                .preview_pane
                .preview
                .wheel(&mut text.page, &mut text.view, delta)
            {
                window::invalidate(hwnd, None);
            }
        } else if ctrl_down() {
            // A touchpad turns by less than a notch at a time.
            self.zoom.wheel += i32::from(delta);
            let steps = self.zoom.wheel / NOTCH;
            self.zoom.wheel -= steps * NOTCH;
            if steps != 0 {
                self.zoom_by(hwnd, steps);
            }
        } else if shift_down() {
            // Turned towards the user: to the right, as down is.
            text.view.wheel_across(delta.saturating_neg());
            window::invalidate(hwnd, None);
        } else {
            text.view.wheel(delta);
            window::invalidate(hwnd, None);
        }
    }

    /// The wheel was tilted: the text scrolls across. The preview does not.
    pub(super) fn on_tilt_wheel(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        let at = window::to_client(hwnd, POINT { x, y });
        if self.enlarged()
            || self.over_preview(hwnd, at.x, at.y)
            || self.over_host(hwnd, at.x, at.y)
        {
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
        // The host's panel and its tabs: the arrow, until one asks otherwise.
        if window::cursor_in_client(hwnd).is_some_and(|p| self.over_host(hwnd, p.x, p.y)) {
            window::set_arrow_cursor();
            return Some(LRESULT(1));
        }
        if window::cursor_in_client(hwnd).is_some_and(|p| self.on_panel_edge(hwnd, p.x, p.y)) {
            window::set_width_cursor();
            return Some(LRESULT(1));
        }
        if let Some(p) = window::cursor_in_client(hwnd)
            && (self.over_preview(hwnd, p.x, p.y)
                || (self.enlarged() && p.y >= self.frame.strip_height()))
            && let Some(text) = text_at_mut(&mut self.documents, self.active)
        {
            self.preview_pane
                .preview
                .set_cursor(&mut text.page, &mut text.view, p.x, p.y);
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
        } else if area.is_some_and(|(a, p)| TextEdit::is_over_text(a, scale, p.x, p.y)) {
            // Over the selection: the arrow.
            window::set_arrow_cursor();
            Some(LRESULT(1))
        } else {
            None
        }
    }
}
