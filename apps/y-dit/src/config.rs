//! `y-dit.xml`: where it is, what it holds and how it is read. A malformed
//! file is refused with its line; anything else wrong is a warning, and the
//! rest of the file is read (`docs/design/next-steps.md`, step A).

use crate::clipboard;
use std::path::{Path, PathBuf};

use y_core::frame::{PinnedMark, PinnedShow, PinnedStyle, PinnedWidth};
use y_core::keys::{KeyEntry, KeyTable, Keys, parse_key_list};
use y_core::xml::{self, Document, Element, Warn};
use y_editor::{Face, Language, LanguageFont, Options, WrapIndent};
use y_text::encoding::{Encoding, Format, LineEnding};

use crate::commands::{self, Command};

pub mod tabicons;
pub mod theme;

pub const FILE_NAME: &str = "y-dit.xml";

/// What is written when the user asks for the settings and has no file: every
/// setting at its default.
pub const DEFAULT_TEXT: &str = include_str!("../rsc/y-dit.xml");

/// Who draws the preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// GDI, and DirectWrite for the words that hold an emoji.
    #[default]
    Auto,
    Gdi,
    DirectWrite,
}

/// Where the Markdown toolbar is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Toolbar {
    /// Under the tabs.
    #[default]
    Top,
    /// Over the status bar.
    Bottom,
    Off,
}

#[derive(Debug, PartialEq)]
pub struct Config {
    pub editor: Options,
    pub renderer: Renderer,
    /// The preview follows the editor's top line.
    pub sync_scroll: bool,
    /// What `<colors>` changes: for the light side, then the dark one.
    pub colors: [theme::Layer; 2],
    /// The themes named for a light window and for a dark one, and what
    /// their files hold ([`Config::load_themes`]).
    pub theme_names: [Option<String>; 2],
    pub themes: [Option<theme::ThemeFile>; 2],
    pub keys: KeyTable<Command>,
    /// `<tabs>`: how pinned tabs look.
    pub pinned: PinnedStyle,
    /// `<markdown toolbar>`.
    pub toolbar: Toolbar,
    /// What `<tab-icons>` changes.
    pub tab_icons: tabicons::Rules,
    /// How a new document is to be saved.
    pub new_format: Format,
    /// A larger file opens read-only; 0: none does.
    pub read_only_above: u64,
    pub clipboard: clipboard::Settings,
    /// How many recent files are listed; 0 keeps none.
    pub recent_files: usize,
    /// The tabs, unsaved text included, come back at the next start.
    pub restore_session: bool,
    /// A second start opens in a window of its own, not in a tab of the
    /// running one.
    pub new_window: bool,
}

/// [`Config::read_only_above`] unless the file says otherwise.
const READ_ONLY_ABOVE: u64 = 10 * 1024 * 1024;

impl Default for Config {
    fn default() -> Self {
        Self {
            editor: Options::default(),
            renderer: Renderer::Auto,
            sync_scroll: true,
            colors: Default::default(),
            theme_names: Default::default(),
            themes: Default::default(),
            keys: commands::table(&[]).0,
            pinned: Default::default(),
            toolbar: Toolbar::default(),
            tab_icons: Default::default(),
            new_format: Format::NEW,
            read_only_above: READ_ONLY_ABOVE,
            restore_session: true,
            clipboard: clipboard::Settings::default(),
            recent_files: 20,
            new_window: false,
        }
    }
}

