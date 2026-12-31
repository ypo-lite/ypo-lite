//! The edits the screens make to the [`Draft`], as plain data and one
//! function. No window: a screen builds an [`Edit`] from what the user did,
//! [`apply`] writes it (clamped to the reader's ranges) and says whether
//! anything changed, which is what decides if the file is dirty. A value equal
//! to the current one changes nothing, because WinUI controls report a value
//! when it is first set, not only when the user changes it.
//!
//! The file types are a list with comments: they change through the
//! library's `Draft` functions, so a comment stays with its line. What an edit
//! takes away is worth an Undo: [`Edit::undo_label`] says so, and what to call
//! it.

use std::sync::Arc;

use y_plore::look::{ColorDef, FileType, IconDef, ListIcons, Look, OTHERS, Source};
use y_plore::model::display::{Layout, Spacing};
use y_plore::settings::edit::{
    ADDRESS_MIN, Draft, GIT_TIMEOUT, List, MARK_OPACITY, OPEN_ASK_ABOVE, QUICK_JUMP_MAX,
    RECENT_KEEP, TREE_MAX_FOLDERS, free_name, glyph_of,
};
use y_plore::settings::favourites::Keys;
use y_plore::settings::git::GitView;
use y_plore::settings::marks::{Bar, MarkColor, MarkIcon, MarkStyle};
use y_plore::settings::{
    AddressBar, CloseButton, InstanceOpen, LaunchMode, Narrow, NewTab, PINNED_PIXELS, PINNED_SHARE,
    PinnedMark, PinnedShow, PinnedWidth, Restore, Settings,
};
use y_plore::settings::{OpenRule, Program, Target};
use y_plore::shortcuts::Shortcut;
use y_plore::tree::Reveal;
use y_plore::vcs::badge::{BadgeLook, DeletedFade, Edge, FolderBadge};
use y_plore::vcs::git::EngineChoice;
use y_plore::vcs::status::{Priority, State};
use y_plore::vcs::style::{StateStyle, Symbol};

/// The five places that draw a folder as its Windows icon or as a glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconsOf {
    Places,
    Tree,
    Tabs,
    Jump,
    PathBar,
}

impl IconsOf {
    fn slot(self, settings: &mut Settings) -> &mut ListIcons {
        match self {
            IconsOf::Places => &mut settings.places_icons,
            IconsOf::Tree => &mut settings.tree_icons,
            IconsOf::Tabs => &mut settings.tab_icons,
            IconsOf::Jump => &mut settings.jump_icons,
            IconsOf::PathBar => &mut settings.path_bar_icons,
        }
    }

    pub fn get(self, settings: &Settings) -> ListIcons {
        match self {
            IconsOf::Places => settings.places_icons,
            IconsOf::Tree => settings.tree_icons,
            IconsOf::Tabs => settings.tab_icons,
            IconsOf::Jump => settings.jump_icons,
            IconsOf::PathBar => settings.path_bar_icons,
        }
    }
}

/// One source of quick jump (`<quick-jump sources>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpSource {
    Tabs,
    Favourites,
    Shelf,
    Recent,
    Drives,
    History,
}

impl JumpSource {
    pub const ALL: [JumpSource; 6] = [
        JumpSource::Tabs,
        JumpSource::Favourites,
        JumpSource::Shelf,
        JumpSource::Recent,
        JumpSource::Drives,
        JumpSource::History,
    ];

    fn slot(self, settings: &mut Settings) -> &mut bool {
        let sources = &mut settings.quick_jump.sources;
        match self {
            JumpSource::Tabs => &mut sources.tabs,
            JumpSource::Favourites => &mut sources.favourites,
            JumpSource::Shelf => &mut sources.shelf,
            JumpSource::Recent => &mut sources.recent,
            JumpSource::Drives => &mut sources.drives,
            JumpSource::History => &mut sources.history,
        }
    }

    pub fn get(self, settings: &Settings) -> bool {
        let sources = &settings.quick_jump.sources;
        match self {
            JumpSource::Tabs => sources.tabs,
            JumpSource::Favourites => sources.favourites,
            JumpSource::Shelf => sources.shelf,
            JumpSource::Recent => sources.recent,
            JumpSource::Drives => sources.drives,
            JumpSource::History => sources.history,
        }
    }
}

/// Where a new tab opens, without the folder that `NewTab::Path` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewTabKind {
    SameFolder,
    Home,
    Start,
    Folder,
}

impl NewTabKind {
    pub fn of(new_tab: &NewTab) -> NewTabKind {
        match new_tab {
            NewTab::SameFolder => NewTabKind::SameFolder,
            NewTab::Home => NewTabKind::Home,
            NewTab::Start => NewTabKind::Start,
            NewTab::Path(_) => NewTabKind::Folder,
        }
    }
}

/// The two marks of `<marks>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Cut,
    Copy,
}

impl MarkKind {
    pub fn is_cut(self) -> bool {
        self == MarkKind::Cut
    }

    pub fn get(self, settings: &Settings) -> &MarkStyle {
        match self {
            MarkKind::Cut => &settings.marks.cut,
            MarkKind::Copy => &settings.marks.copied,
        }
    }

    fn slot(self, settings: &mut Settings) -> &mut MarkStyle {
        match self {
            MarkKind::Cut => &mut settings.marks.cut,
            MarkKind::Copy => &mut settings.marks.copied,
        }
    }
}

/// A text box whose model is not the text typed (extensions read from it, a
/// name trimmed, a code read as a glyph): while it is in use, the box shows
/// what was typed, kept in `ConfigApp::typing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextField {
    Extensions(usize),
    IconName(usize),
    IconCode(usize),
    IconFile(usize),
    ColorName(usize),
    /// `<open-with>`: a program's extensions, and its path (kept as typed:
    /// the model's is trimmed).
    ProgramExtensions(usize),
    ProgramPath(usize),
    FallbackPath(Fallback),
    GitProgram,
    /// A favourite's name, on the Favourites screen (written at once).
    FavouriteName(usize),
}

/// The box being typed in and its text, if any.
pub type Typing = Option<(TextField, String)>;

/// What box `field` shows: its text as typed while it is the one in use,
/// else `model`'s.
pub fn shown(typing: &Typing, field: TextField, model: String) -> String {
    match typing {
        Some((at, text)) if *at == field => text.clone(),
        _ => model,
    }
}

/// What an icon of the catalog is drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Glyph,
    File,
}

impl IconKind {
    pub fn of(source: &Source) -> IconKind {
        match source {
            Source::Glyph(_) => IconKind::Glyph,
            Source::File { .. } => IconKind::File,
        }
    }
}

/// Which of a colour's two values: for the light theme, the dark one, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shade {
    Light,
    Dark,
    Both,
}

/// The two rules of `<open-with>` that are for a kind of file rather than
/// for extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// A name with no extension.
    NoExtension,
    /// An extension Windows has no program for.
    Unknown,
}

impl Fallback {
    pub fn target(self) -> Target {
        match self {
            Fallback::NoExtension => Target::NoExtension,
            Fallback::Unknown => Target::Unknown,
        }
    }
}

/// The program a new rule of `<open-with>` starts with: Y-Dit, which comes
/// with Y-Plore.
pub const NEW_PROGRAM: &str = "y-dit";

