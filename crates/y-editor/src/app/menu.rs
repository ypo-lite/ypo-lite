//! The menus of the editor: the right-click one, where the click or the caret
//! is, the title bar button's, and doing what was chosen.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use y_core::popmenu::{self, Close, Item, Outcome};
use y_core::window::{self, lparam_point};
use y_textedit::{Command as Editing, TextEdit};

use super::App;
use super::content::text_at;
use super::input::focus_later;
use crate::app::contextmenu::{self, Context, Plain, TextState, Ticks};
use crate::commands::Command;
use crate::identity::WM_MENU_DONE;
use crate::preview::split::Mode;
use crate::tabs;

impl App {
    /// Whether (`x`, `y`) of the window is over the editor's text.
    pub(super) fn over_text(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.editor_area(hwnd)
            .is_some_and(|area| TextEdit::is_over_text(area, self.frame.scale(), x, y))
    }

    /// The menu of a right click (or of the menu key, at the caret): it runs
    /// after this message, and posts what was chosen.
    pub(super) fn open_context_menu(&mut self, hwnd: HWND, lparam: LPARAM) {
        self.close_palette(hwnd);
        self.close_zoom(hwnd);
        self.close_table_picker(hwnd);
        let (sx, sy) = lparam_point(lparam);
        // The preview's menu: at the click in it, or from the keyboard when
        // it has the keys.
        let from_keyboard = sx == -1 && sy == -1;
        let point = window::to_client(hwnd, POINT { x: sx, y: sy });
        if from_keyboard && (self.preview_focused() || self.enlarged()) {
            if let Some(area) = self.preview_area(hwnd) {
                let at = window::to_screen(
                    hwnd,
                    POINT {
                        x: area.left,
                        y: area.top,
                    },
                );
                self.open_preview_menu(hwnd, at, None);
            }
            return;
        }
        let over_picture = self.enlarged() && point.y >= self.frame.strip_height();
        if !from_keyboard && (over_picture || self.over_preview(hwnd, point.x, point.y)) {
            self.preview_pane.clicked_last = true;
            window::invalidate(hwnd, None);
            self.open_preview_menu(hwnd, POINT { x: sx, y: sy }, Some(point));
            return;
        }
        let (Some(area), scale) = (self.editor_area(hwnd), self.frame.scale()) else {
            return;
        };
        // From the keyboard the point is (-1, -1): the menu opens under the caret.
        if self.find_open() {
            focus_later(hwnd);
        }
        let at = if from_keyboard {
            let Some((x, y, height)) = self.editor().and_then(|e| e.caret_point()) else {
                return;
            };
            window::to_screen(hwnd, POINT { x, y: y + height })
        } else {
            self.preview_pane.clicked_last = false;
            if !self
                .editor()
                .is_some_and(|e| e.context_click(area, scale, point.x, point.y))
            {
                return;
            }
            POINT { x: sx, y: sy }
        };
        let Some(text) = self.text_state() else {
            return;
        };
        let context = Context {
            text: Some(text),
            ..Context::default()
        };
        let items = contextmenu::items(context, &self.config.keys);
        self.show_menu(hwnd, items, POINT { x: at.x, y: at.y });
    }

    /// The menu of the title bar's button, under it at (`x`, `y`) of the
    /// window.
    pub(super) fn open_app_menu(&mut self, hwnd: HWND, x: i32, y: i32) {
        let host_off = self.host_commands_off();
        let context = Context {
            host_off: &host_off,
            ..self.command_context()
        };
        let view = self.editor().and_then(|e| e.view().binary_view());
        let editor = &self.config.editor;
        let mode = self.mode();
        let shown = Ticks {
            beside: mode == Mode::Split,
            alone: mode == Mode::Preview,
            view,
            line_numbers: editor.line_numbers,
            wrap: editor.wrap,
            special: editor.show_whitespace || editor.show_eol || editor.show_control,
        };
        self.list_recent();
        let recent = &self.cards.files;
        let items = contextmenu::app_items(context, shown, &self.config.keys, recent);
        let at = window::to_screen(hwnd, POINT { x, y });
        self.show_menu(hwnd, items, at);
    }

