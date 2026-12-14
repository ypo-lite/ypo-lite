//! The internal clipboard in the window: what cut, copy and paste do while it
//! is on, and its panel (`clipboard/panel.rs`). The panel is the switch: it is
//! there while the clipboard is on, unfolded or as a strip.

use std::io;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use y_core::frame::tip::TabTip;
use y_core::window::{self, client_size};
use y_textedit::{Area, Command as Editing};

use super::App;
use super::focus::{Focus, Grab};
use super::input::ctrl_down;
use super::input::focus_later;
use crate::clipboard::panel::{
    Entry, Hit, Layout, MAX_KEPT_WIDTH, MIN_WIDTH, Marks, Panel, Row, STRIP,
};
use crate::clipboard::{History, System};
use crate::commands::{self, Command};
use crate::preview::split::Mode;
use crate::session;

#[derive(Default)]
pub(super) struct Clipboard {
    history: History,
    pub(super) panel: Panel,
    /// The panel's tooltip, once the window exists.
    pub(super) tip: Option<TabTip>,
    /// Switched on or off while running; else the settings say.
    switched: Option<bool>,
    /// The list is what the last run left, so it may be written over.
    loaded: bool,
    /// Windows' clipboard, by its change number: when it was last taken into
    /// the list, and when its entry of the panel was last read.
    imported: u32,
    read: u32,
    system: Option<Entry>,
    /// The panel's rows, made again when what they show changes.
    rows: Vec<Entry>,
    stale: bool,
}

fn kept_file() -> PathBuf {
    crate::config::state_path("clipboard.bin")
}

/// Whether the panel is folded and how wide it is, from one run to the next.
fn place_file() -> PathBuf {
    crate::config::state_path("clipboard-panel.txt")
}

/// The rows a notch of the wheel scrolls the list by.
const WHEEL_ROWS: isize = 3;
/// The tooltips' ids: the buttons above the rows are under `TIP_ROWS`.
const TIP_ROWS: usize = 10;
const TIPS_PER_ROW: usize = 4;

impl App {
    /// Cut, copy and paste use the program's own list.
    pub(super) fn internal_clipboard(&self) -> bool {
        self.clipboard
            .switched
            .unwrap_or(self.config.clipboard.internal)
    }

    pub(super) fn can_paste(&mut self) -> bool {
        if !self.internal_clipboard() {
            return y_core::clipboard::text().is_some_and(|t| !t.is_empty());
        }
        self.import_system();
        !self.clipboard.history.is_empty()
    }

    /// The list of the last run, if it is to be kept; else none is left on
    /// disk.
    pub(super) fn load_clipboard(&mut self) {
        let written = std::fs::read_to_string(place_file()).unwrap_or_default();
        let mut words = written.split_whitespace();
        self.clipboard.panel.folded = words.next() == Some("folded");
        if let Some(width) = words.next().and_then(|w| w.parse::<f32>().ok()) {
            self.clipboard.panel.width = width.clamp(MIN_WIDTH, MAX_KEPT_WIDTH);
        }
        if !self.sessions.primary {
            return;
        }
        if self.config.clipboard.keep {
            let written = std::fs::read(kept_file()).unwrap_or_default();
            self.clipboard.history = History::decode(&written, &self.config.clipboard);
        } else {
            self.forget_kept();
        }
        (self.clipboard.loaded, self.clipboard.stale) = (true, true);
    }