/// The extensions of a `<program>` as typed: [`extensions`] without `*`
/// (which `<file-types>` uses for the other files and `<open-with>` has no
/// use for: `<unknown>` is that).
pub fn program_extensions(text: &str) -> (Vec<String>, Vec<String>) {
    let (good, mut bad) = extensions(text);
    let (good, stars): (Vec<String>, Vec<String>) = good.into_iter().partition(|e| e != OTHERS);
    bad.extend(stars);
    (good, bad)
}

/// The glyph a new icon, or an icon turned into a glyph, starts as: the star.
pub const NEW_GLYPH: char = '\u{E734}';

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    ConfirmDelete(bool),
    ConfirmPermanentDelete(bool),
    InstanceOpen(InstanceOpen),
    Restore(Restore),
    SessionTree(bool),
    RecentKeep(usize),
    /// `<open-with ask-above>`.
    OpenAskAbove(u8),
    /// `<open-with launch>`.
    OpenLaunch(LaunchMode),
    /// Where a new tab opens; `Folder` keeps the folder already chosen, else
    /// starts from the one given (the user's folder, a sensible start).
    NewTabKind(NewTabKind, String),
    /// The folder of `new-tab`, as typed (only while it is a folder).
    NewTabFolder(String),
    CloseButton(CloseButton),
    PinnedShow(PinnedShow),
    PinnedMark(PinnedMark),
    PinnedDivider(bool),
    /// The pinned width in pixels (`true`) or as a share of a tab.
    PinnedWidthInPixels(bool),
    /// The pinned width's number, in its unit.
    PinnedWidth(usize),
    StartTitle(String),
    /// An icon of the catalog by name; `None`: the house.
    StartIcon(Option<Arc<str>>),
    StartColor(Option<Arc<str>>),
    Icons(IconsOf, ListIcons),
    TreeReveal(Reveal),
    TreeNetwork(Reveal),
    TreeMaxFolders(usize),
    TreeHideDots(bool),
    JumpSource(JumpSource, bool),
    JumpMax(usize),
    /// `<list icons>`: Windows icons or glyphs in the file list.
    ListIcons(ListIcons),
    /// `<list folder-color>`: a name of the catalog; `None`: the text's.
    FolderColor(Option<Arc<str>>),
    ProgramIcons(bool),
    /// What a new tab starts with: layout, picture size (the layout's), spacing.
    Layout(Layout),
    Size(i32),
    Spacing(Spacing),
    /// `<list folders-first>`: a new tab lists the folders before the files.
    FoldersFirst(bool),
    /// `<second-pane enabled>`.
    SecondPaneEnabled(bool),
    /// `<keys>`: `action` gets `new`, in place of `old` or besides its keys;
    /// another action that had `new` loses it.
    SetKey {
        action: Shortcut,
        old: Option<Keys>,
        new: Keys,
    },
    /// `<keys>`: `action` loses this key.
    RemoveKey(Shortcut, Keys),
    /// `<keys>`: `action` back to its own keys.
    ResetKeys(Shortcut),
    /// `<second-pane narrow>`: what gives way in a narrow window.
    SecondPaneNarrow(Narrow),
    /// `<second-pane address-bar>`: the pane the address bar and the buttons
    /// follow.
    SecondPaneAddress(AddressBar),
    /// `<second-pane address-min>`, in %.
    SecondPaneAddressMin(u8),
    /// A file type's extensions, as typed (see [`extensions`]).
    TypeExtensions(usize, String),
    TypeIcon(usize, Option<Arc<str>>),
    TypeColor(usize, Option<Arc<str>>),
    /// A new file type, before the line for the other files.
    AddType,
    RemoveType(usize),
    /// A file type one place down (`true`) or up.
    MoveType(usize, bool),
    /// `<open-with>`: a new `<program>`, after the others.
    AddProgram,
    /// The rule at this index of `settings.open_with`.
    RemoveProgram(usize),
    /// A program past the next one (`true`) or the previous one.
    MoveProgram(usize, bool),
    /// A program's extensions, as typed (see [`program_extensions`]).
    ProgramExtensions(usize, String),
    /// A program's path, as typed (kept trimmed).
    ProgramPath(usize, String),
    ProgramArgs(usize, String),
    /// Gives `<no-extension>` or `<unknown>` a program (Y-Dit), or takes it
    /// away.
    UseFallback(Fallback, bool),
    FallbackPath(Fallback, String),
    FallbackArgs(Fallback, String),
    FallbackConfirm(Fallback, bool),
    /// A ready-made style, replacing the mark's parts.
    MarkPreset(MarkKind, &'static str),
    MarkBar(MarkKind, Bar),
    MarkBarColor(MarkKind, MarkColor),
    MarkBackground(MarkKind, Option<MarkColor>),
    MarkOpacity(MarkKind, u8),
    MarkText(MarkKind, Option<MarkColor>),
    MarkIcon(MarkKind, MarkIcon),
    /// An icon's name, as typed (kept trimmed).
    IconName(usize, String),
    IconKind(usize, IconKind),
    /// A glyph's code as typed (`E734`); one that is not a code changes
    /// nothing.
    IconCode(usize, String),
    IconGlyph(usize, char),
    /// An icon file's path, as typed (kept trimmed).
    IconFile(usize, String),
    IconIndex(usize, i32),
    AddIcon,
    RemoveIcon(usize),
    MoveIcon(usize, bool),
    /// Back to the 25 glyphs y-plore has without `<icons>`.
    ResetIcons,
    ColorName(usize, String),
    ColorRgb(usize, Shade, u32),
    /// A whole colour, as it was (a picker's Cancel).
    ColorDef(usize, ColorDef),
    AddColor,
    RemoveColor(usize),
    MoveColor(usize, bool),
    /// Back to the 8 colours y-plore has without `<colors>`.
    ResetColors,
    GitEnabled(bool),
    /// `git.exe`'s full path as typed; empty: the one of the `PATH`.
    GitProgram(String),
    GitEngine(EngineChoice),
    GitTimeout(u16),
    GitIgnored(bool),
    GitView(GitView),
    GitOverlay(bool),
    GitColumn(bool),
    /// `status-text="words"`.
    GitWords(bool),
    GitNameColor(bool),
    GitFolders(bool),
    GitShowDeleted(bool),
    GitDeletedFade(DeletedFade),
    BadgeSize(u8),
    BadgeEdge(Edge),
    FolderBadge(FolderBadge),
    /// `<git shape>`: every state's symbol, unless its own says otherwise.
    GitShape(Option<Symbol>),
    /// A state's own shape (`None`: as every state; never an icon here).
    StateSymbol(State, Option<Symbol>),
    /// A state's icon, by name; `None`: its shape again.
    StateIcon(State, Option<Arc<str>>),
    StateColor(State, Option<Arc<str>>),
    StateShow(State, bool),
    /// A state one place later (`true`) or earlier in the order of urgency.
    MovePriority(State, bool),
}

impl Edit {
    /// The box this edit comes from and its text, if its model is not the
    /// text.
    pub fn typed(&self) -> Option<(TextField, String)> {
        let (field, text) = match self {
            Edit::TypeExtensions(index, text) => (TextField::Extensions(*index), text),
            Edit::IconName(index, text) => (TextField::IconName(*index), text),
            Edit::IconCode(index, text) => (TextField::IconCode(*index), text),
            Edit::IconFile(index, text) => (TextField::IconFile(*index), text),
            Edit::ColorName(index, text) => (TextField::ColorName(*index), text),
            Edit::GitProgram(text) => (TextField::GitProgram, text),
            Edit::ProgramExtensions(index, text) => (TextField::ProgramExtensions(*index), text),
            Edit::ProgramPath(index, text) => (TextField::ProgramPath(*index), text),
            Edit::FallbackPath(which, text) => (TextField::FallbackPath(*which), text),
            _ => return None,
        };
        Some((field, text.clone()))
    }

