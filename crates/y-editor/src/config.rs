//! The settings file (`y-dit.xml` for y-dit): where it is, what it holds and
//! how it is read. A malformed file is refused with its line; anything else
//! wrong is a warning, and the rest of the file is read
//! (`apps/y-dit/docs/design/next-steps.md`, step A).

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

use y_core::frame::{PinnedMark, PinnedShow, PinnedStyle, PinnedWidth};
use y_core::keys::{KeyEntry, KeyTable, Keys, parse_key_list};
use y_core::xml::kept::{self, Note, Part};
use y_core::xml::{self, Element, Warn};
use y_text::encoding::{Encoding, LineEnding};
use y_textedit::{Face, Language, LanguageFont, Options, WrapIndent};

use crate::commands::{self, Command};
use crate::identity::names;

mod attributes;
pub mod clipboard;
mod file;
mod moved;
mod settings;
pub mod tabicons;
pub mod theme;
mod themefile;
mod write;

pub use file::SettingsFile;
pub use settings::*;
pub use themefile::ThemeDocument;
pub use write::{List, save};

/// Who draws the preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// GDI, and DirectWrite for the words that hold an emoji.
    #[default]
    Auto,
    /// GDI for everything.
    Gdi,
    /// DirectWrite for everything.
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
    /// Not shown.
    Off,
}

/// What the editor runs with: the [`Settings`] (reached as fields of this)
/// and what is made from them.
#[derive(Debug, PartialEq)]
pub struct Config {
    settings: Settings,
    /// What `<colors>` changes: for the light side, then the dark one.
    pub colors: [theme::Layer; 2],
    /// What the files of [`Settings::theme_names`] hold
    /// ([`Config::load_themes`]).
    pub themes: [Option<theme::ThemeFile>; 2],
    /// The keys of the commands: the defaults, then what `<keys>` changes.
    pub keys: KeyTable<Command>,
    /// What `<tab-icons>` changes.
    pub tab_icons: tabicons::Rules,
}

impl From<Settings> for Config {
    fn from(settings: Settings) -> Self {
        Self {
            colors: theme::sides(&settings.color_rules),
            themes: Default::default(),
            keys: commands::table(&settings.key_entries).0,
            tab_icons: tabicons::Rules::new(&settings.icon_rules),
            settings,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Settings::default().into()
    }
}

impl Deref for Config {
    type Target = Settings;

    fn deref(&self) -> &Settings {
        &self.settings
    }
}

/// For what the menus switch for this run. What is made from the settings
/// (colours, keys, icons) does not follow.
impl DerefMut for Config {
    fn deref_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }
}

/// Next to the executable if there is one there, else
/// `%APPDATA%\Ypo-Lite\` and the settings file's name.
pub fn path() -> PathBuf {
    let file_name = names::get().settings_file;
    if let Ok(exe) = std::env::current_exe()
        && let Some(directory) = exe.parent()
    {
        let portable = directory.join(file_name);
        if portable.is_file() {
            return portable;
        }
    }
    match std::env::var_os("APPDATA") {
        Some(appdata) => PathBuf::from(appdata).join("Ypo-Lite").join(file_name),
        None => PathBuf::from(file_name),
    }
}

/// Where the application keeps what it writes for itself: with a settings
/// file beside the program, `<name>-data` there too; else
/// `%LOCALAPPDATA%\Ypo-Lite\<name>\`, which does not follow a roaming
/// profile.
fn state_folder() -> PathBuf {
    let (name, settings) = (names::get().name, path());
    let beside_program = std::env::current_exe()
        .is_ok_and(|exe| exe.parent() == settings.parent() && settings.is_file());
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) if !beside_program => PathBuf::from(local).join("Ypo-Lite").join(name),
        _ => settings.with_file_name(format!("{name}-data")),
    }
}

/// A state file, or folder, of the state folder.
pub fn state_path(suffix: &str) -> PathBuf {
    state_folder().join(suffix)
}

/// Brings what earlier versions kept beside the settings into the state
/// folder.
///
/// # Errors
///
/// Something could not be moved; it is left where it was.
pub(crate) fn move_old_state() -> std::io::Result<()> {
    moved::move_from(&path(), names::get().name, &state_folder())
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

impl Settings {
    /// The settings `text` gives, and what is wrong with it.
    ///
    /// # Errors
    ///
    /// The text is not XML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), xml::Error> {
        let (settings, _, warnings) = file::read(text)?;
        Ok((settings, warnings))
    }
}

