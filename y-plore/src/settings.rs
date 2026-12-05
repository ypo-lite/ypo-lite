//! The user's settings, from `y-plore.xml`, with what `y-plore-folders.xml`
//! says about given folders (favourites, looks, git trust; see
//! [`crate::folders`]): read at start and again when the file changes,
//! defaults when the file is absent, and the suite's severity split when it is not right: a
//! document that cannot be parsed is reported with its line and the defaults
//! are used, anything recognized-but-wrong (an unknown attribute, a value
//! that is not a yes/no) is a warning and the rest loads.
//!
//! ```xml
//! <y-plore>
//!   <operations confirm-delete="yes" confirm-permanent-delete="yes"/>
//!   <tabs new-tab="same-folder" close-button="all" icons="windows"/>
//!   <!-- new-tab: same-folder, home, start (the start page), or a path -->
//!   <session restore="yes" tree="no"/>
//!   <instance open="auto"/>
//!   <recent keep="50"/>
//!   <sidebar tree-reveal="list" tree-network="list" tree-max-folders="100" tree-dot-folders="hide"
//!            places-icons="windows" tree-icons="windows"/>
//!   <quick-jump sources="tabs favourites shelf recent drives history" max="12"
//!               icons="windows"/>
//!   <path-bar icons="windows"/>
//!   <icons>…</icons>  <colors>…</colors>     (see `catalog.rs`)
//!   <list icons="windows" folder-color="yellow" program-icons="yes"
//!         layout="details" size="16" spacing="compact"/>
//!   <file-types>…</file-types>                (see `list.rs`)
//!   <second-pane enabled="no" narrow="sidebar"/>
//!   <keys>…</keys>                            (see `keys.rs`)
//!   <git enabled="no">…</git>                 (see `git.rs`)
//!   <marks>…</marks>                          (see `marks.rs`)
//! </y-plore>
//! ```
//!
//! The file is looked for, in order: `--config <path>`, next to the
//! executable (a portable copy), then `%APPDATA%\Ypo-Lite\y-plore.xml`;
//! `y-plore-folders.xml` is next to it. **y-plore never writes
//! `y-plore.xml`**: the settings app does, or a person.

mod catalog;
pub mod edit;
pub mod favourites;
pub mod git;
pub mod kept;
pub mod keys;
mod list;
pub mod marks;
pub mod problems;
mod write;

use std::path::{Path, PathBuf};

use y_core::xml::Document;
use y_core::xml::kept::{Note, Part, Section, inner_notes, notes_of};

use crate::shortcuts::KeyEntry;
pub use kept::Kept;
pub use write::{save, to_xml};

use crate::look::{Catalog, ListIcons, ListStyle, Looks};
use crate::model::display::Display;
use crate::quickjump::{QuickJump, Sources};
use crate::tree::Reveal;

pub use favourites::{Favourite, Keys};
pub use git::GitSettings;
pub use marks::MarkStyles;

pub const FILE_NAME: &str = "y-plore.xml";

/// The shipped `y-plore.xml`, every setting at its default with its
/// explanation: what the settings app starts from when there is no file, so
/// its first Save writes a file that explains itself.
pub const DEFAULT_XML: &str = include_str!("../rsc/y-plore.xml");

/// `<quick-jump max>`: how many rows.
pub const QUICK_JUMP_MAX: std::ops::RangeInclusive<usize> = 1..=100;
/// `<git timeout>`, in seconds.
pub const GIT_TIMEOUT: std::ops::RangeInclusive<u16> = 1..=600;
/// `<mark opacity>`, in %.
pub const MARK_OPACITY: std::ops::RangeInclusive<u8> = 5..=60;
/// `<recent keep>`: how many recent folders; 0, none.
pub const RECENT_KEEP: std::ops::RangeInclusive<usize> = 0..=1000;
/// `<sidebar tree-max-folders>`; 0, no limit.
pub const TREE_MAX_FOLDERS: std::ops::RangeInclusive<usize> = 0..=10_000;

/// Where Ctrl+T (and the `+` button) opens a new tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum NewTab {
    /// In the folder of the current tab.
    #[default]
    SameFolder,
    /// In the user's profile folder.
    Home,
    /// In this folder.
    Path(String),
    /// On the start page (D14).
    Start,
}

/// `<start-page>`: what its tab is called and how it looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartPage {
    /// The tab's text (and the window's title while it shows).
    pub title: String,
    /// Its icon and colour, as a favourite's; none: the home glyph.
    pub look: crate::look::Look,
}

impl Default for StartPage {
    fn default() -> Self {
        StartPage {
            title: "Start".to_string(),
            look: crate::look::Look::default(),
        }
    }
}

