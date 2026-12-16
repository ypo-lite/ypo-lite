//! The four simple screens: General, Markdown, Clipboard and Tabs. Each is a
//! function of the settings and a `Viewport`; every control reports an
//! [`Edit`], which `ConfigApp::update` applies.

use std::path::Path;

use windows_reactor::*;
use y_core::frame::{PINNED_PIXELS, PINNED_SHARE, PinnedMark, PinnedShow, PinnedWidth};
use y_editor::config::clipboard::{ENTRIES, System};
use y_editor::config::{RECENT_FILES_MAX, Renderer, Settings, Toolbar};
use y_text::encoding::{Encoding, LineEnding};
use ypo_ui::prelude::*;

use crate::edit::{Edit, NewEncoding, Size, Unit, WidthKind, split};
use crate::widgets::{choose, position, range, row, toggle};
use crate::{ConfigApp, Msg};

/// The largest number a size's box takes, in any unit.
const MOST_AMOUNT: f64 = 1_000_000.0;
/// The narrowest the number and the unit of a size are usable at.
const SIZE_FIELD: f64 = 140.0;

const OPEN_IN: &[(bool, &str)] = &[(false, "A tab"), (true, "A window of its own")];

const ENCODINGS: &[(NewEncoding, &str)] = &[
    ((Encoding::Utf8, false), "UTF-8"),
    ((Encoding::Utf8, true), "UTF-8 with its mark (BOM)"),
    ((Encoding::Utf16Le, true), "UTF-16, little endian"),
    ((Encoding::Utf16Be, true), "UTF-16, big endian"),
    ((Encoding::Ansi, false), "ANSI (the system's code page)"),
];

const BREAKS: &[(LineEnding, &str)] = &[
    (LineEnding::CrLf, "CRLF (Windows)"),
    (LineEnding::Lf, "LF (Unix)"),
    (LineEnding::Cr, "CR"),
];

const TOOLBARS: &[(Toolbar, &str)] = &[
    (Toolbar::Top, "Under the tabs"),
    (Toolbar::Bottom, "Over the status bar"),
    (Toolbar::Off, "Hidden"),
];

const RENDERERS: &[(Renderer, &str)] = &[
    (Renderer::Auto, "Automatic"),
    (Renderer::Gdi, "GDI"),
    (Renderer::DirectWrite, "DirectWrite"),
];

const SYSTEM_TEXT: &[(System, &str)] = &[
    (System::Separate, "Stays apart: paste-system pastes it"),
    (System::Import, "Becomes the newest entry"),
    (System::Panel, "Shows in the panel's own entry only"),
];

const SHOWS: &[(PinnedShow, &str)] = &[
    (PinnedShow::Name, "Icon and name"),
    (PinnedShow::Icon, "Icon only"),
];

const WIDTHS: &[(WidthKind, &str)] = &[
    (WidthKind::Share, "Part of a tab"),
    (WidthKind::Pixels, "Fixed"),
];

const MARKS: &[(PinnedMark, &str)] = &[
    (PinnedMark::Line, "Line"),
    (PinnedMark::Pin, "Pin"),
    (PinnedMark::Both, "Both"),
    (PinnedMark::None, "Nothing"),
];

/// A size as a number and its unit, side by side.
fn size(
    context: &ViewContext<ConfigApp>,
    bytes: u64,
    viewport: Viewport,
    make: fn(Size) -> Edit,
) -> View {
    let (amount, unit) = split(bytes);
    let typed = context.callback(move |value: Option<f64>| match value {
        Some(value) => Msg::Edit(make(Size::Amount(value.round().max(0.0) as u64))),
        None => Msg::Ignored,
    });
    let units = context.callback(move |index: Option<usize>| {
        match index.and_then(|index| Unit::ALL.get(index)) {
            Some((unit, _)) => Msg::Edit(make(Size::Unit(*unit))),
            None => Msg::Ignored,
        }
    });
    // WinUI clamps a value to the box's maximum and reports that as typed:
    // the maximum is never under what the file says.
    let most = MOST_AMOUNT.max(amount as f64);
    let unit_box = combo(
        Unit::ALL.map(|(_, label)| label),
        position(&Unit::ALL, unit),
        units,
    )
    // 0 has no unit: a choice would show and not be kept.
    .is_enabled(amount > 0);
    AutoGrid::new(SIZE_FIELD)
        .max_columns(2)
        .items([
            (
                "amount",
                View::from(number_box(Some(amount as f64), 0.0, most, typed)),
            ),
            ("unit", View::from(unit_box)),
        ])
        .build(viewport)
}

