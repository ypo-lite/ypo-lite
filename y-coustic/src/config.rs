//! `y-coustic.xml`: reading it, and writing it back.
//!
//! Same loader shape as `y-snap`'s: a malformed document aborts the load with
//! a line number ([`LoadError::Malformed`]); anything recognized-but-wrong (an
//! unknown action, a bad key combination, an unknown attribute) is a warning
//! in [`Settings::warnings`] and the rest of the file still loads.

use std::fmt;
use std::io;
use std::path::PathBuf;

use y_core::hotkey::Hotkey;
use y_core::overlay::Color;
use y_core::xml;

use crate::appearance;
use crate::controls::{self, Controls, KeysGroup, Layer, Plain, Scope};
use crate::input::{Input, MouseBinding};
use crate::kept::{self, Kept};
use crate::model::{Action, Target};

mod read;
mod write;

/// The file y-coustic looks for.
pub const FILE_NAME: &str = "y-coustic.xml";

/// The shipped default, used when no file exists: a fresh install works with
/// nothing to copy.
pub const DEFAULT_XML: &str = include_str!("../rsc/y-coustic.xml");

/// The step range, in percent of the full range (VulCan's).
pub const STEP_RANGE: std::ops::RangeInclusive<u32> = 1..=30;
/// The step when the file does not say, in percent.
pub const DEFAULT_STEP: u32 = 5;

/// How long the HUD stays, in milliseconds.
pub const TIMEOUT_RANGE: std::ops::RangeInclusive<u32> = 100..=10_000;
/// The HUD's timeout when the file does not say, in milliseconds.
pub const DEFAULT_TIMEOUT: u32 = 1200;
/// How long the HUD takes to fade in and out, in milliseconds; `0` is no fade.
pub const FADE_RANGE: std::ops::RangeInclusive<u32> = 0..=1000;

/// Everything the configuration file says.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The file this came from, for the tray menu and error messages.
    pub path: PathBuf,
    /// Percent of the full range one step moves, within [`STEP_RANGE`].
    pub step: u32,
    /// The single `<hotkey>`s, as written. What to register is
    /// [`Settings::bindings`], which adds the expansion of `controls`.
    pub hotkeys: Vec<Binding>,
    /// The `<controls>` groups and layers, as written.
    pub controls: Controls,
    /// The `<mouse>` wheel and button bindings, in file order.
    pub mouse: Vec<MouseBinding>,
    /// What to do when the master or the microphone changes from outside: `<watch>`.
    pub watch: Watch,
    /// Where the mixer opens, how tall it gets, what it lists: `<mixer>`.
    pub mixer: MixerConfig,
    /// What the tray icon does on hover, click and wheel: `<tray>`.
    pub tray: TrayConfig,
    /// Where and how the HUD shows, with its colours: `<hud>` and `<colors>`.
    pub hud: HudConfig,
    /// What a save gives back besides the values: comments, attributes and
    /// elements y-coustic cannot use. See [`crate::kept`].
    pub kept: Kept,
    /// Problems that did not stop the file from loading, one line each.
    pub warnings: Vec<String>,
}

/// One hotkey and what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// The combination that triggers the action.
    pub hotkey: Hotkey,
    /// What the combination does.
    pub action: Action,
    /// What the action is done to.
    pub target: Target,
    /// Register on the keyboard hook only, never through `RegisterHotKey`:
    /// what a media key needs (see `y_core::hotkey::Fallback::HookOnly`).
    pub hook_only: bool,
}

/// What to do when an endpoint changes from outside y-coustic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchMode {
    /// Nothing, and nothing resident for that endpoint.
    Off,
    /// Keep the tray icon true (the microphone's muted variant).
    Tray,
    /// The same, and show the HUD.
    Hud,
}

impl WatchMode {
    /// The name used in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Tray => "tray",
            Self::Hud => "hud",
        }
    }

    /// The one the file calls `name`; `None` for a name nobody knows.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "tray" => Some(Self::Tray),
            "hud" => Some(Self::Hud),
            _ => None,
        }
    }
}

/// The `<watch>` section. The defaults follow from what Windows already does:
/// it shows a flyout for the master when a volume key reaches it, so a HUD
/// there would double it; it shows nothing for the microphone, where a wrong
/// belief costs the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    /// What to do when the master volume changes from outside.
    pub master: WatchMode,
    /// What to do when the microphone changes from outside.
    pub microphone: WatchMode,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            master: WatchMode::Off,
            microphone: WatchMode::Hud,
        }
    }
}