/// What gives way first when the window is too narrow for the sidebar and
/// two panes at their least (`<second-pane narrow>`, dual pane). Only for
/// lack of room: wide again, it is back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Narrow {
    /// The sidebar hides; then the second pane, if that is not enough.
    #[default]
    Sidebar,
    /// The second pane hides; the sidebar only shrinks, as with one pane.
    Second,
    /// Nothing hides: the panes stop at their least.
    Nothing,
}

/// Which tabs show a close button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseButton {
    /// Every tab.
    #[default]
    All,
    /// The active tab and the one under the pointer.
    Active,
}

/// What a start without a folder brings back of the last session (see
/// `state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Restore {
    /// Every window and tab.
    #[default]
    Yes,
    /// The pinned tabs only, in their windows.
    Pinned,
    /// Nothing: a fresh window.
    No,
}

/// Where a folder given to a second start (handed to the running process)
/// opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstanceOpen {
    /// A new tab if there is one window, a new window if there are several.
    #[default]
    Auto,
    /// A new tab of the most recently active window.
    Tab,
    /// A new window.
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Ask before moving files to the Recycle Bin (Delete). On by default.
    pub confirm_delete: bool,
    /// Ask before deleting for good (Shift+Delete). On by default.
    pub confirm_permanent_delete: bool,
    pub new_tab: NewTab,
    pub start_page: StartPage,
    pub close_button: CloseButton,
    pub restore: Restore,
    /// `<session tree>`: each tab's open folders of the tree are written in
    /// the state file, so the tree comes back after a restart. Off by default.
    pub session_tree: bool,
    pub instance_open: InstanceOpen,
    /// How many recent folders are kept (for quick jump); 0: none.
    pub recent_keep: usize,
    /// `<sidebar tree-reveal="list|path">`: whether the folder tree reads
    /// the levels on the way to the current folder (list, the default) or
    /// shows the way only.
    pub tree_reveal: Reveal,
    /// `<sidebar tree-network="list|path">`: the same, for shares, network
    /// drives and WSL.
    pub tree_network: Reveal,
    /// `<sidebar tree-max-folders>`: the folder tree does not list in full a
    /// folder with more subfolders than this; 0: no limit.
    pub tree_max_folders: usize,
    /// `<sidebar tree-dot-folders="hide|show">`: the folder tree shows a dot
    /// folder (`.git`) only when it is gone into. On (hide) by default.
    pub tree_hide_dots: bool,
    /// `<sidebar places-icons="windows|glyphs">`: how the Places of the
    /// sidebar are drawn.
    pub places_icons: ListIcons,
    /// `<sidebar tree-icons>`: the same, for the folder tree.
    pub tree_icons: ListIcons,
    /// `<tabs icons="windows|glyphs">`: how a tab draws its folder.
    pub tab_icons: ListIcons,
    /// `<quick-jump icons>`: the same, for the rows of quick jump.
    pub jump_icons: ListIcons,
    /// `<path-bar icons>`: the same, for the folders the go-to box suggests.
    pub path_bar_icons: ListIcons,
    /// `<quick-jump>`: which sources `Ctrl+P` searches, and how many rows.
    pub quick_jump: QuickJump,
    /// `<favourites>` of `y-plore-folders.xml`, in their order.
    pub favourites: Vec<Favourite>,
    /// `<looks>` of `y-plore-folders.xml`: the looks of the folders that are
    /// not favourites.
    pub looks: Looks,
    /// `<icons>` and `<colors>`: what a folder's look is made of.
    pub catalog: Catalog,
    /// `<list>` and `<file-types>`: how the file list draws its icons.
    pub list: ListStyle,
    /// `<list layout spacing>`: how a new tab shows its folder. A tab opened
    /// from another shows it as that one does.
    pub new_tab_display: Display,
    /// `<git>`: whether git is on, and where it may run.
    pub git: GitSettings,
    /// `<marks>`: how the list marks the files cut or copied.
    pub marks: MarkStyles,
    /// `<second-pane enabled>`: whether a tab can have a second pane (off by
    /// default; off, the pairs of a session are split into tabs).
    pub second_pane_enabled: bool,
    /// `<second-pane narrow>`: what hides first in a narrow window.
    pub second_pane_narrow: Narrow,
    /// `<keys>`: the actions whose keys the file gives, in its order
    /// (`shortcuts::KeyTable::new` lays them over the defaults).
    pub keys: Vec<KeyEntry>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            confirm_delete: true,
            confirm_permanent_delete: true,
            new_tab: NewTab::default(),
            start_page: StartPage::default(),
            close_button: CloseButton::default(),
            restore: Restore::default(),
            session_tree: false,
            instance_open: InstanceOpen::default(),
            recent_keep: 50,
            tree_reveal: Reveal::List,
            tree_network: Reveal::List,
            tree_max_folders: 100,
            tree_hide_dots: true,
            places_icons: ListIcons::Windows,
            tree_icons: ListIcons::Windows,
            tab_icons: ListIcons::Windows,
            jump_icons: ListIcons::Windows,
            path_bar_icons: ListIcons::Windows,
            quick_jump: QuickJump::default(),
            favourites: Vec::new(),
            looks: Looks::default(),
            catalog: Catalog::default(),
            list: ListStyle::default(),
            new_tab_display: Display::default(),
            git: GitSettings::default(),
            marks: MarkStyles::default(),
            second_pane_enabled: false,
            second_pane_narrow: Narrow::Sidebar,
            keys: Vec::new(),
        }
    }
}

