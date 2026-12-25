//! The state of one tab, with no window handles (phase 1, see
//! `docs/design/skeleton.md`): where it is, the back and forward history,
//! how it is sorted. Everything the navigation commands decide is here, so it
//! is tested without a window.
//!
//! Paths are plain `String`s in the form the address bar shows: `C:\dir`, a
//! drive root `C:\`, a share `\\server\share\dir`, `\\wsl.localhost\…`. No
//! trailing separator except on a drive root.
pub mod complete;
pub mod display;
pub mod gobox;
pub mod history;
pub mod names;

use crate::list::read::SortKey;
use display::Display;

/// The start page's location (phase 4, slice 14, D14): a tab may be on it as
/// on a folder (history, session, carried to another window). Never a
/// Windows path: no folder name has a `:` but a drive's.
pub const START: &str = "start:";

/// Whether `location` is the start page, not a folder.
pub fn is_start(location: &str) -> bool {
    location.eq_ignore_ascii_case(START)
}

/// The same folder, ignoring ASCII case and a trailing separator.
pub fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

/// A folder's name for a new favourite: its last part, or the drive (`C:`).
pub fn default_name(path: &str) -> String {
    let trimmed = path.trim_end_matches('\\');
    match trimmed.rsplit_once('\\') {
        Some((_, last)) if !last.is_empty() => last.to_string(),
        _ => trimmed.to_string(),
    }
}

/// A folder path in its canonical form: `/` turned into `\`, no trailing
/// separator, except that `C:` and `C:\` both become `C:\` (a bare `C:` means
/// "the current directory of C:", never what is meant here).
pub fn normalize(path: &str) -> String {
    let mut path = path.replace('/', "\\");
    while path.len() > 3 && path.ends_with('\\') {
        path.pop();
    }
    if path.len() == 2 && path.ends_with(':') {
        path.push('\\');
    }
    path
}

/// The folder above `path`, `None` at a drive root or a share root.
pub fn parent(path: &str) -> Option<String> {
    if is_start(path) {
        return None;
    }
    let path = normalize(path);
    let above = complete::parent(&format!("{}\\", path.trim_end_matches('\\')))?;
    Some(normalize(&above))
}

pub use y_core::text::join_path as join;

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian (the
/// list's dates, the menu's previous sessions).
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The last component, for a tab's title: `C:\Dev\ypo-lite` → `ypo-lite`, a
/// drive root keeps its drive, `C:\`.
pub fn title(path: &str) -> String {
    if is_start(path) {
        return "Start".to_string();
    }
    let path = normalize(path);
    match path.trim_end_matches('\\').rsplit('\\').next() {
        Some(last) if !last.is_empty() && !path.ends_with(":\\") => last.to_string(),
        _ => path,
    }
}

/// A breadcrumb segment: what it shows and the folder it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub label: String,
    /// The folder, in the canonical form of [`normalize`]: no trailing `\`
    /// except on a drive root.
    pub path: String,
}

/// The breadcrumb of `dir`: the root (`C:`, or `\\server\share` as one
/// segment), then one segment per folder.
pub fn segments(dir: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    // The start page has no path to show.
    if is_start(dir) || dir.is_empty() {
        return out;
    }
    let (root, rest) = if let Some(unc) = dir.strip_prefix("\\\\") {
        let mut parts = unc.splitn(3, '\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        (format!("\\\\{server}\\{share}"), parts.next().unwrap_or(""))
    } else {
        let cut = dir.find('\\').unwrap_or(dir.len());
        (dir[..cut].to_string(), dir.get(cut + 1..).unwrap_or(""))
    };
    let mut path = format!("{root}\\");
    out.push(Segment {
        label: root,
        path: path.clone(),
    });
    for part in rest.split('\\').filter(|p| !p.is_empty()) {
        path.push_str(part);
        out.push(Segment {
            label: part.to_string(),
            path: path.clone(),
        });
        path.push('\\');
    }
    out
}

/// One tab: a location, its history, its sort, its display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    location: String,
    back: Vec<String>,
    forward: Vec<String>,
    sort: (SortKey, bool),
    /// Folders are listed before the files (the default), or among them.
    folders_first: bool,
    display: Display,
}

/// On the start page, with no history.
impl Default for Tab {
    fn default() -> Self {
        Tab::new(START)
    }
}

