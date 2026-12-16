//! The open levels of a menu, the root and the sub-menus beside it: what is
//! lit, which one is open, and what the pointer and the keys do to them.
//! No window here: the caller makes a popup for each [`Level`].
//!
//! A sub-menu opens or closes by the pointer only after [`SUBMENU_DELAY`]:
//! on its way to a sub-menu the pointer crosses other rows of the parent.
//! Clicks and keys act at once.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};

use super::{Close, Item};
use crate::font::scale;
use crate::monitor::Monitor;

const WIDTH: i32 = 280;
const PAD: i32 = 4;
const ICON_ROW: i32 = 46;
const ENTRY: i32 = 34;
const SEPARATOR: i32 = 9;
/// How far a sub-menu lies over its parent, so no gap shows between them.
const OVERLAP: i32 = 4;
/// Shorter than the system's menu delay (400 ms), which feels slow here.
pub(super) const SUBMENU_DELAY: Duration = Duration::from_millis(250);

pub(super) enum Kind {
    Button {
        glyph: char,
    },
    Entry {
        label: String,
        hint: String,
        glyph: Option<char>,
        chevron: bool,
    },
    Separator,
}

pub(super) struct Cell {
    pub rect: RECT,
    pub id: u32,
    pub enabled: bool,
    pub selectable: bool,
    /// Row number; the buttons of the icon row share one.
    pub row: usize,
    pub kind: Kind,
    /// The rows of the sub-menu this entry opens.
    sub: Option<Vec<Item>>,
}

impl Cell {
    fn new(rect: RECT, row: usize, kind: Kind) -> Self {
        Self {
            rect,
            id: 0,
            enabled: false,
            selectable: false,
            row,
            kind,
            sub: None,
        }
    }

    fn chosen_by(mut self, id: u32, enabled: bool) -> Self {
        self.id = id;
        self.enabled = enabled;
        self.selectable = true;
        self
    }
}

/// One menu on screen.
pub(super) struct Level {
    pub cells: Vec<Cell>,
    pub hot: Option<usize>,
    /// Top-left corner, screen coordinates.
    pub origin: POINT,
    pub size: (i32, i32),
    /// The cell of the level before that opened this one.
    opener: usize,
    /// Tells one level from another that took its place.
    pub serial: u32,
}

impl Level {
    fn contains(&self, at: POINT) -> bool {
        let (x, y) = (at.x - self.origin.x, at.y - self.origin.y);
        x >= 0 && y >= 0 && x < self.size.0 && y < self.size.1
    }

    /// The cell under screen point `at`.
    fn cell_at(&self, at: POINT) -> Option<usize> {
        let (x, y) = (at.x - self.origin.x, at.y - self.origin.y);
        self.cells.iter().position(|c| {
            x >= c.rect.left && x < c.rect.right && y >= c.rect.top && y < c.rect.bottom
        })
    }

    fn opens(&self, cell: Option<usize>) -> bool {
        cell.is_some_and(|i| self.cells[i].sub.is_some())
    }
}

/// What the pointer will do once it has stayed long enough.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Pending {
    level: usize,
    cell: Option<usize>,
    due: Instant,
}

pub(super) struct Stack {
    pub levels: Vec<Level>,
    /// The level the keys act on.
    active: usize,
    pending: Option<Pending>,
    monitor: Monitor,
    serial: u32,
}

impl Stack {
    /// The root menu near `at`, kept inside the work area of `monitor`.
    pub fn new(items: &[Item], at: POINT, monitor: Monitor) -> Self {
        let (cells, size) = layout(items, monitor.dpi);
        Self {
            levels: vec![Level {
                cells,
                hot: None,
                origin: monitor.keep_inside(at, size),
                size,
                opener: 0,
                serial: 0,
            }],
            active: 0,
            pending: None,
            monitor,
            serial: 0,
        }
    }

    pub fn dpi(&self) -> u32 {
        self.monitor.dpi
    }

    /// The deepest level under `at`: sub-menus lie over their parents.
    fn level_at(&self, at: POINT) -> Option<usize> {
        self.levels.iter().rposition(|level| level.contains(at))
    }

    pub fn contains(&self, at: POINT) -> bool {
        self.level_at(at).is_some()
    }

    /// What the levels show, to know whether to repaint.
    pub fn shown(&self) -> Vec<(u32, Option<usize>)> {
        self.levels.iter().map(|l| (l.serial, l.hot)).collect()
    }

    /// The id of the lit row, `None` for none and for a sub-menu's row.
    pub fn hovered_id(&self) -> Option<u32> {
        let level = self.levels.get(self.active)?;
        let cell = &level.cells[level.hot?];
        cell.sub.is_none().then_some(cell.id)
    }

