//! Reading `y-snap.xml`.
//!
//! The file is the whole user interface: y-snap has no settings dialog, so a
//! mistake in it has to come back as something better than "invalid". A
//! malformed document is fatal and reported with its line number; anything
//! else — an unknown action, a key combination that does not parse, an
//! attribute nobody recognises — is collected as a warning, and the rest of
//! the file still loads. Losing every binding because one of them has a typo
//! would be the worse failure.
//!
//! See `docs/configuration.md` for the schema.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, VIRTUAL_KEY};
use y_core::hotkey::Hotkey;
use y_core::overlay::Color;
use y_core::theme;
use y_core::xml::{self, Document};

use crate::action::{Action, Target};

mod finder;
mod read;
mod write;
use finder::write_finder;
pub use finder::{
    Finder, Look, Recall, Shake, ShakeShape, Shape, Side, Style, Tap, TapKey, normalize_process,
    range as finder_range,
};
use read::Reader;
pub use read::is_minbutton_action;
use write::{write_hotkeys, write_min_button, write_mouse, write_overlay};

/// The file y-snap looks for.
pub const FILE_NAME: &str = "y-snap.xml";

/// Everything the configuration file says.
#[derive(Debug)]
pub struct Settings {
    /// The file this came from, for the tray menu and error messages.
    pub path: PathBuf,
    pub hotkeys: Vec<Binding>,
    pub mouse: Mouse,
    /// The `<shortcut>`s inside `<mouse>`. Kept apart from [`Mouse`], which is
    /// `Copy` and handed to the gesture code by value.
    pub mouse_shortcuts: Vec<MouseShortcut>,
    pub overlay: Overlay,
    /// The `<minbutton>` popup, and what a right-click on the button does.
    pub min_button: MinButton,
    /// The `<finder>` section: the mouse finder's look and its triggers.
    pub finder: Finder,
    /// Problems that did not stop the file from loading, one line each.
    pub warnings: Vec<String>,
}

/// The `<minbutton>` section: how long the pointer has to sit still before
/// its popup appears, what a plain right-click on the button does instead,
/// and the popup's own tiles.
#[derive(Clone, Debug)]
pub struct MinButton {
    /// How long the pointer has to stop moving over the button before the
    /// popup appears, in milliseconds.
    pub hover_delay_ms: u32,
    /// Fired directly on a right-click over the button — no popup, no dwell.
    /// `None` (the default when `<minbutton>` is absent, or set to `"none"`)
    /// turns the behaviour off.
    pub right_click_action: Option<Action>,
    /// Tiles per row of the popup — 2 with four tiles makes a 2×2 grid.
    /// `0` (the default) puts every tile on one row.
    pub columns: u32,
    pub items: Vec<QuickAction>,
}

impl Default for MinButton {
    fn default() -> Self {
        Self {
            hover_delay_ms: 700,
            right_click_action: None,
            columns: 0,
            items: Vec::new(),
        }
    }
}

/// One tile of the popup shown when hovering a window's minimize button —
/// `<minbutton>`'s own, smaller vocabulary of `<action>`: no key (the mouse
/// is what drives it), no group (there is only ever one row of tiles).
#[derive(Clone, Debug)]
pub struct QuickAction {
    pub action: Action,
    pub label: Option<String>,
    pub icon: Option<String>,
}

/// One `<hotkey>`.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub hotkey: Hotkey,
    pub action: Action,
    pub target: Target,
    /// Which desktop `desktop-move`/`desktop-send` go to, 1-based; 0 when unset.
    pub desktop: u32,
    /// Which finder style `find-mouse` plays: an index into
    /// `Settings::finder.styles`, `None` for the default one.
    pub style: Option<u16>,
    /// Take the combination with a low-level keyboard hook when the system
    /// refuses to register it — how a `Win+…` combination the shell already
    /// owns can be reclaimed. Off by default: a combination belonging to
    /// another application belongs to that application.
    pub steal: bool,
}

