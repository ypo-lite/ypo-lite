//! The light list's selection: **one bit for each entry** of the listing, by
//! the entry's own number, so that a sort or a filter would carry it over.

#[derive(Default)]
pub struct Selection {
    bits: Vec<u64>,
    count: usize,
}

impl Selection {
    pub fn new(entries: usize) -> Self {
        Self {
            bits: vec![0; entries.div_ceil(64)],
            count: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn has(&self, entry: usize) -> bool {
        self.bits
            .get(entry / 64)
            .is_some_and(|word| word & (1 << (entry % 64)) != 0)
    }

    pub fn set(&mut self, entry: usize, on: bool) {
        if self.has(entry) == on {
            return;
        }
        let Some(word) = self.bits.get_mut(entry / 64) else {
            return;
        };
        *word ^= 1 << (entry % 64);
        if on {
            self.count += 1;
        } else {
            self.count -= 1;
        }
    }

    pub fn clear(&mut self) {
        self.bits.fill(0);
        self.count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_set_is_counted_once() {
        let mut selection = Selection::new(130);
        selection.set(0, true);
        selection.set(64, true);
        selection.set(129, true);
        selection.set(129, true);
        assert_eq!(selection.count(), 3);
        assert!(selection.has(64));
        assert!(!selection.has(65));
        selection.set(64, false);
        selection.set(64, false);
        assert_eq!(selection.count(), 2);
        selection.clear();
        assert_eq!(selection.count(), 0);
        assert!(!selection.has(0));
    }

    #[test]
    fn an_entry_there_is_not_is_left_alone() {
        let mut selection = Selection::new(10);
        selection.set(1_000, true);
        assert_eq!(selection.count(), 0);
        assert!(!selection.has(1_000));
    }
}
