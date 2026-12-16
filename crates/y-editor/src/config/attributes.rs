//! Each section and entry as attributes, in the words the reader takes. A
//! name with no value is one the settings leave unset.

use y_core::keys::{KeyEntry, key_list_text};
use y_text::encoding::{Encoding, LineEnding};
use y_textedit::{LanguageFont, WrapIndent};

use super::tabicons::{IconRule, Target};
use super::{Renderer, Settings, Toolbar, clipboard};
use crate::commands::Command;

pub(super) type Attributes = Vec<(&'static str, Option<String>)>;

/// The sections that are one element, in the order a new one takes its place.
pub(super) const SECTIONS: [&str; 14] = [
    "editor",
    "language",
    "colors",
    "show",
    "files",
    "tabs",
    "tab-icons",
    "recent",
    "clipboard",
    "preview",
    "session",
    "window",
    "markdown",
    "keys",
];

fn said(value: impl ToString) -> Option<String> {
    Some(value.to_string())
}

/// `10485760` as `10MB`.
fn size(bytes: u64) -> String {
    for (unit, name) in [(1u64 << 30, "GB"), (1 << 20, "MB"), (1 << 10, "KB")] {
        if bytes >= unit && bytes.is_multiple_of(unit) {
            return format!("{}{name}", bytes / unit);
        }
    }
    bytes.to_string()
}

/// `theme`, `theme-light` and `theme-dark`: one name for both sides if they
/// have the same.
fn themes([light, dark]: &[Option<String>; 2]) -> [Option<String>; 3] {
    match light == dark {
        true => [light.clone(), None, None],
        false => [None, light.clone(), dark.clone()],
    }
}

/// What `<editor>` says.
fn editor(settings: &Settings) -> Attributes {
    let options = &settings.editor;
    let face = &options.face;
    let [theme, light, dark] = themes(&settings.theme_names);
    vec![
        ("font", said(&face.font)),
        ("font-size", said(face.size)),
        ("font-weight", said(face.weight)),
        ("line-height", said(face.line_height)),
        ("letter-spacing", said(face.letter_spacing)),
        ("tab-width", said(options.tab_width)),
        (
            "indent",
            said(if options.indent_spaces {
                "spaces"
            } else {
                "tabs"
            }),
        ),
        ("colours", said(options.colours)),
        ("wrap", said(options.wrap)),
        (
            "wrap-indent",
            said(match options.wrap_indent {
                WrapIndent::Auto => "auto",
                WrapIndent::Indent => "indent",
                WrapIndent::Left => "left",
            }),
        ),
        ("auto-indent", said(options.auto_indent)),
        ("auto-close", said(options.auto_close)),
        ("detect-indent", said(options.detect_indent)),
        ("theme", theme),
        ("theme-light", light),
        ("theme-dark", dark),
    ]
}

/// What `<name>` says for `settings`. Empty for a section that only holds
/// entries.
pub(super) fn section(settings: &Settings, name: &str) -> Attributes {
    let options = &settings.editor;
    match name {
        "editor" => editor(settings),
        "show" => vec![
            ("line-numbers", said(options.line_numbers)),
            ("whitespace", said(options.show_whitespace)),
            ("eol", said(options.show_eol)),
            ("control", said(options.show_control)),
            ("current-line", said(options.current_line)),
            ("changed-lines", said(options.changed_lines)),
        ],
        "files" => {
            let format = &settings.new_format;
            vec![
                (
                    "new-encoding",
                    said(match (format.encoding, format.bom) {
                        (Encoding::Utf8, false) => "utf-8",
                        (Encoding::Utf8, true) => "utf-8-bom",
                        (Encoding::Utf16Le, _) => "utf-16le",
                        (Encoding::Utf16Be, _) => "utf-16be",
                        (Encoding::Ansi, _) => "ansi",
                    }),
                ),
                (
                    "new-line-ending",
                    said(match format.line_ending {
                        LineEnding::CrLf => "crlf",
                        LineEnding::Lf => "lf",
                        LineEnding::Cr => "cr",
                    }),
                ),
                ("read-only-above", Some(size(settings.read_only_above))),
            ]
        }
        "tabs" => vec![
            ("pinned", said(settings.pinned.show.name())),
            ("pinned-width", Some(settings.pinned.width.name())),
            ("pinned-mark", said(settings.pinned.mark.name())),
            ("pinned-divider", said(settings.pinned.divider)),
        ],
        "recent" => vec![("files", said(settings.recent_files))],
        "clipboard" => {
            let list = &settings.clipboard;
            vec![
                ("internal", said(list.internal)),
                ("keep", said(list.keep)),
                ("entries", said(list.entries)),
                ("max-size", Some(size(list.max_size))),
                (
                    "system",
                    said(match list.system {
                        clipboard::System::Separate => "separate",
                        clipboard::System::Import => "import",
                        clipboard::System::Panel => "panel",
                    }),
                ),
            ]
        }
        "preview" => vec![
            (
                "renderer",
                said(match settings.renderer {
                    Renderer::Auto => "auto",
                    Renderer::Gdi => "gdi",
                    Renderer::DirectWrite => "directwrite",
                }),
            ),
            ("sync-scroll", said(settings.sync_scroll)),
        ],
        "session" => vec![
            ("restore", said(settings.restore_session)),
            ("compress", said(settings.compress_backups)),
        ],
        "window" => vec![(
            "open-in",
            said(if settings.new_window { "window" } else { "tab" }),
        )],
        "markdown" => vec![
            (
                "toolbar",
                said(match settings.toolbar {
                    Toolbar::Top => "top",
                    Toolbar::Bottom => "bottom",
                    Toolbar::Off => "false",
                }),
            ),
            ("continue-lists", said(options.continue_lists)),
            ("paste-link", said(options.paste_link)),
        ],
        _ => Vec::new(),
    }
}

/// A `<language>`.
pub(super) fn language(own: &LanguageFont) -> Attributes {
    vec![
        ("name", said(own.language.name())),
        ("font", own.font.clone()),
        ("font-size", own.size.and_then(said)),
        ("font-weight", own.weight.and_then(said)),
        ("line-height", own.line_height.and_then(said)),
        ("letter-spacing", own.letter_spacing.and_then(said)),
    ]
}

/// A `<key>`.
pub(super) fn key(entry: &KeyEntry<Command>) -> Attributes {
    vec![
        ("action", said(entry.action.name())),
        ("keys", Some(key_list_text(&entry.keys))),
    ]
}

/// An `<icon>`.
pub(super) fn icon(rule: &IconRule) -> Attributes {
    let mut language = None;
    let mut extensions = Vec::new();
    let mut name = None;
    for target in &rule.on {
        match target {
            Target::Language(own) => language = said(own.name()),
            Target::Extension(own) => extensions.push(own.as_str()),
            Target::Name(own) => name = said(own),
        }
    }
    vec![
        ("language", language),
        (
            "extension",
            (!extensions.is_empty()).then(|| extensions.join(" ")),
        ),
        ("name", name),
        ("symbol", rule.symbol.clone()),
        ("color", rule.color.clone()),
    ]
}