    /// Whether it adds, removes or moves entries of a list: a box being typed
    /// in no longer is where it was.
    pub fn reshapes(&self) -> bool {
        matches!(
            self,
            Edit::AddType
                | Edit::RemoveType(_)
                | Edit::MoveType(..)
                | Edit::AddProgram
                | Edit::RemoveProgram(_)
                | Edit::MoveProgram(..)
                | Edit::UseFallback(..)
                | Edit::AddIcon
                | Edit::RemoveIcon(_)
                | Edit::MoveIcon(..)
                | Edit::ResetIcons
                | Edit::AddColor
                | Edit::RemoveColor(_)
                | Edit::MoveColor(..)
                | Edit::ResetColors
        )
    }

    /// What to call the edit in the bar's Undo, if it takes something away
    /// that is more than one click to set again; `None` otherwise (and when
    /// it would change nothing).
    pub fn undo_label(&self, settings: &Settings) -> Option<String> {
        match self {
            // A key given may be taken from another action: all three undo.
            Edit::SetKey { action, new, .. } => Some(format!(
                "Gave {} to {}",
                new.label(),
                crate::keys_view::title(*action)
            )),
            Edit::RemoveKey(action, gone) => Some(format!(
                "Removed {} from {}",
                gone.label(),
                crate::keys_view::title(*action)
            )),
            Edit::ResetKeys(action) => Some(format!(
                "Put back the keys of {}",
                crate::keys_view::title(*action)
            )),
            Edit::RemoveType(index) => settings.list.types.get(*index).map(|rule| {
                let extensions = rule.extensions.join(" ");
                if extensions.is_empty() {
                    "Removed a file type".to_owned()
                } else {
                    format!("Removed the file type {}", shorten(&extensions))
                }
            }),
            Edit::RemoveProgram(index) => {
                settings
                    .open_with
                    .get(*index)
                    .map(|rule| match &rule.target {
                        Target::Extensions(list) if !list.is_empty() => {
                            format!("Removed the program for {}", shorten(&list.join(" ")))
                        }
                        _ => "Removed a program".to_owned(),
                    })
            }
            Edit::UseFallback(which, false) => settings
                .open_with
                .iter()
                .any(|rule| rule.target == which.target())
                .then(|| {
                    match which {
                        Fallback::NoExtension => "Removed the program for files without extension",
                        Fallback::Unknown => "Removed the program for unknown extensions",
                    }
                    .to_owned()
                }),
            Edit::RemoveIcon(index) => settings
                .catalog
                .icons
                .get(*index)
                .map(|icon| format!("Removed the icon {}", shorten(&icon.name))),
            Edit::RemoveColor(index) => settings
                .catalog
                .colors
                .get(*index)
                .map(|color| format!("Removed the colour {}", shorten(&color.name))),
            Edit::ResetIcons => (settings.catalog.icons != y_plore::look::Catalog::default().icons)
                .then(|| "Put back the 25 icons".to_owned()),
            Edit::ResetColors => (settings.catalog.colors
                != y_plore::look::Catalog::default().colors)
                .then(|| "Put back the 8 colours".to_owned()),
            Edit::MarkPreset(kind, name) => {
                let preset = MarkStyle::preset(name, kind.is_cut())?;
                (*kind.get(settings) != preset).then(|| {
                    format!(
                        "Set the {} mark to {name}",
                        if kind.is_cut() { "cut" } else { "copy" }
                    )
                })
            }
            _ => None,
        }
    }
}

