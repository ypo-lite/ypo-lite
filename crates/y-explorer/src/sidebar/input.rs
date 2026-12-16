//! What the user does to the sidebar: the mouse (hover, resize, clicks,
//! the shelf's reorder, the scroll bar, the wheel), files held over it, the keyboard
//! (moves, folds, type-ahead).

use super::*;
use crate::tab::is_start;
use y_core::scrollbar::TrackHit;

/// Keys typed within this time make one type-ahead prefix.
pub(super) const TYPE_AHEAD: Duration = Duration::from_millis(1000);

/// A press on a shelf row: a click if the pointer stays, a reorder once it
/// has moved.
#[derive(Clone, Copy, Debug)]
pub(super) struct Press {
    /// The row pressed, and where the pointer was (client y).
    pub(super) index: usize,
    pub(super) y: i32,
    pub(super) dragging: bool,
    /// The row it would go to (within the shelf's rows).
    pub(super) over: usize,
}

/// The scroll bar is held.
#[derive(Clone, Copy, Debug)]
pub(super) enum BarPress {
    /// By the thumb: the offset of the pointer from its top.
    Thumb(f32),
    /// On the track: a page was scrolled, nothing follows.
    Track,
}

impl Sidebar {
    // --- Mouse ------------------------------------------------------------------

    /// The pointer moved to (`x`, `y`) of the client area. True if the
    /// sidebar took it (it is being resized).
    pub fn mouse_move(&mut self, x: i32, y: i32) -> bool {
        if let Some(offset) = self.resizing {
            let wide = match self.dock {
                Dock::Left => x - self.left + offset,
                // Its right side stays: what is left of the edge grows it.
                Dock::Right => self.left + self.width - x + offset,
            };
            let dip = width_dip(wide as f32, self.scale);
            if dip != self.pane.width {
                self.pane.width = dip;
                return true;
            }
            return true;
        }
        if let Some(bar) = self.bar {
            if let BarPress::Thumb(offset) = bar {
                let top = (y - self.top) as f32 - offset;
                self.scroll_to(self.geometry().first_at(top));
            }
            return false;
        }
        if self.press.is_some() {
            self.drag_row(y);
            return false;
        }
        let hit = self.hit(x, y);
        if hit != self.hover {
            let before = std::mem::replace(&mut self.hover, hit);
            self.invalidate_hit(before);
            self.invalidate_hit(hit);
            // The thumb lights up under the pointer.
            if before == Hit::Bar || hit == Hit::Bar {
                self.invalidate();
            }
        }
        false
    }

