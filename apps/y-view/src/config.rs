//! `y-view.xml`. A malformed document is refused as a whole; anything else
//! that is wrong is a warning, and the rest is read.

mod write;

pub use write::save_changes;

use crate::command::{self, Command};
use crate::decode::Depth;
use crate::folder::{Kinds, Show, Sort, SortKey};
use std::path::{Path, PathBuf};

use y_core::keys::{KeyEntry, parse_key_list};
use y_core::xml::{Document, Element};

/// The file written when the settings are first asked for.
pub const SAMPLE: &str = include_str!("../rsc/y-view.xml");

const FILE_NAME: &str = "y-view.xml";

/// The look behind the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    /// Dark or light, as Windows is.
    #[default]
    System,
    Dark,
    Light,
}

/// What is seen through a transparent picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transparency {
    #[default]
    Checkerboard,
    /// The colour of the background.
    Plain,
}

/// The pictures decoded before they are asked for: each is held in memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadAhead {
    /// The one shown only.
    #[default]
    None,
    /// The next one, in the direction of travel.
    Next,
    /// The next and the previous.
    Both,
}

impl ReadAhead {
    /// How many neighbours are read.
    pub fn count(self) -> usize {
        self as usize
    }

    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            ReadAhead::None => "none",
            ReadAhead::Next => "next",
            ReadAhead::Both => "both",
        }
    }
}

/// What is under a zoomed picture where its part has not been read yet: a copy
/// of the whole of it, held while it is zoomed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underlay {
    /// Nothing: the background shows.
    #[default]
    None,
    /// Decoded for half the window: blurred, a quarter of the memory.
    Soft,
    /// Decoded for the window.
    Full,
}

impl Underlay {
    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            Underlay::None => "none",
            Underlay::Soft => "soft",
            Underlay::Full => "full",
        }
    }

    /// The room the copy is decoded for; none, no copy.
    pub fn room(self, (w, h): (u32, u32)) -> Option<(u32, u32)> {
        match self {
            Underlay::None => None,
            Underlay::Soft => Some(((w / 2).max(1), (h / 2).max(1))),
            Underlay::Full => Some((w, h)),
        }
    }
}

/// Where the grid is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabMode {
    /// Any tab shows the grid of its folder.
    #[default]
    Browsers,
    /// One tab is the browser; the others each show a picture.
    OneBrowser,
}

impl TabMode {
    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            TabMode::Browsers => "browsers",
            TabMode::OneBrowser => "one-browser",
        }
    }
}

/// The side of the picture the thumbnail strip is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StripSide {
    #[default]
    Bottom,
    Left,
    Right,
}

impl StripSide {
    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            StripSide::Bottom => "bottom",
            StripSide::Left => "left",
            StripSide::Right => "right",
        }
    }
}

/// What comes back beside a file y-view is started with, while a session is
/// kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileStart {
    /// The file alone; the session waits for a start without one.
    #[default]
    File,
    /// The unsaved pictures with it.
    Unsaved,
    /// Every tab of the session.
    Everything,
}

impl FileStart {
    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            FileStart::File => "file",
            FileStart::Unsaved => "unsaved",
            FileStart::Everything => "session",
        }
    }
}

/// What a notch of the mouse wheel does over the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelAction {
    /// Around the pointer.
    Zoom,
    /// A quarter turn, down to the right.
    Rotate,
    /// Down to the next picture.
    Picture,
    None,
}

impl WheelAction {
    fn from_name(name: &str) -> Option<WheelAction> {
        match name {
            "zoom" => Some(WheelAction::Zoom),
            "rotate" => Some(WheelAction::Rotate),
            "picture" => Some(WheelAction::Picture),
            "none" => Some(WheelAction::None),
            _ => None,
        }
    }
}

/// The wheel alone, with Ctrl held, with Shift held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wheel {
    pub plain: WheelAction,
    pub ctrl: WheelAction,
    pub shift: WheelAction,
}

impl Default for Wheel {
    fn default() -> Self {
        Wheel {
            plain: WheelAction::Zoom,
            ctrl: WheelAction::Picture,
            shift: WheelAction::Rotate,
        }
    }
}

/// The narrowest and the widest the sidebar is, at 96 DPI.
pub const SIDEBAR_WIDTH: (u16, u16) = (
    y_explorer::sidebar::MIN_W as u16,
    y_explorer::sidebar::MAX_W as u16,
);