/// The size range of the HUD, in percent of its design size.
pub const SCALE_RANGE: std::ops::RangeInclusive<u32> = 50..=300;
/// The corner radius range, in design pixels.
pub const RADIUS_RANGE: std::ops::RangeInclusive<u32> = 0..=40;
/// The border width range, in design pixels.
pub const BORDER_RANGE: std::ops::RangeInclusive<u32> = 0..=8;
/// The opacity range, in percent.
pub const OPACITY_RANGE: std::ops::RangeInclusive<u32> = 10..=100;
/// The corner radius when the file does not say, in design pixels.
pub const DEFAULT_RADIUS: u32 = 10;
/// The font when the file does not say.
pub const DEFAULT_FONT: &str = "Segoe UI";

/// The HUD: where, how long, how it looks and whether the pointer can use it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudConfig {
    /// Milliseconds the HUD stays after the last change, within
    /// [`TIMEOUT_RANGE`].
    pub timeout: u32,
    /// Where the HUD shows on the monitor.
    pub position: Position,
    /// Whether the pointer can use the HUD: the wheel, a click or a drag on it,
    /// a click on its glyph. `false` keeps it click-through, and turns off the
    /// hover on the tray icon, which would offer a bar that cannot be used.
    pub interactive: bool,
    /// The HUD's style.
    pub style: Style,
    /// Size in percent of the design size, within [`SCALE_RANGE`].
    pub scale: u32,
    /// Corner radius, in design pixels (before `scale` and the DPI).
    pub radius: u32,
    /// Border width in design pixels, `0` for none.
    pub border: u32,
    /// How opaque the whole HUD is, in percent, within [`OPACITY_RANGE`].
    pub opacity: u32,
    /// The font family of the text.
    pub font: String,
    /// The colours, shared with the mixer: `<colors>`.
    pub colors: Colors,
    /// Milliseconds to fade in and out, within [`FADE_RANGE`]; `0` shows and
    /// hides at once.
    pub fade: u32,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_TIMEOUT,
            position: Position::BottomCenter,
            interactive: true,
            style: Style::Bar,
            scale: 100,
            radius: DEFAULT_RADIUS,
            border: 0,
            opacity: 100,
            font: DEFAULT_FONT.to_owned(),
            colors: Colors::default(),
            fade: 0,
        }
    }
}

/// The colours of one look: each is optional, what is left out comes from the
/// theme (see `Palette` in the HUD).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tint {
    /// The window's background.
    pub panel: Option<Color>,
    /// Text and glyphs.
    pub text: Option<Color>,
    /// The empty part of a bar.
    pub track: Option<Color>,
    /// The filled part of a bar, while sound is on.
    pub accent: Option<Color>,
    /// The filled part while muted.
    pub muted: Option<Color>,
}

/// The colours of the HUD and of the mixer, which share them: one set for
/// everything, and one per kind of volume so a glance tells them apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Colors {
    /// For every kind. Its `accent` is not the microphone's: that one is red
    /// unless `<microphone accent>` says otherwise, because mistaking a live
    /// microphone for the master is the costly mistake.
    pub all: Tint,
    /// The colours of the master volume.
    pub master: Tint,
    /// The colours of the microphone.
    pub microphone: Tint,
    /// The colours of the applications' volumes.
    pub application: Tint,
}

/// What the HUD looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Glyph, a horizontal bar and the percentage.
    Bar,
    /// A tall one: glyph above, a vertical bar, the percentage below.
    VBar,
    /// A ring that fills clockwise, the glyph and the percentage inside.
    Ring,
    /// Glyph and percentage, no bar.
    Text,
    /// A small bar: glyph and bar, no percentage.
    Compact,
}

impl Style {
    /// The name used in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::VBar => "vbar",
            Self::Ring => "ring",
            Self::Text => "text",
            Self::Compact => "compact",
        }
    }

    /// The one the file calls `name`; `None` for a name nobody knows.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "bar" => Some(Self::Bar),
            "vbar" => Some(Self::VBar),
            "ring" => Some(Self::Ring),
            "text" => Some(Self::Text),
            "compact" => Some(Self::Compact),
            _ => None,
        }
    }
}

