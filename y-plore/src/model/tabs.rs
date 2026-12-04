//! The tabs of one window: the list, which one is shown, and the ones that
//! were closed (to be reopened). No window handle, no disk: unit tested.
//!
//! Each tab is a [`Tab`] (location, history, sort) plus what the list showed
//! when the tab was left ([`ViewMemory`]: the selection and the place in the
//! list). A tab in the background keeps only that: its listing is dropped and
//! the folder is read again when the tab is shown, so a tab costs a few
//! hundred bytes, not a folder's entries.

use super::Tab;
use super::display::Display;
use crate::listing::SortKey;
use crate::tree::{Branch, TabTree};

/// What the list looked like when the tab was left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewMemory {
    /// The names of the selected items (not paths: the folder is the tab's).
    pub selected: Vec<String>,
    /// The row at the top of the list; `None`: wherever shows the first
    /// selected item (a tab opened on a file's folder, the file selected).
    pub top: Option<usize>,
    /// The text the list was filtered on (type-to-filter, D9): the tab keeps
    /// it while another is shown. Not written to the state file nor carried
    /// to another window: a restart or a move starts without a filter.
    pub filter: String,
}

/// One tab and what it remembers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Never reused in the window: what a tab is told apart by while the
    /// list changes under it (dragging, closing).
    pub id: u64,
    pub tab: Tab,
    pub memory: ViewMemory,
    /// The folders open in the sidebar's tree while the tab is shown.
    pub tree: TabTree,
    /// Pinned tabs are the first ones, small, and not closed by accident.
    pub pinned: bool,
}

/// What closing a tab leaves.
#[derive(Debug, PartialEq, Eq)]
pub enum Closed {
    /// It was the only tab: the window closes.
    Window,
    /// Closed; this tab is the one shown now (it may be the same as before).
    Tab(usize),
    /// It is pinned: nothing was closed.
    Pinned,
}

/// How many closed tabs are kept for Ctrl+Shift+T.
const KEEP_CLOSED: usize = 20;

#[derive(Debug)]
pub struct TabSet {
    entries: Vec<Entry>,
    active: usize,
    next_id: u64,
    /// Closed tabs, the latest last, with the place they had.
    closed: Vec<(Entry, usize)>,
}

impl TabSet {
    pub fn new(tab: Tab) -> Self {
        let mut set = Self {
            entries: Vec::new(),
            active: 0,
            next_id: 1,
            closed: Vec::new(),
        };
        let entry = set.entry_for(tab);
        set.entries.push(entry);
        set
    }

    fn entry_for(&mut self, tab: Tab) -> Entry {
        let id = self.next_id;
        self.next_id += 1;
        Entry {
            id,
            tab,
            memory: ViewMemory::default(),
            tree: TabTree::default(),
            pinned: false,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active(&self) -> &Tab {
        &self.entries[self.active].tab
    }

    pub fn active_mut(&mut self) -> &mut Tab {
        &mut self.entries[self.active].tab
    }

    pub fn memory_mut(&mut self, index: usize) -> Option<&mut ViewMemory> {
        self.entries.get_mut(index).map(|e| &mut e.memory)
    }

    /// Tab `id` (if it is still there) has this open in the folder tree.
    pub fn set_tree(&mut self, id: u64, tree: &TabTree) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id)
            && entry.tree != *tree
        {
            entry.tree = tree.clone();
        }
    }

    /// The folder `gone` is not there any more: no tab has it open in the
    /// folder tree.
    pub fn forget_open(&mut self, gone: &str) {
        for entry in &mut self.entries {
            entry.tree.drop_gone(gone);
        }
    }

    /// How many tabs are pinned. They are always the first ones.
    pub fn pinned_count(&self) -> usize {
        self.entries.iter().take_while(|e| e.pinned).count()
    }

    fn index_of(&self, id: u64) -> usize {
        self.entries.iter().position(|e| e.id == id).unwrap_or(0)
    }

    /// Adds `tab` right after the active one (as browsers do, but never among
    /// the pinned tabs) and returns its index. With `activate` it becomes the
    /// active tab.
    pub fn open(&mut self, tab: Tab, activate: bool) -> usize {
        let entry = self.entry_for(tab);
        let at = (self.active + 1).max(self.pinned_count());
        self.entries.insert(at, entry);
        if activate {
            self.active = at;
        } else if at <= self.active {
            self.active += 1;
        }
        at
    }

    /// Adds `tab` after all the others and makes it the active one: a new tab
    /// (`Ctrl+T`, the `+`), which is not opened *from* the current one (user,
    /// 2026-12-02: next to it "feels weird"; a folder opened in a new tab
    /// still goes next to its tab, [`open`](Self::open)).
    pub fn open_last(&mut self, tab: Tab) -> usize {
        let entry = self.entry_for(tab);
        self.entries.push(entry);
        self.active = self.entries.len() - 1;
        self.active
    }

