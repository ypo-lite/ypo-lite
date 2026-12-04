//! `<git>` of `y-plore.xml` (`docs/design/git-plan.md`, G19): whether git is
//! on and how it shows; and `<git-trust>` of `y-plore-folders.xml`: where it
//! may run.
//!
//! ```xml
//! <git enabled="yes" program="" overlay="yes" badge-size="8"
//!      badge-edge="window" folder-badge="smaller" view="both"/>
//!
//! <git-trust>
//!   <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
//!   <folder path="C:\Dev\downloads" trust="no" subfolders="yes"/>
//!   <folder path="C:\Dev\tool" trust="yes">
//!     <allow in=".git/config" key="core.fsmonitor" value="watch.sh"/>
//!   </folder>
//! </git-trust>
//! ```
//!
//! **What is wrong never grants trust**: a `<folder>` with anything not
//! understood is read as not trusted, and a folder written twice too.
//!
//! The app changes the entries through [`apply`], in
//! [`crate::folders::update`], which reads the file back before it saves.

use y_core::xml::{Element, kept};

use super::{FILE_NAME, Loaded};
use crate::vcs::badge::{BadgeLook, DeletedFade, Edge, FolderBadge};
use crate::vcs::git::EngineChoice;
use crate::vcs::status::{Priority, State};
use crate::vcs::style::{GitStyle, Symbol, state_named};
use crate::vcs::trust::{Allowed, Entry, TrustList, same_folder};

/// `<git view>`: where git shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitView {
    /// The file list only: no panel.
    List,
    /// The panel only: the file list stays as it is.
    Panel,
    #[default]
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitSettings {
    /// `<git enabled>`: no by default, and then nothing of git is done.
    pub enabled: bool,
    /// `<git program>`: the full path of the `git.exe` to run; empty: the
    /// one of the `PATH`.
    pub program: String,
    pub folders: TrustList,
    /// `<git overlay>`: a badge on the icons; yes by default.
    pub overlay: bool,
    /// `badge-size`, `badge-edge` and `folder-badge`.
    pub badge: BadgeLook,
    pub view: GitView,
    /// `<git show-deleted>`: rows for what was deleted; yes by default.
    pub show_deleted: bool,
    pub deleted_fade: DeletedFade,
    /// The states' symbols and colours, and the column's ways (`<state>`,
    /// `shape`, `priority`, `name-color`, `status-text`, `column`,
    /// `folders`).
    pub style: GitStyle,
    /// `<git engine>`: git, or libgit2 when there is none.
    pub engine: EngineChoice,
    /// `<git ignored>`: ignored files are asked for, and marked.
    pub ignored: bool,
    /// `<git timeout>`, in seconds: git is ended when it takes longer.
    pub timeout: u16,
}

impl Default for GitSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            program: String::new(),
            folders: TrustList::default(),
            overlay: true,
            badge: BadgeLook::default(),
            view: GitView::default(),
            show_deleted: true,
            deleted_fade: DeletedFade::default(),
            style: GitStyle::default(),
            engine: EngineChoice::default(),
            ignored: false,
            timeout: 10,
        }
    }
}

impl GitSettings {
    /// Whether git runs under `other` as under `self`: what was read stays
    /// good, and only its look may differ.
    pub fn runs_as(&self, other: &Self) -> bool {
        (self.enabled, &self.program, &self.folders)
            == (other.enabled, &other.program, &other.folders)
            && (self.engine, self.ignored, self.timeout)
                == (other.engine, other.ignored, other.timeout)
    }

    /// The badges to put on the icons, if any.
    pub fn badges(&self) -> Option<BadgeLook> {
        (self.overlay && self.marks_the_list()).then_some(self.badge)
    }

    /// Whether the file list shows git: its column and its badges.
    pub fn marks_the_list(&self) -> bool {
        self.view != GitView::Panel
    }