/// The settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub background: Background,
    pub status_bar: bool,
    /// The thumbnails under the picture.
    pub strip: bool,
    pub strip_side: StripSide,
    /// A double-click on a picture of the grid opens a new tab.
    pub double_click_new_tab: bool,
    /// The same for a middle-click.
    pub middle_click_new_tab: bool,
    /// The places and folders beside the grid.
    pub sidebar: bool,
    /// Its width at 96 DPI.
    pub sidebar_width: u16,
    /// It shows the folder tree rather than the places.
    pub sidebar_folders: bool,
    /// The commands given other keys than their own.
    pub keys: Vec<KeyEntry<Command>>,
    pub tabs: TabMode,
    /// A file opened from outside goes to a tab of the window already open.
    pub open_in_tab: bool,
    /// The tabs come back at the next start, unsaved pictures with them.
    pub restore_session: bool,
    pub with_file: FileStart,
    pub transparency: Transparency,
    pub sort: Sort,
    pub ahead: ReadAhead,
    /// How a decoded picture is held.
    pub depth: Depth,
    /// The zoom stays from one picture to the next.
    pub keep_zoom: bool,
    /// The fixed sizes a zoom steps through, in percent.
    pub zoom_stops: Vec<f64>,
    /// An enlarged picture is smoothed instead of showing square pixels.
    pub smooth: bool,
    pub underlay: Underlay,
    pub wheel: Wheel,
    /// What the grid lists.
    pub show: Show,
    /// Names under the grid's pictures; none: only when more than pictures
    /// are listed.
    pub names: Option<bool>,
    /// Asks before a delete to the recycle bin; a permanent one always asks.
    pub confirm_delete: bool,
    /// Asks before a pasted picture that is not saved is let go.
    pub confirm_unsaved: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            background: Background::default(),
            status_bar: true,
            strip: false,
            strip_side: StripSide::default(),
            double_click_new_tab: false,
            middle_click_new_tab: true,
            sidebar: true,
            sidebar_width: 220,
            sidebar_folders: false,
            keys: Vec::new(),
            tabs: TabMode::default(),
            open_in_tab: false,
            restore_session: true,
            with_file: FileStart::default(),
            transparency: Transparency::default(),
            sort: Sort::default(),
            ahead: ReadAhead::default(),
            depth: Depth::default(),
            keep_zoom: false,
            zoom_stops: crate::zoom::PERCENTS.to_vec(),
            smooth: false,
            underlay: Underlay::default(),
            wheel: Wheel::default(),
            show: Show::default(),
            names: None,
            confirm_delete: true,
            confirm_unsaved: true,
        }
    }
}

/// Where the settings are: beside the program if a file is there (portable),
/// else in `%APPDATA%\Ypo-Lite`.
pub fn path() -> PathBuf {
    y_core::config::file_path(FILE_NAME)
}

/// The settings of [`path`], the defaults if there is no file, and what is to
/// be told to the user.
pub fn load() -> (Config, Vec<String>) {
    match std::fs::read_to_string(path()) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(error) => (Config::default(), vec![format!("{FILE_NAME}: {error}")]),
    }
}

/// The settings of the file at `path` and its warnings, for the settings app:
/// the defaults if there is no file.
///
/// # Errors
///
/// The file cannot be read or is not well formed: it must not be written.
pub fn read(path: &Path) -> Result<(Config, Vec<String>), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(error) => return Err(format!("{FILE_NAME}: {error}")),
    };
    Document::parse(text.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("{FILE_NAME} not read, {error}"))?;
    Ok(parse(&text))
}

fn parse(text: &str) -> (Config, Vec<String>) {
    let mut config = Config::default();
    let mut warnings = Vec::new();
    let document = match Document::parse(text.trim_start_matches('\u{feff}')) {
        Ok(document) => document,
        Err(error) => return (config, vec![format!("{FILE_NAME} not read, {error}")]),
    };
    for element in document.root().children() {
        match element.name() {
            "window" => window(&element, &mut config, &mut warnings),
            "picture" => picture(&element, &mut config, &mut warnings),
            "folder" => folder(&element, &mut config, &mut warnings),
            "mouse" => mouse(&element, &mut config, &mut warnings),
            "keys" => keys(&element, &mut config, &mut warnings),
            name => warnings.push(unknown(&element, &format!("element <{name}>"))),
        }
    }
    (config, warnings)
}

