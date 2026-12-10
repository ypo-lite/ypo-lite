//! The state of the go-to box with its terminal-style completion (phase 1,
//! milestone M3; the behaviour is the one spike S8 settled on, see "Getting
//! to a folder fast" in `docs/design/file-explorer.md`). No window and no disk
//! access here: the text comes in, the text to show comes out, and the folder
//! to list is asked for, so the UI thread never reads a folder and everything
//! is tested without a window.
//!
//! The box holds a path; what follows its last `\` is the *fragment*, which
//! filters the subfolders of the folder before it (the *base*). Tab completes
//! as a terminal does; ↓ and ↑ move through the suggestions; `\` or `/` on a
//! selected one goes into it; Space is just a space.

use std::collections::HashMap;
use std::time::Duration;

use crate::model::complete::{self, Folder, Split};

/// How the listing of the base folder stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// Asked for, not here yet (a slow share, a stopped distribution).
    Loading,
    Ready(Duration),
    Failed(String),
}

/// What Tab asks the box to do.
#[derive(Debug, PartialEq, Eq)]
pub enum TabAction {
    Nothing,
    /// Show this text; the cycling through the matches goes on.
    Show(String),
    /// Show this text and treat it as typed (its folder is listed next).
    Complete(String),
}

/// A listing the box keeps.
struct Lookup {
    base: String,
    folders: Vec<Folder>,
    elapsed: Duration,
    error: Option<String>,
}

pub struct GoBox {
    split: Split,
    folders: Vec<Folder>,
    /// Indices into `folders`, best first.
    matches: Vec<usize>,
    /// Index into `matches`.
    selected: Option<usize>,
    /// The text we last put in the box: a change notification for it is
    /// ours, not typing.
    shown: String,
    listed: Listed,
    /// Folders listed during this box session.
    cache: HashMap<String, Lookup>,
    /// Said in the suggestions' header instead of a beep.
    notice: Option<String>,
}

impl Default for GoBox {
    fn default() -> Self {
        Self::new()
    }
}

impl GoBox {
    pub fn new() -> Self {
        Self {
            split: Split {
                base: String::new(),
                fragment: String::new(),
            },
            folders: Vec::new(),
            matches: Vec::new(),
            selected: None,
            shown: String::new(),
            listed: Listed::Loading,
            cache: HashMap::new(),
            notice: None,
        }
    }

    /// The text the box should hold now: set by us, so not typing.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    pub fn base(&self) -> &str {
        &self.split.base
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn is_selected(&self) -> bool {
        self.selected.is_some()
    }

    /// The suggestions, best first: name and whether the folder is hidden.
    pub fn rows(&self) -> Vec<(&str, bool)> {
        self.matches
            .iter()
            .map(|&i| (self.folders[i].name.as_str(), self.folders[i].hidden))
            .collect()
    }

    fn name_at(&self, row: usize) -> &str {
        &self.folders[self.matches[row]].name
    }

    /// The text changed (typed, or put by us and now being taken as typed):
    /// new split, suggestions ranked. Returns the folder to list when it is a
    /// new one that was not listed yet in this session.
    pub fn type_text(&mut self, text: &str, current: &str) -> Option<String> {
        self.shown = text.to_string();
        self.notice = None;
        let split = complete::split(text, current);
        let mut request = None;
        if !split.base.eq_ignore_ascii_case(&self.split.base) || self.listed == Listed::Loading {
            let key = split.base.to_lowercase();
            match self.cache.get(&key) {
                Some(kept) => {
                    self.folders = kept.folders.clone();
                    self.listed = match &kept.error {
                        Some(error) => Listed::Failed(error.clone()),
                        None => Listed::Ready(kept.elapsed),
                    };
                }
                None => {
                    self.folders.clear();
                    self.listed = Listed::Loading;
                    request = Some(split.base.clone());
                }
            }
        }
        self.matches = complete::rank(&self.folders, &split.fragment);
        self.split = split;
        self.selected = None;
        request
    }