    /// The rows of deleted files and folders, if any: how they are faded.
    pub fn deleted_rows(&self) -> Option<DeletedFade> {
        (self.show_deleted && self.marks_the_list()).then_some(self.deleted_fade)
    }

    /// Whether the git panel may be opened.
    pub fn has_panel(&self) -> bool {
        self.enabled && self.view != GitView::List
    }
}

/// Reads `<git>` into `loaded`.
pub(super) fn read(git: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in git.attributes() {
        match name {
            "enabled" => match git.attr_bool(name) {
                Some(on) => loaded.settings.git.enabled = on,
                None => warn(
                    loaded,
                    format!("\"{value}\" is not yes or no for enabled"),
                    git.line(),
                ),
            },
            "program" => {
                let program = value.trim().replace('/', "\\");
                if program.is_empty() || is_full_path(&program) {
                    loaded.settings.git.program = program;
                } else {
                    warn(
                        loaded,
                        format!("program of <git> needs a full path, not \"{value}\""),
                        git.line(),
                    );
                    // Not the PATH's in its place: none, until it is right.
                    loaded.settings.git.program = program;
                }
            }
            "name-color" | "column" | "folders" | "ignored" => match git.attr_bool(name) {
                Some(on) => {
                    let settings = &mut loaded.settings.git;
                    let field = match name {
                        "name-color" => &mut settings.style.name_color,
                        "column" => &mut settings.style.column,
                        "folders" => &mut settings.style.folders,
                        _ => &mut settings.ignored,
                    };
                    *field = on;
                }
                None => warn(
                    loaded,
                    format!("\"{value}\" is not yes or no for {name}"),
                    git.line(),
                ),
            },
            "engine" => match EngineChoice::parse(value.trim()) {
                Some(engine) => loaded.settings.git.engine = engine,
                None => warn(
                    loaded,
                    format!("engine is auto, git or libgit2, not \"{value}\""),
                    git.line(),
                ),
            },
            "status-text" => match value.trim() {
                "symbols" => loaded.settings.git.style.words = false,
                "words" => loaded.settings.git.style.words = true,
                _ => warn(
                    loaded,
                    format!("status-text is symbols or words, not \"{value}\""),
                    git.line(),
                ),
            },
            "shape" => match value.trim() {
                "" => loaded.settings.git.style.shape = None,
                text => match Symbol::of_shape(text) {
                    Some(symbol) => loaded.settings.git.style.shape = Some(symbol),
                    None => warn(loaded, format!("{SHAPES}, not \"{value}\""), git.line()),
                },
            },
            "priority" => {
                let named: Option<Vec<_>> = value.split_whitespace().map(state_named).collect();
                match named {
                    Some(first) => loaded.settings.git.style.order = Priority::new(&first),
                    None => warn(
                        loaded,
                        format!("priority is a list of {STATES}, not \"{value}\""),
                        git.line(),
                    ),
                }
            }
            "timeout" => match value
                .trim()
                .parse()
                .ok()
                .filter(|s| super::GIT_TIMEOUT.contains(s))
            {
                Some(seconds) => loaded.settings.git.timeout = seconds,
                None => warn(
                    loaded,
                    format!("timeout is a number of seconds from 1 to 600, not \"{value}\""),
                    git.line(),
                ),
            },
            "show-deleted" => match git.attr_bool(name) {
                Some(on) => loaded.settings.git.show_deleted = on,
                None => warn(
                    loaded,
                    format!("\"{value}\" is not yes or no for show-deleted"),
                    git.line(),
                ),
            },
            "deleted-fade" => match DeletedFade::parse(value.trim()) {
                Some(fade) => loaded.settings.git.deleted_fade = fade,
                None => warn(
                    loaded,
                    format!("deleted-fade is windows, own or none, not \"{value}\""),
                    git.line(),
                ),
            },
            "view" => match value.trim() {
                "list" => loaded.settings.git.view = GitView::List,
                "panel" => loaded.settings.git.view = GitView::Panel,
                "both" => loaded.settings.git.view = GitView::Both,
                _ => warn(
                    loaded,
                    format!("view is list, panel or both, not \"{value}\""),
                    git.line(),
                ),
            },
            "overlay" => match git.attr_bool(name) {
                Some(on) => loaded.settings.git.overlay = on,
                None => warn(
                    loaded,
                    format!("\"{value}\" is not yes or no for overlay"),
                    git.line(),
                ),
            },
            "badge-size" => {
                let size = value.trim().parse().ok();
                match size.filter(|size| BadgeLook::SIZES.contains(size)) {
                    Some(size) => loaded.settings.git.badge.size = size,
                    None => warn(
                        loaded,
                        format!(
                            "badge-size is a number from {} to {}, not \"{value}\"",
                            BadgeLook::SIZES.start(),
                            BadgeLook::SIZES.end()
                        ),
                        git.line(),
                    ),
                }
            }
            "badge-edge" => match Edge::parse(value.trim()) {
                Some(edge) => loaded.settings.git.badge.edge = edge,
                None => warn(
                    loaded,
                    format!("badge-edge is none, window, white, black or disc, not \"{value}\""),
                    git.line(),
                ),
            },
            "folder-badge" => match FolderBadge::parse(value.trim()) {
                Some(folder) => loaded.settings.git.badge.folder = folder,
                None => warn(
                    loaded,
                    format!("folder-badge is same, smaller or hollow, not \"{value}\""),
                    git.line(),
                ),
            },
            _ => warn(
                loaded,
                format!("unknown setting \"{name}\" in <git>"),
                git.line(),
            ),
        }
    }
    let mut moved = None;
    let (items, tail) = kept::walk(git, |element| match element.name() {
        "state" => state(element, loaded).map(|state| (state, STATE_ATTRS)),
        // Where git may run is in y-plore-folders.xml now: kept as a comment.
        "folder" => {
            moved.get_or_insert(element.line());
            None
        }
        other => {
            warn(
                loaded,
                format!("<{other}> is not expected in <git>, <state> is"),
                element.line(),
            );
            None
        }
    });
    loaded.kept.states = items;
    loaded.kept.section_mut("git").tail = tail;
    if let Some(line) = moved {
        warn(
            loaded,
            format!(
                "<folder> of <git> is no longer read here: where git may run is in {}",
                crate::folders::FILE_NAME
            ),
            line,
        );
    }
}