fn window(element: &Element, config: &mut Config, warnings: &mut Vec<String>) {
    for (name, value) in element.attributes() {
        match (name, value) {
            ("background", "system") => config.background = Background::System,
            ("background", "dark") => config.background = Background::Dark,
            ("background", "light") => config.background = Background::Light,
            ("status-bar", "yes") => config.status_bar = true,
            ("status-bar", "no") => config.status_bar = false,
            ("strip", "yes") => config.strip = true,
            ("strip", "no") => config.strip = false,
            // "folder" and "picture" are what files written before say.
            ("tabs", "browsers" | "folder") => config.tabs = TabMode::Browsers,
            ("tabs", "one-browser" | "picture") => config.tabs = TabMode::OneBrowser,
            ("strip-side", "bottom") => config.strip_side = StripSide::Bottom,
            ("strip-side", "left") => config.strip_side = StripSide::Left,
            ("strip-side", "right") => config.strip_side = StripSide::Right,
            ("open", "window") => config.open_in_tab = false,
            ("open", "tab") => config.open_in_tab = true,
            ("restore-session", "yes") => config.restore_session = true,
            ("restore-session", "no") => config.restore_session = false,
            ("with-file", "file") => config.with_file = FileStart::File,
            ("with-file", "unsaved") => config.with_file = FileStart::Unsaved,
            ("with-file", "session") => config.with_file = FileStart::Everything,
            ("sidebar", "yes") => config.sidebar = true,
            ("sidebar", "no") => config.sidebar = false,
            ("sidebar-view", "places") => config.sidebar_folders = false,
            ("sidebar-view", "folders") => config.sidebar_folders = true,
            ("sidebar-width", width) if width.parse::<u16>().is_ok() => {
                config.sidebar_width = width.parse().unwrap_or(config.sidebar_width);
            }
            _ => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
        }
    }
}

fn folder(element: &Element, config: &mut Config, warnings: &mut Vec<String>) {
    for (name, value) in element.attributes() {
        match (name, value) {
            ("sort", "name") => config.sort.key = SortKey::Name,
            ("sort", "date") => config.sort.key = SortKey::Date,
            ("sort", "size") => config.sort.key = SortKey::Size,
            ("sort", "type") => config.sort.key = SortKey::Type,
            ("order", "ascending") => config.sort.descending = false,
            ("order", "descending") => config.sort.descending = true,
            ("show", "pictures") => config.show.kinds = Kinds::Pictures,
            ("show", "folders") => config.show.kinds = Kinds::Folders,
            ("show", "all") => config.show.kinds = Kinds::All,
            ("confirm-delete", "no") => config.confirm_delete = false,
            ("confirm-delete", "yes") => config.confirm_delete = true,
            ("confirm-unsaved", "no") => config.confirm_unsaved = false,
            ("confirm-unsaved", "yes") => config.confirm_unsaved = true,
            ("names", "no") => config.names = Some(false),
            ("names", "yes") => config.names = Some(true),
            ("hidden", "no") => config.show.hidden = false,
            ("hidden", "yes") => config.show.hidden = true,
            ("ahead", "none") => config.ahead = ReadAhead::None,
            ("ahead", "next") => config.ahead = ReadAhead::Next,
            ("ahead", "both") => config.ahead = ReadAhead::Both,
            _ => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
        }
    }
}

fn picture(element: &Element, config: &mut Config, warnings: &mut Vec<String>) {
    for (name, value) in element.attributes() {
        match (name, value) {
            ("transparency", "checkerboard") => config.transparency = Transparency::Checkerboard,
            ("transparency", "plain") => config.transparency = Transparency::Plain,
            ("bits", "24") => config.depth = Depth::Bits24,
            ("bits", "32") => config.depth = Depth::Bits32,
            ("zoom", "reset") => config.keep_zoom = false,
            ("zoom", "keep") => config.keep_zoom = true,
            ("zoom-stops", list) => match percents(list) {
                Some(stops) => config.zoom_stops = stops,
                None => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
            },
            ("enlarge", "pixels") => config.smooth = false,
            ("enlarge", "smooth") => config.smooth = true,
            ("underlay", "none") => config.underlay = Underlay::None,
            ("underlay", "soft") => config.underlay = Underlay::Soft,
            ("underlay", "full") => config.underlay = Underlay::Full,
            _ => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
        }
    }
}

/// Sizes in percent, separated by spaces, as `zoom-stops` holds them; none if
/// one is not a size.
pub fn percents(list: &str) -> Option<Vec<f64>> {
    let stops: Option<Vec<f64>> = list
        .split_whitespace()
        .map(|word| {
            word.parse()
                .ok()
                .filter(|p: &f64| p.is_finite() && *p > 0.0)
        })
        .collect();
    stops.filter(|stops| !stops.is_empty())
}