/// The `<mouse>` gestures. Each is a button plus the modifiers held with it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mouse {
    pub drag: Option<Gesture>,
    pub resize: Option<Gesture>,
    /// `allow-maximized` on `<mouse>`: whether drag and resize act on a
    /// maximized window as they do on any other. Off by default, in which case
    /// a maximized window stays put until the pointer crosses to another
    /// monitor, and then goes there still maximized.
    pub allow_maximized: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Gesture {
    pub button: Button,
    pub modifiers: HOT_KEY_MODIFIERS,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name.trim() {
            "left" => Self::Left,
            "right" => Self::Right,
            "middle" => Self::Middle,
            _ => return None,
        })
    }

    /// The name [`Button::from_name`] reads back.
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
        }
    }
}

/// What can start a [`MouseShortcut`]. Wider than [`Button`] on purpose:
/// `<drag button="wheel-left">` means nothing and must keep warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseTrigger {
    Left,
    Middle,
    Right,
    /// Wheel tilted left (`WM_MOUSEHWHEEL`, negative delta).
    WheelLeft,
    /// Wheel tilted right (`WM_MOUSEHWHEEL`, positive delta).
    WheelRight,
    /// The "back" side button.
    X1,
    /// The "forward" side button.
    X2,
}

impl MouseTrigger {
    pub const ALL: [Self; 7] = [
        Self::Left,
        Self::Middle,
        Self::Right,
        Self::WheelLeft,
        Self::WheelRight,
        Self::X1,
        Self::X2,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name.trim())
    }

    /// The name [`MouseTrigger::from_name`] reads back.
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Middle => "middle",
            Self::Right => "right",
            Self::WheelLeft => "wheel-left",
            Self::WheelRight => "wheel-right",
            Self::X1 => "x1",
            Self::X2 => "x2",
        }
    }

    /// Position in [`MouseTrigger::ALL`], for tables indexed by trigger.
    pub fn index(self) -> usize {
        self as usize
    }

    /// Whether this is a plain left or right click, which can never be taken
    /// without a modifier (it would eat every click on the machine).
    pub fn is_primary(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

impl From<Button> for MouseTrigger {
    fn from(button: Button) -> Self {
        match button {
            Button::Left => Self::Left,
            Button::Right => Self::Right,
            Button::Middle => Self::Middle,
        }
    }
}

/// One `<shortcut>`: a modifier plus a mouse trigger fires one action, the
/// way a hotkey does. Fires on the press; see `docs/mouse-shortcuts-plan.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseShortcut {
    pub trigger: MouseTrigger,
    /// Matched exactly, left and right `Win` alike. Empty means "no modifier".
    pub modifiers: HOT_KEY_MODIFIERS,
    pub action: Action,
    /// Defaults to [`Target::Pointed`] here, unlike a hotkey: the pointer is
    /// the point of a mouse shortcut.
    pub target: Target,
    /// Which desktop `desktop-move`/`desktop-send` go to, 1-based; 0 when unset.
    pub desktop: u32,
    /// Which finder style `find-mouse` plays, see [`Binding::style`].
    pub style: Option<u16>,
}

impl MouseShortcut {
    /// The target a `<shortcut>` without a `target` attribute gets.
    pub const DEFAULT_TARGET: Target = Target::Pointed;
}

/// Why a [`MouseShortcut`] cannot be added. See [`shortcut_problem`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutProblem {
    /// A plain left or right click, which would be taken everywhere.
    PlainClick,
    /// Another shortcut already has this combination.
    Duplicate,
    /// A `<drag>` or `<resize>` already has it; the name is the element's.
    Gesture(&'static str),
}

impl fmt::Display for ShortcutProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlainClick => f.write_str("a plain left or right click cannot be taken"),
            Self::Duplicate => f.write_str("another shortcut already uses this combination"),
            Self::Gesture(name) => write!(f, "this combination is already used by <{name}>"),
        }
    }
}