const SHAPES: &str = "a shape is dot, square, ring, triangle, plus, minus, check, question, \
                      diamond, dotted or none";
const STATES: &str = "conflict, deleted, modified, renamed, staged, untracked and ignored";

/// What `<git>` and `<state>` read, in the order the settings app writes
/// them; the rest is kept as it is written. `<git>`'s first two are always
/// written (as the shipped file has them), the others when they are not the
/// default.
pub(super) const GIT_ATTRS: &[&str] = &[
    "enabled",
    "program",
    "engine",
    "show-deleted",
    "deleted-fade",
    "shape",
    "priority",
    "name-color",
    "column",
    "status-text",
    "folders",
    "ignored",
    "timeout",
    "view",
    "overlay",
    "badge-size",
    "badge-edge",
    "folder-badge",
];
pub(super) const STATE_ATTRS: &[&str] = &["name", "shape", "icon", "color", "show"];

/// One `<state>`: what it changes of one state; `None` if it names none.
fn state(element: Element<'_>, loaded: &mut Loaded) -> Option<State> {
    let line = element.line();
    let name = element.attr("name").unwrap_or("");
    let Some(state) = state_named(name) else {
        warn(
            loaded,
            format!("the name of a <state> is one of {STATES}, not \"{name}\""),
            line,
        );
        return None;
    };
    let mut style = loaded.settings.git.style.of(state).clone();
    let mut faults = Vec::new();
    for (attribute, value) in element.attributes() {
        let value = value.trim();
        match attribute {
            "name" => {}
            "shape" => match Symbol::of_shape(value) {
                Some(symbol) => style.symbol = Some(symbol),
                None => faults.push(format!("{SHAPES}, not \"{value}\"")),
            },
            // An icon says more than a shape: it wins, in either order.
            "icon" if !value.is_empty() => {}
            "color" if !value.is_empty() => style.color = Some(value.to_string()),
            "show" => match element.attr_bool(attribute) {
                Some(show) => style.hidden = !show,
                None => faults.push(format!("\"{value}\" is not yes or no for show")),
            },
            _ => faults.push(format!("unknown or empty \"{attribute}\" in <state>")),
        }
    }
    if let Some(icon) = element
        .attr("icon")
        .map(str::trim)
        .filter(|i| !i.is_empty())
    {
        if element.attr("shape").is_some() {
            faults.push("a <state> takes a shape or an icon: the icon is used".to_string());
        }
        style.symbol = Some(Symbol::Icon(icon.to_string()));
    }
    for fault in faults {
        warn(loaded, fault, line);
    }
    *loaded.settings.git.style.of_mut(state) = style;
    Some(state)
}