impl Tab {
    pub fn new(location: &str) -> Self {
        Self {
            location: normalize(location),
            back: Vec::new(),
            forward: Vec::new(),
            sort: (SortKey::Name, false),
            folders_first: true,
            display: Display::default(),
        }
    }

    /// A tab put back together from its parts (a tab carried to another
    /// window, see `tabs::encode`).
    pub fn with_history(
        location: &str,
        back: Vec<String>,
        forward: Vec<String>,
        sort: (SortKey, bool),
    ) -> Self {
        Self {
            location: normalize(location),
            back,
            forward,
            sort,
            folders_first: true,
            display: Display::default(),
        }
    }

    /// The back steps, the oldest first.
    pub fn back_steps(&self) -> &[String] {
        &self.back
    }

    /// The forward steps, the farthest first (the next one is the last).
    pub fn forward_steps(&self) -> &[String] {
        &self.forward
    }

    pub fn location(&self) -> &str {
        &self.location
    }

    pub fn title(&self) -> String {
        title(&self.location)
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn can_go_up(&self) -> bool {
        parent(&self.location).is_some()
    }

    /// Goes to `path`, which becomes a new step of the history (and ends the
    /// forward one). The same folder again is not a step. Returns whether the
    /// location changed.
    pub fn go_to(&mut self, path: &str) -> bool {
        let path = normalize(path);
        if path.eq_ignore_ascii_case(&self.location) {
            return false;
        }
        self.back.push(std::mem::replace(&mut self.location, path));
        self.forward.clear();
        true
    }

    /// One folder up, as a step of the history. `false` at a root.
    pub fn up(&mut self) -> bool {
        match parent(&self.location) {
            Some(above) => self.go_to(&above),
            None => false,
        }
    }

    /// Back one step; the place left becomes the forward step.
    pub fn go_back(&mut self) -> bool {
        match self.back.pop() {
            Some(previous) => {
                self.forward
                    .push(std::mem::replace(&mut self.location, previous));
                true
            }
            None => false,
        }
    }

    pub fn go_forward(&mut self) -> bool {
        match self.forward.pop() {
            Some(next) => {
                self.back.push(std::mem::replace(&mut self.location, next));
                true
            }
            None => false,
        }
    }

    pub fn sort(&self) -> (SortKey, bool) {
        self.sort
    }

    /// A click on a column: the same column reverses the order; another one
    /// starts ascending for the name and the git status (the most urgent
    /// first), descending for the others (newest and biggest first).
    pub fn sort_by(&mut self, key: SortKey) {
        let descending = if self.sort.0 == key {
            !self.sort.1
        } else {
            !matches!(key, SortKey::Name | SortKey::Git)
        };
        self.sort = (key, descending);
    }

    /// The sort as chosen in the view menu: the key and the direction at once.
    pub fn set_sort(&mut self, key: SortKey, descending: bool) {
        self.sort = (key, descending);
    }

    pub fn folders_first(&self) -> bool {
        self.folders_first
    }

    /// The same tab, with its folders listed first or among the files: what a
    /// tab carried, restored or opened starts with.
    pub fn with_folders_first(mut self, first: bool) -> Self {
        self.folders_first = first;
        self
    }

    pub fn set_folders_first(&mut self, first: bool) {
        self.folders_first = first;
    }

    pub fn display(&self) -> Display {
        self.display
    }

    /// The same tab, shown as `display`: what a tab carried, restored or
    /// opened from another starts with.
    pub fn with_display(mut self, display: Display) -> Self {
        self.display = display;
        self
    }

    pub fn set_display(&mut self, display: Display) {
        self.display = display;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_start_page_is_a_location_with_no_parent_and_no_path() {
        assert!(is_start(START) && is_start("Start:") && !is_start(r"C:\"));
        assert_eq!(normalize(START), START);
        assert_eq!(title(START), "Start");
        assert_eq!(parent(START), None);
        assert!(segments(START).is_empty() && segments("").is_empty());
        let mut tab = Tab::new(START);
        assert!(!tab.can_go_up() && !tab.up());
        assert!(tab.go_to(r"D:\"));
        assert!(tab.go_back(), "back to the start page");
        assert!(is_start(tab.location()));
    }

    use super::*;

    #[test]
    fn paths_are_normalized() {
        assert_eq!(normalize("C:/Users/me/"), "C:\\Users\\me");
        assert_eq!(normalize("C:"), "C:\\");
        assert_eq!(normalize("C:\\"), "C:\\");
        assert_eq!(normalize("\\\\srv\\share\\dir\\"), "\\\\srv\\share\\dir");
    }

    #[test]
    fn up_stops_at_roots() {
        assert_eq!(parent("C:\\Users\\me").as_deref(), Some("C:\\Users"));
        assert_eq!(parent("C:\\Users").as_deref(), Some("C:\\"));
        assert_eq!(parent("C:\\"), None);
        assert_eq!(
            parent("\\\\srv\\share\\dir").as_deref(),
            Some("\\\\srv\\share")
        );
        assert_eq!(parent("\\\\srv\\share"), None);
        assert_eq!(
            parent("\\\\wsl.localhost\\Ubuntu\\home").as_deref(),
            Some("\\\\wsl.localhost\\Ubuntu")
        );
    }

    #[test]
    fn a_title_is_the_last_component() {
        assert_eq!(title("C:\\Dev\\ypo-lite"), "ypo-lite");
        assert_eq!(title("C:\\"), "C:\\");
        assert_eq!(title("\\\\srv\\share"), "share");
    }

    #[test]
    fn the_breadcrumb_has_a_segment_per_folder() {
        let labels = |dir: &str| {
            segments(dir)
                .into_iter()
                .map(|s| s.label)
                .collect::<Vec<_>>()
        };
        assert_eq!(labels("C:\\Dev\\ypo-lite"), ["C:", "Dev", "ypo-lite"]);
        assert_eq!(labels("C:\\"), ["C:"]);
        // A share is one segment, not two.
        assert_eq!(labels("\\\\srv\\share\\a\\b"), ["\\\\srv\\share", "a", "b"]);
        let last = segments("C:\\Dev\\ypo-lite").pop().unwrap();
        assert_eq!(last.path, "C:\\Dev\\ypo-lite");
        assert_eq!(segments("C:\\Dev")[0].path, "C:\\");
        assert_eq!(segments("\\\\srv\\share\\a")[0].path, "\\\\srv\\share\\");
    }

    #[test]
    fn join_adds_one_separator() {
        assert_eq!(join("C:\\Users", "me"), "C:\\Users\\me");
        assert_eq!(join("C:\\", "Users"), "C:\\Users");
    }

    #[test]
    fn history_goes_back_and_forward() {
        let mut tab = Tab::new("C:\\a");
        assert!(!tab.can_go_back() && !tab.can_go_forward());
        assert!(tab.go_to("C:\\a\\b"));
        assert!(tab.go_to("C:\\a\\b\\c"));
        assert_eq!(tab.location(), "C:\\a\\b\\c");

        assert!(tab.go_back());
        assert_eq!(tab.location(), "C:\\a\\b");
        assert!(tab.go_back());
        assert_eq!(tab.location(), "C:\\a");
        assert!(!tab.go_back());

        assert!(tab.go_forward());
        assert_eq!(tab.location(), "C:\\a\\b");
        // A new step ends the forward history.
        assert!(tab.go_to("C:\\x"));
        assert!(!tab.can_go_forward());
        assert!(tab.go_back());
        assert_eq!(tab.location(), "C:\\a\\b");
    }

    #[test]
    fn the_same_folder_is_not_a_step() {
        let mut tab = Tab::new("C:\\a");
        assert!(!tab.go_to("c:\\A\\"));
        assert!(!tab.can_go_back());
    }

    #[test]
    fn up_is_a_step_of_the_history() {
        let mut tab = Tab::new("C:\\a\\b");
        assert!(tab.up());
        assert_eq!(tab.location(), "C:\\a");
        assert!(tab.go_back());
        assert_eq!(tab.location(), "C:\\a\\b");
        let mut root = Tab::new("C:\\");
        assert!(!root.up() && !root.can_go_up());
    }

    #[test]
    fn a_column_click_toggles_or_switches_the_sort() {
        let mut tab = Tab::new("C:\\");
        assert_eq!(tab.sort(), (SortKey::Name, false));
        tab.sort_by(SortKey::Name);
        assert_eq!(tab.sort(), (SortKey::Name, true));
        tab.sort_by(SortKey::Size);
        assert_eq!(tab.sort(), (SortKey::Size, true), "biggest first");
        tab.sort_by(SortKey::Size);
        assert_eq!(tab.sort(), (SortKey::Size, false));
        tab.sort_by(SortKey::Name);
        assert_eq!(tab.sort(), (SortKey::Name, false));
    }
}