    /// Only the row `hit` is, repainted (nothing for the edge or the empty
    /// room: hover paints rows only): the hover moves from row to row without
    /// repainting them all.
    fn invalidate_hit(&self, hit: Hit) {
        let Hit::Row(index) = hit else { return };
        let geometry = self.geometry();
        let Some(top) = geometry.row_top(index) else {
            return;
        };
        let area = RECT {
            left: self.left,
            top: self.top + top as i32,
            right: self.left + self.width,
            bottom: self.top + (top + geometry.row_h()) as i32,
        };
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.parent), Some(&area), false) };
    }

    /// A shelf entry is held and the pointer is at client `y`: past a few
    /// pixels it is a reorder, going to the row under the pointer (kept
    /// within the shelf's rows).
    fn drag_row(&mut self, y: i32) {
        let Some(mut press) = self.press else { return };
        if !press.dragging && (y - press.y).abs() < (4.0 * self.scale) as i32 {
            return;
        }
        let Some((first, last)) = self.shelf_rows() else {
            return;
        };
        let local = (y - self.top) as f32;
        let over = if local < 0.0 {
            first
        } else {
            match self.geometry().hit(1.0, local) {
                Hit::Row(index) => index.clamp(first, last),
                _ => last,
            }
        };
        if !press.dragging || press.over != over {
            press.dragging = true;
            press.over = over;
            self.press = Some(press);
            self.invalidate();
        }
    }

    /// Whether a shelf entry is being dragged (the window does nothing else
    /// with the pointer then).
    pub fn is_reordering(&self) -> bool {
        self.press.is_some_and(|p| p.dragging)
    }

    pub fn mouse_leave(&mut self) {
        if self.hover != Hit::None {
            let before = std::mem::replace(&mut self.hover, Hit::None);
            self.invalidate_hit(before);
            if before == Hit::Bar {
                self.invalidate();
            }
        }
    }

    /// Whether the pointer is held by something that is not a row: the
    /// sidebar does not take the keyboard for it.
    pub fn takes_no_focus(&self) -> bool {
        self.resizing.is_some() || self.bar.is_some()
    }

    /// Scrolls so that row `first` is the first shown, as far as it can.
    fn scroll_to(&mut self, first: usize) {
        let first = self.geometry().clamp_first(first);
        if first != self.first {
            self.first = first;
            self.follow = false;
            self.invalidate();
        }
    }

    /// A press on the scroll bar at client `y`: the thumb is held, the track
    /// scrolls a page towards the pointer.
    fn press_bar(&mut self, y: i32) {
        let geometry = self.geometry();
        let Some(hit) = geometry.bar_hit((y - self.top) as f32) else {
            return;
        };
        let page = geometry.visible().max(2) as isize - 1;
        self.bar = Some(match hit {
            TrackHit::Before => {
                self.scroll_to(geometry.scroll().stepped(-page));
                BarPress::Track
            }
            TrackHit::After => {
                self.scroll_to(geometry.scroll().stepped(page));
                BarPress::Track
            }
            TrackHit::Thumb(offset) => BarPress::Thumb(offset),
        });
        y_core::window::capture_mouse(self.parent);
        self.invalidate();
    }

    /// Whether its edge is being dragged.
    pub fn is_resizing(&self) -> bool {
        self.resizing.is_some()
    }

    /// Over the edge that resizes it: the cursor shows so.
    pub fn on_edge(&self, x: i32, y: i32) -> bool {
        self.resizing.is_some() || self.hit(x, y) == Hit::Edge
    }

    /// A press at (`x`, `y`). True if it was the sidebar's: the edge starts
    /// a resize; a row gets the keyboard.
    pub fn button_down(&mut self, x: i32, y: i32) -> bool {
        match self.hit(x, y) {
            Hit::Edge => {
                self.resizing = Some(match self.dock {
                    Dock::Left => self.left + self.width - x,
                    Dock::Right => x - self.left,
                });
                y_core::window::capture_mouse(self.parent);
                true
            }
            Hit::Bar => {
                self.press_bar(y);
                true
            }
            Hit::Row(index) => {
                self.cursor = index;
                self.active = true;
                // A shelf entry: a click, or a drag to reorder (the pointer
                // is captured so it can be followed out of the pane).
                let on_shelf = self
                    .with_row(
                        index,
                        |row| matches!(row, Row::Place(place) if place.kind == Kind::Shelf),
                    )
                    .unwrap_or(false);
                if on_shelf {
                    self.press = Some(Press {
                        index,
                        y,
                        dragging: false,
                        over: index,
                    });
                    y_core::window::capture_mouse(self.parent);
                }
                self.invalidate();
                true
            }
            Hit::None => self.contains(x, y) || self.header_view(x, y).is_some(),
        }
    }

    /// A release at (`x`, `y`): the end of a resize, or a click on a row.
    pub fn button_up(&mut self, x: i32, y: i32) -> Option<Event> {
        if self.resizing.take().is_some() {
            y_core::window::release_capture();
            return Some(Event::Resized);
        }
        if self.bar.take().is_some() {
            y_core::window::release_capture();
            self.invalidate();
            return None;
        }
        if let Some(press) = self.press.take() {
            y_core::window::release_capture();
            if press.dragging {
                self.invalidate();
                let (from, over) = (press.index, press.over);
                return match self.shelf_rows() {
                    Some((first, _)) if from != over => {
                        Some(Event::ReorderShelf(from - first, over - first))
                    }
                    _ => None,
                };
            }
        }
        if let Some(folders) = self.header_view(x, y) {
            return self.set_view(folders);
        }
        match self.hit(x, y) {
            Hit::Row(index) if let Some(path) = self.file_at(index) => {
                Some(if self.double_click(index, x, y) {
                    Event::OpenFile(path)
                } else {
                    Event::PreviewFile(path)
                })
            }
            Hit::Row(index) if self.pane.folders && self.on_expander(index, x) => {
                self.toggle_node(index)
            }
            Hit::Row(index) if self.pane.folders && self.double_click(index, x, y) => {
                self.toggle_node(index)
            }
            Hit::Row(index) => self.activate(index),
            _ => None,
        }
    }

    /// Whether a click on tree row `index` completes a double click (the
    /// window class has no `CS_DBLCLKS`, as the list's). The first click
    /// opened the folder, the second folds or unfolds it.
    fn double_click(&mut self, index: usize, x: i32, y: i32) -> bool {
        let now = std::time::Instant::now();
        let time = std::time::Duration::from_millis(u64::from(y_core::window::double_click_ms()));
        let near = (4.0 * self.scale) as i32;
        let double = self.last_click.is_some_and(|(row, px, py, at)| {
            row == index
                && now.duration_since(at) <= time
                && (x - px).abs() <= near
                && (y - py).abs() <= near
        });
        self.last_click = (!double).then_some((index, x, y, now));
        double
    }

    /// The capture was lost (Esc, another window): a resize ends there, a
    /// reorder is given up, the scroll bar is let go.
    pub fn capture_lost(&mut self) -> Option<Event> {
        if self.bar.take().is_some() {
            self.invalidate();
        }
        if self.press.take().is_some_and(|p| p.dragging) {
            self.invalidate();
        }
        self.resizing.take().map(|_| Event::Resized)
    }

    /// A middle click: a place opens in a background tab.
    pub fn middle_up(&mut self, x: i32, y: i32) -> Option<Event> {
        let Hit::Row(index) = self.hit(x, y) else {
            return None;
        };
        self.row_path(index).map(Event::OpenInTab)
    }

    /// A right click: a place's menu.
    pub fn right_up(&mut self, x: i32, y: i32) -> Option<Event> {
        let Hit::Row(index) = self.hit(x, y) else {
            return self.contains(x, y).then_some(None).flatten();
        };
        let mut at = POINT { x, y };
        // SAFETY: converts for our own window.
        let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(self.parent, &mut at) };
        self.row_menu(index, at)
    }

    /// The menu of row `index`: its folder's, or its heading's.
    fn row_menu(&self, index: usize, at: POINT) -> Option<Event> {
        if let Some(path) = self.row_path(index) {
            return Some(Event::Menu(path, at));
        }
        self.with_row(index, |row| match row {
            Row::Heading { title, .. } => Group::ALL.into_iter().find(|g| g.title() == *title),
            _ => None,
        })
        .flatten()
        .map(|group| Event::HeadingMenu(group, at))
    }

    /// The folder row `index` opens, if it is one.
    fn row_path(&self, index: usize) -> Option<String> {
        self.with_row(index, |row| row.path().map(str::to_string))
            .flatten()
    }

    /// The wheel over the sidebar scrolls it (by rows). True if over it.
    pub fn wheel(&mut self, delta: i16, x: i32, y: i32) -> bool {
        if !self.contains(x, y) {
            return false;
        }
        let rows = (i32::from(delta) / 40).clamp(-12, 12);
        self.scroll_to((self.first as i32 - rows).max(0) as usize);
        true
    }

    /// A row chosen (click, Enter): a heading folds or unfolds, a place opens.
    fn activate(&mut self, index: usize) -> Option<Event> {
        enum Chosen {
            Fold(&'static str, bool),
            Open(String),
            Ghost,
            File(String),
            Nothing,
        }
        let chosen = self.with_row(index, |row| match row {
            Row::Heading { title, collapsed } => Chosen::Fold(title, !collapsed),
            Row::Place(place) => Chosen::Open(place.path.clone()),
            Row::Node(node) => match node.note {
                Some(Note::Unlisted) => Chosen::Ghost,
                Some(Note::More(_) | Note::MoreFiles(_)) => Chosen::Nothing,
                Some(Note::File(_)) => Chosen::File(node.path.clone()),
                None => Chosen::Open(node.path.clone()),
            },
        })?;
        match chosen {
            Chosen::Fold(title, collapse) => {
                self.fold(title, collapse);
                None
            }
            Chosen::Open(path) => Some(Event::Open(path)),
            Chosen::File(path) => Some(Event::OpenFile(path)),
            Chosen::Ghost => self.toggle_node(index),
            Chosen::Nothing => None,
        }
    }

    fn fold(&mut self, title: &'static str, collapse: bool) {
        self.collapsed.retain(|t| *t != title);
        if collapse {
            self.collapsed.push(title);
        }
        self.places_changed();
    }

    // --- Drops (D12) --------------------------------------------------------------

    /// The place under (`x`, `y`) files would drop into, highlighted
    /// (`None` clears the highlight).
    pub fn drop_over(&mut self, x: i32, y: i32) -> DropOn {
        let hit = self.hit(x, y);
        let (row, path) = match hit {
            // Nothing is copied into the start page.
            Hit::Row(index) => match self.row_path(index).filter(|path| !is_start(path)) {
                Some(path) => (Some(index), Some(path)),
                None => (None, None),
            },
            _ => (None, None),
        };
        let zone = path.is_none() && self.shelf_zone(x, y);
        if row != self.drop_row || zone != self.shelf_drop {
            self.drop_row = row;
            self.shelf_drop = zone;
            self.invalidate();
        }
        match path {
            Some(path) => DropOn::Place(path),
            None if zone => DropOn::Shelf,
            None => DropOn::Nothing,
        }
    }

    /// Whether (`x`, `y`), a client point, is on the shelf's drop zone (D5):
    /// the Shelf heading, or the empty room below the rows if there is room
    /// for a row there (so it can say so). The entries are not in it: files
    /// dropped on one go into its folder (D12).
    pub fn shelf_zone(&self, x: i32, y: i32) -> bool {
        // No zone for a shelf that is not shown.
        let hidden = SHARED.with_borrow(|s| !s.arrangement.shows_group(Group::Shelf));
        if hidden || self.pane.folders || !self.contains(x, y) {
            return false;
        }
        let geometry = self.geometry();
        match geometry.hit((x - self.left) as f32, (y - self.top) as f32) {
            Hit::Row(index) => self
                .with_row(
                    index,
                    |row| matches!(row, Row::Heading { title, .. } if *title == SHELF),
                )
                .unwrap_or(false),
            Hit::None => {
                let shown = geometry
                    .rows
                    .saturating_sub(geometry.first)
                    .min(geometry.visible());
                self.height as f32 - shown as f32 * geometry.row_h() >= geometry.row_h()
            }
            Hit::Bar | Hit::Edge => false,
        }
    }

    /// Over the sidebar at all (a drop there is not the strip's).
    pub fn is_over(&self, x: i32, y: i32) -> bool {
        self.contains(x, y)
    }

    pub fn drop_done(&mut self) {
        let was = self.drop_row.take().is_some() || self.shelf_drop;
        self.shelf_drop = false;
        if was {
            self.invalidate();
        }
    }

    // --- Keyboard -----------------------------------------------------------------

    /// The file of row `index`, if that is what it is.
    fn file_at(&self, index: usize) -> Option<String> {
        self.with_row(index, |row| match row {
            Row::Node(node) if matches!(node.note, Some(Note::File(_))) => Some(node.path.clone()),
            _ => None,
        })
        .flatten()
    }

    /// The file the keyboard's mark is on.
    pub fn cursor_file(&self) -> Option<String> {
        self.file_at(self.cursor)
    }

    pub fn is_active(&self) -> bool {
        self.active && self.is_visible()
    }

    /// The keyboard comes to the sidebar (F6, a click), or leaves it.
    pub fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.active = active && self.is_visible();
            if self.active {
                // The cursor starts on the current folder, if it is listed.
                if let Some(index) = self.row_of(&self.current) {
                    self.cursor = index;
                }
                self.show_cursor();
            }
            self.invalidate();
        }
    }

    /// The window got or lost the focus.
    pub fn set_focused(&mut self, focused: bool) {
        if self.focused != focused {
            self.focused = focused;
            self.invalidate();
        }
    }

    pub(super) fn show_cursor(&mut self) {
        self.first = self.geometry().first_showing(self.cursor);
        self.first = self.geometry().clamp_first(self.first);
    }

    pub(super) fn move_cursor(&mut self, to: usize) {
        let rows = self.row_count();
        if rows == 0 {
            return;
        }
        self.cursor = to.min(rows - 1);
        self.follow = false;
        self.show_cursor();
        self.invalidate();
    }

    /// `WM_KEYDOWN` while it has the keyboard.
    pub fn key_down(&mut self, key: u16, shift: bool) -> Option<Event> {
        let page = self.geometry().visible().max(2) - 1;
        let heading = self
            .with_row(self.cursor, |row| match row {
                Row::Heading { title, collapsed } => Some((*title, *collapsed)),
                _ => None,
            })
            .flatten();
        match key {
            k if self.pane.folders && (k == VK_LEFT.0 || k == VK_RIGHT.0) => {
                return self.tree_arrow(k == VK_RIGHT.0);
            }
            k if k == VK_F5.0 => return Some(Event::Refresh),
            k if k == VK_UP.0 => self.move_cursor(self.cursor.saturating_sub(1)),
            k if k == VK_DOWN.0 => self.move_cursor(self.cursor + 1),
            k if k == VK_PRIOR.0 => self.move_cursor(self.cursor.saturating_sub(page)),
            k if k == VK_NEXT.0 => self.move_cursor(self.cursor + page),
            k if k == VK_HOME.0 => self.move_cursor(0),
            k if k == VK_END.0 => self.move_cursor(usize::MAX),
            k if k == VK_LEFT.0 => {
                if let Some((title, false)) = heading {
                    self.fold(title, true);
                }
            }
            k if k == VK_RIGHT.0 => {
                if let Some((title, true)) = heading {
                    self.fold(title, false);
                }
            }
            k if k == VK_RETURN.0 || k == VK_SPACE.0 => return self.activate(self.cursor),
            k if k == VK_ESCAPE.0 && self.press.is_some() => {
                // A reorder in progress is given up (the capture goes with it).
                if self.press.take().is_some_and(|p| p.dragging) {
                    self.invalidate();
                }
                y_core::window::release_capture();
            }
            k if k == VK_ESCAPE.0 => return Some(Event::ToList),
            k if k == VK_APPS.0 || (k == VK_F10.0 && shift) => {
                {
                    let geometry = self.geometry();
                    let y = geometry.row_top(self.cursor).unwrap_or(0.0) + geometry.row_h();
                    let mut at = POINT {
                        x: self.left + (self.width / 3),
                        y: self.top + y as i32,
                    };
                    // SAFETY: converts for our own window.
                    let _ = unsafe {
                        windows::Win32::Graphics::Gdi::ClientToScreen(self.parent, &mut at)
                    };
                    return self.row_menu(self.cursor, at);
                }
            }
            _ => {}
        }
        None
    }

    /// `WM_CHAR` while it has the keyboard: type-ahead on the names.
    pub fn char(&mut self, c: char) {
        if c.is_control() || c == ' ' && self.typed.is_empty() {
            return;
        }
        let fresh = self.typed_at.is_none_or(|at| at.elapsed() > TYPE_AHEAD);
        if fresh {
            self.typed.clear();
        }
        self.typed.push(c);
        self.typed_at = Some(Instant::now());
        // A new prefix looks from the next row; a longer one stays put if it
        // still matches.
        let from = if self.typed.chars().count() == 1 {
            self.cursor + 1
        } else {
            self.cursor
        };
        // The names of every row: the tree's are made for the key typed, the
        // places' are borrowed where they live.
        let found = if self.pane.folders {
            let names: Vec<String> = FOLDERS.with_borrow(|cache| {
                self.tree
                    .rows()
                    .iter()
                    .enumerate()
                    .map(|(index, row)| match row.note {
                        // A big folder's "N more folders" is not a name to type.
                        Some(Note::More(_) | Note::MoreFiles(_)) => String::new(),
                        _ => self.tree.name(index, cache),
                    })
                    .collect()
            });
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            places::find_prefix(&names, from, &self.typed)
        } else {
            SHARED.with_borrow(|shared| {
                let mut names: Vec<&str> = Vec::new();
                for section in &shared.sections {
                    names.push(section.title);
                    if !self.collapsed.contains(&section.title) {
                        names.extend(section.places.iter().map(|p| p.name.as_str()));
                    }
                }
                places::find_prefix(&names, from, &self.typed)
            })
        };
        if let Some(index) = found {
            self.move_cursor(index);
        }
    }
}