/// Next to the executable if there is one there, else
/// `%APPDATA%\Ypo-Lite\y-dit.xml`.
pub fn path() -> PathBuf {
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

#[derive(Default)]
struct Reader {
    warnings: Vec<String>,
}

impl Warn for Reader {
    fn warnings_mut(&mut self) -> &mut Vec<String> {
        &mut self.warnings
    }
}

impl Config {
    /// The settings `text` gives, and what is wrong with it.
    ///
    /// # Errors
    ///
    /// The text is not XML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), xml::Error> {
        let document = Document::parse(text)?;
        let root = document.root();
        let mut config = Self::default();
        let mut reader = Reader::default();
        if root.name() != "y-dit" {
            reader.warn(root, "the root element is not <y-dit>");
        }
        reader.check(root, &[]);
        let mut seen = Vec::new();
        for element in root.children() {
            let name = element.name().to_string();
            // One per side or language, so there may be several.
            if name == "colors" {
                reader.colors(element, &mut config.colors);
                continue;
            }
            if name == "language" {
                reader.own_font(element, &mut config.editor.fonts);
                continue;
            }
            if seen.contains(&name) {
                reader.warn_second(element, &name);
                continue;
            }
            match name.as_str() {
                "editor" => reader.editor(element, &mut config),
                "preview" => reader.preview(element, &mut config),
                "markdown" => reader.markdown(element, &mut config),
                "show" => reader.show(element, &mut config.editor),
                "files" => reader.files(element, &mut config),
                "session" => reader.session(element, &mut config),
                "clipboard" => reader.clipboard(element, &mut config.clipboard),
                "recent" => reader.recent(element, &mut config),
                "window" => reader.window(element, &mut config),
                "keys" => config.keys = reader.keys(element),
                "tabs" => config.pinned = reader.tabs(element),
                "tab-icons" => config.tab_icons = reader.tab_icons(element),
                _ => reader.warn(element, format!("<{name}> is not a section")),
            }
            seen.push(name);
        }
        Ok((config, reader.warnings))
    }

    /// Reads the themes named, from `folder` or among the shipped ones: what
    /// is wrong with them.
    pub fn load_themes(&mut self, folder: &Path) -> Vec<String> {
        let mut warnings = Vec::new();
        for (side, name) in self.theme_names.iter().enumerate() {
            self.themes[side] = name.as_deref().and_then(|n| theme::load(n, folder, &mut warnings));
        }
        // One theme for both sides says what is wrong once.
        warnings.dedup();
        warnings
    }
}

/// A size written as "512", "64KB", "10MB" or "1GB".
fn bytes(written: &str) -> Option<u64> {
    let written = written.trim();
    let digits = written.find(|c: char| !c.is_ascii_digit()).unwrap_or(written.len());
    let (number, unit) = written.split_at(digits);
    let unit = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1,
        "KB" => 1 << 10,
        "MB" => 1 << 20,
        "GB" => 1 << 30,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(unit)
}

impl Reader {
    fn editor(&mut self, element: Element<'_>, config: &mut Config) {
        let [light, dark] = &mut config.theme_names;
        for (attribute, sides) in [("theme", [true, true]), ("theme-light", [true, false]), ("theme-dark", [false, true])] {
            let Some(name) = element.attr(attribute).map(str::trim).filter(|n| !n.is_empty()) else {
                continue;
            };
            for (side, wanted) in [&mut *light, &mut *dark].into_iter().zip(sides) {
                if wanted {
                    *side = Some(name.to_string());
                }
            }
        }
        let options = &mut config.editor;
        self.check(
            element,
            &["font", "font-size", "tab-width", "indent", "colours", "wrap", "wrap-indent", "auto-indent", "auto-close", "detect-indent",
                "line-height", "letter-spacing", "font-weight", "theme", "theme-light", "theme-dark"],
        );
        options.auto_indent = self.flag(element, "auto-indent", true);
        options.auto_close = self.flag(element, "auto-close", false);
        options.detect_indent = self.flag(element, "detect-indent", true);
        options.wrap = self.flag(element, "wrap", false);
        options.wrap_indent = match element.attr("wrap-indent") {
            None | Some("auto") => WrapIndent::Auto,
            Some("indent") => WrapIndent::Indent,
            Some("left") => WrapIndent::Left,
            Some(other) => {
                let what =
                    format!("wrap-indent={other:?} is not \"auto\", \"indent\" or \"left\"");
                self.warn(element, what);
                WrapIndent::Auto
            }
        };
        options.face = self.face(element, Language::PLAIN).over(&Face::default());
        options.tab_width = self.number(element, "tab-width", &(1..=16), 4) as usize;
        options.indent_spaces = match element.attr("indent") {
            None | Some("tabs") => false,
            Some("spaces") => true,
            Some(other) => {
                self.warn(
                    element,
                    format!("indent={other:?} is not \"tabs\" or \"spaces\""),
                );
                false
            }
        };
        options.colours = self.flag(element, "colours", true);
    }