/// Whether `candidate` may join `earlier` next to the gestures in `mouse`.
/// One place for the rules, for the reader and the settings app alike.
pub fn shortcut_problem(
    candidate: &MouseShortcut,
    earlier: &[MouseShortcut],
    mouse: &Mouse,
) -> Option<ShortcutProblem> {
    if candidate.trigger.is_primary() && candidate.modifiers.0 == 0 {
        return Some(ShortcutProblem::PlainClick);
    }
    for (name, gesture) in [("drag", mouse.drag), ("resize", mouse.resize)] {
        if let Some(gesture) = gesture
            && MouseTrigger::from(gesture.button) == candidate.trigger
            && gesture.modifiers == candidate.modifiers
        {
            return Some(ShortcutProblem::Gesture(name));
        }
    }
    if earlier
        .iter()
        .any(|s| s.trigger == candidate.trigger && s.modifiers == candidate.modifiers)
    {
        return Some(ShortcutProblem::Duplicate);
    }
    None
}

/// The `<overlay>` popup: how it looks, and what is on it.
#[derive(Clone, Debug)]
pub struct Overlay {
    /// Outline the target window while the overlay is open, so it is obvious
    /// which window is about to be acted on.
    pub focus_border: bool,
    pub border_width: u32,
    pub corner_radius: u32,
    /// Alpha of the popup's own background. The tiles stay opaque.
    pub alpha: u8,
    /// Default grid, for tiles in no group.
    pub columns: u32,
    pub tile: (u32, u32),
    pub key_font_size: u32,
    pub label_font_size: u32,
    pub icon_font: String,
    pub icon_font_size: u32,
    /// The `theme` the colours start from. Kept, rather than only applied
    /// at load, so a save writes `theme="auto"` back instead of freezing
    /// the colours `auto` happened to resolve to that day.
    pub theme: Theme,
    /// The palette `theme` produced when it was applied (at load, or when
    /// a settings app switched themes): what [`Overlay::palette`] is
    /// compared against on save, so only colours someone actually changed
    /// are written. Stored rather than recomputed because `auto` resolves
    /// differently once the system theme changes.
    pub theme_palette: Palette,
    pub palette: Palette,
    pub groups: Vec<Group>,
    pub items: Vec<Item>,
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            focus_border: false,
            border_width: 2,
            corner_radius: 8,
            alpha: 235,
            columns: 4,
            tile: (88, 64),
            key_font_size: 16,
            label_font_size: 9,
            // Substituted silently by GDI when missing, so an unavailable
            // font costs a placeholder glyph, not a failure.
            icon_font: "Segoe Fluent Icons".to_owned(),
            icon_font_size: 22,
            theme: Theme::Auto,
            theme_palette: Palette::LIGHT,
            palette: Palette::LIGHT,
            groups: Vec::new(),
            items: Vec::new(),
        }
    }
}

/// Tile colours: normal, hovered, active (the toggle this tile drives is
/// currently on) and disabled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Palette {
    pub back: Color,
    pub text: Color,
    pub hover_back: Color,
    pub hover_text: Color,
    pub active_back: Color,
    pub active_text: Color,
    pub disabled_back: Color,
    pub disabled_text: Color,
    pub border: Color,
    /// A thin outline around the popup itself, distinct from `border` (which
    /// outlines the *target* window). Subtle by design — a hint that this is
    /// a floating panel, not another accent-coloured element.
    pub panel_border: Color,
}

impl Palette {
    /// Close to Windows 11's own flyouts: accent blue for hover, green for
    /// "this is currently on".
    pub const LIGHT: Self = Self {
        back: Color::rgb(249, 249, 249),
        text: Color::rgb(0, 0, 0),
        hover_back: Color::rgb(0, 120, 215),
        hover_text: Color::rgb(255, 255, 255),
        active_back: Color::rgb(16, 124, 16),
        active_text: Color::rgb(255, 255, 255),
        disabled_back: Color::rgb(200, 200, 200),
        disabled_text: Color::rgb(130, 130, 130),
        border: Color::rgb(0, 120, 215),
        panel_border: Color::rgba(120, 120, 120, 160),
    };

