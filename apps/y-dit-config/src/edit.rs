//! What the screens change in the settings, as plain data and one function. No
//! window: a screen builds an [`Edit`] from what the user did, [`apply`] writes
//! it (clamped to the ranges the reader uses) and says whether anything
//! changed, which is what decides if the file is dirty. A value equal to the
//! current one changes nothing, because WinUI controls report a value when it
//! is first set, not only when the user changes it.

use y_core::frame::{PINNED_PIXELS, PINNED_SHARE, PinnedMark, PinnedShow, PinnedWidth};
use y_core::keys::Keys;
use y_editor::commands::Command;
use y_editor::config::clipboard::{ENTRIES, System};
use y_editor::config::{
    FONT_SIZE, FONT_WEIGHT, LETTER_SPACING, LINE_HEIGHT, RECENT_FILES_MAX, Renderer, Settings,
    SettingsFile, TAB_WIDTH, Toolbar,
};
use y_text::encoding::{Encoding, LineEnding};
use y_textedit::{Language, LanguageFont, WrapIndent};

use crate::colours::{self, Change, Scope};
use crate::icons::{self, IconChange};
use crate::keys;

/// The unit a size is shown and typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Bytes,
    Kilo,
    Mega,
    Giga,
}

impl Unit {
    pub const ALL: [(Unit, &'static str); 4] = [
        (Unit::Bytes, "B"),
        (Unit::Kilo, "KB"),
        (Unit::Mega, "MB"),
        (Unit::Giga, "GB"),
    ];

    fn bytes(self) -> u64 {
        match self {
            Self::Bytes => 1,
            Self::Kilo => 1 << 10,
            Self::Mega => 1 << 20,
            Self::Giga => 1 << 30,
        }
    }
}

/// A size as a number and the largest unit that says it exactly; 0 in MB.
pub fn split(bytes: u64) -> (u64, Unit) {
    if bytes == 0 {
        return (0, Unit::Mega);
    }
    let unit = [Unit::Giga, Unit::Mega, Unit::Kilo]
        .into_iter()
        .find(|unit| bytes.is_multiple_of(unit.bytes()))
        .unwrap_or(Unit::Bytes);
    (bytes / unit.bytes(), unit)
}

/// A change to one half of a size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Amount(u64),
    Unit(Unit),
}

impl Size {
    fn applied_to(self, bytes: u64) -> u64 {
        let (amount, unit) = split(bytes);
        match self {
            Self::Amount(amount) => amount.saturating_mul(unit.bytes()),
            Self::Unit(unit) => amount.saturating_mul(unit.bytes()),
        }
    }
}

/// How a pinned tab's width is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidthKind {
    Share,
    Pixels,
}

impl WidthKind {
    pub fn of(width: PinnedWidth) -> Self {
        match width {
            PinnedWidth::Share(_) => Self::Share,
            PinnedWidth::Pixels(_) => Self::Pixels,
        }
    }
}

/// What a width in pixels starts at, when the file gave a share.
const DEFAULT_PIXELS: u16 = 140;

/// How a new document is to be written: the encoding and whether it starts
/// with its mark.
pub type NewEncoding = (Encoding, bool);

/// A number of the file as it is shown and typed: two decimals.
pub fn shown(value: f32) -> f64 {
    (f64::from(value) * 100.0).round() / 100.0
}

/// `current`, or `typed` within `(low, high)` if that shows otherwise: a value
/// with more decimals than are shown is not rounded by looking at it.
fn typed_over(current: f32, typed: f64, (low, high): (f32, f32)) -> f32 {
    let typed = ((typed * 100.0).round() / 100.0) as f32;
    match shown(current) == shown(typed) {
        true => current,
        false => typed.clamp(low, high),
    }
}

fn whole_within(value: u32, range: &std::ops::RangeInclusive<u32>) -> u32 {
    value.clamp(*range.start(), *range.end())
}

/// The languages with no `<language>`, plain text last: its own face is the
/// one least often wanted.
pub fn unused_languages(settings: &Settings) -> impl Iterator<Item = Language> + '_ {
    Language::all()
        .filter(|&language| language != Language::PLAIN)
        .chain([Language::PLAIN])
        .filter(|&language| {
            !settings
                .editor
                .fonts
                .iter()
                .any(|own| own.language == language)
        })
}