/// Whether `path` starts at a drive's root (`C:\`) or is a share's
/// (`\\server`), as `program` must.
pub fn is_full_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\")
        || path.starts_with(r"\\")
}

/// Reads the `<folder>` entries of `<git-trust>` (in the file `file`) into
/// `list`. **What is wrong never grants trust**: an entry with anything not
/// understood is read as not trusted, and a folder written twice too.
pub(crate) fn read_trust(
    element: Element<'_>,
    file: &str,
    list: &mut TrustList,
    warnings: &mut Vec<String>,
) {
    for (name, _) in element.attributes() {
        warnings.push(format!(
            "{file}: unknown setting \"{name}\" in <{}> (line {})",
            element.name(),
            element.line()
        ));
    }
    let mut entries = Vec::new();
    for child in element.children() {
        if child.name() == "folder" {
            entries.push(child);
        } else {
            warnings.push(format!(
                "{file}: <{}> is not expected in <{}>, <folder> is (line {})",
                child.name(),
                element.name(),
                child.line()
            ));
        }
    }
    read_trust_entries(entries, file, list, warnings);
}

/// Reads `<folder>` elements, entries of where git may run, into `list`.
fn read_trust_entries<'a>(
    entries: impl IntoIterator<Item = Element<'a>>,
    file: &str,
    list: &mut TrustList,
    warnings: &mut Vec<String>,
) {
    for child in entries {
        let Some(entry) = folder(child, file, warnings) else {
            continue;
        };
        match list
            .0
            .iter_mut()
            .find(|other| same_folder(&other.path, &entry.path))
        {
            Some(first) => {
                warnings.push(format!(
                    "{file}: {} is written twice: it is not trusted (line {})",
                    entry.path,
                    child.line()
                ));
                first.trust = Some(false);
                first.allow.clear();
            }
            None => list.0.push(entry),
        }
    }
}