fn starting(settings: &Settings, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    Stack::vertical(space::M)
        .child(
            "restore",
            setting(
                "Reopen the last tabs",
                "The tabs come back at the next start, unsaved text included. Off: closing asks to save.",
                toggle(context, settings.restore_session, Edit::Restore),
                viewport,
            ),
        )
        .child(
            "compress",
            setting(
                "Compress backups",
                "The copies of unsaved text take less room on the disk.",
                toggle(context, settings.compress_backups, Edit::CompressBackups),
                viewport,
            ),
        )
        .child(
            "window",
            setting(
                "A second start opens in",
                "A window of its own keeps no session.",
                row(context, OPEN_IN, settings.new_window, Edit::NewWindow),
                viewport,
            ),
        )
        .child(
            "recent",
            setting_wide(
                "Recent files",
                "How many are listed. 0 keeps none and removes the list.",
                range(
                    context,
                    settings.recent_files,
                    (0, RECENT_FILES_MAX),
                    Edit::RecentFiles,
                ),
            ),
        )
        .into()
}

fn new_and_large(
    settings: &Settings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let format = settings.new_format;
    Stack::vertical(space::M)
        .child(
            "encoding",
            setting(
                "Encoding of a new document",
                "What Save writes it in.",
                choose(
                    context,
                    ENCODINGS,
                    (format.encoding, format.bom),
                    Edit::Encoding,
                ),
                viewport,
            ),
        )
        .child(
            "breaks",
            setting(
                "Line endings of a new document",
                "A file that exists keeps its own.",
                row(context, BREAKS, format.line_ending, Edit::Breaks),
                viewport,
            ),
        )
        .child(
            "read-only",
            setting_wide(
                "Open large files read-only",
                "A file above this size opens read-only. 0: none does.",
                size(
                    context,
                    settings.read_only_above,
                    viewport.inset(CARD_INSET),
                    Edit::ReadOnlyAbove,
                ),
            ),
        )
        .into()
}

pub fn general_view(
    settings: &Settings,
    path: &Path,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let file = setting(
        "Settings file",
        &path.display().to_string(),
        Stack::horizontal(space::S)
            .child(
                "folder",
                button(
                    "Open folder",
                    false,
                    path.parent().is_some_and(Path::is_dir),
                    context.callback(|()| Msg::OpenConfigFolder),
                ),
            )
            .child(
                "edit",
                button(
                    "Edit XML\u{2026}",
                    false,
                    path.is_file(),
                    context.callback(|()| Msg::EditConfigXml),
                ),
            ),
        viewport,
    );

    page(
        "General",
        "How Y-Dit starts, the recent files, new documents and large ones.",
        Stack::vertical(space::XL)
            .child(
                "start",
                section("Starting", starting(settings, viewport, context)),
            )
            .child(
                "files",
                section("Files", new_and_large(settings, viewport, context)),
            )
            .child("file", section("Settings file", file)),
    )
}

pub fn markdown_view(
    settings: &Settings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let writing = Stack::vertical(space::M)
        .child(
            "toolbar",
            setting(
                "Toolbar",
                "The buttons for headings, bold, lists and tables, in a Markdown document.",
                row(context, TOOLBARS, settings.toolbar, Edit::Toolbar),
                viewport,
            ),
        )
        .child(
            "lists",
            setting(
                "Continue lists and quotes",
                "Enter starts the next item.",
                toggle(context, settings.editor.continue_lists, Edit::ContinueLists),
                viewport,
            ),
        )
        .child(
            "link",
            setting(
                "Paste an address over words as a link",
                "The selected words become its text.",
                toggle(context, settings.editor.paste_link, Edit::PasteLink),
                viewport,
            ),
        );
    let preview = Stack::vertical(space::M)
        .child(
            "renderer",
            setting(
                "Renderer",
                "Automatic draws with GDI, and with DirectWrite the words that hold an emoji.",
                row(context, RENDERERS, settings.renderer, Edit::Renderer),
                viewport,
            ),
        )
        .child(
            "sync",
            setting(
                "Follow the text",
                "The preview scrolls with the editor.",
                toggle(context, settings.sync_scroll, Edit::SyncScroll),
                viewport,
            ),
        );
    page(
        "Markdown",
        "Writing Markdown, and its preview.",
        Stack::vertical(space::XL)
            .child("writing", section("Writing", writing))
            .child("preview", section("Preview", preview)),
    )
}