    /// Closes tab `index`. The tab to the right takes its place as the
    /// active one, else the one to the left. A pinned tab is not closed.
    pub fn close(&mut self, index: usize) -> Closed {
        if index >= self.entries.len() {
            return Closed::Tab(self.active);
        }
        if self.entries[index].pinned {
            return Closed::Pinned;
        }
        if self.entries.len() == 1 {
            return Closed::Window;
        }
        let entry = self.entries.remove(index);
        self.remember_closed(entry, index);
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.active = index.min(self.entries.len() - 1);
        }
        Closed::Tab(self.active)
    }

    /// The id of the active tab: what tells that another one took over.
    pub fn active_id(&self) -> u64 {
        self.entries[self.active].id
    }

    /// Closes every tab but `index` and the pinned ones; `index` becomes the
    /// active one. The closed ones can be reopened, the latest of them first.
    pub fn close_others(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        let keep = self.entries[index].id;
        let mut kept = Vec::new();
        let mut gone = Vec::new();
        for (place, entry) in std::mem::take(&mut self.entries).into_iter().enumerate() {
            if entry.pinned || place == index {
                kept.push(entry);
            } else {
                gone.push((entry, place));
            }
        }
        self.entries = kept;
        for (entry, place) in gone {
            self.remember_closed(entry, place);
        }
        self.active = self.index_of(keep);
    }

    /// Closes the tabs to the right of `index`, except pinned ones. The
    /// active one is `index` if it was among those closed.
    pub fn close_right(&mut self, index: usize) {
        if index + 1 >= self.entries.len() {
            return;
        }
        let keep = self.entries[index].id;
        let active = self.active_id();
        let mut kept = Vec::new();
        let mut gone = Vec::new();
        for (place, entry) in std::mem::take(&mut self.entries).into_iter().enumerate() {
            if place <= index || entry.pinned {
                kept.push(entry);
            } else {
                gone.push((entry, place));
            }
        }
        self.entries = kept;
        let active_gone = gone.iter().any(|(entry, _)| entry.id == active);
        for (entry, place) in gone {
            self.remember_closed(entry, place);
        }
        self.active = self.index_of(if active_gone { keep } else { active });
    }

    fn remember_closed(&mut self, entry: Entry, place: usize) {
        self.closed.push((entry, place));
        if self.closed.len() > KEEP_CLOSED {
            self.closed.remove(0);
        }
    }

    /// A copy of tab `index` (history and what it remembers too, not pinned)
    /// right after it, which becomes the active one; its index.
    pub fn duplicate(&mut self, index: usize) -> Option<usize> {
        let source = self.entries.get(index)?.clone();
        let mut copy = self.entry_for(source.tab.clone());
        copy.memory = source.memory;
        copy.tree = source.tree;
        let at = (index + 1).max(self.pinned_count());
        self.entries.insert(at, copy);
        self.active = at;
        Some(at)
    }

    /// Moves tab `from` to place `to` (what dragging a tab does). It stays
    /// within its group: a pinned tab among the pinned ones, another among
    /// the others. `false` if nothing moved.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        let count = self.entries.len();
        if from >= count || to >= count || from == to {
            return false;
        }
        if self.entries[from].pinned != self.entries[to].pinned {
            return false;
        }
        let active = self.active_id();
        let entry = self.entries.remove(from);
        self.entries.insert(to, entry);
        self.active = self.index_of(active);
        true
    }

    /// A copy of tab `source` (history and what it remembers too, not
    /// pinned) at `at`, moved into the group it belongs to; what Ctrl held
    /// while dropping a dragged tab in the strip leaves where it was grabbed.
    /// The active tab stays the same one. Its index.
    pub fn insert_copy(&mut self, source: usize, at: usize) -> Option<usize> {
        let original = self.entries.get(source)?.clone();
        let active = self.active_id();
        let mut copy = self.entry_for(original.tab.clone());
        copy.memory = original.memory;
        copy.tree = original.tree;
        copy.pinned = original.pinned;
        let pinned = self.pinned_count();
        let at = if copy.pinned {
            at.min(pinned)
        } else {
            at.clamp(pinned, self.entries.len())
        };
        self.entries.insert(at, copy);
        self.active = self.index_of(active);
        Some(at)
    }

    /// Pins tab `index`: it moves to the end of the pinned group. Its new
    /// index, or `None` if it was pinned already.
    pub fn pin(&mut self, index: usize) -> Option<usize> {
        if self.entries.get(index)?.pinned {
            return None;
        }
        let active = self.active_id();
        let place = self.pinned_count();
        let mut entry = self.entries.remove(index);
        entry.pinned = true;
        self.entries.insert(place, entry);
        self.active = self.index_of(active);
        Some(place)
    }

    /// Unpins tab `index`: it becomes the first of the others. Its new index,
    /// or `None` if it was not pinned.
    pub fn unpin(&mut self, index: usize) -> Option<usize> {
        if !self.entries.get(index)?.pinned {
            return None;
        }
        let active = self.active_id();
        let mut entry = self.entries.remove(index);
        entry.pinned = false;
        let place = self.pinned_count();
        self.entries.insert(place, entry);
        self.active = self.index_of(active);
        Some(place)
    }

    /// Takes tab `index` out of the window (it goes to another one: it is
    /// not remembered as closed). The active tab is kept, or, if it was the
    /// one taken, its right neighbour, else its left one. `None` for the only
    /// tab: its window goes, or moves, instead.
    pub fn take(&mut self, index: usize) -> Option<Entry> {
        if index >= self.entries.len() || self.entries.len() == 1 {
            return None;
        }
        let entry = self.entries.remove(index);
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.active = index.min(self.entries.len() - 1);
        }
        Some(entry)
    }

    /// A tab come from another window, put at `at` (moved into its group:
    /// a pinned tab among the pinned ones, another after them); it becomes
    /// the active one. It gets an id of this window. Its index.
    pub fn adopt(&mut self, mut entry: Entry, at: usize) -> usize {
        entry.id = self.next_id;
        self.next_id += 1;
        let pinned = self.pinned_count();
        let at = if entry.pinned {
            at.min(pinned)
        } else {
            at.clamp(pinned, self.entries.len())
        };
        self.entries.insert(at, entry);
        self.active = at;
        at
    }

    /// The tabs of a new window, made of one tab come from another window.
    pub fn from_entry(entry: Entry) -> Self {
        let mut set = Self::new(entry.tab.clone());
        set.entries.clear();
        set.adopt(entry, 0);
        set
    }

    /// The tabs of a window brought back by session restore: `entries` in
    /// their order (pinned ones first: one put after an unpinned tab is
    /// unpinned), `active` shown (the first if out of range). `None` without
    /// a tab.
    pub fn restored(entries: Vec<Entry>, active: usize) -> Option<Self> {
        let first = entries.first()?.tab.clone();
        let mut set = Self::new(first);
        set.entries.clear();
        set.next_id = 1;
        let mut pinned_run = true;
        for mut entry in entries {
            pinned_run &= entry.pinned;
            entry.pinned = pinned_run;
            entry.id = set.next_id;
            set.next_id += 1;
            set.entries.push(entry);
        }
        set.active = if active < set.entries.len() {
            active
        } else {
            0
        };
        Some(set)
    }

    /// Brings back the tab closed last, where it was (but not among the
    /// pinned tabs); it becomes active.
    pub fn reopen(&mut self) -> Option<usize> {
        self.reopen_closed(0)
    }

    /// The closed tabs, the latest first (the menu's "Recently closed").
    pub fn closed_tabs(&self) -> impl Iterator<Item = &Entry> {
        self.closed.iter().rev().map(|(entry, _)| entry)
    }

    /// Brings back closed tab `nth` ([`closed_tabs`](Self::closed_tabs)'s
    /// order), as [`reopen`](Self::reopen) does the latest.
    pub fn reopen_closed(&mut self, nth: usize) -> Option<usize> {
        let index = self.closed.len().checked_sub(nth + 1)?;
        let (entry, at) = self.closed.remove(index);
        let at = at.min(self.entries.len()).max(self.pinned_count());
        self.entries.insert(at, entry);
        self.active = at;
        Some(at)
    }

    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Shows tab `index`; whether it changed.
    pub fn activate(&mut self, index: usize) -> bool {
        if index >= self.entries.len() || index == self.active {
            return false;
        }
        self.active = index;
        true
    }

    /// The next tab, wrapping round (Ctrl+Tab); `back` for the previous.
    pub fn step(&mut self, back: bool) -> bool {
        let count = self.entries.len();
        if count < 2 {
            return false;
        }
        self.active = if back {
            (self.active + count - 1) % count
        } else {
            (self.active + 1) % count
        };
        true
    }

    /// Ctrl+1 to Ctrl+8 are the first eight tabs, Ctrl+9 the last (as in
    /// browsers); `number` counts from 1.
    pub fn activate_number(&mut self, number: usize) -> bool {
        let index = if number >= 9 {
            self.entries.len().saturating_sub(1)
        } else {
            number.saturating_sub(1)
        };
        self.activate(index)
    }
}

