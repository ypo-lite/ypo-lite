//! The folder cache (`docs/design/folder-tree.md`, §3): the folder structure
//! the tree has read, **one per process** and shared by every window (they
//! all run on the UI thread). Folders only, never files.
//!
//! A folder is one *slot* whatever the number of windows showing it. A slot
//! has its parent and its own name (in one UTF-16 arena shared by all): a
//! path is built when it is asked for, and none is stored, the index
//! included (it is keyed by a hash of the parent and the name).
//!
//! **Cleaning.** Each window says which slots its tree uses
//! ([`FolderCache::hold`]); [`FolderCache::sweep`] marks them, and their
//! parents. A slot lives while it is marked, or in a listing the cache has,
//! or the parent of a slot that lives, or has a listing of its own. The
//! listings of folders nobody uses are kept within a budget, the least
//! recently used dropped first.
//!
//! No window, no disk (unit tested).

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use crate::listing::{fold_unit, natural_cmp};
use crate::model::complete::Subfolders;

/// What the listings of the folders nobody uses may take.
pub const UNUSED_BUDGET: usize = 256 * 1024;

/// A folder is not checked again sooner than this after a check.
pub const CHECK_EVERY: Duration = Duration::from_secs(3);

/// No slot: the parent of a drive or a share, the end of an index chain.
const NONE: u32 = u32::MAX;

/// What the index costs for one slot, for the budget.
const INDEX_BYTES: usize = 16;

/// Dead names in the arena are left until there are this many units of them,
/// and more than the live ones.
const COMPACT_UNITS: usize = 4096;

/// What the cache knows of a folder's subfolders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Nothing (never listed, dropped, or the last listing failed).
    #[default]
    Unlisted,
    /// All of them: [`FolderCache::children`].
    Listed,
    /// A big folder, with this many: none is kept.
    Big(usize),
}

#[derive(Default)]
struct Folder {
    parent: u32,
    /// The next slot with the same index key.
    next: u32,
    /// Where the name is in the arena.
    start: u32,
    len: u32,
    state: State,
    /// Its subfolders, in natural order, when `Listed`.
    children: Vec<u32>,
    /// The folder's last-write time when it was listed; 0 if unknown.
    written: i64,
    /// The listing was made with other settings: it must be made again,
    /// whatever the time says.
    outdated: bool,
    /// When it was last asked whether it changed.
    checked: Option<Instant>,
    /// When a sweep last found it used.
    used: u64,
    /// It is in its parent's `children`.
    in_listing: bool,
    /// How many live slots have it as parent.
    dependents: u32,
    marked: bool,
    live: bool,
}

/// What the cache holds, for `--stats`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub folders: usize,
    /// Those a window uses (their parents included).
    pub in_use: usize,
    pub bytes: usize,
}

#[derive(Default)]
pub struct FolderCache {
    slots: Vec<Folder>,
    free: Vec<u32>,
    names: Vec<u16>,
    /// Units of `names` no slot refers to.
    dead: usize,
    index: HashMap<u64, u32>,
    /// The slots each owner (a window) uses.
    holds: HashMap<isize, Vec<u32>>,
    tick: u64,
    /// The bytes given back since the last time it was set to 0 (a sweep
    /// counts what its evictions free).
    freed: usize,
}

fn same_name(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| fold_unit(a) == fold_unit(b))
}

fn index_key(parent: u32, name: &[u16]) -> u64 {
    let mut hasher = DefaultHasher::new();
    parent.hash(&mut hasher);
    for &unit in name {
        hasher.write_u16(fold_unit(unit));
    }
    hasher.finish()
}