    pub fn pointer_moved(&mut self, at: POINT, now: Instant) {
        let Some(depth) = self.level_at(at) else {
            let deepest = self.levels.len() - 1;
            self.levels[deepest].hot = None;
            self.pending = None;
            return;
        };
        let level = &self.levels[depth];
        let target = level.cell_at(at).filter(|&i| usable(&level.cells[i]));
        // The way to this level stays lit, whatever was crossed to get here.
        for parent in 0..depth {
            self.levels[parent].hot = Some(self.levels[parent + 1].opener);
        }
        self.active = depth;
        self.levels[depth].hot = target;

        let child = self.levels.get(depth + 1).map(|l| l.opener);
        let wanted = if child.is_some() && child == target {
            // Back on the opener: its sub-menu stays, what that one had open
            // does not.
            if self.levels.len() == depth + 2 {
                self.levels[depth + 1].hot = None;
                None
            } else {
                Some((depth + 1, None))
            }
        } else if child.is_some() || self.levels[depth].opens(target) {
            Some((depth, target))
        } else {
            None
        };
        self.pending = wanted.map(|(level, cell)| match self.pending {
            // Moving inside the same row does not start the wait again.
            Some(p) if p.level == level && p.cell == cell => p,
            _ => Pending {
                level,
                cell,
                due: now + SUBMENU_DELAY,
            },
        });
    }

    /// Opens or closes what the pointer has been waiting on.
    pub fn tick(&mut self, now: Instant) {
        let Some(pending) = self.pending.filter(|p| now >= p.due) else {
            return;
        };
        self.pending = None;
        self.levels.truncate(pending.level + 1);
        if self.levels[pending.level].opens(pending.cell)
            && self.levels[pending.level].hot == pending.cell
            && let Some(cell) = pending.cell
        {
            self.open(pending.level, cell);
        }
    }

    /// A button released at `at`.
    pub fn click(&mut self, at: POINT) -> Option<Close> {
        let depth = self.level_at(at)?;
        let index = self.levels[depth].cell_at(at)?;
        let cell = &self.levels[depth].cells[index];
        if !usable(cell) {
            return None;
        }
        if cell.sub.is_none() {
            return Some(Close::Chose(cell.id));
        }
        self.pending = None;
        self.levels[depth].hot = Some(index);
        let open = self.levels.get(depth + 1).map(|l| l.opener);
        if open != Some(index) {
            self.levels.truncate(depth + 1);
            self.open(depth, index);
        }
        None
    }

    pub fn key(&mut self, key: u16) -> Option<Close> {
        self.pending = None;
        self.active = self.active.min(self.levels.len() - 1);
        let active = self.active;
        let hot = self.levels[active].hot;
        match key {
            k if k == VK_ESCAPE.0 => {
                if self.levels.len() == 1 {
                    return Some(Close::Dismissed("Esc"));
                }
                self.close_from(self.levels.len() - 1);
            }
            k if k == VK_DOWN.0 || k == VK_TAB.0 => self.step(true, hot),
            k if k == VK_UP.0 => self.step(false, hot),
            k if k == VK_HOME.0 => self.step(true, None),
            k if k == VK_END.0 => self.step(false, None),
            k if k == VK_LEFT.0 => match step_horizontal(&self.levels[active].cells, hot, false) {
                Some(next) => self.levels[active].hot = Some(next),
                None if active > 0 => self.close_from(active),
                None => {}
            },
            k if k == VK_RIGHT.0 => {
                if let Some(next) = step_horizontal(&self.levels[active].cells, hot, true) {
                    self.levels[active].hot = Some(next);
                } else if self.levels[active].opens(hot) {
                    self.enter(active, hot?);
                } else if self.chevron(active, hot) {
                    // An entry that leads elsewhere, the caller's to open.
                    return self.activate(active, hot?);
                }
            }
            k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                if self.levels[active].opens(hot) {
                    self.enter(active, hot?);
                } else {
                    return self.activate(active, hot?);
                }
            }
            _ => {}
        }
        None
    }

    fn activate(&self, depth: usize, index: usize) -> Option<Close> {
        let cell = &self.levels[depth].cells[index];
        usable(cell).then_some(Close::Chose(cell.id))
    }

    fn chevron(&self, depth: usize, cell: Option<usize>) -> bool {
        cell.is_some_and(|i| {
            matches!(
                self.levels[depth].cells[i].kind,
                Kind::Entry { chevron: true, .. }
            )
        })
    }

    /// A vertical key: it moves in the active level and closes what is open
    /// beyond it.
    fn step(&mut self, down: bool, from: Option<usize>) {
        self.levels.truncate(self.active + 1);
        let level = &mut self.levels[self.active];
        level.hot = step_vertical(&level.cells, from, down);
    }

    /// Opens the sub-menu of cell `index` and puts the keys on its first row.
    fn enter(&mut self, depth: usize, index: usize) {
        self.levels.truncate(depth + 1);
        self.open(depth, index);
        self.active = depth + 1;
        self.step(true, None);
    }

    /// Closes level `depth` and those beyond it; the keys go back to the one
    /// before, on the row that had opened it.
    fn close_from(&mut self, depth: usize) {
        let opener = self.levels[depth].opener;
        self.levels.truncate(depth);
        self.levels[depth - 1].hot = Some(opener);
        self.active = depth - 1;
    }

    /// Adds the sub-menu of cell `index`, beside the last level `depth`.
    fn open(&mut self, depth: usize, index: usize) {
        let dpi = self.monitor.dpi;
        let parent = &self.levels[depth];
        let Some(items) = &parent.cells[index].sub else {
            return;
        };
        let (cells, size) = layout(items, dpi);
        let overlap = scale(OVERLAP, dpi);
        let right = parent.origin.x + parent.size.0 - overlap;
        // On the other side when the screen ends first.
        let x = if right + size.0 <= self.monitor.work_area.right {
            right
        } else {
            parent.origin.x - size.0 + overlap
        };
        // The first row level with the one that opened it.
        let y = parent.origin.y + parent.cells[index].rect.top - scale(PAD, dpi);
        let origin = self.monitor.keep_inside(POINT { x, y }, size);
        self.serial += 1;
        self.levels.push(Level {
            cells,
            hot: None,
            origin,
            size,
            opener: index,
            serial: self.serial,
        });
    }
}