pub fn clipboard_view(
    settings: &Settings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let list = &settings.clipboard;
    let cards = Stack::vertical(space::M)
        .child(
            "internal",
            setting(
                "Start with Y-Dit's own clipboard",
                "Cut, copy and paste use its list instead of the system's.",
                toggle(context, list.internal, Edit::InternalClipboard),
                viewport,
            ),
        )
        .child(
            "keep",
            setting(
                "Keep the list between runs",
                "The list is written to disk and read at the next start. It may hold passwords.",
                toggle(context, list.keep, Edit::KeepClipboard),
                viewport,
            ),
        )
        .child(
            "entries",
            setting_wide(
                "Entries",
                "How many the list holds.",
                range(
                    context,
                    list.entries,
                    (*ENTRIES.start(), *ENTRIES.end()),
                    Edit::Entries,
                ),
            ),
        )
        .child(
            "max-size",
            setting_wide(
                "Largest size",
                "What all the entries may take together.",
                size(
                    context,
                    list.max_size,
                    viewport.inset(CARD_INSET),
                    Edit::MaxSize,
                ),
            ),
        )
        .child(
            "system",
            setting(
                "Text copied in another program",
                "What Y-Dit's list does with it.",
                choose(context, SYSTEM_TEXT, list.system, Edit::SystemText),
                viewport,
            ),
        );
    page("Clipboard", "Y-Dit's own list of what was copied.", cards)
}

pub fn tabs_view(
    settings: &Settings,
    icons: View,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let pinned = &settings.pinned;
    let (value, range_of) = match pinned.width {
        PinnedWidth::Share(percent) => (percent, PINNED_SHARE),
        PinnedWidth::Pixels(pixels) => (pixels, PINNED_PIXELS),
    };
    let width = Stack::vertical(space::S)
        .child(
            "kind",
            row(
                context,
                WIDTHS,
                WidthKind::of(pinned.width),
                Edit::PinnedKind,
            ),
        )
        // A control of its own for each kind: moving one slider to another
        // range would clamp the value on the way, and report it.
        .child(
            match WidthKind::of(pinned.width) {
                WidthKind::Share => "share",
                WidthKind::Pixels => "pixels",
            },
            range(
                context,
                usize::from(value),
                (*range_of.start(), *range_of.end()),
                Edit::PinnedSize,
            ),
        );
    let cards = Stack::vertical(space::M)
        .child(
            "shows",
            setting(
                "A pinned tab shows",
                "Pinned tabs are first, and not closed until unpinned.",
                row(context, SHOWS, pinned.show, Edit::PinnedShow),
                viewport,
            ),
        )
        .child(
            "width",
            setting_wide(
                "Width",
                "A percentage of another tab's width, shrinking with it, or a fixed number of pixels. A tab showing \
                 its icon only keeps the icon's size with a percentage.",
                width,
            ),
        )
        .child(
            "mark",
            setting(
                "Told apart by",
                "A line of the accent colour round its top, a pin after its name, both or nothing. A tab showing its \
                 icon only has no room for a pin.",
                row(context, MARKS, pinned.mark, Edit::PinnedMark),
                viewport,
            ),
        )
        .child(
            "divider",
            setting(
                "Line after the pinned tabs",
                "Sets them apart from the others.",
                toggle(context, pinned.divider, Edit::PinnedDivider),
                viewport,
            ),
        );
    page(
        "Tabs",
        "Pinned tabs, and the icons of tabs.",
        Stack::vertical(space::XL)
            .child("pinned", section("Pinned tabs", cards))
            .child("icons", section("Tab icons", icons)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_the_settings_start_with_has_its_option() {
        let settings = Settings::default();
        let format = settings.new_format;
        assert!(position(ENCODINGS, (format.encoding, format.bom)).is_some());
        assert!(position(BREAKS, format.line_ending).is_some());
        assert!(position(TOOLBARS, settings.toolbar).is_some());
        assert!(position(RENDERERS, settings.renderer).is_some());
        assert!(position(SYSTEM_TEXT, settings.clipboard.system).is_some());
        assert!(position(SHOWS, settings.pinned.show).is_some());
        assert!(position(MARKS, settings.pinned.mark).is_some());
    }
}