/// `text` cut to a few words, for a label.
fn shorten(text: &str) -> String {
    const MOST: usize = 24;
    match text.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// Extensions as typed, read as y-plore reads `extensions`: separated by
/// spaces or commas, `rs`, `.rs` and `*.rs` the same, in lower case, `*` for
/// the other files. Gives the extensions (each once) and the words that are
/// not extensions, which a line shows as a problem.
pub fn extensions(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for word in text.split([' ', ',', '\t', '\r', '\n']) {
        if word.is_empty() {
            continue;
        }
        let extension = if word == OTHERS {
            word
        } else {
            let bare = word.strip_prefix('*').unwrap_or(word);
            bare.strip_prefix('.').unwrap_or(bare)
        };
        if extension.is_empty()
            || (extension != OTHERS && extension.contains(['.', '*', '?', '\\', '/']))
        {
            bad.push(word.to_owned());
            continue;
        }
        let extension = extension.to_ascii_lowercase();
        if !good.contains(&extension) {
            good.push(extension);
        }
    }
    (good, bad)
}

/// The extensions of line `index` that an earlier line has already, each with
/// that line's index: y-plore uses the earlier one.
pub fn duplicates(types: &[FileType], index: usize) -> Vec<(String, usize)> {
    let Some(rule) = types.get(index) else {
        return Vec::new();
    };
    rule.extensions
        .iter()
        .filter_map(|extension| {
            types[..index]
                .iter()
                .position(|earlier| earlier.extensions.contains(extension))
                .map(|at| (extension.clone(), at))
        })
        .collect()
}

/// Writes `value` into `slot`; whether it changed.
fn set<T: PartialEq>(slot: &mut T, value: T) -> bool {
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}

fn clamp<T: Ord + Copy>(value: T, range: &std::ops::RangeInclusive<T>) -> T {
    value.clamp(*range.start(), *range.end())
}

/// Applies `edit`; whether anything changed.
pub fn apply(draft: &mut Draft, edit: Edit) -> bool {
    match edit {
        Edit::SetKey { action, old, new } => {
            let mut keys: Vec<Keys> = draft.key_table().keys_of(action).collect();
            match old.and_then(|old| keys.iter().position(|k| *k == old)) {
                Some(at) => keys[at] = new,
                None => keys.push(new),
            }
            draft.set_action_keys(action, &keys)
        }
        Edit::RemoveKey(action, gone) => {
            let keys: Vec<Keys> = draft
                .key_table()
                .keys_of(action)
                .filter(|k| *k != gone)
                .collect();
            draft.set_action_keys(action, &keys)
        }
        Edit::ResetKeys(action) => draft.reset_action_keys(action),
        Edit::AddType => {
            let types = &draft.settings.list.types;
            // Before the line for the other files, which reads best last.
            let at = types
                .iter()
                .position(|rule| rule.extensions.iter().any(|e| e == OTHERS))
                .unwrap_or(types.len());
            let rule = FileType {
                extensions: Vec::new(),
                look: Look::parse(Some("document"), None),
            };
            draft.insert_file_type(at, rule);
            true
        }
        Edit::RemoveType(index) => draft.remove_entry(List::FileTypes, index),
        Edit::MoveType(index, down) => draft.move_entry(List::FileTypes, index, down).is_some(),
        Edit::AddProgram => {
            let at = draft
                .settings
                .open_with
                .iter()
                .rposition(|rule| matches!(rule.target, Target::Extensions(_)))
                .map_or(0, |last| last + 1);
            draft.insert_open_rule(
                at,
                OpenRule {
                    target: Target::Extensions(Vec::new()),
                    program: Program {
                        path: NEW_PROGRAM.to_owned(),
                        args: String::new(),
                    },
                    confirm: false,
                },
            );
            true
        }
        Edit::RemoveProgram(index) => draft.remove_open_rule(index),
        Edit::MoveProgram(index, down) => draft.move_open_program(index, down).is_some(),
        Edit::UseFallback(which, on) => {
            let at = draft
                .settings
                .open_with
                .iter()
                .position(|rule| rule.target == which.target());
            match (at, on) {
                (None, true) => {
                    let end = draft.settings.open_with.len();
                    draft.insert_open_rule(
                        end,
                        OpenRule {
                            target: which.target(),
                            program: Program {
                                path: NEW_PROGRAM.to_owned(),
                                args: String::new(),
                            },
                            confirm: true,
                        },
                    );
                    true
                }
                (Some(at), false) => draft.remove_open_rule(at),
                _ => false,
            }
        }
        Edit::AddIcon => {
            let names = draft.settings.catalog.icons.iter().map(|i| &*i.name);
            let name = free("icon", names);
            let at = draft.len_of(List::Icons);
            draft.insert_icon(
                at,
                IconDef {
                    name: name.into(),
                    source: Source::Glyph(NEW_GLYPH),
                },
            );
            true
        }
        Edit::RemoveIcon(index) => draft.remove_entry(List::Icons, index),
        Edit::MoveIcon(index, down) => draft.move_entry(List::Icons, index, down).is_some(),
        Edit::ResetIcons => draft.reset_list(List::Icons),
        Edit::AddColor => {
            let names = draft.settings.catalog.colors.iter().map(|c| &*c.name);
            let name = free("colour", names);
            let at = draft.len_of(List::Colors);
            draft.insert_color(
                at,
                ColorDef {
                    name: name.into(),
                    light: 0x808080,
                    dark: 0x808080,
                },
            );
            true
        }
        Edit::RemoveColor(index) => draft.remove_entry(List::Colors, index),
        Edit::MoveColor(index, down) => draft.move_entry(List::Colors, index, down).is_some(),
        Edit::ResetColors => draft.reset_list(List::Colors),
        Edit::IconName(index, name) => draft.rename_icon(index, name.trim()),
        Edit::ColorName(index, name) => draft.rename_color(index, name.trim()),
        Edit::StateSymbol(state, symbol) => git_state(draft, state, |style| style.symbol = symbol),
        Edit::StateIcon(state, icon) => git_state(draft, state, |style| {
            style.symbol = icon.map(|name| Symbol::Icon(name.to_string()))
        }),
        Edit::StateColor(state, color) => git_state(draft, state, |style| {
            style.color = color.map(|name| name.to_string())
        }),
        Edit::StateShow(state, show) => git_state(draft, state, |style| style.hidden = !show),
        edit => apply_to(&mut draft.settings, edit),
    }
}

/// A git state's own look changed by `change`; through the library, so a
/// look set back to the default takes its `<state>` away.
fn git_state(draft: &mut Draft, state: State, change: impl FnOnce(&mut StateStyle)) -> bool {
    let mut style = draft.settings.git.style.of(state).clone();
    change(&mut style);
    if *draft.settings.git.style.of(state) == style {
        return false;
    }
    draft.set_state(state, style);
    true
}

/// `state` one place later (`down`) or earlier in the order of urgency.
fn moved(order: &Priority, state: State, down: bool) -> Option<Priority> {
    let mut states = order.order().to_vec();
    let at = states.iter().position(|s| *s == state)?;
    let other = if down { at + 1 } else { at.checked_sub(1)? };
    if other >= states.len() {
        return None;
    }
    states.swap(at, other);
    Some(Priority::new(&states))
}

/// The badge's look with `change` made.
fn badge(settings: &mut Settings, change: impl FnOnce(&mut BadgeLook)) -> bool {
    let mut look = settings.git.badge;
    change(&mut look);
    set(&mut settings.git.badge, look)
}

/// `name` if no entry has it, else `name 2`, `name 3`…
fn free<'a>(name: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    if taken.clone().any(|t| t.eq_ignore_ascii_case(name)) {
        free_name(name, taken)
    } else {
        name.to_owned()
    }
}

/// The icon at `index` with its source changed by `change`.
fn icon_source(
    settings: &mut Settings,
    index: usize,
    change: impl FnOnce(&Source) -> Source,
) -> bool {
    let Some(icon) = settings.catalog.icons.get_mut(index) else {
        return false;
    };
    let source = change(&icon.source);
    set(&mut icon.source, source)
}

/// The colour at `index` with `change` made.
fn color(settings: &mut Settings, index: usize, change: impl FnOnce(&mut ColorDef)) -> bool {
    let Some(slot) = settings.catalog.colors.get_mut(index) else {
        return false;
    };
    let mut color = slot.clone();
    change(&mut color);
    set(slot, color)
}

/// `change` made to the rule of `which`, if there is one.
fn fallback(
    settings: &mut Settings,
    which: Fallback,
    change: impl FnOnce(&mut OpenRule) -> bool,
) -> bool {
    match settings
        .open_with
        .iter_mut()
        .find(|rule| rule.target == which.target())
    {
        Some(rule) => change(rule),
        None => false,
    }
}
/// A file type's look with `icon` or `color` changed.
fn type_look(settings: &mut Settings, index: usize, change: impl FnOnce(&mut Look)) -> bool {
    let Some(rule) = settings.list.types.get_mut(index) else {
        return false;
    };
    let mut look = rule.look.clone();
    change(&mut look);
    set(&mut rule.look, look)
}

/// A mark changed by `change`.
fn mark(settings: &mut Settings, kind: MarkKind, change: impl FnOnce(&mut MarkStyle)) -> bool {
    let slot = kind.slot(settings);
    let mut style = slot.clone();
    change(&mut style);
    set(slot, style)
}