    /// The face attributes of `element`, those written.
    fn face(&mut self, element: Element<'_>, language: Language) -> LanguageFont {
        let font = element.attr("font").map(str::trim).filter(|f| !f.is_empty());
        let size = element.attr("font-size").map(|_| self.number(element, "font-size", &(6..=72), 14) as f32);
        let weight = element
            .attr("font-weight")
            .map(|_| self.number(element, "font-weight", &(100..=900), 400) as u16);
        LanguageFont {
            language,
            font: font.map(str::to_string),
            size,
            weight,
            line_height: self.decimal(element, "line-height", (1.0, 3.0)),
            letter_spacing: self.decimal(element, "letter-spacing", (-2.0, 10.0)),
        }
    }

    fn decimal(&mut self, element: Element<'_>, name: &str, (low, high): (f32, f32)) -> Option<f32> {
        let written = element.attr(name)?;
        let value = written.trim().parse::<f32>().ok().filter(|v| (low..=high).contains(v));
        if value.is_none() {
            self.warn(element, format!("{name}={written:?} is not a number from {low} to {high}"));
        }
        value
    }

    /// The language called `name`, with a warning if there is none.
    fn language(&mut self, element: Element<'_>, name: &str) -> Option<Language> {
        let found = Language::find(name);
        if found.is_none() {
            self.warn(element, format!("{name:?} is not a language"));
        }
        found
    }

    /// `<language name="...">`: the face of one language's documents.
    fn own_font(&mut self, element: Element<'_>, fonts: &mut Vec<LanguageFont>) {
        self.check(element, &["name", "font", "font-size", "font-weight", "line-height", "letter-spacing"]);
        let Some(name) = element.attr("name") else {
            self.warn(element, "a <language> needs a name");
            return;
        };
        let Some(language) = self.language(element, name) else {
            return;
        };
        if fonts.iter().any(|f| f.language == language) {
            self.warn(element, format!("{name} has a <language> already"));
        } else {
            let own = self.face(element, language);
            fonts.push(own);
        }
    }

    fn session(&mut self, element: Element<'_>, config: &mut Config) {
        self.check(element, &["restore"]);
        match element.attr("restore") {
            None => {}
            Some("true") => config.restore_session = true,
            Some("false") => config.restore_session = false,
            Some(other) => self.warn(element, format!("restore: {other:?} is not true or false")),
        }
    }

    fn clipboard(&mut self, element: Element<'_>, settings: &mut clipboard::Settings) {
        self.check(element, &["internal", "keep", "entries", "max-size", "system"]);
        settings.internal = self.flag(element, "internal", false);
        settings.keep = self.flag(element, "keep", false);
        if let Some(written) = element.attr("entries") {
            match written.parse::<usize>() {
                Ok(n) if (1..=500).contains(&n) => settings.entries = n,
                _ => self.warn(element, format!("entries={written:?} is not from 1 to 500")),
            }
        }
        if let Some(written) = element.attr("max-size") {
            match bytes(written) {
                Some(size) => settings.max_size = size,
                None => {
                    let what = format!("max-size={written:?} is not a size, such as \"16MB\"");
                    self.warn(element, what);
                }
            }
        }
        settings.system = match element.attr("system") {
            None | Some("separate") => clipboard::System::Separate,
            Some("import") => clipboard::System::Import,
            Some("panel") => clipboard::System::Panel,
            Some(other) => {
                let what =
                    format!("system={other:?} is not \"separate\", \"import\" or \"panel\"");
                self.warn(element, what);
                clipboard::System::Separate
            }
        };
    }