    /// Removes the list on disk, none being wanted; says so if it stays.
    fn forget_kept(&mut self) {
        match std::fs::remove_file(kept_file()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                self.notice = Some(format!("The kept clipboard is not removed: {error}"));
            }
            _ => {}
        }
    }

    /// After a change of the list or of its settings.
    pub(super) fn keep_clipboard(&mut self) {
        self.clipboard.stale = true;
        if !self.clipboard.loaded {
            return;
        }
        self.clipboard.history.trim(&self.config.clipboard);
        if !self.config.clipboard.keep {
            self.forget_kept();
        } else if let Err(error) = session::put(&kept_file(), &self.clipboard.history.encode()) {
            self.notice = Some(format!("The clipboard is not kept: {error}"));
        }
    }

    /// Puts `text` in the list; says why not.
    pub(super) fn remember(&mut self, text: String) -> bool {
        if !self.clipboard.history.push(text, &self.config.clipboard) {
            self.notice = Some("Not copied: larger than the clipboard may be".to_string());
            return false;
        }
        self.keep_clipboard();
        true
    }

    /// In `system="import"`, what another program copied since the last look.
    pub(super) fn import_system(&mut self) {
        if !self.internal_clipboard() || self.config.clipboard.system != System::Import {
            return;
        }
        let number = y_core::clipboard::sequence();
        if number == self.clipboard.imported {
            return;
        }
        self.clipboard.imported = number;
        if let Some(text) = y_core::clipboard::text().filter(|t| !t.is_empty()) {
            self.remember(text);
        }
    }

    /// Writes down whether the panel is folded, and its width.
    pub(super) fn keep_panel_place(&mut self) {
        if !self.sessions.primary {
            return;
        }
        let panel = &self.clipboard.panel;
        let folded = if panel.folded { "folded" } else { "open" };
        let written = format!("{folded} {}", panel.width.round());
        if let Err(error) = session::put(&place_file(), written.as_bytes()) {
            self.notice = Some(format!("The panel's place is not kept: {error}"));
        }
    }

    /// The panel takes room from the text, or gives it back.
    fn after_panel(&mut self, hwnd: HWND) {
        if self.grab == Some(Grab::Divider) {
            self.release_grab();
        }
        window::invalidate(hwnd, None);
    }

    /// `clipboard-panel`: turns the clipboard on, its panel unfolded; gives
    /// the list the keys; turns it off if it has them.
    pub(super) fn toggle_clipboard_panel(&mut self, hwnd: HWND) {
        if !self.internal_clipboard() {
            self.clipboard.switched = Some(true);
            self.notice = Some("Internal clipboard on: Windows' one is left alone".to_string());
            self.unfold_panel(hwnd);
        } else if self.clipboard.panel.folded || self.focus != Focus::Clipboard {
            self.unfold_panel(hwnd);
        } else {
            self.close_clipboard_panel(hwnd);
        }
    }

    fn unfold_panel(&mut self, hwnd: HWND) {
        self.import_system();
        let panel = &mut self.clipboard.panel;
        (panel.folded, panel.first, panel.hover) = (false, 0, None);
        self.focus = Focus::Clipboard;
        // Read again: it may have changed while the list was not shown.
        (self.clipboard.read, self.clipboard.stale) = (0, true);
        self.read_system();
        self.make_rows();
        let current = Row::Entry(self.clipboard.history.current());
        let at = self.clipboard.rows.iter().position(|e| e.row == current);
        self.clipboard.panel.selected = at.unwrap_or(0);
        if let Some(layout) = self.panel_layout(hwnd) {
            let count = self.clipboard.rows.len();
            self.clipboard.panel.follow(count, layout.visible());
        }
        self.keep_panel_place();
        // From a box of the search's card, the keys come back.
        focus_later(hwnd);
        self.after_panel(hwnd);
    }

    fn fold_panel(&mut self, hwnd: HWND) {
        let panel = &mut self.clipboard.panel;
        (panel.folded, panel.first, panel.hover) = (true, 0, None);
        self.leave_focus(Focus::Clipboard);
        self.clipboard.stale = true;
        self.keep_panel_place();
        self.after_panel(hwnd);
    }

    /// The panel goes, and the internal clipboard is off.
    pub(super) fn close_clipboard_panel(&mut self, hwnd: HWND) {
        self.clipboard.switched = Some(false);
        self.clipboard.panel.hover = None;
        self.leave_focus(Focus::Clipboard);
        self.notice = Some("Internal clipboard off".to_string());
        self.after_panel(hwnd);
    }

    /// Escape while the keys are on the list: they go back to the text.
    pub(super) fn leave_clipboard_keys(&mut self, hwnd: HWND) -> bool {
        let had = self.leave_focus(Focus::Clipboard);
        if had {
            self.restart_blink(hwnd);
            window::invalidate(hwnd, None);
        }
        had
    }

    /// Cut, copy and paste with the list. `false` for any other command.
    pub(super) fn run_clipboard(&mut self, hwnd: HWND, editing: Editing) -> bool {
        match editing {
            Editing::Copy | Editing::Cut => {
                let Some(view) = self.editor().map(|e| e.view_mut()) else {
                    return true;
                };
                if !view.has_selection() {
                    return true;
                }
                let Some(text) = self.editor().and_then(|e| e.selected_text()) else {
                    let most = y_textedit::COPY_MAX >> 20;
                    self.notice = Some(format!("Not copied: the selection is over {most} MB"));
                    return true;
                };
                // Not cut unless it is in the list.
                let cut = self.remember(text)
                    && editing == Editing::Cut
                    && self.editor().is_some_and(|e| {
                        let view = e.view_mut();
                        view.can_edit() && view.delete_selection()
                    });
                if cut {
                    self.changed(hwnd);
                }
                window::invalidate(hwnd, None);
            }
            Editing::Paste => {
                self.import_system();
                let current = self.clipboard.history.current();
                if let Some(text) = self.clipboard.history.get(current).map(str::to_string) {
                    self.paste_into_text(hwnd, &text);
                }
            }
            _ => return false,
        }
        true
    }

    /// `paste-system`: what Windows' clipboard holds.
    pub(super) fn paste_system(&mut self, hwnd: HWND) {
        if let Some(text) = y_core::clipboard::text() {
            self.paste_into_text(hwnd, &text);
        }
    }

    fn paste_into_text(&mut self, hwnd: HWND, text: &str) {
        if self.mode() == Mode::Preview || self.preview_focused() || self.enlarged() {
            self.notice = Some("Paste works in the editor".to_string());
        } else if self.editor().is_some_and(|e| e.paste_text(text)) {
            self.restart_blink(hwnd);
            self.changed(hwnd);
            return;
        } else if !text.is_empty() {
            self.notice = Some("The document cannot be changed".to_string());
        }
        window::invalidate(hwnd, None);
    }

    fn read_system(&mut self) {
        let number = y_core::clipboard::sequence();
        if number == self.clipboard.read {
            return;
        }
        self.clipboard.read = number;
        let text = y_core::clipboard::text().filter(|t| !t.is_empty());
        self.clipboard.system = text.map(|t| Entry::of(Row::System, &t));
        self.clipboard.stale = true;
    }

    fn make_rows(&mut self) {
        if !std::mem::take(&mut self.clipboard.stale) {
            return;
        }
        let shown = self
            .clipboard
            .system
            .as_ref()
            .filter(|_| !self.clipboard.panel.folded);
        let system = shown.map(|s| Entry {
            row: s.row,
            text: s.text.clone(),
            detail: s.detail.clone(),
        });
        let history = &self.clipboard.history;
        let entries = (0..history.len())
            .filter_map(|i| history.get(i).map(|text| Entry::of(Row::Entry(i), text)));
        self.clipboard.rows = system.into_iter().chain(entries).collect();
    }

    /// Where the panel is while it is shown: the right of the window, between
    /// what is above the text and the status bar.
    pub(super) fn panel_layout(&self, hwnd: HWND) -> Option<Layout> {
        if !self.internal_clipboard() {
            return None;
        }
        let area = self.area(hwnd);
        Some(Layout {
            area: Area {
                left: area.right,
                right: self.content_span(client_size(hwnd).0).1,
                ..area
            },
            scale: self.frame.scale(),
            folded: self.clipboard.panel.folded,
        })
    }

    /// The panel's width where `width` pixels are left to the text and to it:
    /// half of them at most.
    pub(super) fn panel_width(&self, width: i32) -> i32 {
        if !self.internal_clipboard() {
            return 0;
        }
        let panel = &self.clipboard.panel;
        let wanted = if panel.folded { STRIP } else { panel.width };
        ((wanted * self.frame.scale()).round() as i32).min(width / 2)
    }

    pub(super) fn paint_clipboard_panel(&mut self, hwnd: HWND, hdc: HDC) {
        let Some(layout) = self.panel_layout(hwnd) else {
            return;
        };
        self.read_system();
        self.make_rows();
        let colors = self.frame.palette();
        let key = commands::hint(&self.config.keys, Command::Edit(Editing::Paste));
        let keys = self.focus == Focus::Clipboard;
        let focused = self.caret.focused && keys;
        let edge_held = self.grab == Some(Grab::ClipboardEdge);
        let clip = &mut self.clipboard;
        // The rows may have gone, or the window grown.
        clip.panel.scroll(0, clip.rows.len(), layout.visible());
        let marks = Marks {
            current: clip.history.current(),
            key: &key,
            keys,
            focused,
            edge_held,
        };
        clip.panel.paint(hdc, layout, colors, &clip.rows, &marks);
    }

    fn row_kinds(&self) -> Vec<Row> {
        self.clipboard.rows.iter().map(|e| e.row).collect()
    }

    fn panel_hit(&self, hwnd: HWND, x: i32, y: i32) -> Option<Option<Hit>> {
        let layout = self.panel_layout(hwnd).filter(|l| l.holds(x, y))?;
        Some(layout.hit(&self.row_kinds(), self.clipboard.panel.first, x, y))
    }

    /// Whether (`x`, `y`) is on the panel.
    pub(super) fn over_panel(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.panel_hit(hwnd, x, y).is_some()
    }

    pub(super) fn hover_clipboard_panel(&mut self, hwnd: HWND, x: i32, y: i32) {
        let over = self.panel_hit(hwnd, x, y).flatten();
        if self.clipboard.panel.hover != over {
            self.clipboard.panel.hover = over;
            window::invalidate(hwnd, None);
        }
    }

    /// The pointer on the edge, or the edge held.
    pub(super) fn on_panel_edge(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.grab == Some(Grab::ClipboardEdge)
            || self.panel_hit(hwnd, x, y) == Some(Some(Hit::Edge))
    }

    /// The edge is held and the pointer at `x`.
    pub(super) fn drag_clipboard_panel(&mut self, hwnd: HWND, x: i32) {
        let (left, right) = self.content_span(client_size(hwnd).0);
        let wide = (right - x) as f32 / self.frame.scale();
        let most = (right - left) as f32 / self.frame.scale() / 2.0;
        self.clipboard.panel.width = wide.min(most).max(MIN_WIDTH);
        window::invalidate(hwnd, None);
    }

    /// A press at (`x`, `y`): on the list it gives it the keys, but for a
    /// paste; elsewhere they leave it. `false` if it is not on the panel.
    pub(super) fn click_clipboard_panel(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let keys = self.leave_focus(Focus::Clipboard);
        let Some(hit) = self.panel_hit(hwnd, x, y) else {
            if keys {
                window::invalidate(hwnd, None);
            }
            return false;
        };
        self.notice = None;
        if !self.clipboard.panel.folded && !matches!(hit, Some(Hit::Paste(_))) {
            self.focus = Focus::Clipboard;
            // From a box of the search's card, the keys come back.
            window::focus(hwnd);
            if let Some(Hit::Pick(row)) = hit
                && let Some(at) = self.clipboard.rows.iter().position(|e| e.row == row)
            {
                self.clipboard.panel.selected = at;
            }
        }
        match hit {
            Some(Hit::Close) => self.close_clipboard_panel(hwnd),
            Some(Hit::Fold) => self.fold_panel(hwnd),
            Some(Hit::Unfold) => self.unfold_panel(hwnd),
            Some(Hit::Edge) => {
                self.hold(hwnd, Grab::ClipboardEdge);
            }
            Some(Hit::Clear) => {
                self.clipboard.history.clear();
                self.keep_clipboard();
            }
            Some(Hit::Pick(row)) => self.pick_row(row),
            Some(Hit::Paste(row)) => self.paste_row(hwnd, row),
            Some(Hit::Copy(index)) => self.copy_to_windows(hwnd, index),
            Some(Hit::Delete(index)) => {
                self.clipboard.history.remove(index);
                self.keep_clipboard();
            }
            Some(Hit::Keep) => self.pick_row(Row::System),
            None => {}
        }
        window::invalidate(hwnd, None);
        true
    }

    /// `paste` takes this row from now on; Windows' text comes into the list
    /// for that.
    fn pick_row(&mut self, row: Row) {
        match row {
            Row::Entry(index) => self.clipboard.history.pick(index),
            Row::System => {
                if let Some(text) = y_core::clipboard::text() {
                    self.remember(text);
                }
            }
        }
    }

    fn paste_row(&mut self, hwnd: HWND, row: Row) {
        let text = match row {
            Row::System => y_core::clipboard::text(),
            Row::Entry(index) => self.clipboard.history.get(index).map(str::to_string),
        };
        if let Some(text) = text {
            self.paste_into_text(hwnd, &text);
        }
    }

    /// A mouse message of the window, for the tooltip of the panel's buttons.
    pub(super) fn relay_panel_tip(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        let layout = self.panel_layout(hwnd);
        let folded = self.clipboard.panel.folded;
        // One id a button: each row has four of its own.
        let of_row = |row: usize, button: usize| TIP_ROWS + TIPS_PER_ROW * row + button;
        let said = self.clipboard.panel.hover.and_then(|hit| {
            let (id, text) = match hit {
                Hit::Close => (1, "Close: internal clipboard off"),
                Hit::Fold => (2, "Fold to a strip"),
                Hit::Unfold => (3, "Show the list"),
                Hit::Paste(Row::System) => (4, "Paste"),
                Hit::Keep => (5, "Add to the list"),
                Hit::Paste(Row::Entry(i)) => (of_row(i, 0), "Paste"),
                Hit::Copy(i) => (of_row(i, 1), "Copy to Windows' clipboard"),
                Hit::Delete(i) => (of_row(i, 2), "Delete"),
                // A number says nothing of what it is: its words do.
                Hit::Pick(Row::Entry(i)) if folded => {
                    let row = self
                        .clipboard
                        .rows
                        .iter()
                        .find(|e| e.row == Row::Entry(i))?;
                    (of_row(i, 3), row.text.as_str())
                }
                _ => return None,
            };
            Some((id, text.to_string()))
        });
        let dark = self.frame.is_dark();
        let Some(tip) = &mut self.clipboard.tip else {
            return;
        };
        let area = layout.map_or_else(RECT::default, |l| RECT {
            left: l.area.left,
            top: l.area.top,
            right: l.area.right,
            bottom: l.area.bottom,
        });
        let (id, text) = said.map_or((None, String::new()), |(i, t)| (Some(i), t));
        tip.set_dark(dark);
        tip.set_area(area);
        tip.hover(id, &text);
        tip.relay(msg, wparam, lparam);
    }

    fn copy_to_windows(&mut self, hwnd: HWND, index: usize) {
        let done = self
            .clipboard
            .history
            .get(index)
            .is_some_and(|text| y_core::clipboard::set_text(hwnd, text));
        // Our own writing is not another program's copy.
        self.clipboard.imported = y_core::clipboard::sequence();
        self.notice = Some(if done {
            "Copied to Windows' clipboard".to_string()
        } else {
            "Could not copy: the clipboard is busy".to_string()
        });
    }

    /// The wheel over the panel. `false` if it is elsewhere.
    pub(super) fn wheel_clipboard_panel(&mut self, hwnd: HWND, delta: i16, x: i32, y: i32) -> bool {
        let Some(layout) = self.panel_layout(hwnd).filter(|l| l.holds(x, y)) else {
            return false;
        };
        let by = if delta > 0 { -WHEEL_ROWS } else { WHEEL_ROWS };
        self.clipboard
            .panel
            .scroll(by, self.clipboard.rows.len(), layout.visible());
        window::invalidate(hwnd, None);
        true
    }

    /// A key while the list has them: none reaches the text. `false` if it
    /// has not.
    pub(super) fn clipboard_key(&mut self, hwnd: HWND, key: u16) -> bool {
        if self.focus != Focus::Clipboard {
            return false;
        }
        let Some(layout) = self.panel_layout(hwnd) else {
            return false;
        };
        if [VK_SHIFT.0, VK_CONTROL.0, VK_MENU.0].contains(&key) {
            return false;
        }
        // A shortcut is the text's: Ctrl+V pastes there.
        if ctrl_down() {
            self.leave_clipboard_keys(hwnd);
            return false;
        }
        // Its character is not text either: Enter types a break.
        self.swallow_char = true;
        if key == VK_TAB.0 {
            self.leave_clipboard_keys(hwnd);
            return true;
        }
        let (count, page) = (self.clipboard.rows.len(), layout.visible());
        let selected = self.clipboard.panel.selected;
        let row = self.clipboard.rows.get(selected).map(|e| e.row);
        let to = match key {
            k if k == VK_UP.0 => selected.saturating_sub(1),
            k if k == VK_DOWN.0 => selected + 1,
            k if k == VK_PRIOR.0 => selected.saturating_sub(page),
            k if k == VK_NEXT.0 => selected + page,
            k if k == VK_HOME.0 => 0,
            k if k == VK_END.0 => count,
            k if k == VK_RETURN.0 => {
                if let Some(row) = row {
                    self.leave_focus(Focus::Clipboard);
                    self.paste_row(hwnd, row);
                }
                selected
            }
            k if k == VK_SPACE.0 => {
                if let Some(row) = row {
                    self.pick_row(row);
                    self.make_rows();
                }
                selected
            }
            k if k == VK_DELETE.0 => {
                if let Some(Row::Entry(index)) = row {
                    self.clipboard.history.remove(index);
                    self.keep_clipboard();
                    self.make_rows();
                }
                selected
            }
            _ => selected,
        };
        self.clipboard.panel.selected = to;
        self.clipboard.panel.follow(self.clipboard.rows.len(), page);
        window::invalidate(hwnd, None);
        true
    }
}
