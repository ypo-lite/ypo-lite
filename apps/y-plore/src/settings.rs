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
//!   <tabs new-tab="same-folder" close-button="all" icons="windows"
//!         pinned="name" pinned-mark="line"/>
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
pub mod open_with;
pub mod problems;
mod sections;
mod write;

use std::path::{Path, PathBuf};

use y_core::xml::Document;
use y_core::xml::kept::{Note, Part, Section, inner_notes, notes_of};

use crate::shortcuts::KeyEntry;
pub use kept::Kept;
pub use write::{save, to_xml};

use crate::arrange::Arrangement;
use crate::look::{Catalog, ListIcons, ListStyle, Looks};
use crate::model::display::Display;
use crate::quickjump::{QuickJump, Sources};
use crate::tree::Reveal;

pub use favourites::{Favourite, Keys};
pub use git::GitSettings;
pub use marks::MarkStyles;
pub use open_with::{OpenRule, Program, Target, Way};

pub const FILE_NAME: &str = "y-plore.xml";

/// The shipped `y-plore.xml`, every setting at its default with its
/// explanation: what the settings app starts from when there is no file, so
/// its first Save writes a file that explains itself.
pub const DEFAULT_XML: &str = include_str!("../rsc/y-plore.xml");

/// `<quick-jump max>`: how many rows.
pub const QUICK_JUMP_MAX: std::ops::RangeInclusive<usize> = 1..=100;
/// `<second-pane address-min>`: the least share of the address box the other
/// pane's path keeps in the split bar, in %.
pub const ADDRESS_MIN: std::ops::RangeInclusive<u8> = 10..=50;
/// `<git timeout>`, in seconds.
pub const GIT_TIMEOUT: std::ops::RangeInclusive<u16> = 1..=600;
/// `<mark opacity>`, in %.
pub const MARK_OPACITY: std::ops::RangeInclusive<u8> = 5..=60;
/// `<recent keep>`: how many recent folders; 0, none.
pub const RECENT_KEEP: std::ops::RangeInclusive<usize> = 0..=1000;
/// `<open-with ask-above>`: the starts a selection may make without asking.
pub const OPEN_ASK_ABOVE: std::ops::RangeInclusive<u8> = 1..=20;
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

/// What the address bar, the history buttons and the sidebar act on while a
/// tab has two panes (`<second-pane address-bar>`, focus bar plan).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AddressBar {
    /// The main pane, whatever pane has the focus.
    Main,
    /// The pane that has the focus.
    #[default]
    Focus,
    /// As `Focus` for the buttons and the sidebar; the bar shows both paths.
    Split,
}

pub use y_core::frame::{
    CloseButton, PINNED_PIXELS, PINNED_SHARE, PinnedMark, PinnedShow, PinnedStyle, PinnedWidth,
};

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
    /// `<tabs pinned pinned-mark>`: how pinned tabs look.
    pub pinned: PinnedStyle,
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
    /// `<places>` of `y-plore-folders.xml`.
    pub places: Arrangement,
    /// `<icons>` and `<colors>`: what a folder's look is made of.
    pub catalog: Catalog,
    /// `<list>` and `<file-types>`: how the file list draws its icons.
    pub list: ListStyle,
    /// `<list layout spacing>`: how a new tab shows its folder. A tab opened
    /// from another shows it as that one does.
    pub new_tab_display: Display,
    /// `<list folders-first>`: a new tab lists the folders before the files.
    /// On by default.
    pub folders_first: bool,
    /// `<git>`: whether git is on, and where it may run.
    pub git: GitSettings,
    /// `<marks>`: how the list marks the files cut or copied.
    pub marks: MarkStyles,
    /// `<second-pane enabled>`: whether a tab can have a second pane (off by
    /// default; off, the pairs of a session are split into tabs).
    pub second_pane_enabled: bool,
    /// `<second-pane narrow>`: what hides first in a narrow window.
    pub second_pane_narrow: Narrow,
    /// `<second-pane address-bar>`: the pane the address bar, the history
    /// buttons and the sidebar act on.
    pub second_pane_address: AddressBar,
    /// `<second-pane address-min>`: in `split`, the least share of the address
    /// box (in %) the other pane's path keeps.
    pub second_pane_address_min: u8,
    /// `<keys>`: the actions whose keys the file gives, in its order
    /// (`shortcuts::KeyTable::new` lays them over the defaults).
    pub keys: Vec<KeyEntry>,
    /// `<open-with>`: the programs that replace the registered ones, in the
    /// file's order (see `open_with::resolve`).
    pub open_with: Vec<OpenRule>,
    /// `<open-with ask-above>`: above this many starts, a selection asks first.
    pub open_ask_above: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            confirm_delete: true,
            confirm_permanent_delete: true,
            new_tab: NewTab::default(),
            start_page: StartPage::default(),
            close_button: CloseButton::default(),
            pinned: PinnedStyle::default(),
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
            places: Arrangement::new(),
            catalog: Catalog::default(),
            list: ListStyle::default(),
            new_tab_display: Display::default(),
            folders_first: true,
            git: GitSettings::default(),
            marks: MarkStyles::default(),
            second_pane_enabled: false,
            second_pane_narrow: Narrow::Sidebar,
            second_pane_address: AddressBar::Focus,
            second_pane_address_min: 20,
            keys: Vec::new(),
            open_with: Vec::new(),
            open_ask_above: 5,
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

/// Adds a warning about `what`, at `line` of the file, to what the user is told.
fn warn(loaded: &mut Loaded, what: String, line: u32) {
    loaded
        .warnings
        .push(format!("{FILE_NAME}: {what} (line {line})"));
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
            loaded.settings.places = read.folders.places;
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
            sections::read_operations(operations, &mut loaded);
        }
        if let Some(tabs) = root.child("tabs") {
            sections::read_tabs(tabs, &mut loaded);
        }
        if let Some(session) = root.child("session") {
            sections::read_session(session, &mut loaded);
        }
        if let Some(instance) = root.child("instance") {
            sections::read_instance(instance, &mut loaded);
        }
        if let Some(start) = root.child("start-page") {
            sections::read_start_page(start, &mut loaded);
        }
        if let Some(recent) = root.child("recent") {
            sections::read_recent(recent, &mut loaded);
        }
        if let Some(jump) = root.child("quick-jump") {
            sections::read_quick_jump(jump, &mut loaded);
        }
        if let Some(favourites) = root.child("favourites") {
            sections::read_favourites(favourites, &mut loaded);
        }
        if let Some(sidebar) = root.child("sidebar") {
            sections::read_sidebar(sidebar, &mut loaded);
        }
        if let Some(path_bar) = root.child("path-bar") {
            sections::read_path_bar(path_bar, &mut loaded);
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
            sections::read_second_pane(second, &mut loaded);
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
        if let Some(element) = root.child("open-with") {
            open_with::read(element, &mut loaded);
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
mod tests;