/// What reading the file gave: the settings, and what to tell the user.
#[derive(Debug, Default, Clone)]
pub struct Loaded {
    pub settings: Settings,
    pub warnings: Vec<String>,
    /// The file could not be parsed: `settings` are the defaults, which a
    /// running process does not take (it keeps what it has).
    pub malformed: bool,
    /// What a save gives back besides the values (see [`kept`]); only the
    /// settings app uses it.
    pub kept: Kept,
}

impl Settings {
    /// Reads the settings from where [`path`] finds the file, and the
    /// folders' file next to it. No file is no warning: the defaults are the
    /// configuration, and no folder has anything said about it.
    pub fn load() -> Loaded {
        Self::load_from(&path(), &crate::folders::path())
    }

    /// [`load`](Self::load) from these two files.
    pub fn load_from(settings_file: &Path, folders_file: &Path) -> Loaded {
        let mut problems = Vec::new();
        let mut read = |file: &Path| match std::fs::read_to_string(file) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                problems.push(format!("Cannot read {}: {error}", file.display()));
                None
            }
        };
        let (settings, folders) = (read(settings_file), read(folders_file));
        let mut loaded = Self::parse_both(settings.as_deref(), folders.as_deref());
        problems.append(&mut loaded.warnings);
        loaded.warnings = problems;
        loaded
    }

    /// The settings from the text of `y-plore.xml` and of
    /// `y-plore-folders.xml` (`None`: no such file). `malformed` is about the
    /// settings' file: a folders' file that cannot be parsed gives no
    /// favourite, no look and no trust, and says so.
    pub fn parse_both(settings: Option<&str>, folders: Option<&str>) -> Loaded {
        let mut loaded = settings.map(Self::parse).unwrap_or_default();
        if let Some(text) = folders {
            let read = crate::folders::parse(text);
            loaded.warnings.extend(read.warnings);
            loaded.settings.favourites = read.folders.favourites;
            loaded.settings.looks = read.folders.looks;
            loaded.settings.git.folders = read.folders.trust;
        }
        catalog::check_favourites(&mut loaded);
        loaded
    }

    /// Settings from the text of a configuration file.
    pub fn parse(text: &str) -> Loaded {
        let mut loaded = Loaded::default();
        let document = match Document::parse(text) {
            Ok(document) => document,
            Err(error) => {
                loaded.warnings.push(format!(
                    "{FILE_NAME} is not valid (line {}): {}; the defaults are used",
                    error.line, error.message
                ));
                loaded.malformed = true;
                return loaded;
            }
        };
        keep(&document, &mut loaded.kept);
        let root = document.root();
        if let Some(operations) = root.child("operations") {
            for (name, value) in operations.attributes() {
                let slot = match name {
                    "confirm-delete" => &mut loaded.settings.confirm_delete,
                    "confirm-permanent-delete" => &mut loaded.settings.confirm_permanent_delete,
                    _ => {
                        loaded.warnings.push(format!(
                            "{FILE_NAME}: unknown setting \"{name}\" in <operations> (line {})",
                            operations.line()
                        ));
                        continue;
                    }
                };
                match operations.attr_bool(name) {
                    Some(on) => *slot = on,
                    None => loaded.warnings.push(format!(
                        "{FILE_NAME}: \"{value}\" is not yes or no for {name} (line {})",
                        operations.line()
                    )),
                }
            }
        }
        if let Some(tabs) = root.child("tabs") {
            for (name, value) in tabs.attributes() {
                match name {
                    "new-tab" => {
                        loaded.settings.new_tab = match value.trim() {
                            "same-folder" => NewTab::SameFolder,
                            "home" => NewTab::Home,
                            "start" => NewTab::Start,
                            "" => NewTab::SameFolder,
                            path => NewTab::Path(path.to_string()),
                        }
                    }
                    "close-button" => match value.trim() {
                        "all" => loaded.settings.close_button = CloseButton::All,
                        "active" => loaded.settings.close_button = CloseButton::Active,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: close-button is \"all\" or \"active\", not \"{value}\" (line {})",
                            tabs.line()
                        )),
                    },
                    "icons" => icons(
                        &mut loaded.settings.tab_icons,
                        name,
                        value,
                        tabs.line(),
                        &mut loaded.warnings,
                    ),
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <tabs> (line {})",
                        tabs.line()
                    )),
                }
            }
        }
        if let Some(session) = root.child("session") {
            for (name, value) in session.attributes() {
                match name {
                    "tree" => match session.attr_bool(name) {
                        Some(on) => loaded.settings.session_tree = on,
                        None => loaded.warnings.push(format!(
                            "{FILE_NAME}: \"{value}\" is not yes or no for tree (line {})",
                            session.line()
                        )),
                    },
                    "restore" => match value.trim() {
                        "yes" => loaded.settings.restore = Restore::Yes,
                        "pinned" => loaded.settings.restore = Restore::Pinned,
                        "no" => loaded.settings.restore = Restore::No,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: restore is \"yes\", \"pinned\" or \"no\", not \"{value}\" (line {})",
                            session.line()
                        )),
                    },
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <session> (line {})",
                        session.line()
                    )),
                }
            }
        }
        if let Some(instance) = root.child("instance") {
            for (name, value) in instance.attributes() {
                match name {
                    "open" => match value.trim() {
                        "auto" => loaded.settings.instance_open = InstanceOpen::Auto,
                        "tab" => loaded.settings.instance_open = InstanceOpen::Tab,
                        "window" => loaded.settings.instance_open = InstanceOpen::Window,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: open is \"auto\", \"tab\" or \"window\", not \"{value}\" (line {})",
                            instance.line()
                        )),
                    },
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <instance> (line {})",
                        instance.line()
                    )),
                }
            }
        }
        if let Some(start) = root.child("start-page") {
            let (mut icon, mut color) = (None, None);
            for (name, value) in start.attributes() {
                match name {
                    "title" if !value.trim().is_empty() => {
                        loaded.settings.start_page.title = value.trim().to_string();
                    }
                    "title" => {}
                    "icon" => icon = Some(value),
                    "color" => color = Some(value),
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <start-page> (line {})",
                        start.line()
                    )),
                }
            }
            loaded.settings.start_page.look = crate::look::Look::parse(icon, color);
        }
        if let Some(recent) = root.child("recent") {
            for (name, value) in recent.attributes() {
                match name {
                    "keep" => match value.trim().parse::<usize>() {
                        Ok(keep) if RECENT_KEEP.contains(&keep) => loaded.settings.recent_keep = keep,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: keep is a number of folders from 0 (none) to {}, not \"{value}\" (line {})",
                            RECENT_KEEP.end(),
                            recent.line()
                        )),
                    },
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <recent> (line {})",
                        recent.line()
                    )),
                }
            }
        }
        if let Some(jump) = root.child("quick-jump") {
            for (name, value) in jump.attributes() {
                match name {
                    "sources" => match Sources::parse(value) {
                        Ok(sources) => loaded.settings.quick_jump.sources = sources,
                        Err(error) => loaded.warnings.push(format!(
                            "{FILE_NAME}: {error} for sources in <quick-jump> (line {})",
                            jump.line()
                        )),
                    },
                    "max" => match value.trim().parse::<usize>() {
                        Ok(max) if QUICK_JUMP_MAX.contains(&max) => loaded.settings.quick_jump.max = max,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: max is a number of rows from 1 to 100, not \"{value}\" (line {})",
                            jump.line()
                        )),
                    },
                    "icons" => icons(
                        &mut loaded.settings.jump_icons,
                        name,
                        value,
                        jump.line(),
                        &mut loaded.warnings,
                    ),
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <quick-jump> (line {})",
                        jump.line()
                    )),
                }
            }
        }
        if let Some(favourites) = root.child("favourites") {
            loaded.warnings.push(format!(
                "{FILE_NAME}: <favourites> is no longer read here: the favourites are in {} (line {})",
                crate::folders::FILE_NAME,
                favourites.line()
            ));
        }
        if let Some(sidebar) = root.child("sidebar") {
            for (name, value) in sidebar.attributes() {
                match name {
                    "tree-max-folders" => match value.trim().parse::<usize>() {
                        Ok(max) if TREE_MAX_FOLDERS.contains(&max) => loaded.settings.tree_max_folders = max,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: tree-max-folders is a number of folders from 0 (no limit) to {}, not \"{value}\" (line {})",
                            TREE_MAX_FOLDERS.end(),
                            sidebar.line()
                        )),
                    },
                    "tree-reveal" | "tree-network" => {
                        let reveal = match value.trim() {
                            "list" => Reveal::List,
                            "path" => Reveal::Path,
                            _ => {
                                loaded.warnings.push(format!(
                                    "{FILE_NAME}: {name} is \"list\" or \"path\", not \"{value}\" (line {})",
                                    sidebar.line()
                                ));
                                continue;
                            }
                        };
                        if name == "tree-reveal" {
                            loaded.settings.tree_reveal = reveal;
                        } else {
                            loaded.settings.tree_network = reveal;
                        }
                    }
                    "places-icons" | "tree-icons" => {
                        let slot = if name == "places-icons" {
                            &mut loaded.settings.places_icons
                        } else {
                            &mut loaded.settings.tree_icons
                        };
                        icons(slot, name, value, sidebar.line(), &mut loaded.warnings);
                    }
                    "tree-dot-folders" => match value.trim() {
                        "hide" => loaded.settings.tree_hide_dots = true,
                        "show" => loaded.settings.tree_hide_dots = false,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: tree-dot-folders is \"hide\" or \"show\", not \"{value}\" (line {})",
                            sidebar.line()
                        )),
                    },
                    // Gone (slice 13, D15): a drive's space is an overlay now.
                    "free-space" => loaded.warnings.push(format!(
                        "{FILE_NAME}: free-space of <sidebar> is gone: a drive's free space shows when the pointer rests on it (line {})",
                        sidebar.line()
                    )),
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <sidebar> (line {})",
                        sidebar.line()
                    )),
                }
            }
        }
        if let Some(path_bar) = root.child("path-bar") {
            for (name, value) in path_bar.attributes() {
                match name {
                    "icons" => icons(
                        &mut loaded.settings.path_bar_icons,
                        name,
                        value,
                        path_bar.line(),
                        &mut loaded.warnings,
                    ),
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <path-bar> (line {})",
                        path_bar.line()
                    )),
                }
            }
        }
        if let Some(icons) = root.child("icons") {
            catalog::read_icons(icons, &mut loaded);
        }
        if let Some(colors) = root.child("colors") {
            catalog::read_colors(colors, &mut loaded);
        }
        if let Some(list) = root.child("keys") {
            keys::read(list, &mut loaded);
        }
        if let Some(second) = root.child("second-pane") {
            for (name, value) in second.attributes() {
                match name {
                    "enabled" => match second.attr_bool(name) {
                        Some(on) => loaded.settings.second_pane_enabled = on,
                        None => loaded.warnings.push(format!(
                            "{FILE_NAME}: \"{value}\" is not yes or no for enabled in <second-pane> (line {})",
                            second.line()
                        )),
                    },
                    "narrow" => match value.trim() {
                        "sidebar" => loaded.settings.second_pane_narrow = Narrow::Sidebar,
                        "second" => loaded.settings.second_pane_narrow = Narrow::Second,
                        "nothing" => loaded.settings.second_pane_narrow = Narrow::Nothing,
                        _ => loaded.warnings.push(format!(
                            "{FILE_NAME}: narrow is \"sidebar\", \"second\" or \"nothing\", not \"{value}\" (line {})",
                            second.line()
                        )),
                    },
                    _ => loaded.warnings.push(format!(
                        "{FILE_NAME}: unknown setting \"{name}\" in <second-pane> (line {})",
                        second.line()
                    )),
                }
            }
        }
        let (list_element, types_element) = (root.child("list"), root.child("file-types"));
        let folder_color = list_element
            .as_ref()
            .is_some_and(|l| l.attr("folder-color").is_some());
        let types = types_element.is_some();
        if let Some(element) = list_element {
            list::read_list(element, &mut loaded);
        }
        if let Some(element) = types_element {
            list::read_file_types(element, &mut loaded);
        }
        if let Some(element) = root.child("git") {
            git::read(element, &mut loaded);
        }
        if let Some(element) = root.child("marks") {
            marks::read(element, &mut loaded);
        }
        catalog::check_start_page(&mut loaded);
        list::check_names(&mut loaded, folder_color, types);
        marks::check_names(&mut loaded);
        loaded
    }
}

