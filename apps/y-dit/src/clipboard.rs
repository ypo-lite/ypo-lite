//! The internal clipboard: the list cut and copy fill when it is on, leaving
//! Windows' clipboard alone. Bounded in entries and in bytes. No window: the
//! panel is `clipboard/panel.rs`.

pub mod panel;

/// What happens to text copied in another program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum System {
    /// It stays apart: `paste-system` pastes it.
    #[default]
    Separate,
    /// It becomes the newest entry.
    Import,
    /// It is in the panel's own entry, and nowhere else.
    Panel,
}

/// `<clipboard internal keep entries max-size system/>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Whether y-dit starts with its own list.
    pub internal: bool,
    /// The list is written to disk and back at the next start.
    pub keep: bool,
    pub entries: usize,
    /// The bytes of all the entries together.
    pub max_size: u64,
    pub system: System,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            internal: false,
            keep: false,
            entries: 50,
            max_size: 16 * 1024 * 1024,
            system: System::Separate,
        }
    }
}

/// The entries, the newest first.
#[derive(Debug, Default, PartialEq)]
pub struct History {
    entries: Vec<String>,
    /// The one `paste` takes: the newest, unless another was picked.
    current: usize,
}

impl History {
    /// Puts `text` first; the same text further down is not kept twice, and
    /// the oldest go when the list is over a bound. `false` for a text that is
    /// empty or larger than the list may be: it is left as it was.
    pub fn push(&mut self, text: String, settings: &Settings) -> bool {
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
    pub fn trim(&mut self, settings: &Settings) {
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
    pub fn current(&self) -> usize {
        self.current
    }

    pub fn pick(&mut self, index: usize) {
        if index < self.entries.len() {
            self.current = index;
        }
    }

    pub fn get(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn remove(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        self.entries.remove(index);
        // The same entry stays picked; the next older if it was the one gone.
        let before = usize::from(index < self.current);
        self.current = (self.current - before).min(self.entries.len().saturating_sub(1));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.current = 0;
    }

    /// For the disk: each entry after its length on a line. Any text goes
    /// through, line breaks and `NUL` included.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in &self.entries {
            out.extend_from_slice(format!("{}\n", entry.len()).as_bytes());
            out.extend_from_slice(entry.as_bytes());
        }
        out
    }

    /// What [`History::encode`] wrote, within the bounds; what follows a
    /// damaged entry is left out.
    pub fn decode(bytes: &[u8], settings: &Settings) -> Self {
        let mut entries = Vec::new();
        let mut rest = bytes;
        while let Some(end) = rest.iter().position(|&b| b == b'\n') {
            let length = std::str::from_utf8(&rest[..end]).ok().and_then(|n| n.parse().ok());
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
        let mut history = Self { entries, current: 0 };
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
        assert_eq!(history.get(history.current()), Some("b"), "the one picked is gone");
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