/// A change to one language's face; `None` leaves it to the editor's.
#[derive(Clone, Debug, PartialEq)]
pub enum LanguageEdit {
    Language(Language),
    Font(Option<String>),
    Size(Option<f64>),
    Weight(Option<f64>),
    LineHeight(Option<f64>),
    Spacing(Option<f64>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    // Editor
    Font(String),
    FontSize(u32),
    Weight(u32),
    LineHeight(f64),
    Spacing(f64),
    TabWidth(u32),
    IndentSpaces(bool),
    DetectIndent(bool),
    AutoIndent(bool),
    AutoClose(bool),
    Wrap(bool),
    WrapIndent(WrapIndent),
    Colours(bool),
    LineNumbers(bool),
    ChangedLines(bool),
    CurrentLine(bool),
    Whitespace(bool),
    Eol(bool),
    Control(bool),
    // Languages
    AddLanguage,
    RemoveLanguage(usize),
    Language(usize, LanguageEdit),
    // Colours
    /// The theme of a side: 0 light, 1 dark.
    Theme(usize, Option<String>),
    Colour(Scope, usize, Change),
    /// All that the scope chooses.
    ClearColours(Scope),
    // Tab icons
    AddIcon,
    RemoveIcon(usize),
    Icon(usize, IconChange),
    // Keys
    /// A key for a command, in place of another or added.
    SetKey(Command, Option<Keys>, Keys),
    RemoveKey(Command, Keys),
    ResetKeys(Command),
    // General
    Restore(bool),
    CompressBackups(bool),
    NewWindow(bool),
    RecentFiles(u32),
    Encoding(NewEncoding),
    Breaks(LineEnding),
    ReadOnlyAbove(Size),
    // Markdown
    Toolbar(Toolbar),
    ContinueLists(bool),
    PasteLink(bool),
    Renderer(Renderer),
    SyncScroll(bool),
    // Clipboard
    InternalClipboard(bool),
    KeepClipboard(bool),
    Entries(u32),
    MaxSize(Size),
    SystemText(System),
    // Tabs
    PinnedShow(PinnedShow),
    PinnedKind(WidthKind),
    /// Percent or pixels, as the width is now given.
    PinnedSize(u32),
    PinnedMark(PinnedMark),
    PinnedDivider(bool),
}

/// Writes `edit`; `true` if it changed something.
pub fn apply(file: &mut SettingsFile, edit: Edit) -> bool {
    let before = file.settings.clone();
    match edit {
        // The lists go through the file, so that comments follow their entry.
        Edit::AddLanguage => {
            let free = unused_languages(&file.settings).next();
            if let Some(language) = free {
                file.languages().push(LanguageFont {
                    language,
                    font: None,
                    size: None,
                    weight: None,
                    line_height: None,
                    letter_spacing: None,
                });
            }
        }
        Edit::RemoveLanguage(at) => {
            file.languages().remove(at);
        }
        Edit::Language(at, change) => change_language(&mut file.settings, at, change),
        Edit::Colour(scope, at, change) => colours::change(file, scope, at, change),
        Edit::ClearColours(scope) => colours::clear(file, scope),
        Edit::AddIcon => icons::add(file),
        Edit::RemoveIcon(at) => {
            file.icons().remove(at);
        }
        Edit::Icon(at, change) => icons::change(file, at, change),
        Edit::SetKey(command, old, new) => keys::set(file, command, old, new),
        Edit::RemoveKey(command, old) => keys::remove(file, command, old),
        Edit::ResetKeys(command) => keys::reset(file, command),
        edit => change(&mut file.settings, edit),
    }
    file.settings != before
}

fn change_language(settings: &mut Settings, at: usize, change: LanguageEdit) {
    let taken = |language| {
        settings
            .editor
            .fonts
            .iter()
            .any(|own| own.language == language)
    };
    let free = !matches!(change, LanguageEdit::Language(language) if taken(language));
    let Some(own) = settings.editor.fonts.get_mut(at) else {
        return;
    };
    let over = |current: Option<f32>, typed: Option<f64>, range: (f32, f32)| {
        typed.map(|typed| typed_over(current.unwrap_or(f32::NAN), typed, range))
    };
    let span = |range: &std::ops::RangeInclusive<u32>| (*range.start() as f32, *range.end() as f32);
    match change {
        LanguageEdit::Language(language) => {
            if free {
                own.language = language;
            }
        }
        // Not trimmed: a name is typed with its spaces.
        LanguageEdit::Font(font) => own.font = font.filter(|font| !font.trim().is_empty()),
        LanguageEdit::Size(size) => own.size = over(own.size, size, span(&FONT_SIZE)),
        LanguageEdit::Weight(weight) => {
            own.weight =
                weight.map(|w| whole_within(w.round().max(0.0) as u32, &FONT_WEIGHT) as u16);
        }
        LanguageEdit::LineHeight(height) => {
            own.line_height = over(own.line_height, height, LINE_HEIGHT);
        }
        LanguageEdit::Spacing(spacing) => {
            own.letter_spacing = over(own.letter_spacing, spacing, LETTER_SPACING);
        }
    }
}

fn change(settings: &mut Settings, edit: Edit) {
    let options = &mut settings.editor;
    match edit {
        Edit::Font(font) => {
            if !font.trim().is_empty() {
                options.face.font = font;
            }
        }
        Edit::FontSize(size) => options.face.size = whole_within(size, &FONT_SIZE) as f32,
        Edit::Weight(weight) => {
            options.face.weight = whole_within(weight, &FONT_WEIGHT) as u16;
        }
        Edit::LineHeight(height) => {
            options.face.line_height = typed_over(options.face.line_height, height, LINE_HEIGHT);
        }
        Edit::Spacing(spacing) => {
            options.face.letter_spacing =
                typed_over(options.face.letter_spacing, spacing, LETTER_SPACING);
        }
        Edit::TabWidth(width) => options.tab_width = whole_within(width, &TAB_WIDTH) as usize,
        Edit::IndentSpaces(on) => options.indent_spaces = on,
        Edit::DetectIndent(on) => options.detect_indent = on,
        Edit::AutoIndent(on) => options.auto_indent = on,
        Edit::AutoClose(on) => options.auto_close = on,
        Edit::Wrap(on) => options.wrap = on,
        Edit::WrapIndent(start) => options.wrap_indent = start,
        Edit::Colours(on) => options.colours = on,
        Edit::LineNumbers(on) => options.line_numbers = on,
        Edit::ChangedLines(on) => options.changed_lines = on,
        Edit::CurrentLine(on) => options.current_line = on,
        Edit::Whitespace(on) => options.show_whitespace = on,
        Edit::Eol(on) => options.show_eol = on,
        Edit::Control(on) => options.show_control = on,
        Edit::Theme(side, name) => {
            if let Some(own) = settings.theme_names.get_mut(side) {
                *own = name;
            }
        }
        // Done by `apply`.
        Edit::AddLanguage
        | Edit::RemoveLanguage(_)
        | Edit::Language(..)
        | Edit::Colour(..)
        | Edit::ClearColours(_)
        | Edit::AddIcon
        | Edit::RemoveIcon(_)
        | Edit::Icon(..)
        | Edit::SetKey(..)
        | Edit::RemoveKey(..)
        | Edit::ResetKeys(_) => {}
        Edit::Restore(on) => settings.restore_session = on,
        Edit::CompressBackups(on) => settings.compress_backups = on,
        Edit::NewWindow(on) => settings.new_window = on,
        Edit::RecentFiles(files) => {
            settings.recent_files = (files as usize).min(RECENT_FILES_MAX);
        }
        Edit::Encoding((encoding, bom)) => {
            (settings.new_format.encoding, settings.new_format.bom) = (encoding, bom);
        }
        Edit::Breaks(ending) => settings.new_format.line_ending = ending,
        Edit::ReadOnlyAbove(size) => {
            settings.read_only_above = size.applied_to(settings.read_only_above);
        }
        Edit::Toolbar(toolbar) => settings.toolbar = toolbar,
        Edit::ContinueLists(on) => settings.editor.continue_lists = on,
        Edit::PasteLink(on) => settings.editor.paste_link = on,
        Edit::Renderer(renderer) => settings.renderer = renderer,
        Edit::SyncScroll(on) => settings.sync_scroll = on,
        Edit::InternalClipboard(on) => settings.clipboard.internal = on,
        Edit::KeepClipboard(on) => settings.clipboard.keep = on,
        Edit::Entries(entries) => {
            settings.clipboard.entries = (entries as usize).clamp(*ENTRIES.start(), *ENTRIES.end());
        }
        Edit::MaxSize(size) => {
            settings.clipboard.max_size = size.applied_to(settings.clipboard.max_size);
        }
        Edit::SystemText(system) => settings.clipboard.system = system,
        Edit::PinnedShow(show) => settings.pinned.show = show,
        Edit::PinnedKind(kind) => {
            if WidthKind::of(settings.pinned.width) != kind {
                settings.pinned.width = match kind {
                    WidthKind::Share => PinnedWidth::default(),
                    WidthKind::Pixels => PinnedWidth::Pixels(DEFAULT_PIXELS),
                };
            }
        }
        Edit::PinnedSize(value) => {
            let within = |range: std::ops::RangeInclusive<usize>| {
                (value as usize).clamp(*range.start(), *range.end()) as u16
            };
            settings.pinned.width = match settings.pinned.width {
                PinnedWidth::Share(_) => PinnedWidth::Share(within(PINNED_SHARE)),
                PinnedWidth::Pixels(_) => PinnedWidth::Pixels(within(PINNED_PIXELS)),
            };
        }
        Edit::PinnedMark(mark) => settings.pinned.mark = mark,
        Edit::PinnedDivider(on) => settings.pinned.divider = on,
    }
}

#[cfg(test)]
mod tests;