    /// The listing of `base` arrived (from the worker). Ignored if the box
    /// moved on to another folder meanwhile.
    pub fn folders_ready(
        &mut self,
        base: &str,
        result: Result<Vec<Folder>, String>,
        elapsed: Duration,
    ) {
        let (folders, error) = match result {
            Ok(folders) => (folders, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        self.cache.insert(
            base.to_lowercase(),
            Lookup {
                base: base.to_string(),
                folders: folders.clone(),
                elapsed,
                error: error.clone(),
            },
        );
        if !base.eq_ignore_ascii_case(&self.split.base) {
            return;
        }
        self.folders = folders;
        self.listed = match error {
            Some(error) => Listed::Failed(error),
            None => Listed::Ready(elapsed),
        };
        self.matches = complete::rank(&self.folders, &self.split.fragment);
        self.selected = None;
    }

    /// ↓ / ↑ (and Tab while cycling): the text of the next suggestion,
    /// wrapping around. `None` when there is none.
    pub fn select(&mut self, step: isize) -> Option<String> {
        let n = self.matches.len();
        if n == 0 {
            return None;
        }
        let next = match self.selected {
            None if step >= 0 => 0,
            None => n - 1,
            Some(i) => (i as isize + step).rem_euclid(n as isize) as usize,
        };
        self.selected = Some(next);
        self.shown = format!("{}{}", self.split.base, self.name_at(next));
        Some(self.shown.clone())
    }

    /// Tab, as in a terminal. While cycling through the matches it goes on
    /// to the next. Otherwise: one folder starts with what is typed, complete
    /// it and go into it; several, complete what they share; nothing more to
    /// complete, start cycling. Shift+Tab goes back through the matches.
    pub fn tab(&mut self, back: bool) -> TabAction {
        if self.selected.is_some() || back {
            return match self.select(if back { -1 } else { 1 }) {
                Some(text) => TabAction::Show(text),
                None => TabAction::Nothing,
            };
        }
        let typed = &self.split.fragment;
        let wanted = typed.to_lowercase();
        // Only the folders that begin with the text can be completed to; the
        // ones that merely contain it are for cycling.
        let names: Vec<&str> = self
            .matches
            .iter()
            .map(|&i| self.folders[i].name.as_str())
            .filter(|name| name.to_lowercase().starts_with(&wanted))
            .collect();
        match names.as_slice() {
            [] => match self.select(1) {
                Some(text) => TabAction::Show(text),
                None => TabAction::Nothing,
            },
            [only] => TabAction::Complete(format!("{}{only}\\", self.split.base)),
            several => {
                let shared = complete::common_prefix(several);
                if shared.chars().count() > typed.chars().count() {
                    TabAction::Complete(format!("{}{shared}", self.split.base))
                } else {
                    match self.select(1) {
                        Some(text) => TabAction::Show(text),
                        None => TabAction::Nothing,
                    }
                }
            }
        }
    }

    /// The suggestion (`row`, or the selected one) becomes part of the path:
    /// the text to show, ending with `\`, to be taken as typed.
    pub fn accept(&self, row: Option<usize>) -> Option<String> {
        let row = row.or(self.selected)?;
        (row < self.matches.len()).then(|| format!("{}{}\\", self.split.base, self.name_at(row)))
    }

    /// Back to what was typed (the selection goes): the text to show.
    pub fn drop_selection(&mut self) -> String {
        self.selected = None;
        self.shown = format!("{}{}", self.split.base, self.split.fragment);
        self.shown.clone()
    }

    /// What Enter goes to: the box's text made absolute, or the single
    /// folder the typed text matches.
    pub fn target(&self, box_text: &str, current: &str) -> String {
        let mut target = complete::expand(box_text);
        if self.selected.is_none() && self.matches.len() == 1 && !self.split.fragment.is_empty() {
            target = format!("{}{}", self.split.base, self.name_at(0));
        }
        if !target.contains(':') && !target.starts_with("\\\\") {
            target = format!("{}\\{target}", current.trim_end_matches('\\'));
        }
        target
    }

    /// The listings made of the folders on the way to `target`, itself
    /// included: the folder tree's cache takes them when the user goes
    /// there. Each is (folder, its subfolders).
    pub fn listings_on(&self, target: &str) -> Vec<(String, Vec<Folder>)> {
        let target = format!("{}\\", target.trim_end_matches('\\')).to_lowercase();
        self.cache
            .iter()
            .filter(|(key, kept)| {
                kept.error.is_none()
                    && target.starts_with(key.as_str())
                    // Not a folder's own name: the cache would take it as one.
                    && !key.split('\\').any(|part| part == "." || part == "..")
            })
            .map(|(_, kept)| (kept.base.clone(), kept.folders.clone()))
            .collect()
    }

    /// Enter went somewhere that is not a folder.
    pub fn not_a_folder(&mut self, path: &str) {
        self.notice = Some(format!("not a folder: {path}"));
    }

    /// The line above the suggestions.
    pub fn header(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        let base = &self.split.base;
        match &self.listed {
            Listed::Loading => format!("{base} · reading…"),
            Listed::Failed(error) => format!("{base} · {error}"),
            Listed::Ready(_) if self.matches.is_empty() && !self.folders.is_empty() => format!(
                "no subfolder matches “{}” · {} in {base}",
                self.split.fragment,
                self.folders.len()
            ),
            Listed::Ready(_) if self.folders.is_empty() => format!("no subfolder in {base}"),
            Listed::Ready(elapsed) => format!(
                "{} of {} folders · listed in {:.1} ms · Tab completes, ↑↓ choose, Enter goes",
                self.matches.len(),
                self.folders.len(),
                elapsed.as_secs_f64() * 1000.0
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Folder {
        Folder {
            name: name.into(),
            hidden: false,
        }
    }

    /// A box on `C:\` whose folders are listed.
    fn on_root(names: &[&str], typed: &str) -> GoBox {
        let mut go = GoBox::new();
        let request = go.type_text(&format!("C:\\{typed}"), "C:\\");
        assert_eq!(request.as_deref(), Some("C:\\"), "the base is asked for");
        go.folders_ready(
            "C:\\",
            Ok(names.iter().map(|n| folder(n)).collect()),
            Duration::from_millis(1),
        );
        go
    }

    fn rows(go: &GoBox) -> Vec<&str> {
        go.rows().into_iter().map(|(name, _)| name).collect()
    }

    #[test]
    fn typing_filters_and_a_new_base_is_asked_for_once() {
        let mut go = on_root(&["Users", "Windows", "Program Files"], "");
        assert_eq!(rows(&go), ["Users", "Windows", "Program Files"]);
        // The same base again: nothing to list.
        assert_eq!(go.type_text("C:\\u", "C:\\"), None);
        assert_eq!(rows(&go), ["Users"]);
        // Another base is asked for, and the suggestions wait for it.
        assert_eq!(
            go.type_text("C:\\Users\\", "C:\\").as_deref(),
            Some("C:\\Users\\")
        );
        assert!(rows(&go).is_empty());
        assert!(go.header().contains("reading"));
        // Back to a folder already listed in this session: from the cache.
        assert_eq!(go.type_text("C:\\", "C:\\"), None);
        assert_eq!(rows(&go).len(), 3);
    }

    #[test]
    fn the_listings_on_the_way_to_where_it_goes_are_given() {
        let mut go = on_root(&["Users"], "");
        for base in ["C:\\Users\\", "C:\\Windows\\", "C:\\Users\\me\\..\\"] {
            go.type_text(base, "C:\\");
            go.folders_ready(base, Ok(vec![folder("me")]), Duration::from_millis(1));
        }
        go.type_text("C:\\gone\\", "C:\\");
        go.folders_ready("C:\\gone\\", Err("no".into()), Duration::from_millis(1));
        let mut given: Vec<String> = go
            .listings_on("c:\\users\\ME")
            .into_iter()
            .map(|(base, _)| base)
            .collect();
        given.sort();
        assert_eq!(given, ["C:\\", "C:\\Users\\"]);
        let gone: Vec<String> = go
            .listings_on("C:\\gone")
            .into_iter()
            .map(|(base, _)| base)
            .collect();
        assert_eq!(gone, ["C:\\"], "a failed listing is not one");
    }

    #[test]
    fn a_late_listing_of_another_folder_is_kept_but_not_shown() {
        let mut go = on_root(&["Users"], "");
        go.type_text("C:\\Users\\", "C:\\");
        // The listing of `C:\` arrives again late: not what is shown now.
        go.folders_ready("C:\\", Ok(vec![folder("Other")]), Duration::ZERO);
        assert!(rows(&go).is_empty());
        go.folders_ready("C:\\Users\\", Ok(vec![folder("me")]), Duration::ZERO);
        assert_eq!(rows(&go), ["me"]);
    }

    #[test]
    fn a_failed_listing_says_why() {
        let mut go = GoBox::new();
        go.type_text("\\\\srv\\share\\", "C:\\");
        go.folders_ready(
            "\\\\srv\\share\\",
            Err("access denied".into()),
            Duration::ZERO,
        );
        assert!(go.header().contains("access denied"));
    }

    #[test]
    fn tab_completes_the_only_match_and_goes_into_it() {
        let mut go = on_root(&["Users", "Windows"], "Wi");
        assert_eq!(go.tab(false), TabAction::Complete("C:\\Windows\\".into()));
    }

    #[test]
    fn tab_completes_what_several_share_then_cycles() {
        let mut go = on_root(
            &["Program Files", "Program Files (x86)", "ProgramData"],
            "Pro",
        );
        assert_eq!(go.tab(false), TabAction::Complete("C:\\Program".into()));
        // Typed again as "Program": nothing more to share, so it cycles.
        go.type_text("C:\\Program", "C:\\");
        assert_eq!(go.tab(false), TabAction::Show("C:\\Program Files".into()));
        assert_eq!(
            go.tab(false),
            TabAction::Show("C:\\Program Files (x86)".into())
        );
        assert_eq!(go.tab(true), TabAction::Show("C:\\Program Files".into()));
    }

    #[test]
    fn arrows_wrap_around_and_selecting_changes_the_text() {
        let mut go = on_root(&["a", "b"], "");
        assert_eq!(go.select(1).as_deref(), Some("C:\\a"));
        assert_eq!(go.select(1).as_deref(), Some("C:\\b"));
        assert_eq!(go.select(1).as_deref(), Some("C:\\a"), "wraps");
        assert_eq!(go.select(-1).as_deref(), Some("C:\\b"));
        assert_eq!(go.drop_selection(), "C:\\");
        assert!(!go.is_selected());
    }

    #[test]
    fn accepting_a_suggestion_goes_into_it() {
        let mut go = on_root(&["Users", "Windows"], "");
        assert_eq!(go.accept(None), None, "nothing selected");
        go.select(1);
        assert_eq!(go.accept(None).as_deref(), Some("C:\\Users\\"));
        // A click names its row.
        assert_eq!(go.accept(Some(1)).as_deref(), Some("C:\\Windows\\"));
        assert_eq!(go.accept(Some(9)), None);
    }

    #[test]
    fn enter_goes_to_the_text_or_to_the_single_match() {
        let go = on_root(&["Users", "Windows"], "Wi");
        assert_eq!(go.target("C:\\Wi", "C:\\"), "C:\\Windows");
        let go = on_root(&["Users", "Windows"], "");
        assert_eq!(go.target("C:\\Users", "C:\\"), "C:\\Users");
        // Relative text is under the current folder.
        assert_eq!(go.target("sub", "C:\\Dev\\"), "C:\\Dev\\sub");
    }
}