/// The text of each tab for these folders: the folder's name, and when two
/// tabs show different folders with the same name, the name of the parent
/// too (`src · y-snap`, `src · y-pop`). Tabs on the very same folder keep the
/// same plain text.
pub fn display_titles(places: &[String]) -> Vec<String> {
    let names: Vec<String> = places.iter().map(|p| super::title(p)).collect();
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let clashes = places.iter().enumerate().any(|(other, place)| {
                other != index
                    && names[other].eq_ignore_ascii_case(name)
                    && !place.eq_ignore_ascii_case(&places[index])
            });
            let parent = super::parent(&places[index]).map(|p| super::title(&p));
            match (clashes, parent) {
                (true, Some(parent)) => format!("{name} · {parent}"),
                _ => name.clone(),
            }
        })
        .collect()
}

/// The tabs that items dropped on the empty part of the strip open, in their
/// order: a folder in a tab of its own; files in a tab on their folder with
/// them selected (one tab per folder, whatever the number of its files).
/// `items` are (path, is a folder); the ids are for the window to give.
pub fn tabs_for_drop(items: &[(String, bool)]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    // For each folder of files: the index of its tab in `out`.
    let mut by_folder: Vec<(String, usize)> = Vec::new();
    let new_entry = |location: &str| Entry {
        id: 0,
        tab: Tab::new(location),
        memory: ViewMemory::default(),
        tree: TabTree::default(),
        pinned: false,
    };
    for (path, is_dir) in items {
        if *is_dir {
            out.push(new_entry(path));
            continue;
        }
        let Some(folder) = super::parent(path) else {
            continue;
        };
        let name = super::title(path);
        let slot = match by_folder
            .iter()
            .find(|(f, _)| f.eq_ignore_ascii_case(&folder))
        {
            Some(&(_, slot)) => slot,
            None => {
                out.push(new_entry(&folder));
                by_folder.push((folder, out.len() - 1));
                out.len() - 1
            }
        };
        out[slot].memory.selected.push(name);
    }
    out
}