    fn recent(&mut self, element: Element<'_>, config: &mut Config) {
        self.check(element, &["files"]);
        if let Some(written) = element.attr("files") {
            match written.parse::<usize>() {
                Ok(n) if n <= 100 => config.recent_files = n,
                _ => self.warn(element, format!("files={written:?} is not from 0 to 100")),
            }
        }
    }

    fn window(&mut self, element: Element<'_>, config: &mut Config) {
        self.check(element, &["open-in"]);
        match element.attr("open-in") {
            None => {}
            Some("tab") => config.new_window = false,
            Some("window") => config.new_window = true,
            Some(other) => self.warn(element, format!("open-in: {other:?} is not tab or window")),
        }
    }

    fn files(&mut self, element: Element<'_>, config: &mut Config) {
        self.check(element, &["new-encoding", "new-line-ending", "read-only-above"]);
        if let Some(written) = element.attr("read-only-above") {
            match bytes(written) {
                Some(bytes) => config.read_only_above = bytes,
                None => {
                    let what = format!("read-only-above={written:?} is not a size, such as \"10MB\"");
                    self.warn(element, what);
                }
            }
        }
        let format = &mut config.new_format;
        // A new UTF-16 file has its mark: that is how it is known again.
        let (encoding, bom) = match element.attr("new-encoding") {
            None | Some("utf-8") => (Encoding::Utf8, false),
            Some("utf-8-bom") => (Encoding::Utf8, true),
            Some("utf-16le") => (Encoding::Utf16Le, true),
            Some("utf-16be") => (Encoding::Utf16Be, true),
            Some("ansi") => (Encoding::Ansi, false),
            Some(other) => {
                self.warn(element, format!("new-encoding={other:?} is not an encoding"));
                (Encoding::Utf8, false)
            }
        };
        (format.encoding, format.bom) = (encoding, bom);
        format.line_ending = match element.attr("new-line-ending") {
            None | Some("crlf") => LineEnding::CrLf,
            Some("lf") => LineEnding::Lf,
            Some("cr") => LineEnding::Cr,
            Some(other) => {
                let what = format!("new-line-ending={other:?} is not \"crlf\", \"lf\" or \"cr\"");
                self.warn(element, what);
                LineEnding::CrLf
            }
        };
    }

    fn show(&mut self, element: Element<'_>, options: &mut Options) {
        self.check(element, &["line-numbers", "whitespace", "eol", "control", "current-line"]);
        options.current_line = self.flag(element, "current-line", true);
        options.line_numbers = self.flag(element, "line-numbers", true);
        options.show_whitespace = self.flag(element, "whitespace", false);
        options.show_eol = self.flag(element, "eol", false);
        options.show_control = self.flag(element, "control", false);
    }

    fn preview(&mut self, element: Element<'_>, config: &mut Config) {
        self.check(element, &["renderer", "sync-scroll"]);
        config.renderer = match element.attr("renderer") {
            None | Some("auto") => Renderer::Auto,
            Some("gdi") => Renderer::Gdi,
            Some("directwrite") => Renderer::DirectWrite,
            Some(other) => {
                let what =
                    format!("renderer={other:?} is not \"auto\", \"gdi\" or \"directwrite\"");
                self.warn(element, what);
                Renderer::Auto
            }
        };
        config.sync_scroll = self.flag(element, "sync-scroll", true);
    }

    /// `<markdown toolbar continue-lists paste-link>`.
    fn markdown(&mut self, element: Element<'_>, config: &mut Config) {
        self.check(element, &["toolbar", "continue-lists", "paste-link"]);
        config.toolbar = match element.attr("toolbar") {
            None | Some("top") => Toolbar::Top,
            Some("bottom") => Toolbar::Bottom,
            Some("false") => Toolbar::Off,
            Some(other) => {
                let what = format!("toolbar={other:?} is not \"top\", \"bottom\" or \"false\"");
                self.warn(element, what);
                Toolbar::Top
            }
        };
        config.editor.continue_lists = self.flag(element, "continue-lists", true);
        config.editor.paste_link = self.flag(element, "paste-link", true);
    }