/// The edits of one value of the settings.
fn apply_to(settings: &mut Settings, edit: Edit) -> bool {
    match edit {
        // The lists' edits: [`apply`]'s.
        Edit::SetKey { .. }
        | Edit::RemoveKey(..)
        | Edit::ResetKeys(_)
        | Edit::AddType
        | Edit::RemoveType(_)
        | Edit::MoveType(..)
        | Edit::AddProgram
        | Edit::RemoveProgram(_)
        | Edit::MoveProgram(..)
        | Edit::UseFallback(..)
        | Edit::AddIcon
        | Edit::RemoveIcon(_)
        | Edit::MoveIcon(..)
        | Edit::ResetIcons
        | Edit::AddColor
        | Edit::RemoveColor(_)
        | Edit::MoveColor(..)
        | Edit::ResetColors
        | Edit::IconName(..)
        | Edit::ColorName(..)
        | Edit::StateSymbol(..)
        | Edit::StateIcon(..)
        | Edit::StateColor(..)
        | Edit::StateShow(..) => false,
        Edit::GitEnabled(on) => set(&mut settings.git.enabled, on),
        Edit::GitProgram(text) => set(&mut settings.git.program, text.trim().replace('/', "\\")),
        Edit::GitEngine(engine) => set(&mut settings.git.engine, engine),
        Edit::GitTimeout(seconds) => set(&mut settings.git.timeout, clamp(seconds, &GIT_TIMEOUT)),
        Edit::GitIgnored(on) => set(&mut settings.git.ignored, on),
        Edit::GitView(view) => set(&mut settings.git.view, view),
        Edit::GitOverlay(on) => set(&mut settings.git.overlay, on),
        Edit::GitColumn(on) => set(&mut settings.git.style.column, on),
        Edit::GitWords(on) => set(&mut settings.git.style.words, on),
        Edit::GitNameColor(on) => set(&mut settings.git.style.name_color, on),
        Edit::GitFolders(on) => set(&mut settings.git.style.folders, on),
        Edit::GitShowDeleted(on) => set(&mut settings.git.show_deleted, on),
        Edit::GitDeletedFade(fade) => set(&mut settings.git.deleted_fade, fade),
        Edit::BadgeSize(size) => set(&mut settings.git.badge.size, clamp(size, &BadgeLook::SIZES)),
        Edit::BadgeEdge(edge) => badge(settings, |look| look.edge = edge),
        Edit::FolderBadge(folder) => badge(settings, |look| look.folder = folder),
        Edit::GitShape(shape) => set(&mut settings.git.style.shape, shape),
        Edit::MovePriority(state, down) => match moved(&settings.git.style.order, state, down) {
            Some(order) => set(&mut settings.git.style.order, order),
            None => false,
        },
        Edit::IconKind(index, kind) => {
            icon_source(settings, index, |source| match (kind, source) {
                (IconKind::Glyph, Source::File { .. }) => Source::Glyph(NEW_GLYPH),
                (IconKind::File, Source::Glyph(_)) => Source::File {
                    path: String::new(),
                    index: 0,
                },
                (_, same) => same.clone(),
            })
        }
        Edit::IconCode(index, code) => match glyph_of(code.trim()) {
            Some(glyph) => icon_source(settings, index, |source| match source {
                Source::Glyph(_) => Source::Glyph(glyph),
                file => file.clone(),
            }),
            None => false,
        },
        Edit::IconGlyph(index, glyph) => icon_source(settings, index, |source| match source {
            Source::Glyph(_) => Source::Glyph(glyph),
            file => file.clone(),
        }),
        Edit::IconFile(index, path) => icon_source(settings, index, |source| match source {
            Source::File { index, .. } => Source::File {
                path: path.trim().to_owned(),
                index: *index,
            },
            glyph => glyph.clone(),
        }),
        Edit::IconIndex(index, at) => icon_source(settings, index, |source| match source {
            Source::File { path, .. } => Source::File {
                path: path.clone(),
                index: at,
            },
            glyph => glyph.clone(),
        }),
        Edit::ColorRgb(index, shade, rgb) => color(settings, index, |color| {
            let rgb = rgb & 0xFF_FFFF;
            match shade {
                Shade::Light => color.light = rgb,
                Shade::Dark => color.dark = rgb,
                Shade::Both => (color.light, color.dark) = (rgb, rgb),
            }
        }),
        Edit::ColorDef(index, def) => color(settings, index, |color| *color = def),
        Edit::ConfirmDelete(on) => set(&mut settings.confirm_delete, on),
        Edit::ConfirmPermanentDelete(on) => set(&mut settings.confirm_permanent_delete, on),
        Edit::InstanceOpen(open) => set(&mut settings.instance_open, open),
        Edit::Restore(restore) => set(&mut settings.restore, restore),
        Edit::SessionTree(on) => set(&mut settings.session_tree, on),
        Edit::RecentKeep(keep) => set(&mut settings.recent_keep, clamp(keep, &RECENT_KEEP)),
        Edit::OpenLaunch(mode) => set(&mut settings.open_launch, mode),
        Edit::OpenAskAbove(starts) => {
            set(&mut settings.open_ask_above, clamp(starts, &OPEN_ASK_ABOVE))
        }
        Edit::NewTabKind(kind, start) => {
            let new_tab = match kind {
                NewTabKind::SameFolder => NewTab::SameFolder,
                NewTabKind::Home => NewTab::Home,
                NewTabKind::Start => NewTab::Start,
                NewTabKind::Folder => match &settings.new_tab {
                    NewTab::Path(path) => NewTab::Path(path.clone()),
                    _ => NewTab::Path(start),
                },
            };
            set(&mut settings.new_tab, new_tab)
        }
        Edit::NewTabFolder(path) => match &settings.new_tab {
            NewTab::Path(_) => set(&mut settings.new_tab, NewTab::Path(path)),
            _ => false,
        },
        Edit::CloseButton(button) => set(&mut settings.close_button, button),
        Edit::PinnedShow(show) => set(&mut settings.pinned.show, show),
        Edit::PinnedMark(mark) => set(&mut settings.pinned.mark, mark),
        Edit::PinnedDivider(on) => set(&mut settings.pinned.divider, on),
        Edit::PinnedWidthInPixels(pixels) => {
            let width = match (pixels, settings.pinned.width) {
                (true, PinnedWidth::Share(_)) => PinnedWidth::Pixels(140),
                (false, PinnedWidth::Pixels(_)) => PinnedWidth::default(),
                (_, unchanged) => unchanged,
            };
            set(&mut settings.pinned.width, width)
        }
        Edit::PinnedWidth(number) => {
            let width = match settings.pinned.width {
                PinnedWidth::Share(_) => PinnedWidth::Share(clamp(number, &PINNED_SHARE) as u16),
                PinnedWidth::Pixels(_) => PinnedWidth::Pixels(clamp(number, &PINNED_PIXELS) as u16),
            };
            set(&mut settings.pinned.width, width)
        }
        Edit::StartTitle(title) => set(&mut settings.start_page.title, title),
        Edit::StartIcon(icon) => set(&mut settings.start_page.look.icon, icon),
        Edit::StartColor(color) => set(&mut settings.start_page.look.color, color),
        Edit::Icons(of, icons) => set(of.slot(settings), icons),
        Edit::TreeReveal(reveal) => set(&mut settings.tree_reveal, reveal),
        Edit::TreeNetwork(reveal) => set(&mut settings.tree_network, reveal),
        Edit::TreeMaxFolders(max) => set(
            &mut settings.tree_max_folders,
            clamp(max, &TREE_MAX_FOLDERS),
        ),
        Edit::TreeHideDots(hide) => set(&mut settings.tree_hide_dots, hide),
        Edit::JumpSource(source, on) => set(source.slot(settings), on),
        Edit::JumpMax(max) => set(&mut settings.quick_jump.max, clamp(max, &QUICK_JUMP_MAX)),
        Edit::ListIcons(icons) => set(&mut settings.list.icons, icons),
        Edit::FolderColor(color) => set(&mut settings.list.folder, Look { icon: None, color }),
        Edit::ProgramIcons(on) => set(&mut settings.list.program_icons, on),
        Edit::FoldersFirst(on) => set(&mut settings.folders_first, on),
        Edit::Layout(layout) => {
            let display = settings.new_tab_display.with_layout(layout);
            set(&mut settings.new_tab_display, display)
        }
        Edit::Size(size) => {
            let mut display = settings.new_tab_display;
            display.set_size(size);
            set(&mut settings.new_tab_display, display)
        }
        Edit::Spacing(spacing) => {
            let display = settings.new_tab_display.with_spacing(spacing);
            set(&mut settings.new_tab_display, display)
        }
        Edit::SecondPaneEnabled(on) => set(&mut settings.second_pane_enabled, on),
        Edit::SecondPaneNarrow(narrow) => set(&mut settings.second_pane_narrow, narrow),
        Edit::SecondPaneAddress(mode) => set(&mut settings.second_pane_address, mode),
        Edit::SecondPaneAddressMin(min) => set(
            &mut settings.second_pane_address_min,
            clamp(min, &ADDRESS_MIN),
        ),
        Edit::TypeExtensions(index, text) => match settings.list.types.get_mut(index) {
            Some(rule) => set(&mut rule.extensions, extensions(&text).0),
            None => false,
        },
        Edit::ProgramExtensions(index, text) => match settings.open_with.get_mut(index) {
            Some(OpenRule {
                target: Target::Extensions(list),
                ..
            }) => set(list, program_extensions(&text).0),
            _ => false,
        },
        Edit::ProgramPath(index, text) => match settings.open_with.get_mut(index) {
            Some(rule) => set(&mut rule.program.path, text.trim().to_owned()),
            None => false,
        },
        Edit::ProgramArgs(index, text) => match settings.open_with.get_mut(index) {
            Some(rule) => set(&mut rule.program.args, text),
            None => false,
        },
        Edit::FallbackPath(which, text) => fallback(settings, which, |rule| {
            set(&mut rule.program.path, text.trim().to_owned())
        }),
        Edit::FallbackArgs(which, text) => {
            fallback(settings, which, |rule| set(&mut rule.program.args, text))
        }
        Edit::FallbackConfirm(which, on) => {
            fallback(settings, which, |rule| set(&mut rule.confirm, on))
        }
        Edit::TypeIcon(index, icon) => type_look(settings, index, |look| look.icon = icon),
        Edit::TypeColor(index, color) => type_look(settings, index, |look| look.color = color),
        Edit::MarkPreset(kind, name) => match MarkStyle::preset(name, kind.is_cut()) {
            Some(preset) => set(kind.slot(settings), preset),
            None => false,
        },
        Edit::MarkBar(kind, bar) => mark(settings, kind, |style| style.bar = bar),
        Edit::MarkBarColor(kind, color) => mark(settings, kind, |style| style.color = color),
        Edit::MarkBackground(kind, color) => mark(settings, kind, |style| style.background = color),
        Edit::MarkOpacity(kind, opacity) => {
            let opacity = clamp(opacity, &MARK_OPACITY);
            mark(settings, kind, |style| style.opacity = opacity)
        }
        Edit::MarkText(kind, color) => mark(settings, kind, |style| style.text = color),
        Edit::MarkIcon(kind, icon) => mark(settings, kind, |style| style.icon = icon),
    }
}