/// One `<folder>`; `None` if it names no folder.
fn folder(element: Element<'_>, file: &str, warnings: &mut Vec<String>) -> Option<Entry> {
    let line = element.line();
    let mut entry = Entry::default();
    let mut faults = Vec::new();
    for (name, value) in element.attributes() {
        let yes_or_no = element.attr_bool(name);
        match name {
            "path" => entry.path = value.trim().replace('/', "\\"),
            "trust" | "subfolders" | "show" => match yes_or_no {
                Some(on) if name == "trust" => entry.trust = Some(on),
                Some(on) if name == "show" => entry.show = Some(on),
                Some(on) => entry.subfolders = on,
                None => faults.push(format!("\"{value}\" is not yes or no for {name}")),
            },
            _ => faults.push(format!("unknown setting \"{name}\" in <folder>")),
        }
    }
    if !is_full_path(&entry.path) || entry.path.split('\\').any(|part| part == "..") {
        warnings.push(format!(
            "{file}: a <folder> of where git may run needs a full path, not \"{}\" (line {line})",
            entry.path
        ));
        return None;
    }
    for child in element.children() {
        let attribute = |name: &str| child.attr(name).map(str::to_string);
        let known = child
            .attributes()
            .all(|(name, _)| matches!(name, "in" | "key" | "value"));
        match (
            child.name(),
            attribute("in"),
            attribute("key"),
            attribute("value"),
        ) {
            ("allow", Some(file), Some(key), Some(value)) if known => {
                entry.allow.push(Allowed { file, key, value });
            }
            _ => faults.push("an <allow> needs in, key and value, and no more".to_string()),
        }
    }
    if !faults.is_empty() {
        for fault in faults {
            warnings.push(format!(
                "{file}: {fault}: {} is not trusted (line {line})",
                entry.path
            ));
        }
        // The closest entry wins: this one says no.
        entry.trust = Some(false);
        entry.allow.clear();
    }
    Some(entry)
}

fn warn(loaded: &mut Loaded, what: String, line: u32) {
    loaded
        .warnings
        .push(format!("{FILE_NAME}: {what} (line {line})"));
}

/// One change to where git may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// This folder's entry is to be this one.
    Set(Entry),
    /// This folder is to have none.
    Remove(String),
}