/// Where the HUD sits on the monitor under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// The top left corner of the work area.
    TopLeft,
    /// The middle of the top edge.
    TopCenter,
    /// The top right corner.
    TopRight,
    /// The middle of the left edge.
    CenterLeft,
    /// The middle of the work area.
    Center,
    /// The middle of the right edge.
    CenterRight,
    /// The bottom left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    BottomCenter,
    /// The bottom right corner.
    BottomRight,
    /// Next to the mouse pointer when it shows.
    FollowCursor,
}

impl Position {
    /// The name used in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::CenterLeft => "center-left",
            Self::Center => "center",
            Self::CenterRight => "center-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomCenter => "bottom-center",
            Self::BottomRight => "bottom-right",
            Self::FollowCursor => "follow-cursor",
        }
    }

    /// The one the file calls `name`; `None` for a name nobody knows.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "top-left" => Some(Self::TopLeft),
            "top-center" => Some(Self::TopCenter),
            "top-right" => Some(Self::TopRight),
            "center-left" => Some(Self::CenterLeft),
            "center" | "centre" => Some(Self::Center),
            "center-right" => Some(Self::CenterRight),
            "bottom-left" => Some(Self::BottomLeft),
            "bottom-center" => Some(Self::BottomCenter),
            "bottom-right" => Some(Self::BottomRight),
            "follow-cursor" => Some(Self::FollowCursor),
            _ => None,
        }
    }

    /// On the lower edge of the screen, where a mixer opens upward from.
    pub fn is_bottom(self) -> bool {
        matches!(
            self,
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight | Self::FollowCursor
        )
    }
}

/// How long the pointer rests on the tray icon before the HUD shows, in
/// milliseconds; `0` turns the hover off.
pub const HOVER_DELAY_RANGE: std::ops::RangeInclusive<u32> = 0..=5000;
/// The hover delay when the file does not say, in milliseconds.
pub const DEFAULT_HOVER_DELAY: u32 = 600;

/// What a click on the tray icon does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    /// Nothing.
    None,
    /// Open or close the mixer.
    Mixer,
    /// Show the master volume on the HUD, changing nothing.
    Hud,
    /// Toggle the master's mute.
    Mute,
    /// Toggle the microphone's mute.
    MuteMic,
    /// One step up on the master.
    VolumeUp,
    /// One step down on the master.
    VolumeDown,
}

impl TrayAction {
    /// The name used in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Mixer => "mixer",
            Self::Hud => "hud",
            Self::Mute => "mute",
            Self::MuteMic => "mute-mic",
            Self::VolumeUp => "volume-up",
            Self::VolumeDown => "volume-down",
        }
    }

    /// The one the file calls `name`; `None` for a name nobody knows.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.trim() {
            "none" => Self::None,
            "mixer" => Self::Mixer,
            "hud" => Self::Hud,
            "mute" => Self::Mute,
            "mute-mic" => Self::MuteMic,
            "volume-up" => Self::VolumeUp,
            "volume-down" => Self::VolumeDown,
            _ => return None,
        })
    }
}

/// The tray icon: what resting the pointer on it, and clicking it, do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayConfig {
    /// Milliseconds the pointer rests on the icon before the HUD shows, within
    /// [`HOVER_DELAY_RANGE`]. `0` keeps the standard tooltip instead.
    pub hover_delay: u32,
    /// A single left click. With a `double_click` set it waits the system's
    /// double-click time, to know it is not the first half of one.
    pub click: TrayAction,
    /// A double left click; `None` leaves the single click immediate.
    pub double_click: TrayAction,
    /// A middle click.
    pub middle_click: TrayAction,
    /// Whether the wheel over the icon steps the master volume. Needs the hover
    /// (`hover-delay` above 0): the shell only reports the pointer on an icon
    /// without a tooltip.
    pub wheel: bool,
    /// How the icon changes with the state of the devices: `fixed` (never) by
    /// default, see [`crate::appearance`].
    pub icon: appearance::Rule,
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            hover_delay: DEFAULT_HOVER_DELAY,
            click: TrayAction::Mixer,
            double_click: TrayAction::None,
            middle_click: TrayAction::None,
            wheel: true,
            icon: appearance::Rule::Fixed,
        }
    }
}

/// How many rows the mixer shows before it scrolls.
pub const MAX_ROWS_RANGE: std::ops::RangeInclusive<u32> = 3..=20;
/// The row count when the file does not say.
pub const DEFAULT_MAX_ROWS: u32 = 8;