fn mouse(element: &Element, config: &mut Config, warnings: &mut Vec<String>) {
    for (name, value) in element.attributes() {
        let click = match name {
            "double-click" => Some(&mut config.double_click_new_tab),
            "middle-click" => Some(&mut config.middle_click_new_tab),
            _ => None,
        };
        if let Some(new_tab) = click {
            match value {
                "same-tab" => *new_tab = false,
                "new-tab" => *new_tab = true,
                _ => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
            }
            continue;
        }
        let target = match name {
            "wheel" => &mut config.wheel.plain,
            "ctrl-wheel" => &mut config.wheel.ctrl,
            "shift-wheel" => &mut config.wheel.shift,
            _ => {
                warnings.push(unknown(element, &format!("{name}=\"{value}\"")));
                continue;
            }
        };
        match WheelAction::from_name(value) {
            Some(action) => *target = action,
            None => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
        }
    }
}

/// `<keys>`: what is wrong warns and leaves the command its own keys.
fn keys(list: &Element, config: &mut Config, warnings: &mut Vec<String>) {
    for element in list.children() {
        let line = element.line();
        let mut warn = |what: String| warnings.push(format!("{FILE_NAME} line {line}: {what}"));
        if element.name() != "key" {
            warn(format!("unknown element <{}>", element.name()));
            continue;
        }
        let (mut action, mut written) = (None, None);
        for (name, value) in element.attributes() {
            match name {
                "action" => action = Some(value),
                "keys" => written = Some(value),
                _ => warn(format!("unknown {name}=\"{value}\"")),
            }
        }
        let (Some(action), Some(written)) = (action, written) else {
            warn("a <key> needs an action and keys (keys=\"\" for none)".to_string());
            continue;
        };
        let Some(command) = Command::from_name(action) else {
            warn(format!("\"{action}\" is not an action"));
            continue;
        };
        if config.keys.iter().any(|entry| entry.action == command) {
            warn(format!("{action} has a <key> already"));
            continue;
        }
        match parse_key_list(written) {
            Ok(keys) => config.keys.push(KeyEntry {
                action: command,
                keys,
            }),
            Err(part) => warn(format!("\"{part}\" is not a key")),
        }
    }
    let (_, clashes) = command::key_table(&config.keys);
    for clash in clashes {
        let name = |c: Command| c.name().unwrap_or_default();
        warnings.push(format!(
            "{FILE_NAME}: {} is the key of {} already: {} goes without it",
            clash.keys.label(),
            name(clash.kept),
            name(clash.lost)
        ));
    }
}

fn unknown(element: &Element, what: &str) -> String {
    format!("{FILE_NAME} line {}: unknown {what}", element.line())
}

/// Writes what was chosen in the application: what `edited` changed from
/// `loaded`, the file made first if there is none.
///
/// # Errors
///
/// The file cannot be read or written, or is not well formed enough to be
/// changed.
pub fn save(loaded: &Config, edited: &Config) -> std::io::Result<()> {
    if loaded == edited {
        return Ok(());
    }
    write::save_changes(&path(), loaded, edited, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_the_default_without_warnings() {
        assert_eq!(parse(SAMPLE), (Config::default(), Vec::new()));
    }

    #[test]
    fn what_is_wrong_is_told_and_the_rest_is_read() {
        let text = "<y-view>\n<window background=\"dark\" size=\"9\"/>\n<other/>\n</y-view>";
        let (config, warnings) = parse(text);
        assert_eq!(config.background, Background::Dark);
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("line 2"), "{warnings:?}");
    }

    #[test]
    fn the_wheel_is_given_its_actions() {
        let text =
            r#"<y-view><mouse wheel="picture" ctrl-wheel="zoom" shift-wheel="spin"/></y-view>"#;
        let (config, warnings) = parse(text);
        assert_eq!(config.wheel.plain, WheelAction::Picture);
        assert_eq!(config.wheel.ctrl, WheelAction::Zoom);
        assert_eq!(config.wheel.shift, WheelAction::Rotate);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn a_malformed_document_gives_the_defaults() {
        let (config, warnings) = parse("<y-view><window></y-view>");
        assert_eq!(config, Config::default());
        assert_eq!(warnings.len(), 1);
    }
}