/// Collects what a save gives back besides the values: the comments around
/// and between the sections, the attributes no one reads, the comments inside
/// a section without entries, and the elements no one can use (unknown, a
/// second copy, `<favourites>` that moved), which become comments. Run before
/// the sections are read; the lists' readers add their entries' parts.
fn keep(document: &Document, kept: &mut Kept) {
    kept.prolog = notes_of(document.prolog_comments());
    kept.epilog = notes_of(document.epilog_comments());
    let mut pending: Vec<Note> = Vec::new();
    for node in document.root().children_with_comments() {
        let element = match node {
            y_core::xml::Node::Comment(comment) => {
                pending.push(Note::of(comment));
                continue;
            }
            y_core::xml::Node::Element(element) => element,
        };
        let name = element.name();
        if !kept::SECTIONS.contains(&name) || kept.section(name).is_some() {
            pending.push(Note::of_element(element));
            continue;
        }
        let part = Part::of(
            element,
            std::mem::take(&mut pending),
            write::attributes(name),
        );
        let tail = if kept::LISTS.contains(&name) {
            Vec::new()
        } else {
            inner_notes(element)
        };
        *kept.section_mut(name) = Section { part, tail };
    }
    kept.root_tail = pending;
}

/// Reads the setting `name`, a style of icons, into `slot`: a wrong word
/// warns and the slot keeps what it has.
fn icons(slot: &mut ListIcons, name: &str, value: &str, line: u32, warnings: &mut Vec<String>) {
    match ListIcons::parse(value) {
        Some(icons) => *slot = icons,
        None => warnings.push(format!(
            "{FILE_NAME}: {name} is \"windows\" or \"glyphs\", not \"{value}\" (line {line})"
        )),
    }
}

