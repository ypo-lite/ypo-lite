//! Running a command, whatever asked for it: a key or a menu.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use y_core::frame::StripEvent;
use y_core::window;
use y_textedit::{BinaryView, Command as Editing, Markup, REWRITE_MAX, Ran};

use super::App;
use super::content::text_at_mut;
use super::focus::Focus;
use crate::commands::Command;
use crate::find::Kind;
use crate::preview::split::Viewing;

impl App {
    pub(super) fn run_command(&mut self, hwnd: HWND, command: Command) {
        // What is run is run on the text, but for the host's own.
        if command != Command::ClipboardPanel {
            self.leave_clipboard_keys(hwnd);
        }
        if !matches!(command, Command::Host(_)) {
            self.leave_focus(Focus::HostPanel);
        }
        // A tab of the host's has no text for a key to act on.
        if self.on_host_tab() && command.needs_text() {
            return;
        }
        if self.run_recent(hwnd, command) {
            return;
        }
        match command {
            // Run above.
            Command::Recent | Command::RecentPick(_) | Command::ClearRecent => {}
            Command::New => self.on_strip_event(hwnd, StripEvent::NewTab),
            Command::Open => self.open_dialog(hwnd),
            Command::Save
            | Command::SaveAs
            | Command::Reload
            | Command::CloseTab
            | Command::CloseOthers
            | Command::CloseRight
            | Command::CloseAll
            | Command::PinTab
            | Command::ReopenTab
            | Command::CopyPath
            | Command::CopyName
            | Command::ShowInExplorer
            | Command::MoveToWindow => {
                self.run_tab_command(hwnd, command, self.active);
            }
            Command::ReadOnly => self.toggle_read_only(hwnd),
            Command::Follow => self.toggle_follow(hwnd),
            Command::Reopen(encoding) => self.reopen(hwnd, encoding),
            Command::Encode(..)
            | Command::Breaks(_)
            | Command::Language(_)
            | Command::IndentSpaces(_)
            | Command::TabWidth(_) => self.set_property(hwnd, command),
            Command::NextTab => self.step_tab(hwnd, 1),
            Command::PreviousTab => self.step_tab(hwnd, self.documents.len().saturating_sub(1)),
            Command::Preview => self.toggle_view(hwnd, Viewing::toggle_split),
            Command::PreviewOnly => self.toggle_view(hwnd, Viewing::toggle_preview),
            Command::ShowAs(view) => self.show_binary_as(hwnd, Some(view)),
            Command::NextView => self.show_binary_as(hwnd, None),
            Command::ClipboardPanel => self.toggle_clipboard_panel(hwnd),
            Command::PasteSystem => self.paste_system(hwnd),
            Command::Find => self.open_find(hwnd, Kind::Find, false),
            Command::Replace => self.open_find(hwnd, Kind::Find, true),
            Command::FindNext => self.find_again(hwnd, false),
            Command::FindPrevious => self.find_again(hwnd, true),
            Command::GoToLine => self.open_find(hwnd, Kind::Line, false),
            Command::Bookmarks => self.open_bookmark_list(hwnd),
            Command::SessionSave
            | Command::SessionLoad
            | Command::SessionRename
            | Command::SessionDelete => self.open_sessions(hwnd, command),
            Command::SessionPick(n) => self.on_session_pick(hwnd, n),
            Command::Jump(n) => self.jump(hwnd, n),
            Command::LineNumbers => self.toggle_line_numbers(),
            Command::WordWrap => self.toggle_word_wrap(),
            Command::SpecialCharacters => self.toggle_special_characters(),
            Command::ZoomIn => self.zoom_by(hwnd, 1),
            Command::ZoomOut => self.zoom_by(hwnd, -1),
            Command::ZoomReset => self.zoom_by(hwnd, 0),
            Command::Zoom(percent) => self.zoom_to(hwnd, percent),
            Command::Settings => self.open_settings(hwnd),
            Command::SettingsFile => self.open_settings_file(hwnd),
            Command::Menu => {
                let (x, y) = self.frame.menu_anchor(hwnd);
                self.open_app_menu(hwnd, x, y);
            }
            Command::Palette => self.open_palette(hwnd),
            Command::Exit => window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)),
            Command::Edit(editing) => self.run_editing(hwnd, editing),
            Command::Host(place) => self.run_host_command(hwnd, place),
        }
        window::invalidate(hwnd, None);
    }

    /// Changes what the active document is, apart from its text.
    fn set_property(&mut self, hwnd: HWND, command: Command) {
        let reading = self.preview_focused() || self.enlarged();
        let Some(view) = self.editor().map(|e| e.view_mut()) else {
            return;
        };
        // What a save would write is not changed where nothing is, nor from
        // the preview.
        let written = matches!(command, Command::Encode(..) | Command::Breaks(_));
        if view.is_saving() || (written && (reading || !view.can_edit())) {
            return;
        }
        match command {
            Command::Encode(encoding, bom) => view.set_encoding(encoding, bom),
            Command::Breaks(ending) => view.set_line_ending(ending),
            Command::Language(language) => view.set_language(language),
            Command::IndentSpaces(spaces) => view.set_indent_spaces(spaces),
            Command::TabWidth(width) => view.set_tab_width(width),
            _ => return,
        }
        // The tab may now say the document is modified.
        self.changed(hwnd);
    }

    /// For every document, until the settings are read again.
    fn toggle_line_numbers(&mut self) {
        self.config.editor.line_numbers = !self.config.editor.line_numbers;
        self.apply_options();
    }

    /// For every document, until the settings are read again.
    fn toggle_word_wrap(&mut self) {
        self.config.editor.wrap = !self.config.editor.wrap;
        self.apply_options();
    }

    /// All shown, or all hidden if any is: until the settings are read again.
    fn toggle_special_characters(&mut self) {
        let editor = &mut self.config.editor;
        let show = !(editor.show_whitespace || editor.show_eol || editor.show_control);
        (editor.show_whitespace, editor.show_eol, editor.show_control) = (show, show, show);
        self.apply_options();
    }

    /// Looks at a binary document as `asked`, or the next way round.
    fn show_binary_as(&mut self, hwnd: HWND, asked: Option<BinaryView>) {
        let Some(view) = self.editor().map(|e| e.view_mut()) else {
            return;
        };
        let next = view.binary_view().map(BinaryView::next);
        if asked.or(next).is_some_and(|as_| view.set_binary_view(as_)) {
            // "Go to" asks for what the view shows.
            self.find_retarget();
            self.session_changed(hwnd);
        } else {
            self.notice = Some("These views are for binary files".to_string());
        }
        window::invalidate(hwnd, None);
    }

    fn step_tab(&mut self, hwnd: HWND, by: usize) {
        let next = (self.active + by) % self.documents.len().max(1);
        self.on_strip_event(hwnd, StripEvent::Activate(next));
    }

    /// An editing command, in the preview when it has the keys: nothing there
    /// can be changed.
    fn run_editing(&mut self, hwnd: HWND, editing: Editing) {
        if self.preview_focused() || self.enlarged() {
            match editing {
                Editing::Copy => {
                    self.on_preview_key(hwnd, u16::from(b'C'), true, false);
                }
                Editing::SelectAll => {
                    if let Some(text) = text_at_mut(&mut self.documents, self.active) {
                        self.preview_pane.preview.select_all(&mut text.page);
                    }
                }
                // The rest changes the text.
                _ => {}
            }
            return;
        }
        if self.internal_clipboard() && self.run_clipboard(hwnd, editing) {
            return;
        }
        // A table's size is asked for first.
        if editing == Editing::Markdown(Markup::Table) {
            self.open_table_picker(hwnd);
            return;
        }
        // The image's file is asked for first.
        if editing == Editing::Markdown(Markup::Image) {
            self.pick_image(hwnd);
            return;
        }
        match self.editor().map(|e| e.run(editing, hwnd)) {
            Some(Ran::Changed) => self.changed(hwnd),
            Some(Ran::CopyFailed) => {
                self.notice = Some(
                    "Could not copy: the clipboard is busy, or the selection is over 64 MB"
                        .to_string(),
                );
            }
            Some(Ran::TooBig) => {
                self.notice = Some(format!(
                    "Not done: over {} MB at once; select fewer lines",
                    REWRITE_MAX / (1024 * 1024)
                ));
            }
            Some(Ran::Same) | None => {}
        }
        if let Some(step) = crate::commands::bookmark_step(editing) {
            self.after_bookmark(step);
        }
    }
}
