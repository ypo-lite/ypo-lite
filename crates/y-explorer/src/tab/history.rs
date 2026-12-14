//! The tabs of one window: the list, which one is shown, and the ones that
//! were closed (to be reopened). No window handle, no disk: unit tested.
//!
//! Each tab is a [`Tab`] (location, history, sort) plus what the list showed
//! when the tab was left ([`ViewMemory`]: the selection and the place in the
//! list). A tab in the background keeps only that: its listing is dropped and
//! the folder is read again when the tab is shown, so a tab costs a few
//! hundred bytes, not a folder's entries.
//!
//! **Pairs** (dual pane, `docs/design/dual-pane.md`): a tab, the *owner*, may
//! show another tab, its *partner*, in a second pane. A partner **displayed**
//! keeps its own place in the list and the owner names it by id
//! ([`Second::Shown`]); one **moved in** leaves the list and lives inside its
//! owner ([`Second::Inside`]), so that whatever is done to the owner (closing,
//! reopening, pinning, moving to another window) takes it along. A tab is in
//! one pair at most (DP1): an owner is never a partner, a partner never has
//! one of its own.

use super::Tab;
use super::display::Display;
use crate::list::read::SortKey;
use crate::sidebar::tree::{Branch, TabTree};

mod text;

pub use text::{EntryReader, TabLine, decode, encode, write_entries, write_entry};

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

/// The main pane's share of an owner's width, in thousandths, when nothing
/// else was chosen: the middle.
pub const DEFAULT_SPLIT: u16 = 500;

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
    /// The tab its second pane shows, if it has one: it is then an owner.
    pub second: Option<Second>,
    /// An owner's main pane's share of the width, in thousandths.
    pub split: u16,
    /// An owner's second pane hidden by hand (the navbar's button): the pair
    /// stays, one pane shows.
    pub second_off: bool,
}

impl Entry {
    /// A tab of its own, nothing remembered yet; its id is for the window to
    /// give.
    pub fn new(tab: Tab) -> Self {
        Self {
            id: 0,
            tab,
            memory: ViewMemory::default(),
            tree: TabTree::default(),
            pinned: false,
            second: None,
            split: DEFAULT_SPLIT,
            second_off: false,
        }
    }

    /// The id of the tab this one shows as a displayed partner, if any.
    fn shown(&self) -> Option<u64> {
        match self.second {
            Some(Second::Shown(id)) => Some(id),
            _ => None,
        }
    }
}