/// A path split in the folders it goes through, the first being the drive
/// (`C:`) or the share (`\\server\share`). `None` for a text that is neither.
fn components(path: &str) -> Option<(&str, impl Iterator<Item = &str>)> {
    let trimmed = path.trim_end_matches('\\');
    let end = if let Some(share) = trimmed.strip_prefix(r"\\") {
        // The server and the share are one folder: a server is not one.
        share
            .match_indices('\\')
            .nth(1)
            .map_or(trimmed.len(), |(at, _)| at + 2)
    } else {
        trimmed.find('\\').unwrap_or(trimmed.len())
    };
    let (top, rest) = trimmed.split_at(end);
    (!top.is_empty()).then(|| (top, rest.split('\\').filter(|part| !part.is_empty())))
}

/// The drive's root (`C:\`) or the share `path` is on.
pub fn top_of(path: &str) -> Option<String> {
    let (top, _) = components(path)?;
    Some(if top.ends_with(':') {
        format!("{top}\\")
    } else {
        top.to_string()
    })
}

impl FolderCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn folder(&self, slot: u32) -> &Folder {
        &self.slots[slot as usize]
    }

    fn folder_mut(&mut self, slot: u32) -> &mut Folder {
        &mut self.slots[slot as usize]
    }

    /// The name of `slot` as the disk (or the path it came from) spells it.
    pub fn name(&self, slot: u32) -> &[u16] {
        let folder = self.folder(slot);
        &self.names[folder.start as usize..(folder.start + folder.len) as usize]
    }

    pub fn parent(&self, slot: u32) -> Option<u32> {
        Some(self.folder(slot).parent).filter(|&p| p != NONE)
    }

    pub fn state(&self, slot: u32) -> State {
        self.folder(slot).state
    }

    /// The subfolders of a `Listed` slot, in natural order.
    pub fn children(&self, slot: u32) -> &[u32] {
        &self.folder(slot).children
    }

    /// The last-write time its listing found; 0 if unknown.
    pub fn written(&self, slot: u32) -> i64 {
        self.folder(slot).written
    }

    pub fn is_outdated(&self, slot: u32) -> bool {
        self.folder(slot).outdated
    }

    /// The settings the listings depend on changed: all are to be made
    /// again when next shown.
    pub fn outdate(&mut self) {
        for folder in self.slots.iter_mut().filter(|f| f.state != State::Unlisted) {
            folder.outdated = true;
        }
    }

    /// Whether `slot` may be checked at `now` (not within [`CHECK_EVERY`] of
    /// the last time); if so, it counts as checked then.
    pub fn due(&mut self, slot: u32, now: Instant) -> bool {
        let folder = self.folder_mut(slot);
        let due = folder
            .checked
            .is_none_or(|at| now.saturating_duration_since(at) >= CHECK_EVERY);
        if due {
            folder.checked = Some(now);
        }
        due
    }

    /// The last-write time of a listing that did not know it.
    pub fn stamp(&mut self, path: &str, written: i64) {
        if let Some(slot) = self.lookup(path) {
            let folder = self.folder_mut(slot);
            if folder.state != State::Unlisted && folder.written == 0 {
                folder.written = written;
            }
        }
    }

    /// The slots that have a listing.
    pub fn listings(&self) -> impl Iterator<Item = u32> {
        (0..self.slots.len() as u32).filter(|&s| {
            let folder = self.folder(s);
            folder.live && folder.state != State::Unlisted
        })
    }

    /// The folder `path` is not there any more: it leaves its parent's
    /// listing, and what was known under it is forgotten.
    pub fn gone(&mut self, path: &str) {
        let Some(slot) = self.lookup(path) else {
            return;
        };
        let under: Vec<u32> = (0..self.slots.len() as u32)
            .filter(|&s| self.folder(s).live && self.is_within(s, slot))
            .collect();
        if let Some(parent) = self.parent(slot)
            && self.folder(slot).in_listing
        {
            self.folder_mut(parent).children.retain(|&c| c != slot);
            self.folder_mut(slot).in_listing = false;
        }
        for here in under {
            if self.folder(here).live && self.folder(here).state != State::Unlisted {
                self.drop_listing(here);
            }
        }
        self.try_free(slot);
    }

    /// The path of `slot`; a drive's root has its separator (`C:\`).
    pub fn path(&self, slot: u32) -> String {
        let mut chain = vec![slot];
        while let Some(parent) = self.parent(chain[chain.len() - 1]) {
            chain.push(parent);
        }
        let mut units = Vec::new();
        for (at, &part) in chain.iter().rev().enumerate() {
            if at > 0 {
                units.push(u16::from(b'\\'));
            }
            units.extend_from_slice(self.name(part));
        }
        if chain.len() == 1 && units.last() == Some(&u16::from(b':')) {
            units.push(u16::from(b'\\'));
        }
        String::from_utf16_lossy(&units)
    }

    /// Whether `slot` is `ancestor` or is under it.
    pub fn is_within(&self, slot: u32, ancestor: u32) -> bool {
        let mut at = Some(slot);
        while let Some(here) = at {
            if here == ancestor {
                return true;
            }
            at = self.parent(here);
        }
        false
    }

    fn find_child(&self, parent: u32, name: &[u16]) -> Option<u32> {
        let mut at = *self.index.get(&index_key(parent, name))?;
        while at != NONE {
            if self.folder(at).parent == parent && same_name(self.name(at), name) {
                return Some(at);
            }
            at = self.folder(at).next;
        }
        None
    }

    /// The slot called `name` in `parent` (case ignored), made if there is
    /// none. It is not thereby part of the parent's listing.
    fn child_of(&mut self, parent: u32, name: &[u16]) -> u32 {
        if let Some(slot) = self.find_child(parent, name) {
            return slot;
        }
        let key = index_key(parent, name);
        let folder = Folder {
            parent,
            next: self.index.get(&key).copied().unwrap_or(NONE),
            start: self.names.len() as u32,
            len: name.len() as u32,
            live: true,
            ..Folder::default()
        };
        self.names.extend_from_slice(name);
        let slot = match self.free.pop() {
            Some(slot) => {
                *self.folder_mut(slot) = folder;
                slot
            }
            None => {
                self.slots.push(folder);
                (self.slots.len() - 1) as u32
            }
        };
        self.index.insert(key, slot);
        if parent != NONE {
            self.folder_mut(parent).dependents += 1;
        }
        slot
    }

    /// The slot of the folder `path`, made (with its parents) if there is
    /// none. What no window holds goes at the next sweep.
    pub fn slot(&mut self, path: &str) -> Option<u32> {
        let (top, rest) = components(path)?;
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let mut slot = self.child_of(NONE, &wide(top));
        for part in rest {
            slot = self.child_of(slot, &wide(part));
        }
        Some(slot)
    }

    /// The slot of the folder `path`, if there is one.
    pub fn lookup(&self, path: &str) -> Option<u32> {
        let (top, rest) = components(path)?;
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let mut slot = self.find_child(NONE, &wide(top))?;
        for part in rest {
            slot = self.find_child(slot, &wide(part))?;
        }
        Some(slot)
    }

    /// The name of `slot` as the disk spells it now (its case may differ
    /// from that of the path it was made from).
    fn respell(&mut self, slot: u32, name: &[u16]) {
        if self.name(slot) == name {
            return;
        }
        let start = self.names.len() as u32;
        self.names.extend_from_slice(name);
        let folder = self.folder_mut(slot);
        let old = folder.len as usize;
        folder.start = start;
        folder.len = name.len() as u32;
        self.dead += old;
    }

    /// What a listing of `path` found (`None`: it failed, and what was known
    /// of it is forgotten). A folder that is still there keeps its slot, and
    /// what is known under it. The slot, if the path is one.
    pub fn listed(&mut self, path: &str, found: Option<&Subfolders>) -> Option<u32> {
        let slot = self.slot(path)?;
        let old = std::mem::take(&mut self.folder_mut(slot).children);
        for &child in &old {
            self.folder_mut(child).in_listing = false;
        }
        let mut children = Vec::new();
        let state = match found {
            None => State::Unlisted,
            Some(found) if found.big => State::Big(found.count),
            Some(found) => {
                let mut names: Vec<&[u16]> = found.names().collect();
                names.sort_by(|a, b| natural_cmp(a, b));
                children.reserve_exact(names.len());
                for name in names {
                    let child = self.child_of(slot, name);
                    // Two names that differ only in case (a WSL folder) are
                    // one, as everywhere else.
                    if !self.folder(child).in_listing {
                        self.respell(child, name);
                        self.folder_mut(child).in_listing = true;
                        children.push(child);
                    }
                }
                State::Listed
            }
        };
        let folder = self.folder_mut(slot);
        folder.children = children;
        folder.state = state;
        folder.written = found.map_or(0, |f| f.written);
        folder.outdated = false;
        for child in old {
            self.try_free(child);
        }
        Some(slot)
    }

    /// Forgets the listing of `slot`.
    fn drop_listing(&mut self, slot: u32) {
        let folder = self.folder_mut(slot);
        folder.state = State::Unlisted;
        folder.written = 0;
        folder.outdated = false;
        let children = std::mem::take(&mut folder.children);
        for &child in &children {
            self.folder_mut(child).in_listing = false;
        }
        for child in children {
            self.try_free(child);
        }
        self.try_free(slot);
    }

    fn can_free(&self, slot: u32) -> bool {
        let folder = self.folder(slot);
        folder.live
            && !folder.marked
            && !folder.in_listing
            && folder.dependents == 0
            && folder.state == State::Unlisted
    }

    /// Frees `slot` if nothing needs it, then its parent likewise.
    fn try_free(&mut self, slot: u32) {
        if !self.can_free(slot) {
            return;
        }
        let key = index_key(self.folder(slot).parent, self.name(slot));
        let (parent, next, len) = {
            let folder = self.folder(slot);
            (folder.parent, folder.next, folder.len as usize)
        };
        // Out of its index chain.
        match self.index.get(&key).copied() {
            Some(head) if head == slot => {
                if next == NONE {
                    self.index.remove(&key);
                } else {
                    self.index.insert(key, next);
                }
            }
            Some(mut at) => {
                while at != NONE {
                    if self.folder(at).next == slot {
                        self.folder_mut(at).next = next;
                        break;
                    }
                    at = self.folder(at).next;
                }
            }
            None => {}
        }
        self.freed += self.bytes_of(self.folder(slot));
        *self.folder_mut(slot) = Folder::default();
        self.dead += len;
        self.free.push(slot);
        if parent != NONE {
            self.folder_mut(parent).dependents -= 1;
            self.try_free(parent);
        }
    }

    /// `owner` uses these slots now, in place of what it held; a following
    /// [`FolderCache::sweep`] takes it into account.
    pub fn hold(&mut self, owner: isize, slots: Vec<u32>) {
        self.holds.insert(owner, slots);
    }

    /// `owner` (a window that closed) uses nothing any more.
    pub fn release(&mut self, owner: isize) {
        self.holds.remove(&owner);
    }

    fn bytes_of(&self, folder: &Folder) -> usize {
        size_of::<Folder>()
            + INDEX_BYTES
            + folder.len as usize * 2
            + folder.children.len() * size_of::<u32>()
    }

    fn unused_bytes(&self) -> usize {
        self.slots
            .iter()
            .filter(|f| f.live && !f.marked)
            .map(|f| self.bytes_of(f))
            .sum()
    }

    /// Marks what is held, frees what nothing needs, and drops the least
    /// recently used listings of unused folders until what is unused takes
    /// `budget` bytes at most (0: nothing unused is kept).
    pub fn sweep(&mut self, budget: usize) {
        self.tick += 1;
        for folder in &mut self.slots {
            folder.marked = false;
        }
        let held: HashSet<u32> = self.holds.values().flatten().copied().collect();
        for slot in held {
            let mut at = slot;
            while at != NONE {
                let tick = self.tick;
                let folder = self.folder_mut(at);
                if !folder.live || folder.marked {
                    break;
                }
                folder.marked = true;
                folder.used = tick;
                at = folder.parent;
            }
        }
        for slot in 0..self.slots.len() as u32 {
            self.try_free(slot);
        }
        let mut unused = self.unused_bytes();
        if unused > budget {
            let mut oldest: Vec<(u64, u32)> = (0..self.slots.len() as u32)
                .filter(|&s| {
                    let f = self.folder(s);
                    f.live && !f.marked && f.state != State::Unlisted
                })
                .map(|s| (self.folder(s).used, s))
                .collect();
            oldest.sort_unstable();
            for (_, slot) in oldest {
                if unused <= budget {
                    break;
                }
                let folder = self.folder(slot);
                // Freed with an earlier one.
                if !folder.live || folder.state == State::Unlisted {
                    continue;
                }
                // Its list of subfolders, and the slots only it needed.
                let list = folder.children.len() * size_of::<u32>();
                self.freed = 0;
                self.drop_listing(slot);
                unused = unused.saturating_sub(list + self.freed);
            }
        }
        if self.dead > COMPACT_UNITS && self.dead > self.names.len() / 2 {
            self.compact();
        }
    }

    /// The names written again without the dead ones.
    fn compact(&mut self) {
        let mut names = Vec::with_capacity(self.names.len() - self.dead);
        for folder in self.slots.iter_mut().filter(|f| f.live) {
            let start = folder.start as usize;
            folder.start = names.len() as u32;
            names.extend_from_slice(&self.names[start..start + folder.len as usize]);
        }
        self.names = names;
        self.dead = 0;
    }

    pub fn stats(&self) -> Stats {
        let live = self.slots.iter().filter(|f| f.live);
        Stats {
            folders: live.clone().count(),
            in_use: live.clone().filter(|f| f.marked).count(),
            bytes: live.map(|f| self.bytes_of(f)).sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str], max: usize) -> Subfolders {
        let mut found = Subfolders::default();
        for name in names {
            found.push(&name.encode_utf16().collect::<Vec<_>>(), max);
        }
        found
    }

    fn list(cache: &mut FolderCache, path: &str, names: &[&str]) -> u32 {
        cache.listed(path, Some(&found(names, 0))).unwrap()
    }

    fn names(cache: &FolderCache, slot: u32) -> Vec<String> {
        cache
            .children(slot)
            .iter()
            .map(|&c| String::from_utf16_lossy(cache.name(c)))
            .collect()
    }

    #[test]
    fn a_folder_that_went_leaves_its_parent_and_takes_what_was_under_it() {
        let mut cache = FolderCache::new();
        let drive = list(&mut cache, r"D:\", &["a", "b"]);
        list(&mut cache, r"D:\a", &["inner"]);
        list(&mut cache, r"D:\a\inner", &["deeper"]);
        let held = cache.slot(r"D:\a\inner").unwrap();
        cache.hold(1, vec![drive, held]);
        cache.gone(r"d:\A");
        assert_eq!(names(&cache, drive), ["b"]);
        assert_eq!(
            cache.state(held),
            State::Unlisted,
            "held: kept, but forgotten"
        );
        assert_eq!(cache.lookup(r"D:\a\inner\deeper"), None);
        cache.hold(1, vec![drive]);
        cache.sweep(UNUSED_BUDGET);
        assert_eq!(cache.lookup(r"D:\a"), None);
        cache.gone(r"E:\never");
    }

    #[test]
    fn a_check_is_not_repeated_at_once_and_a_listing_can_be_outdated() {
        let mut cache = FolderCache::new();
        let drive = list(&mut cache, r"D:\", &["a"]);
        let now = Instant::now();
        assert!(cache.due(drive, now));
        assert!(!cache.due(drive, now + CHECK_EVERY / 2));
        assert!(cache.due(drive, now + CHECK_EVERY));
        cache.stamp(r"D:\", 7);
        assert_eq!(cache.written(drive), 7);
        cache.stamp(r"D:\", 8);
        assert_eq!(cache.written(drive), 7, "only a time not known");
        cache.outdate();
        assert!(cache.is_outdated(drive));
        list(&mut cache, r"D:\", &["a"]);
        assert!(!cache.is_outdated(drive));
        let child = cache.slot(r"D:\a").unwrap();
        assert_eq!(cache.listings().collect::<Vec<_>>(), [drive]);
        assert!(!cache.is_outdated(child));
        cache.stamp(r"D:\a", 9);
        assert_eq!(cache.written(child), 0, "no listing to give it to");
    }

    #[test]
    fn the_top_of_a_path_is_its_drive_or_share() {
        assert_eq!(top_of(r"D:\a\b").as_deref(), Some(r"D:\"));
        assert_eq!(
            top_of(r"\\server\share\a").as_deref(),
            Some(r"\\server\share")
        );
        assert_eq!(top_of(""), None);
    }

    #[test]
    fn a_path_is_one_slot_whatever_its_case_and_is_built_back() {
        let mut cache = FolderCache::new();
        let trip = cache.slot(r"D:\Photos\Trip").unwrap();
        assert_eq!(cache.slot(r"d:\photos\TRIP\"), Some(trip));
        assert_eq!(cache.lookup(r"D:\PHOTOS\trip"), Some(trip));
        assert_eq!(cache.lookup(r"D:\Photos\Other"), None);
        assert_eq!(cache.path(trip), r"D:\Photos\Trip", "as first spelt");
        let drive = cache.slot(r"D:\").unwrap();
        assert_eq!(cache.path(drive), r"D:\", "a drive keeps its separator");
        assert!(cache.is_within(trip, drive) && !cache.is_within(drive, trip));
        let share = cache.slot(r"\\wsl.localhost\Ubuntu\home").unwrap();
        let top = cache.parent(share).unwrap();
        assert_eq!(
            cache.path(top),
            r"\\wsl.localhost\Ubuntu",
            "server and share are one"
        );
        assert_eq!(cache.parent(top), None);
        assert_eq!(cache.path(share), r"\\wsl.localhost\Ubuntu\home");
        assert_eq!(cache.slot(""), None);
    }

    #[test]
    fn a_listing_is_kept_in_natural_order_with_the_disks_spelling() {
        let mut cache = FolderCache::new();
        let photos = cache.slot(r"D:\photos").unwrap();
        let drive = list(&mut cache, r"D:\", &["Music 10", "Photos", "Music 2"]);
        assert_eq!(cache.state(drive), State::Listed);
        assert_eq!(names(&cache, drive), ["Music 2", "Music 10", "Photos"]);
        assert_eq!(
            cache.children(drive)[2],
            photos,
            "the slot made from a path"
        );
        assert_eq!(cache.path(photos), r"D:\Photos");
        list(&mut cache, r"D:\", &["a", "A"]);
        assert_eq!(
            cache.children(drive).len(),
            1,
            "names that differ in case only are one"
        );
    }

    #[test]
    fn a_listing_made_again_keeps_what_is_still_there_and_what_is_under_it() {
        let mut cache = FolderCache::new();
        let drive = list(&mut cache, r"D:\", &["a", "b"]);
        let b = cache.children(drive)[1];
        list(&mut cache, r"D:\b", &["inner"]);
        list(&mut cache, r"D:\", &["b", "c"]);
        assert_eq!(names(&cache, drive), ["b", "c"]);
        assert_eq!(cache.children(drive)[0], b);
        assert_eq!(names(&cache, b), ["inner"]);
        assert_eq!(cache.lookup(r"D:\a"), None, "gone, and nobody used it");
    }

    #[test]
    fn a_big_or_failed_listing_keeps_no_name() {
        let mut cache = FolderCache::new();
        let drive = list(&mut cache, r"D:\", &["a", "b"]);
        cache.listed(r"D:\", Some(&found(&["a", "b", "c"], 2)));
        assert_eq!(cache.state(drive), State::Big(3));
        assert!(cache.children(drive).is_empty());
        assert_eq!(cache.lookup(r"D:\a"), None);
        cache.listed(r"D:\", None);
        assert_eq!(cache.state(drive), State::Unlisted);
    }

    #[test]
    fn a_sweep_keeps_what_is_held_and_its_parents() {
        let mut cache = FolderCache::new();
        let deep = cache.slot(r"C:\a\b\c").unwrap();
        cache.slot(r"C:\other\leaf").unwrap();
        cache.hold(1, vec![deep]);
        cache.sweep(0);
        assert_eq!(cache.lookup(r"C:\a\b\c"), Some(deep));
        assert_eq!(cache.lookup(r"C:\other"), None, "nobody uses it");
        assert_eq!(
            cache.stats(),
            Stats {
                folders: 4,
                in_use: 4,
                bytes: cache.stats().bytes
            }
        );
        cache.release(1);
        cache.sweep(0);
        assert_eq!(
            cache.stats(),
            Stats {
                folders: 0,
                in_use: 0,
                bytes: 0
            }
        );
    }

    #[test]
    fn two_windows_share_a_folder_until_both_let_it_go() {
        let mut cache = FolderCache::new();
        let drive = list(&mut cache, r"D:\", &["a"]);
        cache.hold(1, vec![drive]);
        cache.hold(2, vec![drive]);
        cache.release(1);
        cache.sweep(0);
        assert_eq!(
            names(&cache, drive),
            ["a"],
            "listed child kept with its folder in use"
        );
        cache.release(2);
        cache.sweep(0);
        assert_eq!(cache.stats().folders, 0);
    }

    #[test]
    fn unused_listings_are_kept_within_the_budget_the_oldest_going_first() {
        let mut cache = FolderCache::new();
        let many: Vec<String> = (0..50).map(|i| format!("folder {i}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        for drive in [r"C:\", r"D:\", r"E:\"] {
            // Used once, in this order, then let go.
            let slot = list(&mut cache, drive, &many);
            cache.hold(1, vec![slot]);
            cache.sweep(usize::MAX);
        }
        cache.release(1);
        cache.sweep(usize::MAX);
        let all = cache.stats().bytes;
        cache.sweep(all);
        assert_eq!(cache.stats().folders, 3 * 51, "all within the budget");
        cache.sweep(all * 2 / 3);
        assert_eq!(cache.lookup(r"C:\"), None, "the oldest went");
        assert!(cache.lookup(r"D:\").is_some() && cache.lookup(r"E:\").is_some());
        assert!(cache.stats().bytes <= all * 2 / 3);
        cache.sweep(0);
        assert_eq!(cache.stats().folders, 0);
    }

    #[test]
    fn freed_slots_and_the_arena_are_reused() {
        let mut cache = FolderCache::new();
        let many: Vec<String> = (0..2000)
            .map(|i| format!("a long folder name {i}"))
            .collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        list(&mut cache, r"C:\", &many);
        let (slots, arena) = (cache.slots.len(), cache.names.len());
        cache.sweep(0);
        assert!(cache.names.len() < arena / 2, "compacted");
        let drive = list(&mut cache, r"C:\", &many);
        assert_eq!(cache.slots.len(), slots);
        assert_eq!(cache.children(drive).len(), 2000);
        assert!(cache.lookup(r"C:\a long folder name 1999").is_some());
    }
}
