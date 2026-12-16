//! The internal clipboard: the list cut and copy fill when it is on, leaving
//! Windows' clipboard alone. Bounded in entries and in bytes. No window: the
//! panel is `clipboard/panel.rs`.

pub(crate) mod panel;

pub(crate) use crate::config::clipboard::{Settings, System};

/// The entries, the newest first.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct History {
    entries: Vec<String>,
    /// The one `paste` takes: the newest, unless another was picked.
    current: usize,
}

impl History {
    /// Puts `text` first; the same text further down is not kept twice, and
    /// the oldest go when the list is over a bound. `false` for a text that is
    /// empty or larger than the list may be: it is left as it was.
    pub(crate) fn push(&mut self, text: String, settings: &Settings) -> bool {
        if text.is_empty() || text.len() as u64 > settings.max_size {
            return false;
        }
        self.entries.retain(|entry| *entry != text);
        self.entries.insert(0, text);
        self.current = 0;
        self.trim(settings);
        true
    }

    /// Drops what is over the bounds, the oldest first.
    pub(crate) fn trim(&mut self, settings: &Settings) {
        self.entries.truncate(settings.entries);
        let mut bytes = 0;
        let fit = self.entries.iter().take_while(|entry| {
            bytes += entry.len() as u64;
            bytes <= settings.max_size
        });
        let fit = fit.count();
        self.entries.truncate(fit);
        self.current = self.current.min(self.entries.len().saturating_sub(1));
    }

    /// The place of the entry `paste` takes.
    pub(crate) fn current(&self) -> usize {
        self.current
    }

    pub(crate) fn pick(&mut self, index: usize) {
        if index < self.entries.len() {
            self.current = index;
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(String::as_str)
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn remove(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        self.entries.remove(index);
        // The same entry stays picked; the next older if it was the one gone.
        let before = usize::from(index < self.current);
        self.current = (self.current - before).min(self.entries.len().saturating_sub(1));
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.current = 0;
    }

    /// For the disk: each entry after its length on a line. Any text goes
    /// through, line breaks and `NUL` included.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in &self.entries {
            out.extend_from_slice(format!("{}\n", entry.len()).as_bytes());
            out.extend_from_slice(entry.as_bytes());
        }
        out
    }

    /// What [`History::encode`] wrote, within the bounds; what follows a
    /// damaged entry is left out.
    pub(crate) fn decode(bytes: &[u8], settings: &Settings) -> Self {
        let mut entries = Vec::new();
        let mut rest = bytes;
        while let Some(end) = rest.iter().position(|&b| b == b'\n') {
            let length = std::str::from_utf8(&rest[..end])
                .ok()
                .and_then(|n| n.parse().ok());
            let after = &rest[end + 1..];
            let Some((entry, next)) = length.and_then(|n: usize| after.split_at_checked(n)) else {
                break;
            };
            let Ok(entry) = std::str::from_utf8(entry) else {
                break;
            };
            entries.push(entry.to_string());
            rest = next;
        }
        let mut history = Self {
            entries,
            current: 0,
        };
        history.trim(settings);
        history
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(history: &History) -> Vec<&str> {
        (0..history.len()).filter_map(|i| history.get(i)).collect()
    }

    #[test]
    fn the_newest_is_first_and_the_bounds_drop_the_oldest() {
        let settings = Settings {
            entries: 3,
            max_size: 10,
            ..Settings::default()
        };
        let mut history = History::default();
        for text in ["a", "b", "c", "a", "d"] {
            assert!(history.push(text.to_string(), &settings));
        }
        assert_eq!(all(&history), ["d", "a", "c"]);
        assert!(history.push("12345678".to_string(), &settings));
        assert_eq!(all(&history), ["12345678", "d", "a"], "10 bytes in all");
        assert!(!history.push("12345678901".to_string(), &settings));
        assert!(!history.push(String::new(), &settings));
        assert_eq!(history.len(), 3);
    }

    #[test]
    fn the_picked_entry_stays_until_something_new_is_copied() {
        let settings = Settings::default();
        let mut history = History::default();
        for text in ["a", "b", "c"] {
            history.push(text.to_string(), &settings);
        }
        history.pick(2);
        history.remove(0);
        assert_eq!(history.get(history.current()), Some("a"));
        history.remove(1);
        assert_eq!(
            history.get(history.current()),
            Some("b"),
            "the one picked is gone"
        );
        history.push("d".to_string(), &settings);
        assert_eq!(history.get(history.current()), Some("d"));
        history.pick(9);
        assert_eq!(history.current(), 0);
    }

    #[test]
    fn what_is_kept_comes_back() {
        let settings = Settings::default();
        let mut history = History::default();
        for text in ["one\ntwo", "3\n\0x", "é€"] {
            history.push(text.to_string(), &settings);
        }
        let written = history.encode();
        assert_eq!(History::decode(&written, &settings), history);
        let cut = History::decode(&written[..written.len() - 1], &settings);
        assert_eq!(all(&cut), ["é€", "3\n\0x"], "the damaged one is left out");
        assert!(History::decode(b"nonsense", &settings).is_empty());
    }
}
