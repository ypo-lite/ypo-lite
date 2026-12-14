//! The bookkeeping of the images of files (`docs/design/icons.md`, §3): which
//! are wanted, which are there, and which can be dropped. By folder, because
//! a folder is shown, or left, as a whole.
//!
//! What an image is (`V`: a place in an image list) and what loads it are the
//! caller's: program icons now, thumbnails later. Every value taken out of
//! the cache is given back, to be freed.
//!
//! No window, no disk, no clock (unit tested): the time is passed in.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What tells one content of a file from another, as the listing has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// The last-write time.
    pub modified: i64,
    pub size: u64,
}

/// Whether the caller must load the image it asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// It must start.
    Start,
    /// It is on its way.
    Waiting,
    /// Nothing to do: it is there, or there is none.
    No,
}

struct Item<V> {
    stamp: Stamp,
    loading: bool,
    /// Asked again at the next [`ImageCache::ask`], whatever the stamp.
    stale: bool,
    /// None: not there yet, or the file has none. While a changed file is
    /// read again, the old one.
    image: Option<V>,
}

struct Folder<V> {
    /// How many lists show it.
    users: usize,
    /// Since when none does.
    left: Option<Instant>,
    items: HashMap<String, Item<V>>,
}

impl<V> Default for Folder<V> {
    fn default() -> Self {
        Self {
            users: 0,
            left: None,
            items: HashMap::new(),
        }
    }
}

impl<V> Folder<V> {
    fn images(&self) -> usize {
        self.items.values().filter(|i| i.image.is_some()).count()
    }

    fn into_images(self) -> impl Iterator<Item = V> {
        self.items.into_values().filter_map(|i| i.image)
    }
}

/// What the cache holds, for `--stats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub folders: usize,
    /// Those a list shows.
    pub in_use: usize,
    pub files: usize,
    pub images: usize,
}

/// Folders are told apart ignoring ASCII case: the caller gives them in one
/// form ([`folder_key`]). Files by their names as listed.
pub struct ImageCache<V> {
    folders: HashMap<String, Folder<V>>,
}

impl<V> Default for ImageCache<V> {
    fn default() -> Self {
        Self {
            folders: HashMap::new(),
        }
    }
}

/// `folder` as the cache knows it.
pub fn folder_key(folder: &str) -> String {
    folder.trim_end_matches('\\').to_ascii_lowercase()
}

impl<V: Copy> ImageCache<V> {
    /// A list shows `folder`.
    pub fn enter(&mut self, folder: &str) {
        let folder = self.folders.entry(folder.to_string()).or_default();
        folder.users += 1;
        folder.left = None;
    }

    /// A list shows it no more.
    pub fn leave(&mut self, folder: &str, now: Instant) {
        let Some(found) = self.folders.get_mut(folder) else {
            return;
        };
        found.users = found.users.saturating_sub(1);
        if found.users == 0 {
            found.left = Some(now);
            if found.items.is_empty() {
                self.folders.remove(folder);
            }
        }
    }

    /// The image of `name` in a folder a list shows, as it is now, and
    /// whether it must be loaded. Nothing for a folder not entered.
    pub fn ask(&mut self, folder: &str, name: &str, stamp: Stamp) -> (Option<V>, Load) {
        let Some(folder) = self.folders.get_mut(folder) else {
            return (None, Load::No);
        };
        match folder.items.get_mut(name) {
            Some(item) if item.stamp == stamp && !item.stale => {
                let load = if item.loading {
                    Load::Waiting
                } else {
                    Load::No
                };
                (item.image, load)
            }
            Some(item) => {
                item.stamp = stamp;
                item.stale = false;
                item.loading = true;
                (item.image, Load::Start)
            }
            None => {
                let item = Item {
                    stamp,
                    loading: true,
                    stale: false,
                    image: None,
                };
                folder.items.insert(name.to_string(), item);
                (None, Load::Start)
            }
        }
    }

    fn waiting(&mut self, folder: &str, name: &str, stamp: Stamp) -> Option<&mut Item<V>> {
        self.folders
            .get_mut(folder)?
            .items
            .get_mut(name)
            .filter(|item| item.loading && item.stamp == stamp)
    }

    /// What was loaded (`None`: the file has no image, or cannot be read; it
    /// is not asked for again while its stamp is the same). The image to
    /// free: the one replaced, or the new one if nobody waits for it.
    pub fn loaded(
        &mut self,
        folder: &str,
        name: &str,
        stamp: Stamp,
        image: Option<V>,
    ) -> Option<V> {
        match self.waiting(folder, name, stamp) {
            Some(item) => {
                item.loading = false;
                std::mem::replace(&mut item.image, image)
            }
            None => image,
        }
    }