/// The whole numbers a control edits, each in the type its setting is kept in.
pub trait Whole: Copy + 'static {
    /// The number nearest `value` that the type holds (not a number: 0).
    fn from_f64(value: f64) -> Self;
    fn to_f64(self) -> f64;
}

macro_rules! whole {
    ($($type:ty),*) => {$(
        impl Whole for $type {
            fn from_f64(value: f64) -> Self {
                // A float's `as` stops at the type's limits.
                value.round() as $type
            }

            fn to_f64(self) -> f64 {
                self as f64
            }
        }
    )*};
}
whole!(u8, u16, usize);

/// A control's float as a whole, non-negative number.
pub fn whole<T: Whole>(value: f64) -> T {
    T::from_f64(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Draft {
        Draft::from(Settings::parse(y_plore::settings::DEFAULT_XML))
    }

    #[test]
    fn the_current_value_is_not_an_edit() {
        let mut draft = shipped();
        let settings = &draft.settings;
        let (keep, confirm) = (settings.recent_keep, settings.confirm_delete);
        let first = settings.list.types[0].extensions.join(" ");
        let cut = MarkKind::Cut.get(settings).bar;
        let size = settings.new_tab_display.size();
        let unchanged = [
            Edit::RecentKeep(keep),
            Edit::ConfirmDelete(confirm),
            Edit::Icons(IconsOf::Tree, IconsOf::Tree.get(settings)),
            Edit::TypeExtensions(0, first),
            Edit::MarkBar(MarkKind::Cut, cut),
            Edit::Size(size),
            Edit::MarkPreset(MarkKind::Copy, "bar"),
        ];
        for edit in unchanged {
            assert!(!apply(&mut draft, edit.clone()), "{edit:?}");
        }
        assert_eq!(draft, shipped());
    }

    #[test]
    fn numbers_are_brought_into_the_readers_ranges() {
        let mut draft = shipped();
        assert!(apply(&mut draft, Edit::RecentKeep(5000)));
        assert_eq!(draft.settings.recent_keep, *RECENT_KEEP.end());
        assert!(apply(&mut draft, Edit::SecondPaneAddressMin(99)));
        assert_eq!(draft.settings.second_pane_address_min, *ADDRESS_MIN.end());
        assert!(apply(&mut draft, Edit::JumpMax(0)));
        assert_eq!(draft.settings.quick_jump.max, *QUICK_JUMP_MAX.start());
        assert!(apply(&mut draft, Edit::TreeMaxFolders(usize::MAX)));
        assert_eq!(draft.settings.tree_max_folders, *TREE_MAX_FOLDERS.end());
        assert!(apply(&mut draft, Edit::OpenAskAbove(u8::MAX)));
        assert_eq!(draft.settings.open_ask_above, *OPEN_ASK_ABOVE.end());
        assert!(apply(&mut draft, Edit::MarkOpacity(MarkKind::Cut, u8::MAX)));
        assert_eq!(draft.settings.marks.cut.opacity, *MARK_OPACITY.end());
        assert!(apply(&mut draft, Edit::MarkOpacity(MarkKind::Cut, 0)));
        assert_eq!(draft.settings.marks.cut.opacity, *MARK_OPACITY.start());
        // A size the layout has not: the nearest it has.
        assert!(apply(&mut draft, Edit::Layout(Layout::Grid)));
        assert!(apply(&mut draft, Edit::Size(100)));
        assert_eq!(draft.settings.new_tab_display.size(), 96);
        assert_eq!(whole::<u8>(-3.0), 0);
        assert_eq!(whole::<u8>(f64::NAN), 0);
        assert_eq!(whole::<u8>(11.6), 12);
        assert_eq!(whole::<u8>(1000.0), u8::MAX);
    }

    #[test]
    fn a_new_tab_folder_is_kept_through_a_change_of_kind() {
        let mut draft = shipped();
        // Typing a folder while it is not one changes nothing.
        assert!(!apply(&mut draft, Edit::NewTabFolder("D:\\Work".into())));
        assert!(apply(
            &mut draft,
            Edit::NewTabKind(NewTabKind::Folder, "C:\\Users\\me".into())
        ));
        assert_eq!(draft.settings.new_tab, NewTab::Path("C:\\Users\\me".into()));
        assert!(apply(&mut draft, Edit::NewTabFolder("D:\\Work".into())));
        // Choosing *A folder* again keeps the one typed.
        assert!(!apply(
            &mut draft,
            Edit::NewTabKind(NewTabKind::Folder, "C:\\Users\\me".into())
        ));
        assert_eq!(draft.settings.new_tab, NewTab::Path("D:\\Work".into()));
        assert!(apply(
            &mut draft,
            Edit::NewTabKind(NewTabKind::Start, String::new())
        ));
        assert_eq!(NewTabKind::of(&draft.settings.new_tab), NewTabKind::Start);
    }

    #[test]
    fn extensions_are_read_as_y_plore_reads_them() {
        let (good, bad) = extensions("RS .toml, *.md  rs * a.b ?");
        assert_eq!(good, ["rs", "toml", "md", "*"]);
        assert_eq!(bad, ["a.b", "?"]);
        // A space typed at the end is no extension and no problem.
        assert_eq!(extensions("rs ").0, ["rs"]);
        assert!(extensions("rs ").1.is_empty());
    }

    #[test]
    fn an_extension_of_an_earlier_line_is_marked_with_that_line() {
        let mut draft = shipped();
        let last = draft.settings.list.types.len() - 1;
        assert!(apply(
            &mut draft,
            Edit::TypeExtensions(last, "md png *".into())
        ));
        let types = &draft.settings.list.types;
        assert_eq!(
            duplicates(types, last),
            [("md".to_owned(), 0), ("png".to_owned(), 1)]
        );
        assert!(duplicates(types, 0).is_empty(), "the first line wins");
    }

    #[test]
    fn a_new_file_type_goes_before_the_line_for_the_other_files() {
        let mut draft = shipped();
        let count = draft.settings.list.types.len();
        assert!(apply(&mut draft, Edit::AddType));
        let types = &draft.settings.list.types;
        assert_eq!(types.len(), count + 1);
        assert!(types[count - 1].extensions.is_empty(), "the new one");
        assert_eq!(types[count].extensions, [OTHERS]);

        // Moved, then removed with an Undo label; nothing past the ends.
        assert!(apply(&mut draft, Edit::MoveType(0, true)));
        assert_eq!(draft.settings.list.types[1].extensions[0], "txt");
        assert!(!apply(&mut draft, Edit::MoveType(0, false)));
        assert!(!apply(&mut draft, Edit::MoveType(count, true)));
        let label = Edit::RemoveType(1).undo_label(&draft.settings);
        assert!(label.is_some_and(|label| label.starts_with("Removed the file type txt")));
        assert!(apply(&mut draft, Edit::RemoveType(1)));
        assert!(!apply(&mut draft, Edit::RemoveType(99)));
        assert!(Edit::RemoveType(99).undo_label(&draft.settings).is_none());
    }

    #[test]
    fn a_ready_made_style_replaces_the_parts_and_is_worth_an_undo() {
        let mut draft = shipped();
        assert!(apply(
            &mut draft,
            Edit::MarkBackground(MarkKind::Cut, Some(MarkColor::Named("red".into())))
        ));
        let preset = Edit::MarkPreset(MarkKind::Cut, "tint");
        assert!(preset.undo_label(&draft.settings).is_some());
        assert!(apply(&mut draft, preset.clone()));
        assert_eq!(
            draft.settings.marks.cut,
            MarkStyle::preset("tint", true).unwrap()
        );
        assert!(
            preset.undo_label(&draft.settings).is_none(),
            "nothing to take away"
        );
        assert_eq!(
            draft.settings.marks.copied,
            MarkStyle::preset("bar", false).unwrap(),
            "the other mark is left alone"
        );
    }

    #[test]
    fn every_edit_survives_a_save() {
        let mut draft = shipped();
        let edits = [
            Edit::ConfirmDelete(false),
            Edit::ConfirmPermanentDelete(false),
            Edit::InstanceOpen(InstanceOpen::Window),
            Edit::Restore(Restore::Pinned),
            Edit::SessionTree(true),
            Edit::RecentKeep(0),
            Edit::NewTabKind(NewTabKind::Folder, "D:\\Work".into()),
            Edit::CloseButton(CloseButton::Active),
            Edit::PinnedShow(PinnedShow::Icon),
            Edit::PinnedMark(PinnedMark::Both),
            Edit::PinnedDivider(false),
            Edit::PinnedWidthInPixels(true),
            Edit::PinnedWidth(180),
            Edit::StartTitle("Home page".into()),
            Edit::StartIcon(Some("star".into())),
            Edit::StartColor(Some("red".into())),
            Edit::Icons(IconsOf::Places, ListIcons::Glyphs),
            Edit::Icons(IconsOf::Tree, ListIcons::Glyphs),
            Edit::Icons(IconsOf::Tabs, ListIcons::Glyphs),
            Edit::Icons(IconsOf::Jump, ListIcons::Glyphs),
            Edit::Icons(IconsOf::PathBar, ListIcons::Glyphs),
            Edit::TreeReveal(Reveal::Path),
            Edit::TreeNetwork(Reveal::Path),
            Edit::TreeMaxFolders(0),
            Edit::TreeHideDots(false),
            Edit::JumpSource(JumpSource::History, false),
            Edit::JumpMax(30),
            Edit::ListIcons(ListIcons::Glyphs),
            Edit::FolderColor(Some("blue".into())),
            Edit::ProgramIcons(false),
            Edit::Layout(Layout::Grid),
            Edit::Size(128),
            Edit::Spacing(Spacing::Normal),
            Edit::FoldersFirst(false),
            Edit::SecondPaneEnabled(true),
            Edit::SetKey {
                action: Shortcut::CopyToOther,
                old: None,
                new: Keys::plain(0x74),
            },
            Edit::SetKey {
                action: Shortcut::GoBox,
                old: Some(Keys::plain(0x73)),
                new: Keys::ctrl_alt(u16::from(b'G')),
            },
            Edit::RemoveKey(Shortcut::Settings, Keys::ctrl(0xBC)),
            Edit::ResetKeys(Shortcut::CopyToOther),
            Edit::SecondPaneNarrow(Narrow::Nothing),
            Edit::SecondPaneAddress(AddressBar::Split),
            Edit::SecondPaneAddressMin(35),
            Edit::AddType,
            Edit::TypeExtensions(7, "log .out".into()),
            Edit::TypeIcon(7, Some("code".into())),
            Edit::TypeColor(7, Some("red".into())),
            Edit::MoveType(0, true),
            Edit::RemoveType(2),
            Edit::MarkPreset(MarkKind::Cut, "tint"),
            Edit::MarkBar(MarkKind::Cut, Bar::Dotted),
            Edit::MarkBarColor(MarkKind::Cut, MarkColor::Named("green".into())),
            Edit::MarkBackground(MarkKind::Cut, Some(MarkColor::Named("blue".into()))),
            Edit::MarkOpacity(MarkKind::Cut, 35),
            Edit::MarkText(MarkKind::Copy, Some(MarkColor::Accent)),
            Edit::MarkIcon(MarkKind::Copy, MarkIcon::Own),
            Edit::AddIcon,
            Edit::IconName(25, " rust ".into()),
            Edit::IconKind(25, IconKind::File),
            Edit::IconFile(25, r"icons\rust.ico".into()),
            Edit::IconIndex(25, 2),
            Edit::IconCode(0, "U+E735".into()),
            Edit::IconGlyph(1, '\u{E8A5}'),
            Edit::MoveIcon(0, true),
            Edit::RemoveIcon(3),
            Edit::AddColor,
            Edit::ColorName(8, "amber".into()),
            Edit::ColorRgb(8, Shade::Both, 0xE3A21A),
            Edit::ColorRgb(0, Shade::Dark, 0x123456),
            Edit::MoveColor(1, false),
            Edit::AddColor,
            Edit::RemoveColor(9),
            Edit::GitEnabled(true),
            Edit::GitProgram(r" C:/Git/cmd/git.exe ".into()),
            Edit::GitEngine(EngineChoice::Git),
            Edit::GitTimeout(30),
            Edit::GitIgnored(true),
            Edit::GitView(GitView::Panel),
            Edit::GitOverlay(false),
            Edit::GitColumn(false),
            Edit::GitWords(true),
            Edit::GitNameColor(true),
            Edit::GitFolders(false),
            Edit::GitShowDeleted(false),
            Edit::GitDeletedFade(DeletedFade::Own),
            Edit::BadgeSize(12),
            Edit::BadgeEdge(Edge::Disc),
            Edit::FolderBadge(FolderBadge::Hollow),
            Edit::GitShape(Some(Symbol::Shape(y_plore::vcs::marks::Shape::Square))),
            Edit::StateSymbol(State::Modified, Some(Symbol::Nothing)),
            Edit::StateIcon(State::Untracked, Some("star".into())),
            Edit::StateColor(State::Staged, Some("purple".into())),
            Edit::StateShow(State::Ignored, false),
            Edit::MovePriority(State::Ignored, false),
        ];
        for edit in edits {
            assert!(apply(&mut draft, edit.clone()), "{edit:?}");
        }
        let again = Settings::parse(&draft.to_xml());
        assert!(again.warnings.is_empty(), "{:?}", again.warnings);
        assert_eq!(again.settings, draft.settings);
    }

    #[test]
    fn an_icon_changes_kind_and_keeps_its_name() {
        let mut draft = shipped();
        assert!(apply(&mut draft, Edit::IconKind(0, IconKind::File)));
        let star = &draft.settings.catalog.icons[0];
        assert_eq!(&*star.name, "star");
        assert_eq!(
            star.source,
            Source::File {
                path: String::new(),
                index: 0
            }
        );
        assert!(
            !apply(&mut draft, Edit::IconKind(0, IconKind::File)),
            "already"
        );
        // A file's edits do nothing to a glyph, and the reverse.
        assert!(!apply(&mut draft, Edit::IconGlyph(0, 'x')));
        assert!(!apply(&mut draft, Edit::IconIndex(1, 3)));
        assert!(apply(&mut draft, Edit::IconKind(0, IconKind::Glyph)));
        assert_eq!(
            draft.settings.catalog.icons[0].source,
            Source::Glyph(NEW_GLYPH)
        );
        // A code that is not one changes nothing; one being typed may.
        assert!(!apply(&mut draft, Edit::IconCode(1, "E7G".into())));
        assert!(apply(&mut draft, Edit::IconCode(1, " e734 ".into())));
        assert_eq!(
            draft.settings.catalog.icons[1].source,
            Source::Glyph('\u{E734}')
        );
    }

    #[test]
    fn a_new_entry_gets_a_free_name_and_a_name_is_kept_trimmed() {
        let mut draft = shipped();
        assert!(apply(&mut draft, Edit::AddIcon));
        assert!(apply(&mut draft, Edit::AddIcon));
        let icons = &draft.settings.catalog.icons;
        assert_eq!((&*icons[25].name, &*icons[26].name), ("icon", "icon 2"));
        assert!(apply(&mut draft, Edit::ColorName(0, "crimson ".into())));
        assert_eq!(&*draft.settings.catalog.colors[0].name, "crimson");
        assert!(
            !apply(&mut draft, Edit::ColorName(0, " crimson".into())),
            "the same"
        );
        let edit = Edit::ColorName(0, "crimson ".into());
        assert_eq!(
            edit.typed(),
            Some((TextField::ColorName(0), "crimson ".to_owned()))
        );
        assert!(!edit.reshapes() && Edit::AddColor.reshapes());
    }

    #[test]
    fn a_colour_value_and_both_and_a_cancel() {
        let mut draft = shipped();
        let before = draft.settings.catalog.colors[0].clone();
        assert!(apply(
            &mut draft,
            Edit::ColorRgb(0, Shade::Light, 0xFF000000 | 0x112233)
        ));
        assert_eq!(draft.settings.catalog.colors[0].light, 0x112233, "no alpha");
        assert!(apply(&mut draft, Edit::ColorRgb(0, Shade::Both, 0x445566)));
        let color = &draft.settings.catalog.colors[0];
        assert_eq!((color.light, color.dark), (0x445566, 0x445566));
        assert!(apply(&mut draft, Edit::ColorDef(0, before.clone())));
        assert_eq!(draft.settings.catalog.colors[0], before);
    }

    #[test]
    fn removing_or_putting_back_a_list_is_worth_an_undo_when_it_changes_something() {
        let mut draft = shipped();
        let settings = &draft.settings;
        assert!(
            Edit::ResetIcons.undo_label(settings).is_none(),
            "the defaults"
        );
        assert!(Edit::ResetColors.undo_label(settings).is_none());
        assert_eq!(
            Edit::RemoveIcon(0).undo_label(settings).as_deref(),
            Some("Removed the icon star")
        );
        assert!(Edit::RemoveColor(99).undo_label(settings).is_none());
        assert!(apply(&mut draft, Edit::RemoveColor(0)));
        assert!(Edit::ResetColors.undo_label(&draft.settings).is_some());
        assert!(apply(&mut draft, Edit::ResetColors));
        assert_eq!(draft.settings.catalog.colors.len(), 8);
    }

    #[test]
    fn a_state_back_to_its_default_leaves_no_state_and_the_priority_moves() {
        let mut draft = shipped();
        assert!(apply(&mut draft, Edit::StateShow(State::Modified, false)));
        assert!(
            draft
                .to_xml()
                .contains(r#"<state name="modified" show="no"/>"#)
        );
        assert!(apply(&mut draft, Edit::StateShow(State::Modified, true)));
        assert!(
            !draft
                .to_xml()
                .contains(r#"<state name="modified" show="no"/>"#),
            "the default is not written"
        );
        assert!(!apply(&mut draft, Edit::StateShow(State::Modified, true)));

        // An icon replaces the shape; no icon gives the shape back.
        assert!(apply(
            &mut draft,
            Edit::StateIcon(State::Deleted, Some("star".into()))
        ));
        let symbol = &draft.settings.git.style.of(State::Deleted).symbol;
        assert_eq!(symbol, &Some(Symbol::Icon("star".into())));
        assert!(apply(&mut draft, Edit::StateIcon(State::Deleted, None)));
        assert_eq!(draft.settings.git.style.of(State::Deleted).symbol, None);

        let order = |draft: &Draft| draft.settings.git.style.order.order().to_vec();
        assert!(
            !apply(&mut draft, Edit::MovePriority(State::Conflict, false)),
            "first"
        );
        assert!(
            !apply(&mut draft, Edit::MovePriority(State::Ignored, true)),
            "last"
        );
        assert!(apply(&mut draft, Edit::MovePriority(State::Conflict, true)));
        assert_eq!(&order(&draft)[..2], [State::Deleted, State::Conflict]);
    }

    #[test]
    fn git_numbers_and_the_program_as_the_reader_takes_them() {
        let mut draft = shipped();
        assert!(apply(&mut draft, Edit::GitTimeout(0)));
        assert_eq!(draft.settings.git.timeout, *GIT_TIMEOUT.start());
        assert!(apply(&mut draft, Edit::BadgeSize(99)));
        assert_eq!(draft.settings.git.badge.size, *BadgeLook::SIZES.end());
        assert!(apply(
            &mut draft,
            Edit::GitProgram(" D:/git/git.exe".into())
        ));
        assert_eq!(draft.settings.git.program, r"D:\git\git.exe");
        assert_eq!(
            Edit::GitProgram("x ".into()).typed(),
            Some((TextField::GitProgram, "x ".to_owned()))
        );
    }
}