/// The mixer: where it opens, how tall it gets, what it lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixerConfig {
    /// Where the mixer opens.
    pub anchor: Anchor,
    /// Rows shown before the list scrolls with the selection, within
    /// [`MAX_ROWS_RANGE`].
    pub max_rows: u32,
    /// Whether Windows' own system sounds get a last row.
    pub system_sounds: bool,
}

impl Default for MixerConfig {
    fn default() -> Self {
        Self {
            anchor: Anchor::Tray,
            max_rows: DEFAULT_MAX_ROWS,
            system_sounds: true,
        }
    }
}

/// Where the mixer opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Next to the tray icon (the pointer's place when the shell does not say
    /// where the icon is).
    Tray,
    /// At the mouse pointer.
    Cursor,
    /// Where the HUD appears.
    Hud,
}

impl Anchor {
    /// The name used in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Cursor => "cursor",
            Self::Hud => "hud",
        }
    }

    /// The one the file calls `name`; `None` for a name nobody knows.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "tray" => Some(Self::Tray),
            "cursor" => Some(Self::Cursor),
            "hud" => Some(Self::Hud),
            _ => None,
        }
    }
}

/// Why the configuration could not be read at all.
#[derive(Debug)]
pub enum LoadError {
    /// There is no file at that path: a first run, which starts from [`DEFAULT_XML`].
    Missing(PathBuf),
    /// The file is there and cannot be read.
    Unreadable(PathBuf, io::Error),
    /// The file is not well-formed XML; the error says where.
    Malformed(PathBuf, xml::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(path) => write!(f, "No configuration file at {}", path.display()),
            Self::Unreadable(path, error) => write!(f, "Cannot read {}: {error}", path.display()),
            Self::Malformed(path, error) => write!(f, "{}, {error}", path.display()),
        }
    }
}

impl std::error::Error for LoadError {}

impl Settings {
    /// Nothing configured yet, for a file that does not exist: what a
    /// settings app edits on a machine where saving will create `path`.
    pub fn empty(path: PathBuf) -> Self {
        Self {
            path,
            step: DEFAULT_STEP,
            hotkeys: Vec::new(),
            controls: Controls::default(),
            mouse: Vec::new(),
            watch: Watch::default(),
            mixer: MixerConfig::default(),
            tray: TrayConfig::default(),
            hud: HudConfig::default(),
            kept: Kept::default(),
            warnings: Vec::new(),
        }
    }

    /// Reads the configuration from wherever [`path`] finds it.
    ///
    /// # Errors
    ///
    /// As [`Settings::load_from`].
    pub fn load() -> Result<Self, LoadError> {
        Self::load_from(path())
    }

    /// Reads the configuration file at `path`.
    ///
    /// # Errors
    ///
    /// [`LoadError::Missing`] when there is no such file (the caller may then
    /// start from [`DEFAULT_XML`]), [`LoadError::Unreadable`] when it cannot be
    /// read, [`LoadError::Malformed`] when it is not well-formed XML.
    pub fn load_from(path: PathBuf) -> Result<Self, LoadError> {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(LoadError::Missing(path));
            }
            Err(error) => return Err(LoadError::Unreadable(path, error)),
        };
        Self::parse(path, &text)
    }

    /// Everything to register: the single hotkeys, then the groups crossed with
    /// the layers. The same expansion that produced the load warnings.
    pub fn bindings(&self) -> Vec<Binding> {
        controls::expand(&self.hotkeys, &self.controls).0
    }

    /// Whether the configuration has any group of volume keys: when the tray
    /// offers the toggle below.
    pub fn has_media_group(&self) -> bool {
        self.controls.keys.iter().any(KeysGroup::has_media_keys)
    }

    /// Whether any media group lets y-coustic take the bare volume keys: what
    /// the tray's *Replace the Windows volume indicator* toggle shows.
    pub fn replaces_windows_volume(&self) -> bool {
        self.controls
            .keys
            .iter()
            .any(|group| group.has_media_keys() && group.plain == Plain::Replace)
    }

    /// Sets `plain` on every media group: the tray toggle.
    pub fn set_replace_windows_volume(&mut self, replace: bool) {
        let plain = if replace {
            Plain::Replace
        } else {
            Plain::Windows
        };
        for group in &mut self.controls.keys {
            if group.has_media_keys() {
                group.plain = plain;
            }
        }
    }
}

/// Where the configuration file lives, in the order the places are tried:
/// `-config <path>`, then next to the executable (a portable copy), then
/// `%APPDATA%\Ypo-Lite`.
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
/// written: a path with a stray `%` in it is better shown back intact than
/// silently emptied.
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
