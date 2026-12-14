//! The editor's commands that have a name, a row each.

use y_text::encoding::{Encoding, LineEnding};
use y_textedit::{BinaryView, CellEdit, Language, Markup};

use super::{Command, markdown};

/// One of the editor's commands: all that is said of it but its keys, its
/// glyph in the menus and what runs it.
pub(crate) struct Listed {
    pub(crate) command: Command,
    /// What `<keys>` writes.
    pub(super) name: &'static str,
    /// The group it is listed under, and what it is called there.
    pub(super) group: &'static str,
    pub(super) label: &'static str,
    /// It acts on the text of the tab.
    pub(super) needs_text: bool,
}

impl Listed {
    const fn without_text(mut self) -> Self {
        self.needs_text = false;
        self
    }
}

const fn row(
    command: Command,
    name: &'static str,
    group: &'static str,
    label: &'static str,
) -> Listed {
    Listed {
        command,
        name,
        group,
        label,
        needs_text: true,
    }
}

/// A language is called what it calls itself.
const fn language(called: &'static str, name: &'static str) -> Listed {
    let command = Command::Language(Language::named(called));
    row(command, name, "Language", called)
}

/// Every command that has a name, in the order of their codes.
pub(crate) const COMMANDS: &[Listed] = &[
    row(Command::New, "new", "File", "New tab").without_text(),
    row(Command::Open, "open", "File", "Open\u{2026}").without_text(),
    row(Command::Save, "save", "File", "Save"),
    row(Command::SaveAs, "save-as", "File", "Save As\u{2026}"),
    row(Command::Reload, "reload", "File", "Reload"),
    row(Command::ReadOnly, "read-only", "File", "Read-only"),
    row(Command::Follow, "follow", "File", "Follow end of file"),
    row(Command::CloseTab, "close-tab", "File", "Close tab").without_text(),
    row(Command::CloseOthers, "close-others", "Tabs", "Close others").without_text(),
    row(
        Command::CloseRight,
        "close-right",
        "Tabs",
        "Close to the right",
    )
    .without_text(),
    row(Command::CloseAll, "close-all", "Tabs", "Close all").without_text(),
    row(Command::PinTab, "pin-tab", "Tabs", "Pin or unpin tab").without_text(),
    row(
        Command::ReopenTab,
        "reopen-tab",
        "Tabs",
        "Reopen closed tab",
    )
    .without_text(),
    row(Command::CopyPath, "copy-path", "File", "Copy path"),
    row(Command::CopyName, "copy-name", "File", "Copy file name"),
    row(
        Command::ShowInExplorer,
        "show-in-explorer",
        "File",
        "Show in Explorer",
    ),
    row(
        Command::MoveToWindow,
        "move-to-window",
        "Tabs",
        "Move to new window",
    ),
    row(Command::NextTab, "next-tab", "Tabs", "Next tab").without_text(),
    row(Command::PreviousTab, "previous-tab", "Tabs", "Previous tab").without_text(),
    row(Command::Find, "find", "Search", "Find\u{2026}"),
    row(Command::Replace, "replace", "Search", "Replace\u{2026}"),
    row(Command::FindNext, "find-next", "Search", "Find next"),
    row(
        Command::FindPrevious,
        "find-previous",
        "Search",
        "Find previous",
    ),
    row(
        Command::GoToLine,
        "go-to-line",
        "Search",
        "Go to line or offset\u{2026}",
    ),
    row(
        Command::Preview,
        "preview",
        "View",
        "Markdown preview beside",
    ),
    row(
        Command::PreviewOnly,
        "preview-only",
        "View",
        "Markdown preview alone",
    ),
    row(
        Command::ShowAs(BinaryView::Hex),
        "hex-view",
        "View",
        "Hex view",
    ),
    row(
        Command::ShowAs(BinaryView::Binary),
        "binary-view",
        "View",
        "Binary view",
    ),
    row(
        Command::ShowAs(BinaryView::Plain),
        "plain-view",
        "View",
        "Plain view",
    ),
    row(Command::NextView, "next-view", "View", "Next binary view"),
    row(
        Command::ClipboardPanel,
        "clipboard-panel",
        "Edit",
        "Internal clipboard",
    ),
    row(
        Command::PasteSystem,
        "paste-system",
        "Edit",
        "Paste from Windows",
    ),
    row(Command::LineNumbers, "line-numbers", "View", "Line numbers").without_text(),
    row(Command::WordWrap, "word-wrap", "View", "Word wrap").without_text(),
    row(
        Command::SpecialCharacters,
        "special-characters",
        "View",
        "Special characters",
    )
    .without_text(),
    row(Command::ZoomIn, "zoom-in", "View", "Zoom in").without_text(),
    row(Command::ZoomOut, "zoom-out", "View", "Zoom out").without_text(),
    row(Command::ZoomReset, "zoom-reset", "View", "Reset zoom").without_text(),
    row(Command::Zoom(50), "zoom-50", "View", "Zoom 50%").without_text(),
    row(Command::Zoom(75), "zoom-75", "View", "Zoom 75%").without_text(),
    row(Command::Zoom(125), "zoom-125", "View", "Zoom 125%").without_text(),
    row(Command::Zoom(150), "zoom-150", "View", "Zoom 150%").without_text(),
    row(Command::Zoom(200), "zoom-200", "View", "Zoom 200%").without_text(),
    row(Command::Settings, "settings", "Application", "Settings").without_text(),
    row(
        Command::SettingsFile,
        "settings-file",
        "Application",
        "Edit settings file",
    )
    .without_text(),
    row(Command::Menu, "menu", "Application", "Menu").without_text(),
    row(
        Command::Palette,
        "command-palette",
        "Application",
        "Command palette\u{2026}",
    )
    .without_text(),
    row(Command::Exit, "exit", "Application", "Exit").without_text(),
    row(
        Command::Edit(y_textedit::Command::Undo),
        "undo",
        "Edit",
        "Undo",
    ),
    row(
        Command::Edit(y_textedit::Command::Redo),
        "redo",
        "Edit",
        "Redo",
    ),
    row(
        Command::Edit(y_textedit::Command::Cut),
        "cut",
        "Edit",
        "Cut",
    ),
    row(
        Command::Edit(y_textedit::Command::Copy),
        "copy",
        "Edit",
        "Copy",
    ),
    row(
        Command::Edit(y_textedit::Command::Paste),
        "paste",
        "Edit",
        "Paste",
    ),
    row(
        Command::Edit(y_textedit::Command::SelectAll),
        "select-all",
        "Edit",
        "Select all",
    ),
    row(
        Command::Edit(y_textedit::Command::Duplicate),
        "duplicate",
        "Edit",
        "Duplicate",
    ),
    row(
        Command::Edit(y_textedit::Command::SelectNext),
        "select-next",
        "Edit",
        "Select next occurrence",
    ),
    row(
        Command::Edit(y_textedit::Command::MoveLinesUp),
        "move-lines-up",
        "Lines",
        "Move up",
    ),
    row(
        Command::Edit(y_textedit::Command::MoveLinesDown),
        "move-lines-down",
        "Lines",
        "Move down",
    ),
    row(
        Command::Edit(y_textedit::Command::DeleteLines),
        "delete-lines",
        "Lines",
        "Delete",
    ),
    row(
        Command::Edit(y_textedit::Command::JoinLines),
        "join-lines",
        "Lines",
        "Join",
    ),
    row(
        Command::Edit(y_textedit::Command::ToggleComment),
        "toggle-comment",
        "Lines",
        "Toggle comment",
    ),
    row(
        Command::Edit(y_textedit::Command::SortLines),
        "sort-lines",
        "Lines",
        "Sort",
    ),
    row(
        Command::Edit(y_textedit::Command::RemoveDuplicateLines),
        "remove-duplicate-lines",
        "Lines",
        "Remove duplicates",
    ),
    row(
        Command::Edit(y_textedit::Command::TrimSpaces),
        "trim-spaces",
        "Lines",
        "Trim trailing spaces",
    ),
    row(
        Command::Edit(y_textedit::Command::TabsToSpaces),
        "tabs-to-spaces",
        "Convert",
        "Tabs to spaces",
    ),
    row(
        Command::Edit(y_textedit::Command::SpacesToTabs),
        "spaces-to-tabs",
        "Convert",
        "Indent spaces to tabs",
    ),
    row(
        Command::Edit(y_textedit::Command::UpperCase),
        "upper-case",
        "Convert",
        "UPPER CASE",
    ),
    row(
        Command::Edit(y_textedit::Command::LowerCase),
        "lower-case",
        "Convert",
        "lower case",
    ),
    #[cfg(feature = "bookmarks")]
    row(
        Command::Edit(y_textedit::Command::ToggleBookmark),
        "bookmark-toggle",
        "Bookmarks",
        "Toggle",
    ),
    #[cfg(feature = "bookmarks")]
    row(
        Command::Edit(y_textedit::Command::NextBookmark),
        "bookmark-next",
        "Bookmarks",
        "Next",
    ),
    #[cfg(feature = "bookmarks")]
    row(
        Command::Edit(y_textedit::Command::PreviousBookmark),
        "bookmark-previous",
        "Bookmarks",
        "Previous",
    ),
    #[cfg(feature = "bookmarks")]
    row(
        Command::Edit(y_textedit::Command::ClearBookmarks),
        "bookmark-clear",
        "Bookmarks",
        "Clear all",
    ),
    #[cfg(feature = "bookmarks")]
    row(
        Command::Bookmarks,
        "bookmark-list",
        "Bookmarks",
        "List\u{2026}",
    ),
    row(
        Command::SessionSave,
        "session-save",
        "Sessions",
        "Save as\u{2026}",
    )
    .without_text(),
    row(
        Command::SessionLoad,
        "session-load",
        "Sessions",
        "Load\u{2026}",
    )
    .without_text(),
    row(
        Command::Recent,
        "recent-files",
        "File",
        "Open recent\u{2026}",
    )
    .without_text(),
    row(
        Command::ClearRecent,
        "clear-recent",
        "File",
        "Clear recent files",
    )
    .without_text(),
    row(
        Command::SessionRename,
        "session-rename",
        "Sessions",
        "Rename\u{2026}",
    )
    .without_text(),
    row(
        Command::SessionDelete,
        "session-delete",
        "Sessions",
        "Delete\u{2026}",
    )
    .without_text(),
    row(
        Command::Reopen(Encoding::Utf8),
        "reopen-utf-8",
        "Reopen with encoding",
        "UTF-8",
    ),
    row(
        Command::Reopen(Encoding::Utf16Le),
        "reopen-utf-16-le",
        "Reopen with encoding",
        "UTF-16 LE",
    ),
    row(
        Command::Reopen(Encoding::Utf16Be),
        "reopen-utf-16-be",
        "Reopen with encoding",
        "UTF-16 BE",
    ),
    row(
        Command::Reopen(Encoding::Ansi),
        "reopen-ansi",
        "Reopen with encoding",
        "ANSI",
    ),
    row(
        Command::Encode(Encoding::Utf8, false),
        "encoding-utf-8",
        "Change encoding",
        "UTF-8",
    ),
    row(
        Command::Encode(Encoding::Utf8, true),
        "encoding-utf-8-bom",
        "Change encoding",
        "UTF-8 BOM",
    ),
    row(
        Command::Encode(Encoding::Utf16Le, true),
        "encoding-utf-16-le",
        "Change encoding",
        "UTF-16 LE BOM",
    ),
    row(
        Command::Encode(Encoding::Utf16Be, true),
        "encoding-utf-16-be",
        "Change encoding",
        "UTF-16 BE BOM",
    ),
    row(
        Command::Encode(Encoding::Ansi, false),
        "encoding-ansi",
        "Change encoding",
        "ANSI",
    ),
    row(
        Command::Breaks(LineEnding::CrLf),
        "line-ending-crlf",
        "Line endings",
        "CRLF (Windows)",
    ),
    row(
        Command::Breaks(LineEnding::Lf),
        "line-ending-lf",
        "Line endings",
        "LF (Unix)",
    ),
    row(
        Command::Breaks(LineEnding::Cr),
        "line-ending-cr",
        "Line endings",
        "CR (old Mac)",
    ),
    language("Plain text", "language-plain"),
    language("Markdown", "language-markdown"),
    language("C", "language-c"),
    language("C#", "language-csharp"),
    language("C++", "language-cpp"),
    language("Go", "language-go"),
    language("Java", "language-java"),
    language("JavaScript", "language-javascript"),
    language("JSON", "language-json"),
    language("Kotlin", "language-kotlin"),
    language("PHP", "language-php"),
    language("Python", "language-python"),
    language("Rust", "language-rust"),
    language("Swift", "language-swift"),
    language("TOML", "language-toml"),
    language("TypeScript", "language-typescript"),
    language("XML", "language-xml"),
    language("HTML", "language-html"),
    language("CSS", "language-css"),
    language("PowerShell", "language-powershell"),
    language("Shell", "language-shell"),
    language("Batch", "language-batch"),
    language("SQL", "language-sql"),
    language("YAML", "language-yaml"),
    language("INI", "language-ini"),
    row(
        Command::IndentSpaces(false),
        "indent-tabs",
        "Indentation",
        "Tabs",
    ),
    row(
        Command::IndentSpaces(true),
        "indent-spaces",
        "Indentation",
        "Spaces",
    ),
    row(
        Command::TabWidth(2),
        "tab-width-2",
        "Indentation",
        "Width 2",
    ),
    row(
        Command::TabWidth(4),
        "tab-width-4",
        "Indentation",
        "Width 4",
    ),
    row(
        Command::TabWidth(8),
        "tab-width-8",
        "Indentation",
        "Width 8",
    ),
    row(markdown(Markup::Bold), "bold", "Markdown", "Bold"),
    row(markdown(Markup::Italic), "italic", "Markdown", "Italic"),
    row(
        markdown(Markup::Strike),
        "strikethrough",
        "Markdown",
        "Strikethrough",
    ),
    row(markdown(Markup::Code), "code", "Markdown", "Code"),
    row(markdown(Markup::Link), "link", "Markdown", "Link"),
    row(
        markdown(Markup::Image),
        "image",
        "Markdown",
        "Image\u{2026}",
    ),
    row(
        markdown(Markup::Heading(1)),
        "heading-1",
        "Markdown",
        "Heading 1",
    ),
    row(
        markdown(Markup::Heading(2)),
        "heading-2",
        "Markdown",
        "Heading 2",
    ),
    row(
        markdown(Markup::Heading(3)),
        "heading-3",
        "Markdown",
        "Heading 3",
    ),
    row(
        markdown(Markup::Heading(4)),
        "heading-4",
        "Markdown",
        "Heading 4",
    ),
    row(
        markdown(Markup::Heading(5)),
        "heading-5",
        "Markdown",
        "Heading 5",
    ),
    row(
        markdown(Markup::Heading(6)),
        "heading-6",
        "Markdown",
        "Heading 6",
    ),
    row(
        markdown(Markup::Heading(0)),
        "paragraph",
        "Markdown",
        "Plain text",
    ),
    row(
        markdown(Markup::List),
        "bullet-list",
        "Markdown",
        "Bulleted list",
    ),
    row(
        markdown(Markup::Numbered),
        "numbered-list",
        "Markdown",
        "Numbered list",
    ),
    row(markdown(Markup::Task), "task-list", "Markdown", "Task list"),
    row(markdown(Markup::Quote), "quote", "Markdown", "Quote"),
    row(
        markdown(Markup::Table),
        "table",
        "Markdown",
        "Table\u{2026}",
    ),
    row(
        markdown(Markup::AlignTable),
        "align-table",
        "Markdown",
        "Align table",
    ),
    row(
        markdown(Markup::Cells(CellEdit::RowAbove)),
        "table-row-above",
        "Markdown",
        "Insert row above",
    ),
    row(
        markdown(Markup::Cells(CellEdit::RowBelow)),
        "table-row-below",
        "Markdown",
        "Insert row below",
    ),
    row(
        markdown(Markup::Cells(CellEdit::RowDelete)),
        "table-row-delete",
        "Markdown",
        "Delete row",
    ),
    row(
        markdown(Markup::Cells(CellEdit::RowUp)),
        "table-row-up",
        "Markdown",
        "Move row up",
    ),
    row(
        markdown(Markup::Cells(CellEdit::RowDown)),
        "table-row-down",
        "Markdown",
        "Move row down",
    ),
    row(
        markdown(Markup::Cells(CellEdit::ColumnLeft)),
        "table-column-left",
        "Markdown",
        "Insert column left",
    ),
    row(
        markdown(Markup::Cells(CellEdit::ColumnRight)),
        "table-column-right",
        "Markdown",
        "Insert column right",
    ),
    row(
        markdown(Markup::Cells(CellEdit::ColumnDelete)),
        "table-column-delete",
        "Markdown",
        "Delete column",
    ),
    row(
        markdown(Markup::Cells(CellEdit::ColumnMoveLeft)),
        "table-column-move-left",
        "Markdown",
        "Move column left",
    ),
    row(
        markdown(Markup::Cells(CellEdit::ColumnMoveRight)),
        "table-column-move-right",
        "Markdown",
        "Move column right",
    ),
];