/// The first line of tabs carried between windows (the version may change
/// between builds: a window of an older build ignores what it cannot read).
const CARRY_HEADER: &str = "y-plore tabs 1";

fn sort_name(key: SortKey) -> &'static str {
    match key {
        SortKey::Name => "name",
        SortKey::Modified => "modified",
        SortKey::Size => "size",
        SortKey::Git => "git",
    }
}

fn sort_key(name: &str) -> Option<SortKey> {
    match name {
        "name" => Some(SortKey::Name),
        "modified" => Some(SortKey::Modified),
        "size" => Some(SortKey::Size),
        "git" => Some(SortKey::Git),
        _ => None,
    }
}

/// Tabs as one window hands them to another (a tab dragged onto another
/// window's strip, possibly of another process: `WM_COPYDATA`), with the
/// screen x where they were dropped. Plain lines, `key value`: a path or a
/// file name cannot hold a line break. Each tab is [`write_entry`]'s lines,
/// which the state file uses too.
pub fn encode(drop_x: i32, entries: &[Entry]) -> String {
    let mut out = format!("{CARRY_HEADER}\nx {drop_x}\n");
    for entry in entries {
        write_entry(&mut out, entry);
    }
    out
}

/// One tab as lines: `tab`, what it holds, and its folder (`at`) last.
pub fn write_entry(out: &mut String, entry: &Entry) {
    let tab = &entry.tab;
    out.push_str("tab\n");
    if entry.pinned {
        out.push_str("pinned\n");
    }
    for step in tab.back_steps() {
        out.push_str(&format!("back {step}\n"));
    }
    for step in tab.forward_steps() {
        out.push_str(&format!("forward {step}\n"));
    }
    let (key, descending) = tab.sort();
    out.push_str(&format!(
        "sort {} {}\n",
        sort_name(key),
        if descending { "desc" } else { "asc" }
    ));
    out.push_str(&format!("display {}\n", tab.display().words()));
    for name in &entry.memory.selected {
        out.push_str(&format!("selected {name}\n"));
    }
    if let Some(top) = entry.memory.top {
        out.push_str(&format!("top {top}\n"));
    }
    for branch in &entry.tree.open {
        out.push_str(&format!("open {}\t{}\n", branch.root, branch.path));
    }
    // Last: it closes the tab.
    out.push_str(&format!("at {}\n", tab.location()));
}

/// What one line read by an [`EntryReader`] was.
#[derive(Debug)]
pub enum TabLine {
    /// Not a tab's line: the caller's own, or unknown.
    Other,
    /// A line of the tab being read.
    Read,
    /// The tab's last line: the tab (its id is for the window that adopts it
    /// to give). Boxed: a tab is large beside the other answers.
    Done(Box<Entry>),
}

/// Reads [`write_entry`]'s lines one at a time, so that tabs can sit inside
/// another format (the carried text, the state file).
#[derive(Default)]
pub struct EntryReader {
    pinned: bool,
    back: Vec<String>,
    forward: Vec<String>,
    sort: Option<(SortKey, bool)>,
    display: Display,
    memory: ViewMemory,
    tree: TabTree,
}

impl EntryReader {
    /// One line, split as `key value`.
    pub fn line(&mut self, key: &str, value: &str) -> TabLine {
        match key {
            "tab" => *self = Self::default(),
            "pinned" => self.pinned = true,
            "back" => self.back.push(value.to_string()),
            "forward" => self.forward.push(value.to_string()),
            "sort" => {
                let (name, order) = value.split_once(' ').unwrap_or((value, "asc"));
                if let Some(key) = sort_key(name) {
                    self.sort = Some((key, order == "desc"));
                }
            }
            "display" => self.display = Display::from_words(value),
            "selected" => self.memory.selected.push(value.to_string()),
            "top" => self.memory.top = value.parse().ok(),
            "open" => {
                if let Some((root, path)) = value.split_once('\t') {
                    self.tree.open.push(Branch {
                        root: root.to_string(),
                        path: path.to_string(),
                    });
                }
            }
            "at" if !value.is_empty() => {
                let read = std::mem::take(self);
                return TabLine::Done(Box::new(Entry {
                    id: 0,
                    tab: Tab::with_history(
                        value,
                        read.back,
                        read.forward,
                        read.sort.unwrap_or((SortKey::Name, false)),
                    )
                    .with_display(read.display),
                    memory: read.memory,
                    tree: read.tree,
                    pinned: read.pinned,
                }));
            }
            _ => return TabLine::Other,
        }
        TabLine::Read
    }
}