    pub const DARK: Self = Self {
        back: Color::rgb(32, 32, 32),
        text: Color::rgb(255, 255, 255),
        active_back: Color::rgb(49, 150, 79),
        disabled_back: Color::rgb(58, 58, 58),
        disabled_text: Color::rgb(130, 130, 130),
        panel_border: Color::rgba(160, 160, 160, 140),
        ..Self::LIGHT
    };
}

/// The `<overlay theme="…">` a palette starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Theme {
    /// Follows Windows' app light/dark setting — as of when it's applied.
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.name() == name.trim())
    }

    /// The palette this theme stands for right now.
    pub fn palette(self) -> Palette {
        match self {
            Self::Light => Palette::LIGHT,
            Self::Dark => Palette::DARK,
            Self::Auto if theme::is_dark() => Palette::DARK,
            Self::Auto => Palette::LIGHT,
        }
    }
}

/// A `<group>`: a row of tiles laid out on its own, with its own grid. What
/// puts the per-desktop tiles on one wide row instead of in the main grid.
#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub columns: Option<u32>,
    pub tile_width: Option<u32>,
    pub tile_height: Option<u32>,
}

/// One `<action>` tile of the overlay.
#[derive(Clone, Debug)]
pub struct Item {
    /// The key that triggers it. Absent only for `desktop-list`, which has no
    /// tile of its own — it expands into tiles that carry their own keys.
    pub key: Option<VIRTUAL_KEY>,
    pub action: Action,
    pub label: Option<String>,
    /// Shown in place of `label` while the toggle is on: "Pin" / "Unpin".
    pub label_on: Option<String>,
    /// A glyph from the icon font, shown instead of the key letter.
    pub icon: Option<String>,
    /// The `<group>` this tile belongs to, if any.
    pub group: Option<String>,
    /// Which desktop `desktop-move`/`desktop-send` go to, 1-based; 0 when unset.
    pub desktop: u32,
}

/// Why the configuration could not be read at all.
#[derive(Debug)]
pub enum LoadError {
    Missing(PathBuf),
    Unreadable(PathBuf, std::io::Error),
    Malformed(PathBuf, xml::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(path) => write!(f, "No configuration file at {}", path.display()),
            Self::Unreadable(path, error) => {
                write!(f, "Cannot read {}: {error}", path.display())
            }
            Self::Malformed(path, error) => {
                write!(f, "{}, {error}", path.display())
            }
        }
    }
}

impl std::error::Error for LoadError {}

impl Settings {
    /// Nothing configured yet, for a file that does not exist: what a settings
    /// app edits on a machine where saving will create `path`.
    pub fn empty(path: PathBuf) -> Self {
        Self {
            path,
            hotkeys: Vec::new(),
            mouse: Mouse::default(),
            mouse_shortcuts: Vec::new(),
            overlay: Overlay::default(),
            min_button: MinButton::default(),
            finder: Finder::default(),
            warnings: Vec::new(),
        }
    }

    /// Reads the configuration from wherever [`path`] finds it.
    ///
    /// # Errors
    ///
    /// See [`Settings::load_from`].
    pub fn load() -> Result<Self, LoadError> {
        Self::load_from(path())
    }