    /// A load that will not happen (its row left the screen): the next
    /// [`ask`](Self::ask) starts it again.
    pub fn abandon(&mut self, folder: &str, name: &str, stamp: Stamp) {
        if let Some(item) = self.waiting(folder, name, stamp) {
            item.loading = false;
            item.stale = true;
        }
    }

    /// F5: every file of `folder` is read again when asked for, its image
    /// shown until then.
    pub fn forget(&mut self, folder: &str) {
        if let Some(folder) = self.folders.get_mut(folder) {
            for item in folder.items.values_mut() {
                item.stale = true;
            }
        }
    }

    /// Drops the folders left for `delay` or more, then, while those left
    /// hold more than `budget` images, the longest left. The images to free.
    pub fn sweep(&mut self, now: Instant, delay: Duration, budget: usize) -> Vec<V> {
        let mut left: Vec<(Instant, usize, String)> = self
            .folders
            .iter()
            .filter_map(|(key, f)| Some((f.left?, f.images(), key.clone())))
            .collect();
        left.sort();
        let mut held: usize = left.iter().map(|(_, images, _)| images).sum();
        let mut freed = Vec::new();
        for (since, images, key) in left {
            if now.saturating_duration_since(since) < delay && held <= budget {
                break;
            }
            held -= images;
            if let Some(folder) = self.folders.remove(&key) {
                freed.extend(folder.into_images());
            }
        }
        freed
    }

    /// When [`sweep`](Self::sweep) next has something to drop.
    pub fn next_due(&self, delay: Duration) -> Option<Instant> {
        self.folders
            .values()
            .filter_map(|f| f.left)
            .min()
            .map(|left| left + delay)
    }

    /// Drops the folders no list shows whose key `which` takes. The images to
    /// free.
    pub fn drop_folders(&mut self, which: impl Fn(&str) -> bool) -> Vec<V> {
        let gone: Vec<String> = self
            .folders
            .iter()
            .filter(|(key, f)| f.users == 0 && which(key))
            .map(|(key, _)| key.clone())
            .collect();
        gone.iter()
            .filter_map(|key| self.folders.remove(key))
            .flat_map(Folder::into_images)
            .collect()
    }

    /// Drops every folder no list shows. The images to free.
    pub fn trim(&mut self) -> Vec<V> {
        let left: Vec<String> = self
            .folders
            .iter()
            .filter(|(_, f)| f.users == 0)
            .map(|(key, _)| key.clone())
            .collect();
        left.iter()
            .filter_map(|key| self.folders.remove(key))
            .flat_map(Folder::into_images)
            .collect()
    }