/// What an owner's second pane shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Second {
    /// A partner displayed: tab `id`, which keeps its place in the list. In a
    /// state file just read, until [`number_read`] has run: its index among
    /// the window's tabs.
    Shown(u64),
    /// A partner moved in: not in the list, it lives in its owner.
    Inside(Box<Entry>),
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
            ..Entry::new(tab)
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
            if let Some(Second::Inside(partner)) = &mut entry.second {
                partner.tree.drop_gone(gone);
            }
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
        self.drop_dangling();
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
        self.drop_dangling();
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
        self.drop_dangling();
    }

    /// Keeps a closed tab to reopen. A partner moved in stays in it (reopened
    /// with it, still moved in); a displayed one is not closed with it, so
    /// the pair ends (DP4).
    fn remember_closed(&mut self, mut entry: Entry, place: usize) {
        if entry.shown().is_some() {
            entry.second = None;
        }
        self.closed.push((entry, place));
        if self.closed.len() > KEEP_CLOSED {
            self.closed.remove(0);
        }
    }

    /// A copy of tab `index` (history and what it remembers too, not pinned,
    /// and with one pane: DP12) right after it, which becomes the active one;
    /// its index.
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
    ///
    /// A partner moved in goes with its owner; a displayed one stays, and
    /// its pair ends, whichever of the two goes (DP2).
    pub fn take(&mut self, index: usize) -> Option<Entry> {
        if index >= self.entries.len() || self.entries.len() == 1 {
            return None;
        }
        let mut entry = self.entries.remove(index);
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.active = index.min(self.entries.len() - 1);
        }
        if entry.shown().is_some() {
            entry.second = None;
        }
        self.drop_dangling();
        Some(entry)
    }

    /// A tab come from another window, put at `at` (moved into its group:
    /// a pinned tab among the pinned ones, another after them); it becomes
    /// the active one. It gets an id of this window. Its index.
    pub fn adopt(&mut self, mut entry: Entry, at: usize) -> usize {
        entry.id = self.next_id;
        self.next_id += 1;
        match &mut entry.second {
            // Its partner moved in comes along, and gets an id here too.
            Some(Second::Inside(partner)) => {
                partner.id = self.next_id;
                self.next_id += 1;
            }
            // Ids of another window: the pair cannot follow (DP2).
            Some(Second::Shown(_)) => entry.second = None,
            None => {}
        }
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
    /// a tab. They get ids of this window, and their pairs follow; a pair
    /// whose displayed partner is not among them is dropped quietly, the
    /// owner keeping one pane.
    pub fn restored(entries: Vec<Entry>, active: usize) -> Option<Self> {
        let first = entries.first()?.tab.clone();
        let mut set = Self::new(first);
        set.entries.clear();
        set.next_id = 1;
        let mut pinned_run = true;
        // The ids they had, and the ones they get.
        let mut renamed = Vec::new();
        for mut entry in entries {
            pinned_run &= entry.pinned;
            entry.pinned = pinned_run;
            renamed.push((entry.id, set.next_id));
            entry.id = set.next_id;
            set.next_id += 1;
            set.entries.push(entry);
        }
        for entry in &mut set.entries {
            match &mut entry.second {
                Some(Second::Shown(id)) => {
                    let old = *id;
                    // Ids are never 0: a tab without one has no partner.
                    match renamed.iter().find(|(was, _)| old != 0 && *was == old) {
                        Some(&(_, now)) => *id = now,
                        None => entry.second = None,
                    }
                }
                Some(Second::Inside(partner)) => {
                    partner.id = set.next_id;
                    set.next_id += 1;
                }
                None => {}
            }
        }
        set.check_pairs();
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

    // --- Pairs (dual pane) -------------------------------------------------

    /// The partner of tab `index`, if it is an owner: moved in or displayed.
    pub fn partner(&self, index: usize) -> Option<&Entry> {
        match &self.entries.get(index)?.second {
            Some(Second::Inside(partner)) => Some(partner),
            Some(Second::Shown(id)) => self.entries.iter().find(|e| e.id == *id),
            None => None,
        }
    }

    pub fn partner_mut(&mut self, index: usize) -> Option<&mut Entry> {
        let shown = match &self.entries.get(index)?.second {
            Some(Second::Shown(id)) => *id,
            Some(Second::Inside(_)) => {
                return match &mut self.entries[index].second {
                    Some(Second::Inside(partner)) => Some(partner),
                    _ => None,
                };
            }
            None => return None,
        };
        self.entries.iter_mut().find(|e| e.id == shown)
    }

    /// The index of the tab whose displayed partner tab `index` is.
    pub fn owner_of(&self, index: usize) -> Option<usize> {
        let id = self.entries.get(index)?.id;
        self.entries.iter().position(|e| e.shown() == Some(id))
    }

    /// The index of the displayed partner of tab `index`.
    pub fn partner_index(&self, index: usize) -> Option<usize> {
        let id = self.entries.get(index)?.shown()?;
        self.entries.iter().position(|e| e.id == id)
    }

    /// Whether tab `index` may become the second pane of tab `owner` (the
    /// menu's entries): another tab, not its partner already, and not an
    /// owner itself; `owner` must not be a partner (DP1).
    pub fn can_pair(&self, owner: usize, partner: usize) -> bool {
        let (Some(o), Some(p)) = (self.entries.get(owner), self.entries.get(partner)) else {
            return false;
        };
        owner != partner
            && p.second.is_none()
            && o.shown() != Some(p.id)
            && self.owner_of(owner).is_none()
    }

    /// Makes tab `partner` the second pane of tab `owner`: moved in if
    /// `inside` (it leaves the list), else displayed. A tab that was another
    /// one's partner leaves that pair (DP1); a partner `owner` had already
    /// goes back to being a tab of its own. The active tab stays the same,
    /// or becomes `owner` if it was the one moved in. Whether it was done
    /// ([`can_pair`](Self::can_pair)).
    pub fn pair(&mut self, owner: usize, partner: usize, inside: bool) -> bool {
        if !self.can_pair(owner, partner) {
            return false;
        }
        let owner_id = self.entries[owner].id;
        let partner_id = self.entries[partner].id;
        if let Some(old) = self.owner_of(partner) {
            self.entries[old].second = None;
        }
        self.split_pair(owner);
        let active = self.active_id();
        let owner = self.index_of(owner_id);
        if inside {
            let partner = self.index_of(partner_id);
            let moved = self.entries.remove(partner);
            let owner = self.index_of(owner_id);
            self.entries[owner].second = Some(Second::Inside(Box::new(moved)));
            self.active = self.index_of(if active == partner_id {
                owner_id
            } else {
                active
            });
        } else {
            self.entries[owner].second = Some(Second::Shown(partner_id));
        }
        true
    }

    /// *Open second pane here*: a new tab moved into tab `owner`, on its
    /// folder (with its history, sort and display, as a copy of it). Whether
    /// it was done: not on a partner, nor on an owner already.
    pub fn open_second_here(&mut self, owner: usize) -> bool {
        let Some(source) = self.entries.get(owner) else {
            return false;
        };
        if source.second.is_some() || self.owner_of(owner).is_some() {
            return false;
        }
        let (tab, memory) = (source.tab.clone(), source.memory.clone());
        let mut partner = self.entry_for(tab);
        partner.memory = memory;
        self.entries[owner].second = Some(Second::Inside(Box::new(partner)));
        true
    }

    /// *Show second pane's tab*: the partner moved into tab `owner` gets its
    /// own tab back, right after the owner (in its group: pinned with a
    /// pinned owner). Whether it was moved in.
    pub fn show_partner_tab(&mut self, owner: usize) -> bool {
        let Some(partner) = self.take_inside(owner) else {
            return false;
        };
        let id = partner.id;
        self.insert_after(owner, partner);
        self.entries[owner].second = Some(Second::Shown(id));
        true
    }

    /// *Hide second pane's tab*: the displayed partner of tab `owner` leaves
    /// the list and moves in. If it was the tab shown, its owner is now.
    pub fn hide_partner_tab(&mut self, owner: usize) -> bool {
        let Some(partner) = self.partner_index(owner) else {
            return false;
        };
        let owner_id = self.entries[owner].id;
        let partner_id = self.entries[partner].id;
        let active = self.active_id();
        let mut moved = self.entries.remove(partner);
        moved.pinned = false;
        let owner = self.index_of(owner_id);
        self.entries[owner].second = Some(Second::Inside(Box::new(moved)));
        self.active = self.index_of(if active == partner_id {
            owner_id
        } else {
            active
        });
        true
    }

    /// *Split into two tabs*: the pair of tab `owner` ends, both are tabs of
    /// their own; a partner moved in goes right after its owner. Whether
    /// `owner` had a partner.
    pub fn split_pair(&mut self, owner: usize) -> bool {
        if let Some(partner) = self.take_inside(owner) {
            self.insert_after(owner, partner);
            return true;
        }
        match self.entries.get_mut(owner) {
            Some(entry) if entry.second.is_some() => {
                entry.second = None;
                true
            }
            _ => false,
        }
    }

    /// Every pair ends, as *Split into two tabs* (the second pane switched
    /// off). Whether there was any.
    pub fn split_all(&mut self) -> bool {
        let mut any = false;
        let mut index = 0;
        while index < self.entries.len() {
            any |= self.split_pair(index);
            index += 1;
        }
        any
    }

    /// *Close second pane*: the pair of tab `owner` ends. A partner moved in
    /// is closed (*Reopen closed tab* brings it back as a tab of its own); a
    /// displayed one keeps its tab (DP3). Whether `owner` had a partner.
    pub fn close_second(&mut self, owner: usize) -> bool {
        if let Some(partner) = self.take_inside(owner) {
            self.remember_closed(partner, owner + 1);
            return true;
        }
        self.split_pair(owner)
    }

    /// The main pane's share of tab `index`'s width, in thousandths.
    pub fn set_split(&mut self, index: usize, split: u16) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.split = split.min(1000);
        }
    }

    /// Tab `index`'s second pane hidden by hand (`true`) or shown; false if
    /// it has none.
    pub fn set_second_off(&mut self, index: usize, off: bool) -> bool {
        match self.entries.get_mut(index) {
            Some(entry) if entry.second.is_some() => {
                entry.second_off = off;
                true
            }
            _ => false,
        }
    }

    /// Takes the partner moved into tab `owner` out of it.
    fn take_inside(&mut self, owner: usize) -> Option<Entry> {
        let entry = self.entries.get_mut(owner)?;
        if !matches!(entry.second, Some(Second::Inside(_))) {
            return None;
        }
        match entry.second.take() {
            Some(Second::Inside(partner)) => Some(*partner),
            _ => None,
        }
    }

    /// Puts `entry`, a partner coming out of tab `owner`, right after it, in
    /// the owner's group; the active tab stays the same one.
    fn insert_after(&mut self, owner: usize, mut entry: Entry) {
        let active = self.active_id();
        entry.pinned = self.entries[owner].pinned;
        self.entries.insert(owner + 1, entry);
        self.active = self.index_of(active);
    }

    /// A displayed partner that is no longer in the list (closed, taken to
    /// another window): its owner goes back to one pane (DP4).
    fn drop_dangling(&mut self) {
        let ids: Vec<u64> = self.entries.iter().map(|e| e.id).collect();
        for entry in &mut self.entries {
            if entry.shown().is_some_and(|id| !ids.contains(&id)) {
                entry.second = None;
            }
        }
    }

    /// Makes a list read from elsewhere keep DP1: a displayed partner is a
    /// tab with no partner of its own, shown by one owner, not itself; a
    /// partner moved in has none either. What breaks it is dropped.
    fn check_pairs(&mut self) {
        self.drop_dangling();
        let mut taken: Vec<u64> = Vec::new();
        for index in 0..self.entries.len() {
            let Some(id) = self.entries[index].shown() else {
                continue;
            };
            let partner = self.entries.iter().find(|e| e.id == id);
            let fine = id != self.entries[index].id
                && !taken.contains(&id)
                && partner.is_some_and(|p| p.second.is_none());
            if fine {
                taken.push(id);
            } else {
                self.entries[index].second = None;
            }
        }
        // An owner that is somebody's displayed partner loses its own pair.
        for index in 0..self.entries.len() {
            if self.entries[index].second.is_some() && self.owner_of(index).is_some() {
                self.entries[index].second = None;
            }
        }
        for entry in &mut self.entries {
            if let Some(Second::Inside(partner)) = &mut entry.second {
                partner.second = None;
            }
        }
    }
}

/// Tabs just read from a state file: a displayed partner, written as its
/// place among them, is named by an id, each tab getting its place counted
/// from 1 as its id. Without a displayed pair the ids stay 0: nothing names
/// them. ([`TabSet::restored`] gives them the window's ids later.)
pub fn number_read(entries: &mut [Entry]) {
    if entries.iter().all(|e| e.shown().is_none()) {
        return;
    }
    let count = entries.len() as u64;
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.id = index as u64 + 1;
        if let Some(Second::Shown(place)) = &mut entry.second {
            if *place < count {
                *place += 1;
            } else {
                entry.second = None;
            }
        }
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
    let new_entry = |location: &str| Entry::new(Tab::new(location));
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

#[cfg(test)]
mod tests;