    /// What the editor's commands can act on. Whoever lists the host's too
    /// adds `host_commands_off`.
    pub(super) fn command_context(&mut self) -> Context<'static> {
        let has_recent = !self.list_recent().is_empty();
        let mut text = self.text_state();
        // In the preview only its selection can be acted on.
        if (self.preview_focused() || self.enlarged())
            && let Some(text) = &mut text
        {
            let page = text_at(&self.documents, self.active).map(|t| &t.page);
            text.selection = page.is_some_and(|page| self.preview_pane.preview.has_selection(page));
            text.can_edit = false;
        }
        Context {
            text,
            can_reopen: self.tabs.can_reopen(),
            has_recent,
            several: self.documents.len() > 1,
            internal_clipboard: self.internal_clipboard(),
            host_off: &[],
        }
    }

    /// What can be done to the tab's text, if it shows one.
    fn text_state(&mut self) -> Option<TextState> {
        let can_paste = self.can_paste();
        let in_table = self.editor().is_some_and(|e| e.view_mut().in_table());
        let view = self.editor()?.view();
        Some(TextState {
            selection: view.has_selection(),
            can_undo: view.can_undo(),
            can_redo: view.can_redo(),
            can_paste,
            can_edit: view.can_edit(),
            empty: view.is_empty(),
            has_file: view.path().is_some(),
            read_only: view.is_read_only(),
            following: view.is_following(),
            markdown: view.is_markdown() && !view.is_binary(),
            in_table,
            binary: view.is_binary(),
            hex: view.shows_bytes(),
        })
    }

    /// Runs `items` as a menu once this message is done; the choice comes
    /// back as [`WM_MENU_DONE`].
    pub(super) fn show_menu(&mut self, hwnd: HWND, items: Vec<Item>, at: POINT) {
        self.tabs.menu = None;
        let dark = self.frame.is_dark();
        let window = hwnd.0 as isize;
        window::invalidate(hwnd, None);
        window::defer(move || {
            let hwnd = HWND(window as _);
            let id = match popmenu::track(hwnd, &items, at, dark, &mut Plain) {
                Ok(Outcome {
                    close: Close::Chose(id),
                    ..
                }) => id,
                _ => 0,
            };
            window::post(hwnd, WM_MENU_DONE, WPARAM(id as usize), LPARAM(0));
        });
    }

    /// A row of the right-click menu was chosen.
    pub(super) fn on_menu_choice(&mut self, hwnd: HWND, id: u32) {
        let tab = self.tabs.menu.take().and_then(|id| self.index_of(id));
        if self.on_preview_choice(hwnd, id) {
            return;
        }
        if let Some(n) = contextmenu::recent_of(id) {
            self.run_command(hwnd, Command::RecentPick(n));
            return;
        }
        // The tab list's ids are over every other.
        if let Some(picked) = tabs::picked(id) {
            self.on_tab_picked(hwnd, picked);
            return;
        }
        if let Some(command) = contextmenu::command_of(id)
            && let Some(index) = tab
            && self.run_tab_command(hwnd, command, index)
        {
            window::invalidate(hwnd, None);
            return;
        }
        if let Some(command) = contextmenu::command_of(id) {
            // Its row is ticked: choosing it unticks, wherever the keys are.
            if command == Command::ClipboardPanel && self.internal_clipboard() {
                self.close_clipboard_panel(hwnd);
                return;
            }
            self.run_command(hwnd, command);
            return;
        }
        let editing = match id {
            contextmenu::ID_CUT => Editing::Cut,
            contextmenu::ID_COPY => Editing::Copy,
            contextmenu::ID_PASTE => Editing::Paste,
            contextmenu::ID_UNDO => Editing::Undo,
            contextmenu::ID_REDO => Editing::Redo,
            contextmenu::ID_SELECT_ALL => Editing::SelectAll,
            contextmenu::ID_DELETE => {
                if self
                    .editor()
                    .is_some_and(|e| e.view_mut().delete_selection())
                {
                    self.changed(hwnd);
                }
                return;
            }
            _ => {
                window::invalidate(hwnd, None);
                return;
            }
        };
        self.run_command(hwnd, Command::Edit(editing));
    }
}
