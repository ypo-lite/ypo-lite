//! `y-view.xml`. A malformed document is refused as a whole; anything else
//! that is wrong is a warning, and the rest is read.

mod edit;

use crate::decode::Depth;
use crate::folder::{Sort, SortKey};
use std::path::PathBuf;

use y_core::xml::{Document, Element};

/// The file written when the settings are first asked for.
pub const SAMPLE: &str = include_str!("../y-view.xml");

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

/// What a tab keeps of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabMode {
    /// Its picture, how it is looked at, and whether it shows the grid.
    #[default]
    Folder,
    /// Its picture and how it is looked at: the grid is the window's.
    Picture,
}

impl TabMode {
    /// As written in the file.
    pub fn name(self) -> &'static str {
        match self {
            TabMode::Folder => "folder",
            TabMode::Picture => "picture",
        }
    }
}

/// The settings.
#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub background: Background,
    pub status_bar: bool,
    /// The thumbnails under the picture.
    pub strip: bool,
    pub tabs: TabMode,
    /// A file opened from outside goes to a tab of the window already open.
    pub open_in_tab: bool,
    pub transparency: Transparency,
    pub sort: Sort,
    pub ahead: ReadAhead,
    /// How a decoded picture is held.
    pub depth: Depth,
    /// The zoom stays from one picture to the next.
    pub keep_zoom: bool,
    /// An enlarged picture is smoothed instead of showing square pixels.
    pub smooth: bool,
    pub underlay: Underlay,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            background: Background::default(),
            status_bar: true,
            strip: false,
            tabs: TabMode::default(),
            open_in_tab: false,
            transparency: Transparency::default(),
            sort: Sort::default(),
            ahead: ReadAhead::default(),
            depth: Depth::default(),
            keep_zoom: false,
            smooth: false,
            underlay: Underlay::default(),
        }
    }
}

/// Where the settings are: beside the program if a file is there (portable),
/// else in `%APPDATA%\Ypo-Lite`.
pub fn path() -> PathBuf {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(FILE_NAME)))
        .filter(|file| file.is_file());
    portable.unwrap_or_else(|| match std::env::var_os("APPDATA") {
        Some(appdata) => PathBuf::from(appdata).join("Ypo-Lite").join(FILE_NAME),
        None => PathBuf::from(FILE_NAME),
    })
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
            ("tabs", "folder") => config.tabs = TabMode::Folder,
            ("tabs", "picture") => config.tabs = TabMode::Picture,
            ("open", "window") => config.open_in_tab = false,
            ("open", "tab") => config.open_in_tab = true,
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
            ("enlarge", "pixels") => config.smooth = false,
            ("enlarge", "smooth") => config.smooth = true,
            ("underlay", "none") => config.underlay = Underlay::None,
            ("underlay", "soft") => config.underlay = Underlay::Soft,
            ("underlay", "full") => config.underlay = Underlay::Full,
            _ => warnings.push(unknown(element, &format!("{name}=\"{value}\""))),
        }
    }
}

fn unknown(element: &Element, what: &str) -> String {
    format!("{FILE_NAME} line {}: unknown {what}", element.line())
}

/// Writes one value chosen in the application, the file made first if there
/// is none.
///
/// # Errors
///
/// The file cannot be read or written, or is not well formed enough to be
/// changed.
pub fn save(element: &str, name: &str, value: &str) -> std::io::Result<()> {
    let path = path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => SAMPLE.to_string(),
        Err(error) => return Err(error),
    };
    let new = edit::set(&text, element, name, value)
        .ok_or_else(|| std::io::Error::other("the file is not well formed"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, new)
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
    fn a_malformed_document_gives_the_defaults() {
        let (config, warnings) = parse("<y-view><window></y-view>");
        assert_eq!(config, Config::default());
        assert_eq!(warnings.len(), 1);
    }
}