/// What [`encode`] wrote: the drop's screen x and the tabs (their ids are
/// for the window that adopts them to give). `None` if it is not ours, or
/// has no tab; lines it does not know are skipped.
pub fn decode(text: &str) -> Option<(i32, Vec<Entry>)> {
    let mut lines = text.lines();
    if lines.next()? != CARRY_HEADER {
        return None;
    }
    let drop_x = lines.next()?.strip_prefix("x ")?.parse().ok()?;
    let mut entries = Vec::new();
    let mut reader = EntryReader::default();
    for line in lines {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if let TabLine::Done(entry) = reader.line(key, value) {
            entries.push(*entry);
        }
    }
    (!entries.is_empty()).then_some((drop_x, entries))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_new_tab_goes_last_and_a_folder_opened_in_a_tab_next_to_its_own() {
        let mut tabs = TabSet::new(Tab::new(r"C:\a"));
        tabs.open(Tab::new(r"C:\b"), false);
        tabs.open(Tab::new(r"C:\c"), false);
        // a, c, b: each opened next to the active one, a.
        assert_eq!(tabs.active_index(), 0);
        let at = tabs.open_last(Tab::new(r"C:\new"));
        assert_eq!(at, 3);
        assert_eq!(tabs.active_index(), 3);
        assert_eq!(tabs.active().location(), r"C:\new");
    }

    use super::*;

    fn set(names: &[&str]) -> TabSet {
        let mut tabs = TabSet::new(Tab::new(names[0]));
        for name in &names[1..] {
            let at = tabs.len() - 1;
            tabs.activate(at);
            tabs.open(Tab::new(name), true);
        }
        tabs
    }

    fn places(tabs: &TabSet) -> Vec<String> {
        tabs.entries()
            .iter()
            .map(|e| e.tab.location().to_string())
            .collect()
    }

    #[test]
    fn a_new_tab_opens_after_the_active_one_and_may_take_over() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(0);
        let at = tabs.open(Tab::new(r"C:\x"), false);
        assert_eq!(at, 1);
        assert_eq!(tabs.active_index(), 0, "opened in the background");
        assert_eq!(places(&tabs), [r"C:\a", r"C:\x", r"C:\b", r"C:\c"]);
        tabs.open(Tab::new(r"C:\y"), true);
        assert_eq!(tabs.active_index(), 1);
        assert_eq!(tabs.active().location(), r"C:\y");
    }

    #[test]
    fn closing_the_active_tab_shows_its_right_neighbour_else_the_left() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(1);
        assert_eq!(tabs.close(1), Closed::Tab(1));
        assert_eq!(tabs.active().location(), r"C:\c");
        assert_eq!(tabs.close(1), Closed::Tab(0), "the last one: the left");
        assert_eq!(tabs.active().location(), r"C:\a");
    }

    #[test]
    fn closing_another_tab_keeps_the_active_one() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(2);
        assert_eq!(tabs.close(0), Closed::Tab(1));
        assert_eq!(tabs.active().location(), r"C:\c");
        assert_eq!(tabs.close(0), Closed::Tab(0));
        assert_eq!(tabs.active().location(), r"C:\c");
    }

    #[test]
    fn the_last_tab_closes_the_window() {
        let mut tabs = set(&[r"C:\a"]);
        assert_eq!(tabs.close(0), Closed::Window);
        assert_eq!(tabs.len(), 1, "nothing was removed: the window goes");
    }

    #[test]
    fn a_closed_tab_comes_back_where_it_was_with_what_it_remembered() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.memory_mut(1).unwrap().selected = vec!["file.txt".into()];
        tabs.close(1);
        assert!(tabs.can_reopen());
        assert_eq!(tabs.reopen(), Some(1));
        assert_eq!(tabs.active().location(), r"C:\b");
        assert_eq!(tabs.entries()[1].memory.selected, ["file.txt"]);
        assert!(!tabs.can_reopen());
        assert_eq!(tabs.reopen(), None);
    }

    #[test]
    fn only_the_latest_closed_tabs_are_kept() {
        let mut tabs = set(&[r"C:\a"]);
        for n in 0..KEEP_CLOSED + 5 {
            tabs.open(Tab::new(&format!(r"C:\t{n}")), true);
            tabs.close(tabs.active_index());
        }
        let mut count = 0;
        while tabs.reopen().is_some() {
            count += 1;
        }
        assert_eq!(count, KEEP_CLOSED);
    }

    #[test]
    fn ctrl_tab_wraps_and_numbers_pick_a_tab() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(0);
        assert!(tabs.step(true));
        assert_eq!(tabs.active_index(), 2, "back from the first wraps");
        assert!(tabs.step(false));
        assert_eq!(tabs.active_index(), 0);
        assert!(tabs.activate_number(2));
        assert_eq!(tabs.active_index(), 1);
        assert!(tabs.activate_number(9), "Ctrl+9 is the last");
        assert_eq!(tabs.active_index(), 2);
        assert!(!tabs.activate_number(3), "already there");
        assert!(!set(&[r"C:\a"]).step(false), "one tab: nowhere to go");
    }

    #[test]
    fn ids_are_never_reused() {
        let mut tabs = set(&[r"C:\a", r"C:\b"]);
        let first = tabs.entries()[1].id;
        tabs.close(1);
        tabs.open(Tab::new(r"C:\c"), true);
        assert_ne!(tabs.entries()[1].id, first);
    }

    #[test]
    fn two_folders_with_the_same_name_show_their_parent() {
        let places: Vec<String> = [r"C:\Dev\y-snap\src", r"C:\Dev\y-pop\src", r"C:\Dev\docs"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            display_titles(&places),
            ["src · y-snap", "src · y-pop", "docs"]
        );
    }

    #[test]
    fn tabs_on_the_same_folder_keep_the_plain_name() {
        let places: Vec<String> = [r"C:\Dev\src", r"c:\dev\SRC"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(display_titles(&places), ["src", "SRC"]);
    }

    #[test]
    fn a_root_has_no_parent_to_show() {
        let places: Vec<String> = [r"C:\", r"D:\"].iter().map(|s| s.to_string()).collect();
        assert_eq!(display_titles(&places), [r"C:\", r"D:\"]);
    }

    #[test]
    fn closing_the_others_keeps_one_which_becomes_active() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
        tabs.activate(0);
        tabs.close_others(2);
        assert_eq!(places(&tabs), [r"C:\c"]);
        assert_eq!(tabs.active_index(), 0);
        assert_eq!(tabs.active().location(), r"C:\c");
        // The last one closed comes back first, as near its place as there is room.
        assert_eq!(tabs.reopen(), Some(1));
        assert_eq!(tabs.active().location(), r"C:\d");
    }

    #[test]
    fn a_lone_tab_has_no_others_to_close() {
        let mut tabs = set(&[r"C:\a"]);
        tabs.close_others(0);
        assert_eq!(tabs.len(), 1);
        assert!(!tabs.can_reopen());
    }

    #[test]
    fn closing_to_the_right_leaves_the_tabs_up_to_the_chosen_one() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
        tabs.activate(3);
        tabs.close_right(1);
        assert_eq!(places(&tabs), [r"C:\a", r"C:\b"]);
        assert_eq!(tabs.active_index(), 1, "the active one was closed");
        tabs.close_right(1);
        assert_eq!(tabs.len(), 2, "nothing to the right");
        assert_eq!(tabs.reopen(), Some(2));
    }

    #[test]
    fn closing_to_the_right_keeps_an_active_tab_on_the_left() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(0);
        tabs.close_right(0);
        assert_eq!(tabs.active_index(), 0);
        assert_eq!(tabs.active_id(), tabs.entries()[0].id);
    }

    #[test]
    fn a_duplicate_has_the_history_and_memory_and_takes_over() {
        let mut tabs = set(&[r"C:\a", r"C:\b"]);
        tabs.activate(0);
        tabs.active_mut().go_to(r"C:\a\x");
        tabs.memory_mut(0).unwrap().selected = vec!["f".into()];
        let original = tabs.entries()[0].id;
        assert_eq!(tabs.duplicate(0), Some(1));
        assert_eq!(tabs.active_index(), 1);
        assert_ne!(tabs.active_id(), original);
        assert_eq!(tabs.active().location(), r"C:\a\x");
        assert!(tabs.active().can_go_back(), "the history came with it");
        assert_eq!(tabs.entries()[1].memory.selected, ["f"]);
        assert_eq!(tabs.entries()[2].tab.location(), r"C:\b");
        assert_eq!(tabs.duplicate(9), None);
    }

    #[test]
    fn a_pinned_tab_moves_to_the_end_of_the_pinned_group() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
        tabs.activate(3);
        assert_eq!(tabs.pin(2), Some(0));
        assert_eq!(places(&tabs), [r"C:\c", r"C:\a", r"C:\b", r"C:\d"]);
        assert_eq!(tabs.active().location(), r"C:\d", "the active tab is kept");
        assert_eq!(tabs.pin(3), Some(1));
        assert_eq!(places(&tabs), [r"C:\c", r"C:\d", r"C:\a", r"C:\b"]);
        assert_eq!(tabs.pinned_count(), 2);
        assert_eq!(tabs.pin(0), None, "already pinned");
        assert_eq!(tabs.active().location(), r"C:\d");
    }

    #[test]
    fn unpinning_puts_the_tab_first_among_the_others() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.pin(1);
        tabs.pin(2);
        assert_eq!(places(&tabs), [r"C:\b", r"C:\c", r"C:\a"]);
        assert_eq!(tabs.unpin(0), Some(1));
        assert_eq!(places(&tabs), [r"C:\c", r"C:\b", r"C:\a"]);
        assert_eq!(tabs.pinned_count(), 1);
        assert_eq!(tabs.unpin(2), None, "not pinned");
    }

    #[test]
    fn a_pinned_tab_is_not_closed_and_new_tabs_open_after_the_pinned_ones() {
        let mut tabs = set(&[r"C:\a", r"C:\b"]);
        tabs.pin(0);
        tabs.activate(0);
        assert_eq!(tabs.close(0), Closed::Pinned);
        assert_eq!(tabs.len(), 2);
        // From a pinned tab, a new tab goes after the pinned group.
        let at = tabs.open(Tab::new(r"C:\x"), true);
        assert_eq!(at, 1);
        assert_eq!(places(&tabs), [r"C:\a", r"C:\x", r"C:\b"]);
    }

    #[test]
    fn closing_the_others_or_those_to_the_right_spares_the_pinned_tabs() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
        tabs.pin(0);
        tabs.pin(3);
        assert_eq!(places(&tabs), [r"C:\a", r"C:\d", r"C:\b", r"C:\c"]);
        tabs.activate(3);
        tabs.close_right(2);
        assert_eq!(places(&tabs), [r"C:\a", r"C:\d", r"C:\b"]);
        assert_eq!(
            tabs.active().location(),
            r"C:\b",
            "the active one was closed"
        );
        tabs.close_others(2);
        assert_eq!(places(&tabs), [r"C:\a", r"C:\d", r"C:\b"]);
        tabs.close_right(0);
        assert_eq!(
            places(&tabs),
            [r"C:\a", r"C:\d"],
            "from a pinned tab: the others go"
        );
    }

    #[test]
    fn a_duplicate_of_a_pinned_tab_is_not_pinned_and_a_reopened_tab_stays_out_of_the_group() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.pin(2);
        let at = tabs.duplicate(0).unwrap();
        assert_eq!(at, 1);
        assert!(!tabs.entries()[1].pinned);
        tabs.close(2);
        tabs.close(1);
        tabs.pin(0);
        assert_eq!(tabs.reopen(), Some(1), "after the pinned group, not before");
    }

    #[test]
    fn a_tab_moves_within_its_group_and_the_active_one_is_kept() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
        tabs.activate(1);
        assert!(tabs.move_tab(1, 3));
        assert_eq!(places(&tabs), [r"C:\a", r"C:\c", r"C:\d", r"C:\b"]);
        assert_eq!(tabs.active().location(), r"C:\b");
        assert!(tabs.move_tab(0, 1));
        assert_eq!(tabs.active().location(), r"C:\b", "another moved past it");
        assert!(!tabs.move_tab(2, 2), "nowhere");
        assert!(!tabs.move_tab(0, 9), "out of range");
    }

    #[test]
    fn a_tab_does_not_cross_into_the_other_group() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.pin(0);
        assert!(!tabs.move_tab(0, 2), "pinned stays among the pinned");
        assert!(!tabs.move_tab(2, 0), "and the others stay out");
        assert_eq!(places(&tabs), [r"C:\a", r"C:\b", r"C:\c"]);
        tabs.pin(1);
        assert!(tabs.move_tab(1, 0));
        assert_eq!(places(&tabs), [r"C:\b", r"C:\a", r"C:\c"]);
    }

    #[test]
    fn a_copy_is_left_where_the_tab_was_grabbed() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(0);
        tabs.active_mut().go_to(r"C:\a\x");
        tabs.move_tab(0, 2);
        let moved = tabs.active_index();
        assert_eq!(moved, 2);
        assert_eq!(tabs.insert_copy(moved, 0), Some(0));
        assert_eq!(places(&tabs), [r"C:\a\x", r"C:\b", r"C:\c", r"C:\a\x"]);
        assert_eq!(
            tabs.active_index(),
            3,
            "the tab that was dragged stays active"
        );
        assert!(
            tabs.entries()[0].tab.can_go_back(),
            "the copy has the history"
        );
        assert_eq!(tabs.insert_copy(9, 0), None);
    }

    #[test]
    fn a_tab_taken_out_leaves_the_active_one_or_its_neighbour() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.activate(2);
        let taken = tabs.take(0).unwrap();
        assert_eq!(taken.tab.location(), r"C:\a");
        assert_eq!(tabs.active().location(), r"C:\c");
        assert!(!tabs.can_reopen(), "moved, not closed");
        tabs.take(1);
        assert_eq!(
            tabs.active().location(),
            r"C:\b",
            "the active one went: the left"
        );
        assert!(
            tabs.take(0).is_none(),
            "the only tab stays: its window goes instead"
        );
        assert!(tabs.take(5).is_none());
    }

    #[test]
    fn an_adopted_tab_goes_in_its_group_and_takes_over() {
        let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
        tabs.pin(0);
        let mut other = set(&[r"C:\x", r"C:\y"]);
        let entry = other.take(1).unwrap();
        assert_eq!(tabs.adopt(entry.clone(), 0), 1, "not among the pinned ones");
        assert_eq!(tabs.active().location(), r"C:\y");
        assert_eq!(tabs.adopt(entry, 99), 4, "at most the end");
        let mut pinned = other.entries()[0].clone();
        pinned.pinned = true;
        assert_eq!(
            tabs.adopt(pinned, 3),
            1,
            "a pinned one at the end of the pinned group"
        );
        let ids: Vec<u64> = tabs.entries().iter().map(|e| e.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "every tab has its own id");
    }

    #[test]
    fn a_new_window_holds_the_tab_it_was_given() {
        let mut other = set(&[r"C:\x"]);
        other.active_mut().go_to(r"C:\x\y");
        other.memory_mut(0).unwrap().top = Some(7);
        let tabs = TabSet::from_entry(other.entries()[0].clone());
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs.active().location(), r"C:\x\y");
        assert!(tabs.active().can_go_back());
        assert_eq!(tabs.entries()[0].memory.top, Some(7));
    }

    #[test]
    fn a_carried_tab_keeps_its_history_sort_selection_and_pin() {
        let mut tabs = set(&[r"C:\a"]);
        tabs.active_mut().go_to(r"C:\a\b");
        tabs.active_mut().go_to(r"C:\a\b\c");
        tabs.active_mut().go_back();
        tabs.active_mut().sort_by(SortKey::Size);
        let normal = Display::default().with_spacing(super::super::display::Spacing::Normal);
        tabs.active_mut().set_display(normal);
        tabs.memory_mut(0).unwrap().selected = vec!["one.txt".into(), "two words".into()];
        tabs.memory_mut(0).unwrap().top = Some(12);
        tabs.pin(0);
        tabs.open(Tab::new(r"\\srv\share\dir"), false);
        let text = encode(-1200, tabs.entries());
        let (x, carried) = decode(&text).unwrap();
        assert_eq!(x, -1200);
        assert_eq!(carried.len(), 2);
        let first = &carried[0];
        assert!(first.pinned);
        assert_eq!(first.tab.location(), r"C:\a\b");
        assert_eq!(first.tab.back_steps(), [r"C:\a"]);
        assert_eq!(first.tab.forward_steps(), [r"C:\a\b\c"]);
        assert_eq!(first.tab.sort(), (SortKey::Size, true));
        assert_eq!(first.tab.display(), normal);
        assert_eq!(carried[1].tab.display(), Display::default());
        assert_eq!(first.memory.selected, ["one.txt", "two words"]);
        assert_eq!(first.memory.top, Some(12));
        assert_eq!(carried[1].memory.top, None, "never scrolled: none carried");
        let second = &carried[1];
        assert!(!second.pinned);
        assert_eq!(second.tab.location(), r"\\srv\share\dir");
        assert!(!second.tab.can_go_back());
        assert!(
            second.memory.selected.is_empty(),
            "nothing of the first one leaks"
        );
    }

    #[test]
    fn dropped_folders_open_tabs_and_files_open_their_folder_selected() {
        let items: Vec<(String, bool)> = [
            (r"C:\Dev\src", true),
            (r"C:\Dev\a.txt", false),
            (r"D:\x\one.md", false),
            (r"c:\dev\b.txt", false),
            (r"C:\", true),
        ]
        .iter()
        .map(|(p, d)| (p.to_string(), *d))
        .collect();
        let tabs = tabs_for_drop(&items);
        let shown: Vec<(&str, Vec<String>)> = tabs
            .iter()
            .map(|e| (e.tab.location(), e.memory.selected.clone()))
            .collect();
        assert_eq!(
            shown,
            [
                (r"C:\Dev\src", vec![]),
                (r"C:\Dev", vec!["a.txt".to_string(), "b.txt".to_string()]),
                (r"D:\x", vec!["one.md".to_string()]),
                (r"C:\", vec![]),
            ]
        );
        assert!(
            tabs.iter().all(|e| e.memory.top.is_none()),
            "scrolled to the selection"
        );
        assert!(tabs_for_drop(&[]).is_empty());
    }

    #[test]
    fn what_is_not_carried_tabs_is_refused() {
        assert!(decode("").is_none());
        assert!(decode("something else\nx 0\ntab\nat C:\\\n").is_none());
        assert!(
            decode(&format!("{CARRY_HEADER}\nx 0\n")).is_none(),
            "no tab"
        );
        let unknown = format!("{CARRY_HEADER}\nx 0\ntab\nwhat is this\nat C:\\\n");
        assert!(decode(&unknown).is_some(), "an unknown line is skipped");
    }

    #[test]
    fn any_closed_tab_can_be_reopened_not_only_the_latest() {
        let mut set = TabSet::new(Tab::new(r"C:\a"));
        set.open(Tab::new(r"C:\b"), true);
        set.open(Tab::new(r"C:\c"), true);
        set.close(1);
        set.close(1);
        let closed: Vec<&str> = set.closed_tabs().map(|e| e.tab.location()).collect();
        assert_eq!(closed, [r"C:\c", r"C:\b"], "the latest first");
        assert_eq!(set.reopen_closed(1), Some(1));
        assert_eq!(set.active().location(), r"C:\b");
        assert_eq!(set.reopen_closed(1), None);
        assert_eq!(set.reopen(), Some(1));
        assert_eq!(set.active().location(), r"C:\c");
        assert!(!set.can_reopen());
    }

    #[test]
    fn restored_tabs_get_ids_and_keep_the_pinned_ones_first() {
        let entry = |path: &str, pinned: bool| Entry {
            tree: TabTree::default(),
            id: 0,
            tab: Tab::new(path),
            memory: ViewMemory::default(),
            pinned,
        };
        assert!(TabSet::restored(Vec::new(), 0).is_none());
        let set = TabSet::restored(
            vec![
                entry(r"C:\a", true),
                entry(r"C:\b", false),
                entry(r"C:\c", true),
            ],
            2,
        )
        .unwrap();
        assert_eq!(set.active_index(), 2);
        assert_eq!(
            set.pinned_count(),
            1,
            "a pinned tab after an unpinned one is not"
        );
        let ids: Vec<u64> = set.entries().iter().map(|e| e.id).collect();
        assert_eq!(ids, [1, 2, 3]);
        let set = TabSet::restored(vec![entry(r"C:\a", false)], 7).unwrap();
        assert_eq!(
            set.active_index(),
            0,
            "an active index out of range is the first"
        );
    }
}
