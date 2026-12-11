//! The internal clipboard in the window: what cut, copy and paste do while it
//! is on, and its panel (`clipboard/panel.rs`). The panel is the switch: it is
//! there while the clipboard is on, unfolded or as a strip.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use y_core::frame::tip::TabTip;
use y_core::window::{self, client_size};
use y_editor::{Area, Command as Editing};

use super::App;
use super::input::ctrl_down;
use crate::clipboard::panel::{Entry, Hit, Layout, MIN_WIDTH, Marks, Panel, Row, STRIP};
use crate::commands::{self, Command};
use crate::clipboard::{History, System};
use crate::session;
use crate::split::Mode;

#[derive(Default)]
pub(super) struct Clip {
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
    session::path().with_file_name("y-dit-clipboard.bin")
}

/// Whether the panel is folded and how wide it is, from one run to the next.
fn place_file() -> PathBuf {
    session::path().with_file_name("y-dit-clipboard-panel.txt")
}

impl App {
    /// Cut, copy and paste use y-dit's own list.
    pub(super) fn internal_clipboard(&self) -> bool {
        self.clip.switched.unwrap_or(self.config.clipboard.internal)
    }

    pub(super) fn can_paste(&mut self) -> bool {
        if !self.internal_clipboard() {
            return y_core::clipboard::text().is_some_and(|t| !t.is_empty());
        }
        self.import_system();
        !self.clip.history.is_empty()
    }

    /// The list of the last run, if it is to be kept; else none is left on
    /// disk.
    pub(super) fn load_clipboard(&mut self) {
        let written = std::fs::read_to_string(place_file()).unwrap_or_default();
        let mut words = written.split_whitespace();
        self.clip.panel.folded = words.next() == Some("folded");
        if let Some(width) = words.next().and_then(|w| w.parse::<f32>().ok()) {
            self.clip.panel.width = width.clamp(MIN_WIDTH, 2000.0);
        }
        if !self.keeping.primary {
            return;
        }
        if self.config.clipboard.keep {
            let written = std::fs::read(kept_file()).unwrap_or_default();
            self.clip.history = History::decode(&written, &self.config.clipboard);
        } else {
            let _ = std::fs::remove_file(kept_file());
        }
        (self.clip.loaded, self.clip.stale) = (true, true);
    }

    /// After a change of the list or of its settings.
    pub(super) fn keep_clipboard(&mut self) {
        self.clip.stale = true;
        if !self.clip.loaded {
            return;
        }
        self.clip.history.trim(&self.config.clipboard);
        if !self.config.clipboard.keep {
            let _ = std::fs::remove_file(kept_file());
        } else if let Err(error) = session::put(&kept_file(), &self.clip.history.encode()) {
            self.notice = Some(format!("The clipboard is not kept: {error}"));
        }
    }