impl Config {
    /// What `text` gives to run with, and what is wrong with it.
    ///
    /// # Errors
    ///
    /// The text is not XML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), xml::Error> {
        let (settings, warnings) = Settings::parse(text)?;
        Ok((settings.into(), warnings))
    }

    /// Reads the themes named, from `folder` or among the shipped ones: what
    /// is wrong with them.
    pub fn load_themes(&mut self, folder: &Path) -> Vec<String> {
        let mut warnings = Vec::new();
        for (side, name) in self.settings.theme_names.iter().enumerate() {
            self.themes[side] = name
                .as_deref()
                .and_then(|n| theme::load(n, folder, &mut warnings));
        }
        // One theme for both sides says what is wrong once.
        warnings.dedup();
        warnings
    }
}

/// A size written as "512", "64KB", "10MB" or "1GB".
fn bytes(written: &str) -> Option<u64> {
    let written = written.trim();
    let digits = written
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(written.len());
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
    fn editor(&mut self, element: Element<'_>, settings: &mut Settings) {
        let [light, dark] = &mut settings.theme_names;
        for (attribute, sides) in [
            ("theme", [true, true]),
            ("theme-light", [true, false]),
            ("theme-dark", [false, true]),
        ] {
            let Some(name) = element
                .attr(attribute)
                .map(str::trim)
                .filter(|n| !n.is_empty())
            else {
                continue;
            };
            for (side, wanted) in [&mut *light, &mut *dark].into_iter().zip(sides) {
                if wanted {
                    *side = Some(name.to_string());
                }
            }
        }
        let options = &mut settings.editor;
        self.check(
            element,
            &[
                "font",
                "font-size",
                "tab-width",
                "indent",
                "colours",
                "wrap",
                "wrap-indent",
                "auto-indent",
                "auto-close",
                "detect-indent",
                "line-height",
                "letter-spacing",
                "font-weight",
                "theme",
                "theme-light",
                "theme-dark",
            ],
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
                let what = format!("wrap-indent={other:?} is not \"auto\", \"indent\" or \"left\"");
                self.warn(element, what);
                WrapIndent::Auto
            }
        };
        options.face = self.face(element, Language::PLAIN).over(&Face::default());
        options.tab_width =
            self.number(element, "tab-width", &TAB_WIDTH, TAB_WIDTH_DEFAULT) as usize;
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
        let font = element
            .attr("font")
            .map(str::trim)
            .filter(|f| !f.is_empty());
        let size = element
            .attr("font-size")
            .map(|_| self.number(element, "font-size", &FONT_SIZE, FONT_SIZE_DEFAULT) as f32);
        let weight = element
            .attr("font-weight")
            .map(|_| self.number(element, "font-weight", &FONT_WEIGHT, 400) as u16);
        LanguageFont {
            language,
            font: font.map(str::to_string),
            size,
            weight,
            line_height: self.decimal(element, "line-height", LINE_HEIGHT),
            letter_spacing: self.decimal(element, "letter-spacing", LETTER_SPACING),
        }
    }

    fn decimal(
        &mut self,
        element: Element<'_>,
        name: &str,
        (low, high): (f32, f32),
    ) -> Option<f32> {
        let written = element.attr(name)?;
        let value = written
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| (low..=high).contains(v));
        if value.is_none() {
            self.warn(
                element,
                format!("{name}={written:?} is not a number from {low} to {high}"),
            );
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
        self.check(
            element,
            &[
                "name",
                "font",
                "font-size",
                "font-weight",
                "line-height",
                "letter-spacing",
            ],
        );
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

    fn session(&mut self, element: Element<'_>, settings: &mut Settings) {
        self.check(element, &["restore", "compress"]);
        settings.compress_backups = self.flag(element, "compress", true);
        match element.attr("restore") {
            None => {}
            Some("true") => settings.restore_session = true,
            Some("false") => settings.restore_session = false,
            Some(other) => self.warn(element, format!("restore: {other:?} is not true or false")),
        }
    }

    fn clipboard(&mut self, element: Element<'_>, settings: &mut clipboard::Settings) {
        self.check(
            element,
            &["internal", "keep", "entries", "max-size", "system"],
        );
        settings.internal = self.flag(element, "internal", false);
        settings.keep = self.flag(element, "keep", false);
        if let Some(written) = element.attr("entries") {
            match written.parse::<usize>() {
                Ok(n) if clipboard::ENTRIES.contains(&n) => settings.entries = n,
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
                let what = format!("system={other:?} is not \"separate\", \"import\" or \"panel\"");
                self.warn(element, what);
                clipboard::System::Separate
            }
        };
    }

    fn recent(&mut self, element: Element<'_>, settings: &mut Settings) {
        self.check(element, &["files"]);
        if let Some(written) = element.attr("files") {
            match written.parse::<usize>() {
                Ok(n) if n <= RECENT_FILES_MAX => settings.recent_files = n,
                _ => self.warn(element, format!("files={written:?} is not from 0 to 100")),
            }
        }
    }

    fn window(&mut self, element: Element<'_>, settings: &mut Settings) {
        self.check(element, &["open-in"]);
        match element.attr("open-in") {
            None => {}
            Some("tab") => settings.new_window = false,
            Some("window") => settings.new_window = true,
            Some(other) => self.warn(element, format!("open-in: {other:?} is not tab or window")),
        }
    }

    fn files(&mut self, element: Element<'_>, settings: &mut Settings) {
        self.check(
            element,
            &["new-encoding", "new-line-ending", "read-only-above"],
        );
        if let Some(written) = element.attr("read-only-above") {
            match bytes(written) {
                Some(bytes) => settings.read_only_above = bytes,
                None => {
                    let what =
                        format!("read-only-above={written:?} is not a size, such as \"10MB\"");
                    self.warn(element, what);
                }
            }
        }
        let format = &mut settings.new_format;
        // A new UTF-16 file has its mark: that is how it is known again.
        let (encoding, bom) = match element.attr("new-encoding") {
            None | Some("utf-8") => (Encoding::Utf8, false),
            Some("utf-8-bom") => (Encoding::Utf8, true),
            Some("utf-16le") => (Encoding::Utf16Le, true),
            Some("utf-16be") => (Encoding::Utf16Be, true),
            Some("ansi") => (Encoding::Ansi, false),
            Some(other) => {
                self.warn(
                    element,
                    format!("new-encoding={other:?} is not an encoding"),
                );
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
        self.check(
            element,
            &[
                "line-numbers",
                "whitespace",
                "eol",
                "control",
                "current-line",
                "changed-lines",
            ],
        );
        options.current_line = self.flag(element, "current-line", true);
        options.changed_lines = self.flag(element, "changed-lines", true);
        options.line_numbers = self.flag(element, "line-numbers", true);
        options.show_whitespace = self.flag(element, "whitespace", false);
        options.show_eol = self.flag(element, "eol", false);
        options.show_control = self.flag(element, "control", false);
    }

    fn preview(&mut self, element: Element<'_>, settings: &mut Settings) {
        self.check(element, &["renderer", "sync-scroll"]);
        settings.renderer = match element.attr("renderer") {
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
        settings.sync_scroll = self.flag(element, "sync-scroll", true);
    }

    /// `<markdown toolbar continue-lists paste-link>`.
    fn markdown(&mut self, element: Element<'_>, settings: &mut Settings) {
        self.check(element, &["toolbar", "continue-lists", "paste-link"]);
        settings.toolbar = match element.attr("toolbar") {
            None | Some("top") => Toolbar::Top,
            Some("bottom") => Toolbar::Bottom,
            Some("false") => Toolbar::Off,
            Some(other) => {
                let what = format!("toolbar={other:?} is not \"top\", \"bottom\" or \"false\"");
                self.warn(element, what);
                Toolbar::Top
            }
        };
        settings.editor.continue_lists = self.flag(element, "continue-lists", true);
        settings.editor.paste_link = self.flag(element, "paste-link", true);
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

    /// `<keys>`: each entry with what goes with it, and what follows the last.
    fn keys(&mut self, list: Element<'_>) -> (Vec<(KeyEntry<Command>, Part)>, Vec<Note>) {
        self.check(list, &[]);
        let mut taken: Vec<KeyEntry<Command>> = Vec::new();
        let (entries, tail) = kept::walk(list, |element| {
            let entry = self.key(element)?;
            if taken.iter().any(|e| e.action == entry.action) {
                let what = format!("{} has a <key> already", entry.action.name());
                self.warn(element, what);
                return None;
            }
            taken.push(entry.clone());
            Some((entry, &[]))
        });
        // The table is made again for what runs; the clashes are said here.
        for clash in commands::table(&taken).1 {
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
        (entries, tail)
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