    /// Reads the configuration at `path`.
    ///
    /// # Errors
    ///
    /// [`LoadError`] when the file is missing, cannot be read, or is not well-formed XML
    /// (the error carries the line). Anything else wrong in it is a warning in
    /// [`Settings::warnings`], and the rest of the file still loads.
    pub fn load_from(path: PathBuf) -> Result<Self, LoadError> {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(LoadError::Missing(path));
            }
            Err(error) => return Err(LoadError::Unreadable(path, error)),
        };

        let document =
            Document::parse(&text).map_err(|error| LoadError::Malformed(path.clone(), error))?;

        let mut reader = Reader::default();
        let root = document.root();
        reader.warn_duplicate_sections(root);

        // First: bindings may name a finder style, which has to be known.
        let finder = reader.finder(root);
        reader.styles = finder
            .styles
            .iter()
            .map(|style| style.name.clone())
            .collect();

        let hotkeys = reader.hotkeys(root);
        let mouse = reader.mouse(root);
        let mouse_shortcuts = reader.mouse_shortcuts(root, &mouse);
        let settings = Self {
            hotkeys,
            mouse,
            mouse_shortcuts,
            overlay: reader.overlay(root),
            min_button: reader.min_button(root),
            finder,
            warnings: std::mem::take(&mut reader.warnings),
            path,
        };
        Ok(settings)
    }

    /// Renders this configuration as `y-snap.xml`, in the shape
    /// [`Settings::load_from`] reads back — what a settings app calls before
    /// [`Settings::save`].
    ///
    /// Comments and layout of a hand-edited file are not preserved: this is a
    /// generator, not an editor of the text. Noted here rather than
    /// silently, per the project's convention on simplifications made while
    /// porting.
    ///
    /// The overlay's `theme` *is* preserved: it is written back as itself,
    /// plus only the colours that differ from what it gave at load
    /// ([`Overlay::theme_palette`]) — so `theme="auto"` keeps following the
    /// system after a save instead of being frozen into ten fixed colours.
    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<y-snap>\n");

        let styles = &self.finder.styles;
        write_mouse(&mut out, &self.mouse, &self.mouse_shortcuts, styles);
        write_hotkeys(&mut out, &self.hotkeys, styles);
        write_overlay(&mut out, &self.overlay);
        write_min_button(&mut out, &self.min_button);
        write_finder(&mut out, &self.finder);

        out.push_str("</y-snap>\n");
        out
    }

    /// Writes [`Settings::to_xml`] to [`Settings::path`].
    ///
    /// # Errors
    ///
    /// The I/O error of writing the file.
    pub fn save(&self) -> io::Result<()> {
        self.save_to(&self.path)
    }

    /// Writes [`Settings::to_xml`] to `path`, regardless of what
    /// [`Settings::path`] says — "save as", or saving a configuration built
    /// in memory rather than loaded from a file. Creates the folder: on a new
    /// machine `%APPDATA%\Ypo-Lite` does not exist yet.
    ///
    /// # Errors
    ///
    /// The I/O error of creating the folder or writing the file.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        std::fs::write(path, self.to_xml())
    }
}

/// Where the configuration file lives, in the order the places are tried.
///
/// Portable first: an executable in a folder with its own `y-snap.xml` next
/// to it is a copy the user carries around, and it should not be quietly
/// steered to a file in their roaming profile.
pub fn path() -> PathBuf {
    if let Some(path) = argument_path() {
        return path;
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

/// `-config <path>`, with `%VARIABLES%` expanded.
fn argument_path() -> Option<PathBuf> {
    let mut arguments = std::env::args().skip(1);

    while let Some(argument) = arguments.next() {
        if argument.eq_ignore_ascii_case("-config") || argument.eq_ignore_ascii_case("--config") {
            return Some(PathBuf::from(expand(&arguments.next()?)));
        }
    }
    None
}

/// Replaces `%NAME%` with the environment variable, leaving an unset one as
/// written — a path with a stray `%` in it is better shown back to the user
/// intact than silently emptied.
fn expand(text: &str) -> String {
    let mut expanded = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 1..];

        match after.find('%') {
            Some(end) => {
                match std::env::var(&after[..end]) {
                    Ok(value) => expanded.push_str(&value),
                    Err(_) => expanded.push_str(&rest[start..=start + end + 1]),
                }
                rest = &after[end + 1..];
            }
            None => {
                expanded.push_str(&rest[start..]);
                return expanded;
            }
        }
    }

    expanded.push_str(rest);
    expanded
}

#[cfg(test)]
mod tests;
