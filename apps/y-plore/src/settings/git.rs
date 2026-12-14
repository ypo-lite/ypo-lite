//! `<git>` of `y-plore.xml` (`docs/design/git.md`, G19): whether git is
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

use super::{Loaded, warn};
use crate::vcs::badge::{BadgeLook, DeletedFade, Edge, FolderBadge};
use crate::vcs::git::EngineChoice;
use crate::vcs::status::{Priority, State};
use crate::vcs::style::{GitStyle, Symbol, state_named};
use crate::vcs::trust::TrustList;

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
        if !(running(&git, name, value, loaded)
            || look(&git, name, value, loaded)
            || badges(&git, name, value, loaded))
        {
            warn(
                loaded,
                format!("unknown setting \"{name}\" in <git>"),
                git.line(),
            );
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

/// What `<git>` says of git's running: whether, which program, which engine,
/// how long, where the changes show. `false` for another attribute.
fn running(git: &Element<'_>, name: &str, value: &str, loaded: &mut Loaded) -> bool {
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
        "engine" => match EngineChoice::parse(value.trim()) {
            Some(engine) => loaded.settings.git.engine = engine,
            None => warn(
                loaded,
                format!("engine is auto, git or libgit2, not \"{value}\""),
                git.line(),
            ),
        },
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
        _ => return false,
    }
    true
}

/// What `<git>` says of the changes' look: names, column, symbols, deleted
/// files. `false` for another attribute.
fn look(git: &Element<'_>, name: &str, value: &str, loaded: &mut Loaded) -> bool {
    match name {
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
        _ => return false,
    }
    true
}

/// What `<git>` says of the badges over the icons. `false` for another
/// attribute.
fn badges(git: &Element<'_>, name: &str, value: &str, loaded: &mut Loaded) -> bool {
    match name {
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
        _ => return false,
    }
    true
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

pub use y_git::trustfile::is_full_path;

pub use crate::vcs::trust::Change;
pub(crate) use y_git::trustfile::read_trust;

/// [`y_git::trustfile::apply`], for this application's file.
pub fn apply(list: &mut TrustList, change: &Change) -> Result<(), String> {
    y_git::trustfile::apply(list, change, crate::folders::FILE_NAME)
}

#[cfg(test)]
mod tests;
