//! The text a tab is written as: carried between windows (`encode`,
//! `decode`) and kept in the session (`write_entries`, [`EntryReader`]).

use super::*;

/// The first line of tabs carried between windows (the version may change
/// between builds: a window of an older build ignores what it cannot read).
pub(super) const CARRY_HEADER: &str = "y-plore tabs 1";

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
/// which the state file uses too. A displayed partner is not carried (its
/// pair ends, DP2); one moved in is.
pub fn encode(drop_x: i32, entries: &[Entry]) -> String {
    let mut out = format!("{CARRY_HEADER}\nx {drop_x}\n");
    for entry in entries {
        write_entry(&mut out, entry);
    }
    out
}

/// A window's tabs as lines ([`write_entry`]'s), each displayed partner
/// written as its place among them (`second <n>`, from 0), which
/// [`number_read`] turns back into an id.
pub fn write_entries(out: &mut String, entries: &[Entry]) {
    for entry in entries {
        let place = entry
            .shown()
            .and_then(|id| entries.iter().position(|e| e.id == id));
        write_tab(out, entry, place);
    }
}

/// One tab as lines: `tab`, what it holds, and its folder (`at`) last. A
/// partner moved in is written first, marked `inside`, and belongs to the tab
/// that follows it; a displayed partner is left out (see [`write_entries`]).
pub fn write_entry(out: &mut String, entry: &Entry) {
    write_tab(out, entry, None);
}

fn write_tab(out: &mut String, entry: &Entry, partner_place: Option<usize>) {
    if let Some(Second::Inside(partner)) = &entry.second {
        write_lines(out, partner, true, None);
    }
    write_lines(out, entry, false, partner_place);
}

fn write_lines(out: &mut String, entry: &Entry, inside: bool, partner_place: Option<usize>) {
    let tab = &entry.tab;
    out.push_str("tab\n");
    if inside {
        out.push_str("inside\n");
    }
    if entry.pinned {
        out.push_str("pinned\n");
    }
    if let Some(place) = partner_place {
        out.push_str(&format!("second {place}\n"));
    }
    if entry.second.is_some() && entry.split != DEFAULT_SPLIT {
        out.push_str(&format!("split {}\n", entry.split));
    }
    if entry.second.is_some() && entry.second_off {
        out.push_str("second-off\n");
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
    // Only when it is not the default, so that older files read the same.
    if !tab.folders_first() {
        out.push_str("folders mixed\n");
    }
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
/// another format (the carried text, the state file). A tab marked `inside`
/// is held, and given to the next tab as its partner moved in. (A build
/// without dual pane reads it as a tab of its own.)
#[derive(Default)]
pub struct EntryReader {
    inside: bool,
    /// A partner moved in, read, waiting for its owner.
    held: Option<Entry>,
    second: Option<u64>,
    split: Option<u16>,
    second_off: bool,
    pinned: bool,
    back: Vec<String>,
    forward: Vec<String>,
    sort: Option<(SortKey, bool)>,
    /// `folders mixed`: not listed before the files.
    mixed: bool,
    display: Display,
    memory: ViewMemory,
    tree: TabTree,
}

impl EntryReader {
    /// One line, split as `key value`.
    pub fn line(&mut self, key: &str, value: &str) -> TabLine {
        match key {
            "tab" => {
                let held = self.held.take();
                *self = Self::default();
                self.held = held;
            }
            "inside" => self.inside = true,
            "pinned" => self.pinned = true,
            "second-off" => self.second_off = true,
            "second" => self.second = value.parse().ok(),
            "split" => self.split = value.parse().ok(),
            "back" => self.back.push(value.to_string()),
            "forward" => self.forward.push(value.to_string()),
            "sort" => {
                let (name, order) = value.split_once(' ').unwrap_or((value, "asc"));
                if let Some(key) = sort_key(name) {
                    self.sort = Some((key, order == "desc"));
                }
            }
            "folders" => self.mixed = value == "mixed",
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
                let mut read = std::mem::take(self);
                let held = read.held.take();
                let second = match (read.inside, held) {
                    // A partner moved in has none of its own.
                    (true, _) => None,
                    (false, Some(partner)) => Some(Second::Inside(Box::new(partner))),
                    (false, None) => read.second.map(Second::Shown),
                };
                let entry = Entry {
                    id: 0,
                    tab: Tab::with_history(
                        value,
                        read.back,
                        read.forward,
                        read.sort.unwrap_or((SortKey::Name, false)),
                    )
                    .with_display(read.display)
                    .with_folders_first(!read.mixed),
                    memory: read.memory,
                    tree: read.tree,
                    pinned: read.pinned,
                    second,
                    split: read.split.unwrap_or(DEFAULT_SPLIT).min(1000),
                    second_off: read.second_off,
                };
                if read.inside {
                    self.held = Some(entry);
                    return TabLine::Read;
                }
                return TabLine::Done(Box::new(entry));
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