/// Where the configuration file is (it may not exist).
pub fn path() -> PathBuf {
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument.eq_ignore_ascii_case("--config")
            && let Some(path) = arguments.next()
        {
            return PathBuf::from(path);
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(directory) = exe.parent()
    {
        let portable = directory.join(FILE_NAME);
        if portable.is_file() {
            return portable;
        }
    }
    match std::env::var_os("APPDATA") {
        Some(appdata) => PathBuf::from(appdata).join("Ypo-Lite").join(FILE_NAME),
        None => PathBuf::from(FILE_NAME),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `rsc/y-plore.xml` documents every setting at its default: it must say
    /// what the code does.
    const SHIPPED: &str = super::DEFAULT_XML;

    #[test]
    fn the_second_pane_is_off_unless_enabled() {
        assert!(!Settings::default().second_pane_enabled);
        let loaded = Settings::parse(r#"<y-plore><second-pane enabled="yes"/></y-plore>"#);
        assert!(loaded.settings.second_pane_enabled);
        let loaded = Settings::parse(r#"<y-plore><second-pane enabled="maybe"/></y-plore>"#);
        assert!(!loaded.settings.second_pane_enabled);
        assert_eq!(loaded.warnings.len(), 1);
    }

    #[test]
    fn the_second_pane_gives_way_as_said_and_the_sidebar_by_default() {
        assert_eq!(Settings::default().second_pane_narrow, Narrow::Sidebar);
        let loaded = Settings::parse(r#"<y-plore><second-pane narrow="second"/></y-plore>"#);
        assert_eq!(loaded.settings.second_pane_narrow, Narrow::Second);
        assert!(loaded.warnings.is_empty());
        let loaded = Settings::parse(r#"<y-plore><second-pane narrow="wide" x="1"/></y-plore>"#);
        assert_eq!(loaded.settings.second_pane_narrow, Narrow::Sidebar);
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn the_shipped_file_is_the_defaults() {
        let loaded = Settings::parse(SHIPPED);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(!loaded.malformed);
        assert_eq!(loaded.settings, Settings::default());
    }

    #[test]
    fn favourites_left_in_the_settings_are_said_to_have_moved() {
        let loaded = Settings::parse(
            r#"<y-plore><favourites><folder path="C:\Dev"/></favourites></y-plore>"#,
        );
        assert!(loaded.settings.favourites.is_empty());
        assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
        assert!(loaded.warnings[0].contains("y-plore-folders.xml"));
    }

    #[test]
    fn both_files_make_the_settings() {
        let loaded = Settings::parse_both(
            Some(r#"<y-plore><git enabled="yes"/></y-plore>"#),
            Some(
                r#"<y-plore-folders>
  <favourites><folder path="C:\Dev" icon="code"/></favourites>
  <looks><folder path="D:\Photos" color="orange"/></looks>
  <git-trust><folder path="C:\Dev" trust="yes"/></git-trust>
</y-plore-folders>"#,
            ),
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let settings = loaded.settings;
        assert!(settings.git.enabled && settings.git.folders.is_trusted(r"C:\Dev"));
        assert_eq!(settings.favourites[0].path, r"C:\Dev");
        assert!(settings.looks.get(r"D:\Photos").is_some());
        let broken = Settings::parse_both(None, Some("<y-plore-folders><looks>"));
        assert!(!broken.malformed, "the settings are not the broken file");
        assert_eq!(broken.warnings.len(), 1, "{:?}", broken.warnings);
        assert!(broken.settings.git.folders.0.is_empty());
    }

    #[test]
    fn without_a_file_every_deletion_is_confirmed() {
        let defaults = Settings::default();
        assert!(defaults.confirm_delete && defaults.confirm_permanent_delete);
        let loaded = Settings::parse("<y-plore/>");
        assert_eq!(loaded.settings, defaults);
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn a_confirmation_can_be_turned_off_on_its_own() {
        let loaded = Settings::parse(r#"<y-plore><operations confirm-delete="no"/></y-plore>"#);
        assert!(!loaded.settings.confirm_delete);
        assert!(loaded.settings.confirm_permanent_delete);
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn a_wrong_value_or_name_warns_and_the_rest_loads() {
        let loaded = Settings::parse(
            r#"<y-plore>
  <operations confirm-delete="maybe" confirm-permanent-delete="off" colour="red"/>
</y-plore>"#,
        );
        assert!(loaded.settings.confirm_delete, "kept its default");
        assert!(!loaded.settings.confirm_permanent_delete);
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    }

    #[test]
    fn tabs_open_in_the_same_folder_with_a_close_button_each_by_default() {
        let defaults = Settings::default();
        assert_eq!(defaults.new_tab, NewTab::SameFolder);
        assert_eq!(defaults.close_button, CloseButton::All);
    }

    #[test]
    fn the_start_page_has_a_title_and_a_look() {
        let defaults = Settings::default().start_page;
        assert_eq!(defaults.title, "Start");
        assert!(defaults.look.is_default());
        let loaded = Settings::parse(
            r#"<y-plore><start-page title="Home" icon="star" color="blue" x="1"/></y-plore>"#,
        );
        assert_eq!(loaded.settings.start_page.title, "Home");
        assert_eq!(
            loaded.settings.start_page.look,
            crate::look::Look::parse(Some("star"), Some("blue"))
        );
        assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
        let unknown = Settings::parse(r#"<y-plore><start-page title=" " icon="nope"/></y-plore>"#);
        assert_eq!(unknown.settings.start_page.title, "Start", "an empty title");
        assert!(
            unknown.warnings[0].contains("\"nope\""),
            "{:?}",
            unknown.warnings
        );
    }

    #[test]
    fn the_tab_settings_are_read() {
        let loaded =
            Settings::parse(r#"<y-plore><tabs new-tab="home" close-button="active"/></y-plore>"#);
        assert_eq!(loaded.settings.new_tab, NewTab::Home);
        assert_eq!(loaded.settings.close_button, CloseButton::Active);
        assert!(loaded.warnings.is_empty());
        let loaded = Settings::parse(r#"<y-plore><tabs new-tab="D:\Work"/></y-plore>"#);
        assert_eq!(loaded.settings.new_tab, NewTab::Path(r"D:\Work".into()));
        let loaded = Settings::parse(r#"<y-plore><tabs new-tab="start"/></y-plore>"#);
        assert_eq!(loaded.settings.new_tab, NewTab::Start);
        let loaded =
            Settings::parse(r#"<y-plore><tabs close-button="sometimes" x="1"/></y-plore>"#);
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn the_session_is_restored_unless_said_otherwise() {
        assert_eq!(Settings::default().restore, Restore::Yes);
        let loaded = Settings::parse(r#"<y-plore><session restore="pinned"/></y-plore>"#);
        assert_eq!(loaded.settings.restore, Restore::Pinned);
        assert!(loaded.warnings.is_empty());
        let loaded = Settings::parse(r#"<y-plore><session restore="no"/></y-plore>"#);
        assert_eq!(loaded.settings.restore, Restore::No);
        let loaded = Settings::parse(r#"<y-plore><session restore="always" x="1"/></y-plore>"#);
        assert_eq!(loaded.settings.restore, Restore::Yes, "kept its default");
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn an_old_free_space_setting_is_a_warning_and_the_rest_still_loads() {
        let loaded = Settings::parse(
            r#"<y-plore><sidebar free-space="no" side="right"/><recent keep="7"/></y-plore>"#,
        );
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
        assert!(loaded.warnings[0].contains("free-space") && loaded.warnings[0].contains("gone"));
        assert!(loaded.warnings[1].contains("side"));
        assert_eq!(loaded.settings.recent_keep, 7);
        assert!(!loaded.malformed);
    }

    #[test]
    fn quick_jump_searches_everything_by_default_and_reads_its_sources_and_rows() {
        let defaults = Settings::default().quick_jump;
        assert_eq!((defaults.sources, defaults.max), (Sources::ALL, 12));
        let loaded =
            Settings::parse(r#"<y-plore><quick-jump sources="tabs recent" max="20"/></y-plore>"#);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let jump = loaded.settings.quick_jump;
        assert!(jump.sources.tabs && jump.sources.recent && !jump.sources.drives);
        assert_eq!(jump.max, 20);
        let wrong = Settings::parse(
            r#"<y-plore><quick-jump sources="tabs bookmarks" max="0" colour="red"/></y-plore>"#,
        );
        assert_eq!(wrong.warnings.len(), 3, "{:?}", wrong.warnings);
        assert_eq!(
            wrong.settings.quick_jump,
            QuickJump::default(),
            "what is wrong keeps its default"
        );
    }

    #[test]
    fn fifty_recent_folders_are_kept_unless_said_otherwise() {
        assert_eq!(Settings::default().recent_keep, 50);
        let loaded = Settings::parse(r#"<y-plore><recent keep="0"/></y-plore>"#);
        assert_eq!(loaded.settings.recent_keep, 0);
        assert!(loaded.warnings.is_empty());
        let loaded = Settings::parse(r#"<y-plore><recent keep="many" days="3"/></y-plore>"#);
        assert_eq!(loaded.settings.recent_keep, 50, "kept its default");
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn the_tree_lists_a_hundred_folders_unless_said_otherwise() {
        assert_eq!(Settings::default().tree_max_folders, 100);
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-max-folders="0"/></y-plore>"#);
        assert_eq!(loaded.settings.tree_max_folders, 0);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-max-folders="all"/></y-plore>"#);
        assert_eq!(loaded.settings.tree_max_folders, 100, "kept its default");
        assert_eq!(loaded.warnings.len(), 1);
    }

    #[test]
    fn the_tree_lists_the_way_to_the_current_folder_unless_said_otherwise() {
        let settings = Settings::default();
        assert_eq!(
            (settings.tree_reveal, settings.tree_network),
            (Reveal::List, Reveal::List)
        );
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-network="path"/></y-plore>"#);
        assert_eq!(loaded.settings.tree_reveal, Reveal::List);
        assert_eq!(loaded.settings.tree_network, Reveal::Path);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-reveal="path"/></y-plore>"#);
        assert_eq!(loaded.settings.tree_reveal, Reveal::Path);
        assert_eq!(loaded.settings.tree_network, Reveal::List);
        let loaded =
            Settings::parse(r#"<y-plore><sidebar tree-reveal="no" tree-network="yes"/></y-plore>"#);
        assert_eq!(
            loaded.settings.tree_reveal,
            Reveal::List,
            "kept its default"
        );
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn the_sidebar_shows_windows_icons_unless_said_otherwise() {
        let settings = Settings::default();
        assert_eq!(
            (settings.places_icons, settings.tree_icons),
            (ListIcons::Windows, ListIcons::Windows)
        );
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-icons="glyphs"/></y-plore>"#);
        assert_eq!(loaded.settings.places_icons, ListIcons::Windows);
        assert_eq!(loaded.settings.tree_icons, ListIcons::Glyphs);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><sidebar places-icons="big"/></y-plore>"#);
        assert_eq!(loaded.settings.places_icons, ListIcons::Windows);
        assert_eq!(loaded.warnings.len(), 1);
    }

    #[test]
    fn tabs_quick_jump_and_the_path_bar_show_windows_icons_unless_said_otherwise() {
        let all = |s: &Settings| [s.tab_icons, s.jump_icons, s.path_bar_icons];
        assert_eq!(all(&Settings::default()), [ListIcons::Windows; 3]);
        let loaded = Settings::parse(
            r#"<y-plore><tabs icons="glyphs"/><quick-jump icons="glyphs"/><path-bar icons="glyphs"/></y-plore>"#,
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(all(&loaded.settings), [ListIcons::Glyphs; 3]);
        let loaded = Settings::parse(
            r#"<y-plore><tabs icons="no"/><quick-jump icons=""/><path-bar icons="x" size="2"/></y-plore>"#,
        );
        assert_eq!(loaded.warnings.len(), 4, "{:?}", loaded.warnings);
        assert_eq!(all(&loaded.settings), [ListIcons::Windows; 3]);
    }

    #[test]
    fn the_tree_hides_dot_folders_unless_said_otherwise() {
        assert!(Settings::default().tree_hide_dots);
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-dot-folders="show"/></y-plore>"#);
        assert!(!loaded.settings.tree_hide_dots);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><sidebar tree-dot-folders="no"/></y-plore>"#);
        assert!(loaded.settings.tree_hide_dots, "kept its default");
        assert_eq!(loaded.warnings.len(), 1);
    }

    #[test]
    fn the_trees_open_folders_are_not_written_unless_asked() {
        assert!(!Settings::default().session_tree);
        let loaded =
            Settings::parse(r#"<y-plore><session tree="yes" restore="pinned"/></y-plore>"#);
        assert!(loaded.settings.session_tree);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let loaded = Settings::parse(r#"<y-plore><session tree="maybe"/></y-plore>"#);
        assert!(!loaded.settings.session_tree);
        assert_eq!(loaded.warnings.len(), 1);
    }

    #[test]
    fn where_a_second_start_opens_is_read() {
        assert_eq!(Settings::default().instance_open, InstanceOpen::Auto);
        let loaded = Settings::parse(r#"<y-plore><instance open="window"/></y-plore>"#);
        assert_eq!(loaded.settings.instance_open, InstanceOpen::Window);
        assert!(loaded.warnings.is_empty());
        let loaded = Settings::parse(r#"<y-plore><instance open="tab"/></y-plore>"#);
        assert_eq!(loaded.settings.instance_open, InstanceOpen::Tab);
        let loaded = Settings::parse(r#"<y-plore><instance open="new" single="no"/></y-plore>"#);
        assert_eq!(
            loaded.settings.instance_open,
            InstanceOpen::Auto,
            "kept its default"
        );
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn a_malformed_file_uses_the_defaults_and_says_where() {
        let loaded = Settings::parse("<y-plore><operations");
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.warnings.len(), 1);
        assert!(loaded.warnings[0].contains("line"));
    }
}