/// `list` with `change` made: an entry replaced in its place or added last,
/// or taken out. The error says why nothing changed.
pub fn apply(list: &mut TrustList, change: &Change) -> Result<(), String> {
    match change {
        Change::Set(entry) => {
            match list
                .0
                .iter_mut()
                .find(|other| same_folder(&other.path, &entry.path))
            {
                Some(other) => *other = entry.clone(),
                None => list.0.push(entry.clone()),
            }
            Ok(())
        }
        Change::Remove(path) => {
            let before = list.0.len();
            list.0.retain(|other| !same_folder(&other.path, path));
            if list.0.len() == before {
                return Err(format!(
                    "{path} has no entry in {}",
                    crate::folders::FILE_NAME
                ));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn load(text: &str) -> (GitSettings, Vec<String>) {
        let loaded = Settings::parse(text);
        (loaded.settings.git, loaded.warnings)
    }

    #[test]
    fn git_is_off_and_trusts_nothing_by_default() {
        let (git, warnings) = load("<y-plore/>");
        assert_eq!(git, GitSettings::default());
        assert!(!git.enabled && !git.folders.is_trusted(r"C:\a"));
        assert!(warnings.is_empty());
    }

    /// Where git may run, from a folders file holding `inside` in its
    /// `<git-trust>`.
    fn trust(inside: &str) -> (TrustList, Vec<String>) {
        let loaded = crate::folders::parse(&format!(
            "<y-plore-folders><git-trust>{inside}</git-trust></y-plore-folders>"
        ));
        (loaded.folders.trust, loaded.warnings)
    }

    #[test]
    fn the_folders_and_what_was_accepted_are_read() {
        let (folders, warnings) = trust(
            r#"
  <folder path="C:/Dev" trust="yes" subfolders="yes" show="yes"/>
  <folder path="C:\Dev\tool" trust="yes">
    <allow in=".git/config" key="core.fsmonitor" value="a &quot;b&quot;&#10;c"/>
  </folder>
"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(folders.is_trusted(r"C:\Dev\x"));
        assert!(folders.is_shown(r"C:\Dev\tool"));
        let tool = folders.entry(r"C:\Dev\tool").expect("its entry");
        assert_eq!(tool.allow[0].value, "a \"b\"\nc");
    }

    #[test]
    fn a_folder_left_in_git_is_said_to_have_moved_and_grants_nothing() {
        let (git, warnings) = load(
            r#"<y-plore><git enabled="yes">
  <folder path="C:\Dev" trust="yes"/>
  <folder path="D:\" trust="yes"/>
  <state name="staged" shape="dot"/>
</git></y-plore>"#,
        );
        assert_eq!(warnings.len(), 1, "once: {warnings:?}");
        assert!(warnings[0].contains("y-plore-folders.xml"), "{warnings:?}");
        assert!(git.enabled && git.folders.0.is_empty());
    }

    #[test]
    fn the_badges_are_read_and_a_wrong_value_keeps_the_default() {
        let plain = GitSettings::default();
        assert_eq!(plain.badges(), Some(BadgeLook::default()));

        let (git, warnings) = load(
            r#"<y-plore><git badge-size="10" badge-edge="disc" folder-badge="hollow"/></y-plore>"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            git.badges(),
            Some(BadgeLook {
                size: 10,
                edge: Edge::Disc,
                folder: FolderBadge::Hollow,
            })
        );
        // Only the look differs: nothing has to be read again.
        assert!(git.runs_as(&plain) && git != plain);

        let (git, warnings) = load(r#"<y-plore><git overlay="no"/></y-plore>"#);
        assert!(warnings.is_empty() && git.badges().is_none());

        for wrong in [
            r#"overlay="maybe""#,
            r#"badge-size="4""#,
            r#"badge-size="15""#,
            r#"badge-size="big""#,
            r#"badge-edge="red""#,
            r#"folder-badge="""#,
        ] {
            let (git, warnings) = load(&format!("<y-plore><git {wrong}/></y-plore>"));
            assert_eq!(warnings.len(), 1, "{wrong}");
            assert_eq!(git, plain, "{wrong}");
        }
        let (on, _) = load(r#"<y-plore><git enabled="yes"/></y-plore>"#);
        assert!(!on.runs_as(&plain));
    }

    #[test]
    fn the_look_of_the_states_is_read() {
        use crate::vcs::marks::Shape;
        use crate::vcs::status::State;

        let (git, warnings) = load(
            r#"<y-plore><git enabled="yes" shape="dot" name-color="yes" status-text="words"
                 column="no" folders="no" ignored="yes" timeout="30"
                 priority="untracked modified">
              <state name="staged" shape="diamond"/>
              <state name="modified" icon="star" color="purple"/>
              <state name="ignored" show="no"/>
            </git></y-plore>"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let style = &git.style;
        assert_eq!(style.symbol(State::Staged), Symbol::Shape(Shape::Diamond));
        assert_eq!(style.symbol(State::Modified), Symbol::Icon("star".into()));
        assert_eq!(style.symbol(State::Deleted), Symbol::Shape(Shape::Dot));
        assert_eq!(style.of(State::Modified).color.as_deref(), Some("purple"));
        assert!(style.of(State::Ignored).hidden);
        assert!(style.name_color && style.words && !style.column && !style.folders);
        assert_eq!(
            style.order.order()[..2],
            [State::Untracked, State::Modified]
        );
        assert!(git.ignored && git.timeout == 30);
        // How it looks is not how it runs; what git is asked is.
        let mut looks = git.clone();
        looks.style = GitStyle::default();
        assert!(looks.runs_as(&git));
        looks.ignored = false;
        assert!(!looks.runs_as(&git));
    }

    #[test]
    fn a_wrong_look_warns_keeps_the_default_and_grants_nothing() {
        let plain = GitSettings::default();
        for wrong in [
            r#"<git shape="star"/>"#,
            r#"<git name-color="x"/>"#,
            r#"<git column="x"/>"#,
            r#"<git folders="x"/>"#,
            r#"<git ignored="x"/>"#,
            r#"<git status-text="both"/>"#,
            r#"<git priority="modified clean"/>"#,
            r#"<git timeout="0"/>"#,
            r#"<git timeout="601"/>"#,
            r#"<git><state name="clean" shape="dot"/></git>"#,
            r#"<git><state shape="dot"/></git>"#,
            r#"<git><state name="staged" shape="star"/></git>"#,
            r#"<git><state name="staged" show="x"/></git>"#,
            r#"<git><state name="staged" colour="red"/></git>"#,
            r#"<git><state name="staged" color=""/></git>"#,
        ] {
            let (git, warnings) = load(&format!("<y-plore>{wrong}</y-plore>"));
            assert_eq!(warnings.len(), 1, "{wrong}: {warnings:?}");
            assert_eq!(git, plain, "{wrong}");
        }
        let (git, warnings) =
            load(r#"<y-plore><git><state name="staged" shape="dot" icon="star"/></git></y-plore>"#);
        assert_eq!(warnings.len(), 1);
        assert_eq!(
            git.style.symbol(crate::vcs::status::State::Staged),
            Symbol::Icon("star".into())
        );
    }

    /// What the documents tell users to write is read without a warning.
    /// What the documents tell users to write is read without a warning: an
    /// example of `y-plore-folders.xml` (it has `<git-trust>`,
    /// `<favourites>` or `<looks>`) as that file, any other as `y-plore.xml`.
    #[test]
    fn the_documents_examples_are_right() {
        for (name, text) in [
            ("user-manual.md", include_str!("../../docs/user-manual.md")),
            (
                "configuration.md",
                include_str!("../../docs/configuration.md"),
            ),
        ] {
            let text = text.replace("\r\n", "\n");
            let mut examples = 0;
            for block in text.split("```xml\n").skip(1) {
                let example = block.split("\n```").next().expect("its end");
                if ["<git-trust", "<favourites", "<looks"]
                    .iter()
                    .any(|tag| example.contains(tag))
                {
                    // A whole file as it is; a part, inside its root.
                    let loaded = if example.contains("<y-plore-folders") {
                        crate::folders::parse(example)
                    } else {
                        crate::folders::parse(&format!(
                            "<y-plore-folders>\n{example}\n</y-plore-folders>"
                        ))
                    };
                    assert!(
                        loaded.warnings.is_empty(),
                        "{name}: {:?}\n{example}",
                        loaded.warnings
                    );
                } else {
                    let (git, warnings) = load(&format!("<y-plore>\n{example}\n</y-plore>"));
                    assert!(warnings.is_empty(), "{name}: {warnings:?}\n{example}");
                    if example.contains("<git") {
                        assert!(git.enabled, "{name}: an example of <git>\n{example}");
                    }
                }
                examples += 1;
            }
            assert!(examples > 0, "{name} has examples");
        }
    }

    #[test]
    fn the_engine_is_read_and_changes_how_git_runs() {
        let of = |attributes: &str| load(&format!("<y-plore><git {attributes}/></y-plore>"));
        assert_eq!(of("").0.engine, EngineChoice::Auto);
        let (library, warnings) = of(r#"engine="libgit2""#);
        assert!(warnings.is_empty() && library.engine == EngineChoice::Libgit2);
        assert!(!library.runs_as(&GitSettings::default()), "read again");
        assert_eq!(of(r#"engine="git""#).0.engine, EngineChoice::Git);
        let (wrong, warnings) = of(r#"engine="gix""#);
        assert!(warnings.len() == 1 && wrong == GitSettings::default());
    }

    #[test]
    fn deleted_rows_are_shown_unless_said_otherwise() {
        let of = |attributes: &str| load(&format!("<y-plore><git {attributes}/></y-plore>"));
        assert_eq!(of("").0.deleted_rows(), Some(DeletedFade::Windows));
        let (own, warnings) = of(r#"deleted-fade="own""#);
        assert!(warnings.is_empty() && own.deleted_rows() == Some(DeletedFade::Own));
        assert_eq!(of(r#"show-deleted="no""#).0.deleted_rows(), None);
        assert_eq!(of(r#"view="panel""#).0.deleted_rows(), None);
        for wrong in [r#"show-deleted="x""#, r#"deleted-fade="grey""#] {
            let (git, warnings) = of(wrong);
            assert!(
                warnings.len() == 1 && git == GitSettings::default(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn the_view_says_where_git_shows() {
        let of = |attributes: &str| load(&format!("<y-plore><git {attributes}/></y-plore>"));
        let (both, _) = of(r#"enabled="yes""#);
        assert_eq!(both.view, GitView::Both);
        assert!(both.has_panel() && both.marks_the_list() && both.badges().is_some());
        let (list, _) = of(r#"enabled="yes" view="list""#);
        assert!(!list.has_panel() && list.marks_the_list());
        let (panel, _) = of(r#"enabled="yes" view="panel""#);
        assert!(panel.has_panel() && !panel.marks_the_list() && panel.badges().is_none());
        // Where git shows says nothing about where it runs.
        assert!(panel.runs_as(&both));
        let (off, _) = of(r#"view="panel""#);
        assert!(!off.has_panel(), "git is off");
        let (wrong, warnings) = of(r#"view="tree""#);
        assert!(warnings.len() == 1 && wrong.view == GitView::Both);
    }

    #[test]
    fn what_is_wrong_never_grants_trust() {
        for wrong in [
            r#"<folder path="C:\Dev\a" trust="yes" subfolder="yes"/>"#,
            r#"<folder path="C:\Dev\a" trust="maybe"/>"#,
            r#"<folder path="C:\Dev\a" trust="yes" show="x"/>"#,
            r#"<folder path="C:\Dev\a" trust="yes"><allow key="k" value="v"/></folder>"#,
            r#"<folder path="C:\Dev\a" trust="yes"><permit/></folder>"#,
            r#"<folder path="C:\Dev\a" trust="yes"/><folder path="c:\dev\A\" trust="yes"/>"#,
        ] {
            // Under a trusted folder: the faulty entry still says no.
            let (folders, warnings) = trust(&format!(
                r#"<folder path="C:\Dev" trust="yes" subfolders="yes"/>{wrong}"#
            ));
            assert!(!warnings.is_empty(), "{wrong}");
            assert!(!folders.is_trusted(r"C:\Dev\a"), "{wrong}");
        }
        for nowhere in ["", "Dev", r"C:Dev", r"C:\Dev\..\x"] {
            let (folders, warnings) = trust(&format!(r#"<folder path="{nowhere}" trust="yes"/>"#));
            assert_eq!(warnings.len(), 1, "{nowhere}");
            assert!(folders.0.is_empty(), "{nowhere}");
        }
        let loaded = crate::folders::parse("<y-plore-folders><git-trust><folder");
        assert!(loaded.malformed && loaded.folders.trust.0.is_empty());
    }

    fn accepted() -> Entry {
        Entry {
            path: r"C:\Dev\tool".into(),
            trust: Some(true),
            subfolders: false,
            show: Some(false),
            allow: vec![Allowed {
                file: ".git/config".into(),
                key: "core.fsmonitor".into(),
                value: "sh -c \"<x> & 'y'\"\n\ttwo\r".into(),
            }],
        }
    }

    #[test]
    fn an_entry_is_added_replaced_in_its_place_and_removed() {
        let mut list = TrustList::default();
        apply(&mut list, &Change::Set(accepted())).expect("added");
        let mut other = accepted();
        other.path = r"C:\Other".into();
        other.allow.clear();
        apply(&mut list, &Change::Set(other.clone())).expect("a second");
        let mut hidden = accepted();
        hidden.path = r"c:\dev\TOOL\".into();
        hidden.allow.clear();
        hidden.trust = Some(false);
        apply(&mut list, &Change::Set(hidden.clone())).expect("replaced");
        assert_eq!(list.0, [hidden, other.clone()], "in its place");
        apply(&mut list, &Change::Remove(r"C:\Dev\tool".into())).expect("removed");
        assert_eq!(list.0, [other]);
        assert!(apply(&mut list, &Change::Remove(r"C:\Nowhere".into())).is_err());
    }
}