    /// `<tabs pinned pinned-width pinned-mark pinned-divider>`.
    fn tabs(&mut self, element: Element<'_>) -> PinnedStyle {
        let known = ["pinned", "pinned-width", "pinned-mark", "pinned-divider"];
        self.check(element, &known);
        let mut style = PinnedStyle::default();
        style.divider = self.flag(element, "pinned-divider", style.divider);
        if let Some(written) = element.attr("pinned") {
            match PinnedShow::from_name(written) {
                Some(show) => style.show = show,
                None => {
                    let what = format!("pinned={written:?} is not \"name\" or \"icon\"");
                    self.warn(element, what);
                }
            }
        }
        if let Some(written) = element.attr("pinned-width") {
            match PinnedWidth::from_name(written) {
                Some(width) => style.width = width,
                None => {
                    let what = format!(
                        "pinned-width={written:?} is not \"30%\" to \"100%\" or \"44\" to \"220\""
                    );
                    self.warn(element, what);
                }
            }
        }
        if let Some(written) = element.attr("pinned-mark") {
            match PinnedMark::from_name(written) {
                Some(mark) => style.mark = mark,
                None => {
                    let what = format!(
                        "pinned-mark={written:?} is not \"line\", \"pin\", \"both\" or \"none\""
                    );
                    self.warn(element, what);
                }
            }
        }
        style
    }

    fn keys(&mut self, list: Element<'_>) -> KeyTable<Command> {
        self.check(list, &[]);
        let mut entries: Vec<KeyEntry<Command>> = Vec::new();
        for element in list.children() {
            if let Some(entry) = self.key(element) {
                if entries.iter().any(|e| e.action == entry.action) {
                    let what = format!("{} has a <key> already", entry.action.name());
                    self.warn(element, what);
                } else {
                    entries.push(entry);
                }
            }
        }
        let (table, clashes) = commands::table(&entries);
        for clash in clashes {
            self.warn(
                list,
                format!(
                    "{} is the key of {}: {} goes without it",
                    clash.keys.label(),
                    clash.kept.name(),
                    clash.lost.name()
                ),
            );
        }
        table
    }

    /// One `<key action keys>`; `None`, with a warning, if it cannot be used.
    fn key(&mut self, element: Element<'_>) -> Option<KeyEntry<Command>> {
        if element.name() != "key" {
            self.warn(
                element,
                format!("<{}> is not expected in <keys>", element.name()),
            );
            return None;
        }
        self.check(element, &["action", "keys"]);
        let (Some(action), Some(written)) = (element.attr("action"), element.attr("keys")) else {
            self.warn(
                element,
                "a <key> needs an action and keys (keys=\"\" for none)",
            );
            return None;
        };
        let Some(command) = Command::from_name(action) else {
            self.warn(element, format!("\"{action}\" is not an action"));
            return None;
        };
        let keys = match parse_key_list(written) {
            Ok(keys) => keys,
            Err(part) => {
                self.warn(
                    element,
                    format!("\"{part}\" is not a key: {action} keeps its own"),
                );
                return None;
            }
        };
        if let Some(typed) = keys.iter().find(|k| !is_shortcut(k)) {
            let what = format!(
                "{} types or edits text: a key needs Ctrl or Alt, or is F1 to F24",
                typed.label()
            );
            self.warn(element, what);
            return None;
        }
        Some(KeyEntry {
            action: command,
            keys,
        })
    }
}

/// Whether a combination can be a shortcut without taking a key the text
/// needs.
fn is_shortcut(keys: &Keys) -> bool {
    const FUNCTION_KEYS: std::ops::RangeInclusive<u16> = 0x70..=0x87;
    keys.ctrl || keys.alt || FUNCTION_KEYS.contains(&keys.key)
}

#[cfg(test)]
mod tests;