    /// Drops every image (the folders shown stay entered). To free.
    pub fn clear(&mut self) -> Vec<V> {
        let mut freed = self.trim();
        for folder in self.folders.values_mut() {
            freed.extend(
                std::mem::take(&mut folder.items)
                    .into_values()
                    .filter_map(|i| i.image),
            );
        }
        freed
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats {
            folders: self.folders.len(),
            ..Stats::default()
        };
        for folder in self.folders.values() {
            stats.in_use += usize::from(folder.users > 0);
            stats.files += folder.items.len();
            stats.images += folder.images();
        }
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: Duration = Duration::from_secs(60);

    fn stamp(modified: i64) -> Stamp {
        Stamp { modified, size: 1 }
    }

    /// A folder shown, with `count` images loaded.
    fn filled(cache: &mut ImageCache<u32>, folder: &str, count: u32) {
        cache.enter(folder);
        for i in 0..count {
            let name = i.to_string();
            cache.ask(folder, &name, stamp(0));
            assert_eq!(cache.loaded(folder, &name, stamp(0), Some(i)), None);
        }
    }

    #[test]
    fn only_the_folders_left_and_chosen_are_dropped() {
        let mut cache = ImageCache::<u32>::default();
        filled(&mut cache, "a|32", 2);
        filled(&mut cache, "b|32", 1);
        filled(&mut cache, "a|16", 1);
        cache.leave("a|32", Instant::now());
        cache.leave("a|16", Instant::now());
        let mut freed = cache.drop_folders(|key| key.ends_with("|32"));
        freed.sort_unstable();
        assert_eq!(freed, [0, 1], "b|32 is still shown, a|16 is another size");
        assert_eq!(cache.stats().folders, 2);
    }

    #[test]
    fn an_image_is_asked_for_once_and_then_there() {
        let mut cache = ImageCache::<u32>::default();
        assert_eq!(cache.ask("a", "x", stamp(0)), (None, Load::No), "not shown");
        cache.enter("a");
        assert_eq!(cache.ask("a", "x", stamp(0)), (None, Load::Start));
        assert_eq!(cache.ask("a", "x", stamp(0)), (None, Load::Waiting));
        assert_eq!(cache.loaded("a", "x", stamp(0), Some(7)), None);
        assert_eq!(cache.ask("a", "x", stamp(0)), (Some(7), Load::No));
    }

    #[test]
    fn a_file_without_an_image_is_not_asked_for_again() {
        let mut cache = ImageCache::<u32>::default();
        cache.enter("a");
        cache.ask("a", "x", stamp(0));
        cache.loaded("a", "x", stamp(0), None);
        assert_eq!(cache.ask("a", "x", stamp(0)), (None, Load::No));
        assert_eq!(cache.ask("a", "x", stamp(1)), (None, Load::Start));
    }

    #[test]
    fn a_changed_file_keeps_its_image_until_the_new_one() {
        let mut cache = ImageCache::<u32>::default();
        filled(&mut cache, "a", 1);
        assert_eq!(cache.ask("a", "0", stamp(1)), (Some(0), Load::Start));
        assert_eq!(
            cache.loaded("a", "0", stamp(0), Some(8)),
            Some(8),
            "what was asked before the change is not wanted"
        );
        assert_eq!(cache.loaded("a", "0", stamp(1), Some(9)), Some(0));
        cache.forget("a");
        assert_eq!(cache.ask("a", "0", stamp(1)), (Some(9), Load::Start));
        assert_eq!(cache.loaded("a", "0", stamp(1), None), Some(9));
    }

    #[test]
    fn an_abandoned_load_starts_again() {
        let mut cache = ImageCache::<u32>::default();
        cache.enter("a");
        cache.ask("a", "x", stamp(0));
        cache.abandon("a", "x", stamp(0));
        assert_eq!(cache.ask("a", "x", stamp(0)), (None, Load::Start));
    }

    #[test]
    fn a_folder_left_is_kept_for_the_delay_and_coming_back_keeps_it() {
        let mut cache = ImageCache::default();
        let start = Instant::now();
        filled(&mut cache, "a", 2);
        cache.enter("a");
        cache.leave("a", start);
        assert_eq!(cache.next_due(DELAY), None, "another list shows it");
        cache.leave("a", start);
        assert_eq!(cache.next_due(DELAY), Some(start + DELAY));
        let almost = start + DELAY - Duration::from_millis(1);
        assert!(cache.sweep(almost, DELAY, 100).is_empty());
        cache.enter("a");
        assert!(cache.sweep(start + DELAY * 2, DELAY, 100).is_empty());
        cache.leave("a", start);
        let mut freed = cache.sweep(start + DELAY, DELAY, 100);
        freed.sort();
        assert_eq!(freed, [0, 1]);
        assert_eq!(cache.stats(), Stats::default());
    }

    #[test]
    fn over_the_budget_the_longest_left_goes_first() {
        let mut cache = ImageCache::default();
        let start = Instant::now();
        for (seconds, folder) in ["a", "b", "c"].into_iter().enumerate() {
            filled(&mut cache, folder, 3);
            cache.leave(folder, start + Duration::from_secs(seconds as u64));
        }
        filled(&mut cache, "shown", 50);
        let soon = start + Duration::from_secs(3);
        assert_eq!(cache.sweep(soon, DELAY, 6).len(), 3, "a, for the other two");
        assert!(cache.ask("b", "0", stamp(0)).0.is_some());
        assert_eq!(cache.sweep(soon, DELAY, 0).len(), 6);
        assert_eq!(cache.stats().images, 50, "what is shown is not counted");
    }

    #[test]
    fn a_result_for_a_folder_left_is_cached_and_for_one_dropped_is_freed() {
        let mut cache = ImageCache::<u32>::default();
        let now = Instant::now();
        cache.enter("a");
        cache.ask("a", "x", stamp(0));
        cache.ask("a", "y", stamp(0));
        cache.leave("a", now);
        assert_eq!(cache.loaded("a", "x", stamp(0), Some(1)), None);
        assert_eq!(cache.trim(), [1]);
        assert_eq!(cache.loaded("a", "y", stamp(0), Some(2)), Some(2));
    }

    #[test]
    fn trim_keeps_what_is_shown_and_clear_does_not() {
        let mut cache = ImageCache::default();
        filled(&mut cache, "a", 1);
        filled(&mut cache, "b", 2);
        cache.leave("b", Instant::now());
        assert_eq!(cache.trim().len(), 2);
        assert_eq!(cache.clear(), [0]);
        assert_eq!(cache.ask("a", "0", stamp(0)), (None, Load::Start));
    }

    #[test]
    fn a_folder_left_with_nothing_is_not_kept() {
        let mut cache = ImageCache::<u32>::default();
        cache.enter("a");
        cache.leave("a", Instant::now());
        assert_eq!(cache.next_due(DELAY), None);
        assert_eq!(folder_key(r"C:\Dev\"), r"c:\dev");
    }
}
