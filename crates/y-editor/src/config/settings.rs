//! The settings as the settings file writes them: each `<colors>`, `<icon>` and
//! `<key>` an entry of its list. What the editor runs with is made from this
//! ([`super::Config`]); the settings app edits it.

use std::ops::RangeInclusive;

use y_core::frame::PinnedStyle;
use y_core::keys::KeyEntry;
use y_text::encoding::Format;
use y_textedit::Options;

use super::tabicons::IconRule;
use super::theme::ColorsRule;
use super::{Renderer, Toolbar, clipboard};
use crate::commands::Command;

/// The sizes a font may have.
pub const FONT_SIZE: RangeInclusive<u32> = 6..=72;
/// The size of a font none is given for.
pub const FONT_SIZE_DEFAULT: u32 = 14;
/// The weights a font may have.
pub const FONT_WEIGHT: RangeInclusive<u32> = 100..=900;
/// Times the size.
pub const LINE_HEIGHT: (f32, f32) = (1.0, 3.0);
/// Pixels.
pub const LETTER_SPACING: (f32, f32) = (-2.0, 10.0);
/// The cells a tab may take.
pub const TAB_WIDTH: RangeInclusive<u32> = 1..=16;
/// The cells a tab takes if nothing says.
pub const TAB_WIDTH_DEFAULT: u32 = 4;
/// The most recent files that may be kept.
pub const RECENT_FILES_MAX: usize = 100;
/// `<files read-only-above>` unless the file says otherwise.
pub const READ_ONLY_ABOVE: u64 = 10 * 1024 * 1024;

/// Every setting, each at its default if the file does not have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `<editor>`, `<show>`, `<language>` and what of `<markdown>` the editor
    /// does.
    pub editor: Options,
    /// What draws the text.
    pub renderer: Renderer,
    /// The preview follows the editor's top line.
    pub sync_scroll: bool,
    /// The themes named for a light window and for a dark one.
    pub theme_names: [Option<String>; 2],
    /// The `<colors>`, in the file's order: a later one goes over an earlier.
    pub color_rules: Vec<ColorsRule>,
    /// The `<key>`s of `<keys>`.
    pub key_entries: Vec<KeyEntry<Command>>,
    /// The `<icon>`s of `<tab-icons>`.
    pub icon_rules: Vec<IconRule>,
    /// `<tabs>`: how pinned tabs look.
    pub pinned: PinnedStyle,
    /// `<markdown toolbar>`.
    pub toolbar: Toolbar,
    /// How a new document is to be saved.
    pub new_format: Format,
    /// A larger file opens read-only; 0: none does.
    pub read_only_above: u64,
    /// `<clipboard>`: the editor's own clipboard.
    pub clipboard: clipboard::Settings,
    /// How many recent files are listed; 0 keeps none.
    pub recent_files: usize,
    /// The tabs, unsaved text included, come back at the next start.
    pub restore_session: bool,
    /// The backups of unsaved text are written compressed. Both are read.
    pub compress_backups: bool,
    /// A second start opens in a window of its own, not in a tab of the
    /// running one.
    pub new_window: bool,
    /// The host's own sections ([`crate::identity::names::Names::host_sections`]),
    /// as written.
    pub host: Vec<HostSection>,
}

/// One element of the host's: what it says and what is under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostSection {
    /// The element's name.
    pub name: String,
    /// Its attributes, in the file's order.
    pub attributes: Vec<(String, String)>,
    /// The elements under it.
    pub children: Vec<HostSection>,
}

impl HostSection {
    /// What `element` holds.
    pub fn of(element: y_core::xml::Element<'_>) -> Self {
        Self {
            name: element.name().to_string(),
            attributes: element
                .attributes()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            children: element.children().map(Self::of).collect(),
        }
    }

    /// The value of attribute `name`.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            editor: Options::default(),
            renderer: Renderer::Auto,
            sync_scroll: true,
            theme_names: Default::default(),
            color_rules: Vec::new(),
            key_entries: Vec::new(),
            icon_rules: Vec::new(),
            pinned: Default::default(),
            toolbar: Toolbar::default(),
            new_format: Format::NEW,
            read_only_above: READ_ONLY_ABOVE,
            clipboard: clipboard::Settings::default(),
            recent_files: 20,
            restore_session: true,
            compress_backups: true,
            new_window: false,
            host: Vec::new(),
        }
    }
}