pub(super) fn layout(items: &[Item], dpi: u32) -> (Vec<Cell>, (i32, i32)) {
    let width = scale(WIDTH, dpi);
    let pad = scale(PAD, dpi);
    let mut cells = Vec::new();
    let mut y = pad;
    let row_of = |y: i32, height: i32| RECT {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + height,
    };
    for (row, item) in items.iter().enumerate() {
        match item {
            Item::Icons(buttons) => {
                let height = scale(ICON_ROW, dpi);
                let each = ((width - 2 * pad) / buttons.len().max(1) as i32).min(scale(56, dpi));
                for (n, button) in buttons.iter().enumerate() {
                    let left = pad + n as i32 * each;
                    let rect = RECT {
                        left,
                        top: y,
                        right: left + each,
                        bottom: y + height,
                    };
                    let kind = Kind::Button {
                        glyph: button.glyph,
                    };
                    cells.push(Cell::new(rect, row, kind).chosen_by(button.id, button.enabled));
                }
                y += height;
            }
            Item::Entry(entry) => {
                let height = scale(ENTRY, dpi);
                let kind = Kind::Entry {
                    label: entry.label.clone(),
                    hint: entry.hint.clone(),
                    glyph: entry.glyph,
                    chevron: entry.chevron,
                };
                cells.push(
                    Cell::new(row_of(y, height), row, kind).chosen_by(entry.id, entry.enabled),
                );
                y += height;
            }
            Item::Submenu(submenu) => {
                let height = scale(ENTRY, dpi);
                let kind = Kind::Entry {
                    label: submenu.label.clone(),
                    hint: String::new(),
                    glyph: submenu.glyph,
                    chevron: true,
                };
                let mut cell = Cell::new(row_of(y, height), row, kind).chosen_by(0, true);
                cell.sub = Some(submenu.items.clone());
                cells.push(cell);
                y += height;
            }
            Item::Separator => {
                let height = scale(SEPARATOR, dpi);
                cells.push(Cell::new(row_of(y, height), row, Kind::Separator));
                y += height;
            }
        }
    }
    (cells, (width, y + pad))
}

fn usable(cell: &Cell) -> bool {
    cell.selectable && cell.enabled
}

fn centre(cell: &Cell) -> i32 {
    (cell.rect.left + cell.rect.right) / 2
}

/// The cell a vertical key goes to: in the next (previous) row that has a
/// usable cell, the one nearest in x; wraps around.
fn step_vertical(cells: &[Cell], current: Option<usize>, down: bool) -> Option<usize> {
    let rows: Vec<usize> = {
        let mut rows: Vec<usize> = cells.iter().filter(|c| usable(c)).map(|c| c.row).collect();
        rows.dedup();
        rows
    };
    let first = rows.first().copied()?;
    let last = rows.last().copied()?;
    let (target, x) = match current {
        None => (if down { first } else { last }, None),
        Some(current) => {
            let row = cells[current].row;
            let next = if down {
                rows.iter().copied().find(|&r| r > row).unwrap_or(first)
            } else {
                rows.iter()
                    .rev()
                    .copied()
                    .find(|&r| r < row)
                    .unwrap_or(last)
            };
            (next, Some(centre(&cells[current])))
        }
    };
    cells
        .iter()
        .enumerate()
        .filter(|(_, c)| usable(c) && c.row == target)
        .min_by_key(|(_, c)| x.map_or(0, |x| (centre(c) - x).abs()))
        .map(|(index, _)| index)
}

/// Next (previous) usable cell in the same row, no wrap.
fn step_horizontal(cells: &[Cell], current: Option<usize>, right: bool) -> Option<usize> {
    let current = current?;
    let row = cells[current].row;
    let candidates = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| usable(c) && c.row == row);
    if right {
        candidates.map(|(i, _)| i).find(|&i| i > current)
    } else {
        candidates.map(|(i, _)| i).rev().find(|&i| i < current)
    }
}

#[cfg(test)]
mod tests;