    /// Puts `text` in the list; says why not.
    pub(super) fn remember(&mut self, text: String) -> bool {
        if !self.clip.history.push(text, &self.config.clipboard) {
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
        if number == self.clip.imported {
            return;
        }
        self.clip.imported = number;
        if let Some(text) = y_core::clipboard::text().filter(|t| !t.is_empty()) {
            self.remember(text);
        }
    }

    fn keep_panel_place(&mut self) {
        if !self.keeping.primary {
            return;
        }
        let panel = &self.clip.panel;
        let folded = if panel.folded { "folded" } else { "open" };
        let written = format!("{folded} {}", panel.width.round());
        if let Err(error) = session::put(&place_file(), written.as_bytes()) {
            self.notice = Some(format!("The panel's place is not kept: {error}"));
        }
    }

    /// The panel takes room from the text, or gives it back.
    fn after_panel(&mut self, hwnd: HWND) {
        if self.split.dragging {
            self.split.dragging = false;
            window::release_capture();
        }
        window::invalidate(hwnd, None);
    }

    /// `clipboard-panel`: turns the clipboard on, its panel unfolded; gives
    /// the list the keys; turns it off if it has them.
    pub(super) fn toggle_clipboard_panel(&mut self, hwnd: HWND) {
        if !self.internal_clipboard() {
            self.clip.switched = Some(true);
            self.notice =
                Some("Internal clipboard on: Windows' one is left alone".to_string());
            self.unfold_panel(hwnd);
        } else if self.clip.panel.folded || !self.clip.panel.keys {
            self.unfold_panel(hwnd);
        } else {
            self.close_clipboard_panel(hwnd);
        }
    }

    fn unfold_panel(&mut self, hwnd: HWND) {
        self.import_system();
        let panel = &mut self.clip.panel;
        (panel.folded, panel.keys, panel.first, panel.hover) = (false, true, 0, None);
        // Read again: it may have changed while the list was not shown.
        (self.clip.read, self.clip.stale) = (0, true);
        self.read_system();
        self.make_rows();
        let current = Row::Entry(self.clip.history.current());
        let at = self.clip.rows.iter().position(|e| e.row == current);
        self.clip.panel.selected = at.unwrap_or(0);
        if let Some(layout) = self.panel_layout(hwnd) {
            let count = self.clip.rows.len();
            self.clip.panel.follow(count, layout.visible());
        }
        self.keep_panel_place();
        // From a box of the search's card, the keys come back.
        let main = hwnd.0 as isize;
        window::defer(move || window::focus(HWND(main as _)));
        self.after_panel(hwnd);
    }

    fn fold_panel(&mut self, hwnd: HWND) {
        let panel = &mut self.clip.panel;
        (panel.folded, panel.keys, panel.first, panel.hover) = (true, false, 0, None);
        self.clip.stale = true;
        self.keep_panel_place();
        self.after_panel(hwnd);
    }

    /// The panel goes, and the internal clipboard is off.
    pub(super) fn close_clipboard_panel(&mut self, hwnd: HWND) {
        self.clip.switched = Some(false);
        (self.clip.panel.keys, self.clip.panel.hover) = (false, None);
        self.notice = Some("Internal clipboard off".to_string());
        self.after_panel(hwnd);
    }

    /// Escape while the keys are on the list: they go back to the text.
    pub(super) fn leave_clipboard_keys(&mut self, hwnd: HWND) -> bool {
        let had = std::mem::take(&mut self.clip.panel.keys);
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
                    self.notice = Some("Not copied: the selection is over 64 MB".to_string());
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
                let current = self.clip.history.current();
                if let Some(text) = self.clip.history.get(current).map(str::to_string) {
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
        if number == self.clip.read {
            return;
        }
        self.clip.read = number;
        let text = y_core::clipboard::text().filter(|t| !t.is_empty());
        self.clip.system = text.map(|t| Entry::of(Row::System, &t));
        self.clip.stale = true;
    }

    fn make_rows(&mut self) {
        if !std::mem::take(&mut self.clip.stale) {
            return;
        }
        let shown = self.clip.system.as_ref().filter(|_| !self.clip.panel.folded);
        let system = shown.map(|s| Entry {
            row: s.row,
            text: s.text.clone(),
            detail: s.detail.clone(),
        });
        let history = &self.clip.history;
        let entries = (0..history.len())
            .filter_map(|i| history.get(i).map(|text| Entry::of(Row::Entry(i), text)));
        self.clip.rows = system.into_iter().chain(entries).collect();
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
                right: client_size(hwnd).0,
                ..area
            },
            scale: self.frame.scale(),
            folded: self.clip.panel.folded,
        })
    }

    /// The panel's width in a window `width` pixels wide: half of it at most.
    pub(super) fn panel_width(&self, width: i32) -> i32 {
        if !self.internal_clipboard() {
            return 0;
        }
        let panel = &self.clip.panel;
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
        let focused = self.focused;
        let clip = &mut self.clip;
        // The rows may have gone, or the window grown.
        clip.panel.scroll(0, clip.rows.len(), layout.visible());
        let marks = Marks {
            current: clip.history.current(),
            key: &key,
            focused: focused && clip.panel.keys,
        };
        clip.panel.paint(hdc, layout, colors, &clip.rows, &marks);
    }

    fn row_kinds(&self) -> Vec<Row> {
        self.clip.rows.iter().map(|e| e.row).collect()
    }

    fn panel_hit(&self, hwnd: HWND, x: i32, y: i32) -> Option<Option<Hit>> {
        let layout = self.panel_layout(hwnd).filter(|l| l.holds(x, y))?;
        Some(layout.hit(&self.row_kinds(), self.clip.panel.first, x, y))
    }

    /// Whether (`x`, `y`) is on the panel.
    pub(super) fn over_panel(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.panel_hit(hwnd, x, y).is_some()
    }

    pub(super) fn hover_clipboard_panel(&mut self, hwnd: HWND, x: i32, y: i32) {
        let over = self.panel_hit(hwnd, x, y).flatten();
        if self.clip.panel.hover != over {
            self.clip.panel.hover = over;
            window::invalidate(hwnd, None);
        }
    }

    /// The pointer on the edge, or the edge held.
    pub(super) fn on_panel_edge(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.clip.panel.dragging || self.panel_hit(hwnd, x, y) == Some(Some(Hit::Edge))
    }

    /// The edge is held and the pointer at `x`. `false` if it is not.
    pub(super) fn drag_clipboard_panel(&mut self, hwnd: HWND, x: i32) -> bool {
        if !self.clip.panel.dragging {
            return false;
        }
        let wide = (client_size(hwnd).0 - x) as f32 / self.frame.scale();
        let most = client_size(hwnd).0 as f32 / self.frame.scale() / 2.0;
        self.clip.panel.width = wide.min(most).max(MIN_WIDTH);
        window::invalidate(hwnd, None);
        true
    }

    /// The button went up, or the mouse was taken: the edge is let go.
    pub(super) fn drop_panel_edge(&mut self) -> bool {
        let held = std::mem::take(&mut self.clip.panel.dragging);
        if held {
            self.keep_panel_place();
        }
        held
    }

    /// A press at (`x`, `y`): on the list it gives it the keys, but for a
    /// paste; elsewhere they leave it. `false` if it is not on the panel.
    pub(super) fn click_clipboard_panel(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let keys = std::mem::take(&mut self.clip.panel.keys);
        let Some(hit) = self.panel_hit(hwnd, x, y) else {
            if keys {
                window::invalidate(hwnd, None);
            }
            return false;
        };
        self.notice = None;
        if !self.clip.panel.folded && !matches!(hit, Some(Hit::Paste(_))) {
            self.clip.panel.keys = true;
            // From a box of the search's card, the keys come back.
            window::focus(hwnd);
            if let Some(Hit::Pick(row)) = hit
                && let Some(at) = self.clip.rows.iter().position(|e| e.row == row)
            {
                self.clip.panel.selected = at;
            }
        }
        match hit {
            Some(Hit::Close) => self.close_clipboard_panel(hwnd),
            Some(Hit::Fold) => self.fold_panel(hwnd),
            Some(Hit::Unfold) => self.unfold_panel(hwnd),
            Some(Hit::Edge) => {
                self.clip.panel.dragging = true;
                window::capture_mouse(hwnd);
            }
            Some(Hit::Clear) => {
                self.clip.history.clear();
                self.keep_clipboard();
            }
            Some(Hit::Pick(row)) => self.pick_row(row),
            Some(Hit::Paste(row)) => self.paste_row(hwnd, row),
            Some(Hit::Copy(index)) => self.copy_to_windows(hwnd, index),
            Some(Hit::Delete(index)) => {
                self.clip.history.remove(index);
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
            Row::Entry(index) => self.clip.history.pick(index),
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
            Row::Entry(index) => self.clip.history.get(index).map(str::to_string),
        };
        if let Some(text) = text {
            self.paste_into_text(hwnd, &text);
        }
    }

    /// A mouse message of the window, for the tooltip of the panel's buttons.
    pub(super) fn relay_panel_tip(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        let layout = self.panel_layout(hwnd);
        let folded = self.clip.panel.folded;
        let said = self.clip.panel.hover.and_then(|hit| {
            let (id, text) = match hit {
                Hit::Close => (1, "Close: internal clipboard off"),
                Hit::Fold => (2, "Fold to a strip"),
                Hit::Unfold => (3, "Show the list"),
                Hit::Paste(Row::System) => (4, "Paste"),
                Hit::Keep => (5, "Add to the list"),
                Hit::Paste(Row::Entry(i)) => (10 + 4 * i, "Paste"),
                Hit::Copy(i) => (11 + 4 * i, "Copy to Windows' clipboard"),
                Hit::Delete(i) => (12 + 4 * i, "Delete"),
                // A number says nothing of what it is: its words do.
                Hit::Pick(Row::Entry(i)) if folded => {
                    let row = self.clip.rows.iter().find(|e| e.row == Row::Entry(i))?;
                    (13 + 4 * i, row.text.as_str())
                }
                _ => return None,
            };
            Some((id, text.to_string()))
        });
        let dark = self.frame.is_dark();
        let Some(tip) = &mut self.clip.tip else {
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
            .clip
            .history
            .get(index)
            .is_some_and(|text| y_core::clipboard::set_text(hwnd, text));
        // Our own writing is not another program's copy.
        self.clip.imported = y_core::clipboard::sequence();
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
        let by = if delta > 0 { -3 } else { 3 };
        self.clip.panel.scroll(by, self.clip.rows.len(), layout.visible());
        window::invalidate(hwnd, None);
        true
    }

    /// A key while the list has them: none reaches the text. `false` if it
    /// has not.
    pub(super) fn clipboard_key(&mut self, hwnd: HWND, key: u16) -> bool {
        if !self.clip.panel.keys {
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
        let (count, page) = (self.clip.rows.len(), layout.visible());
        let selected = self.clip.panel.selected;
        let row = self.clip.rows.get(selected).map(|e| e.row);
        let to = match key {
            k if k == VK_UP.0 => selected.saturating_sub(1),
            k if k == VK_DOWN.0 => selected + 1,
            k if k == VK_PRIOR.0 => selected.saturating_sub(page),
            k if k == VK_NEXT.0 => selected + page,
            k if k == VK_HOME.0 => 0,
            k if k == VK_END.0 => count,
            k if k == VK_RETURN.0 => {
                if let Some(row) = row {
                    self.clip.panel.keys = false;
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
                    self.clip.history.remove(index);
                    self.keep_clipboard();
                    self.make_rows();
                }
                selected
            }
            _ => selected,
        };
        self.clip.panel.selected = to;
        self.clip.panel.follow(self.clip.rows.len(), page);
        window::invalidate(hwnd, None);
        true
    }
}
