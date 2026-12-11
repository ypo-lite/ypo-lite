//! What the keys can ask for, by the names `<keys>` writes, with their keys
//! unless the settings say otherwise.

#[cfg(feature = "bookmarks")]
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F2;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ADD, VK_DIVIDE, VK_DOWN, VK_F3, VK_F5, VK_F10, VK_NUMPAD0, VK_OEM_2, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PLUS,
    VK_SUBTRACT, VK_TAB, VK_UP,
};
use y_core::keys::{Clash, KeyEntry, KeyTable, Keys};
use y_editor::{CellEdit, Language, Markup, BinaryView};
use y_text::encoding::{Encoding, LineEnding};

/// The codes of [`Command::Jump`] start here, over those of the names.
const JUMP_CODES: usize = 0x1_0000;

/// The codes of [`Command::SessionPick`], and the place that means the name
/// typed.
const SESSION_CODES: usize = 0x200_0000;

/// The codes of [`Command::RecentPick`], over every other.
const RECENT_CODES: usize = 0x300_0000;
pub const TYPED_NAME: u32 = 0xFFFF;

/// What a command of the bookmarks does to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkStep {
    /// Sets or takes away: they are to be written down.
    Marked,
    /// Goes to one.
    Moved,
}

/// Which of the two `editing` is, if it is of the bookmarks.
pub fn bookmark_step(editing: y_editor::Command) -> Option<BookmarkStep> {
    use y_editor::Command as Editing;
    match editing {
        Editing::ToggleBookmark | Editing::ClearBookmarks => Some(BookmarkStep::Marked),
        Editing::NextBookmark | Editing::PreviousBookmark => Some(BookmarkStep::Moved),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    /// Reads the file again.
    Reload,
    /// Refuses the edits, or takes them again.
    ReadOnly,
    /// Shows what another program adds to the file.
    Follow,
    CloseTab,
    /// The unpinned tabs: all but one, those after one, all.
    CloseOthers,
    CloseRight,
    CloseAll,
    /// Pins the tab, or unpins it.
    PinTab,
    /// Opens the file closed last.
    ReopenTab,
    CopyPath,
    CopyName,
    ShowInExplorer,
    NextTab,
    PreviousTab,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    GoToLine,
    /// The list of the document's bookmarks, to jump to one.
    Bookmarks,
    /// The bookmark chosen in that list, by its place (no name, no key).
    Jump(u32),
    /// Saves the open files as a named session, loads one, renames, deletes.
    SessionSave,
    SessionLoad,
    SessionRename,
    SessionDelete,
    /// The session chosen on that card, by its place (no name, no key).
    SessionPick(u32),
    /// The recent files, on a card.
    Recent,
    /// The file chosen among them, by its place (no name, no key).
    RecentPick(u32),
    ClearRecent,
    /// Edit, split, preview, and round again.
    /// The preview beside the text.
    Preview,
    PreviewOnly,
    /// The internal clipboard on, its list at the right; or off.
    ClipboardPanel,
    /// Windows' clipboard pasted, whichever one is in use.
    PasteSystem,
    /// A binary file looked at so.
    ShowAs(BinaryView),
    /// And the next way, round the three.
    NextView,
    /// Shows or hides the numbers of the lines.
    LineNumbers,
    /// Wraps long lines, or lets them run off the window.
    WordWrap,
    /// Shows or hides spaces, line breaks and control characters.
    SpecialCharacters,
    /// The text at this percentage of the settings' size.
    Zoom(u32),
    /// Larger text, smaller, and the settings' size again.
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// Opens `y-dit.xml`.
    Settings,
    /// The menu of the title bar's button.
    Menu,
    /// The list of every command, to type the name of one.
    Palette,
    Exit,
    /// Reads the file again in this encoding.
    Reopen(Encoding),
    /// The encoding, and whether with a byte-order mark, of the next save.
    Encode(Encoding, bool),
    /// The line ending of the next save.
    Breaks(LineEnding),
    /// What the document is written in.
    Language(Language),
    /// Tab writes spaces, or a tab, in this document.
    IndentSpaces(bool),
    /// The cells a tab takes in this document.
    TabWidth(usize),
    /// One of the editor's own.
    Edit(y_editor::Command),
}

/// A Markdown helper, as the editor runs it.
pub const fn markdown(markup: Markup) -> Command {
    Command::Edit(y_editor::Command::Markdown(markup))
}

/// Every command and its name.
pub const NAMES: &[(Command, &str)] = &[
    (Command::New, "new"),
    (Command::Open, "open"),
    (Command::Save, "save"),
    (Command::SaveAs, "save-as"),
    (Command::Reload, "reload"),
    (Command::ReadOnly, "read-only"),
    (Command::Follow, "follow"),
    (Command::CloseTab, "close-tab"),
    (Command::CloseOthers, "close-others"),
    (Command::CloseRight, "close-right"),
    (Command::CloseAll, "close-all"),
    (Command::PinTab, "pin-tab"),
    (Command::ReopenTab, "reopen-tab"),
    (Command::CopyPath, "copy-path"),
    (Command::CopyName, "copy-name"),
    (Command::ShowInExplorer, "show-in-explorer"),
    (Command::NextTab, "next-tab"),
    (Command::PreviousTab, "previous-tab"),
    (Command::Find, "find"),
    (Command::Replace, "replace"),
    (Command::FindNext, "find-next"),
    (Command::FindPrevious, "find-previous"),
    (Command::GoToLine, "go-to-line"),
    (Command::Preview, "preview"),
    (Command::PreviewOnly, "preview-only"),
    (Command::ShowAs(BinaryView::Hex), "hex-view"),
    (Command::ShowAs(BinaryView::Binary), "binary-view"),
    (Command::ShowAs(BinaryView::Plain), "plain-view"),
    (Command::NextView, "next-view"),
    (Command::ClipboardPanel, "clipboard-panel"),
    (Command::PasteSystem, "paste-system"),
    (Command::LineNumbers, "line-numbers"),
    (Command::WordWrap, "word-wrap"),
    (Command::SpecialCharacters, "special-characters"),
    (Command::ZoomIn, "zoom-in"),
    (Command::ZoomOut, "zoom-out"),
    (Command::ZoomReset, "zoom-reset"),
    (Command::Zoom(50), "zoom-50"),
    (Command::Zoom(75), "zoom-75"),
    (Command::Zoom(125), "zoom-125"),
    (Command::Zoom(150), "zoom-150"),
    (Command::Zoom(200), "zoom-200"),
    (Command::Settings, "settings"),
    (Command::Menu, "menu"),
    (Command::Palette, "command-palette"),
    (Command::Exit, "exit"),
    (Command::Edit(y_editor::Command::Undo), "undo"),
    (Command::Edit(y_editor::Command::Redo), "redo"),
    (Command::Edit(y_editor::Command::Cut), "cut"),
    (Command::Edit(y_editor::Command::Copy), "copy"),
    (Command::Edit(y_editor::Command::Paste), "paste"),
    (Command::Edit(y_editor::Command::SelectAll), "select-all"),
    (Command::Edit(y_editor::Command::Duplicate), "duplicate"),
    (Command::Edit(y_editor::Command::SelectNext), "select-next"),
    (Command::Edit(y_editor::Command::MoveLinesUp), "move-lines-up"),
    (Command::Edit(y_editor::Command::MoveLinesDown), "move-lines-down"),
    (Command::Edit(y_editor::Command::DeleteLines), "delete-lines"),
    (Command::Edit(y_editor::Command::JoinLines), "join-lines"),
    (Command::Edit(y_editor::Command::ToggleComment), "toggle-comment"),
    (Command::Edit(y_editor::Command::SortLines), "sort-lines"),
    (Command::Edit(y_editor::Command::RemoveDuplicateLines), "remove-duplicate-lines"),
    (Command::Edit(y_editor::Command::TrimSpaces), "trim-spaces"),
    (Command::Edit(y_editor::Command::TabsToSpaces), "tabs-to-spaces"),
    (Command::Edit(y_editor::Command::SpacesToTabs), "spaces-to-tabs"),
    (Command::Edit(y_editor::Command::UpperCase), "upper-case"),
    (Command::Edit(y_editor::Command::LowerCase), "lower-case"),
    #[cfg(feature = "bookmarks")]
    (Command::Edit(y_editor::Command::ToggleBookmark), "bookmark-toggle"),
    #[cfg(feature = "bookmarks")]
    (Command::Edit(y_editor::Command::NextBookmark), "bookmark-next"),
    #[cfg(feature = "bookmarks")]
    (Command::Edit(y_editor::Command::PreviousBookmark), "bookmark-previous"),
    #[cfg(feature = "bookmarks")]
    (Command::Edit(y_editor::Command::ClearBookmarks), "bookmark-clear"),
    #[cfg(feature = "bookmarks")]
    (Command::Bookmarks, "bookmark-list"),
    (Command::SessionSave, "session-save"),
    (Command::SessionLoad, "session-load"),
    (Command::Recent, "recent-files"),
    (Command::ClearRecent, "clear-recent"),
    (Command::SessionRename, "session-rename"),
    (Command::SessionDelete, "session-delete"),
    (Command::Reopen(Encoding::Utf8), "reopen-utf-8"),
    (Command::Reopen(Encoding::Utf16Le), "reopen-utf-16-le"),
    (Command::Reopen(Encoding::Utf16Be), "reopen-utf-16-be"),
    (Command::Reopen(Encoding::Ansi), "reopen-ansi"),
    (Command::Encode(Encoding::Utf8, false), "encoding-utf-8"),
    (Command::Encode(Encoding::Utf8, true), "encoding-utf-8-bom"),
    (Command::Encode(Encoding::Utf16Le, true), "encoding-utf-16-le"),
    (Command::Encode(Encoding::Utf16Be, true), "encoding-utf-16-be"),
    (Command::Encode(Encoding::Ansi, false), "encoding-ansi"),
    (Command::Breaks(LineEnding::CrLf), "line-ending-crlf"),
    (Command::Breaks(LineEnding::Lf), "line-ending-lf"),
    (Command::Breaks(LineEnding::Cr), "line-ending-cr"),
    (Command::Language(Language::named("Plain text")), "language-plain"),
    (Command::Language(Language::named("Markdown")), "language-markdown"),
    (Command::Language(Language::named("C")), "language-c"),
    (Command::Language(Language::named("C#")), "language-csharp"),
    (Command::Language(Language::named("C++")), "language-cpp"),
    (Command::Language(Language::named("Go")), "language-go"),
    (Command::Language(Language::named("Java")), "language-java"),
    (Command::Language(Language::named("JavaScript")), "language-javascript"),
    (Command::Language(Language::named("JSON")), "language-json"),
    (Command::Language(Language::named("Kotlin")), "language-kotlin"),
    (Command::Language(Language::named("PHP")), "language-php"),
    (Command::Language(Language::named("Python")), "language-python"),
    (Command::Language(Language::named("Rust")), "language-rust"),
    (Command::Language(Language::named("Swift")), "language-swift"),
    (Command::Language(Language::named("TOML")), "language-toml"),
    (Command::Language(Language::named("TypeScript")), "language-typescript"),
    (Command::Language(Language::named("XML")), "language-xml"),
    (Command::Language(Language::named("HTML")), "language-html"),
    (Command::Language(Language::named("CSS")), "language-css"),
    (Command::Language(Language::named("PowerShell")), "language-powershell"),
    (Command::Language(Language::named("Shell")), "language-shell"),
    (Command::Language(Language::named("Batch")), "language-batch"),
    (Command::Language(Language::named("SQL")), "language-sql"),
    (Command::Language(Language::named("YAML")), "language-yaml"),
    (Command::Language(Language::named("INI")), "language-ini"),
    (Command::IndentSpaces(false), "indent-tabs"),
    (Command::IndentSpaces(true), "indent-spaces"),
    (Command::TabWidth(2), "tab-width-2"),
    (Command::TabWidth(4), "tab-width-4"),
    (Command::TabWidth(8), "tab-width-8"),
    (markdown(Markup::Bold), "bold"),
    (markdown(Markup::Italic), "italic"),
    (markdown(Markup::Strike), "strikethrough"),
    (markdown(Markup::Code), "code"),
    (markdown(Markup::Link), "link"),
    (markdown(Markup::Image), "image"),
    (markdown(Markup::Heading(1)), "heading-1"),
    (markdown(Markup::Heading(2)), "heading-2"),
    (markdown(Markup::Heading(3)), "heading-3"),
    (markdown(Markup::Heading(4)), "heading-4"),
    (markdown(Markup::Heading(5)), "heading-5"),
    (markdown(Markup::Heading(6)), "heading-6"),
    (markdown(Markup::Heading(0)), "paragraph"),
    (markdown(Markup::List), "bullet-list"),
    (markdown(Markup::Numbered), "numbered-list"),
    (markdown(Markup::Task), "task-list"),
    (markdown(Markup::Quote), "quote"),
    (markdown(Markup::Table), "table"),
    (markdown(Markup::AlignTable), "align-table"),
    (markdown(Markup::Cells(CellEdit::RowAbove)), "table-row-above"),
    (markdown(Markup::Cells(CellEdit::RowBelow)), "table-row-below"),
    (markdown(Markup::Cells(CellEdit::RowDelete)), "table-row-delete"),
    (markdown(Markup::Cells(CellEdit::RowUp)), "table-row-up"),
    (markdown(Markup::Cells(CellEdit::RowDown)), "table-row-down"),
    (markdown(Markup::Cells(CellEdit::ColumnLeft)), "table-column-left"),
    (markdown(Markup::Cells(CellEdit::ColumnRight)), "table-column-right"),
    (markdown(Markup::Cells(CellEdit::ColumnDelete)), "table-column-delete"),
    (markdown(Markup::Cells(CellEdit::ColumnMoveLeft)), "table-column-move-left"),
    (markdown(Markup::Cells(CellEdit::ColumnMoveRight)), "table-column-move-right"),
];

impl Command {
    pub fn from_name(name: &str) -> Option<Self> {
        NAMES
            .iter()
            .find(|(_, n)| *n == name)
            .map(|&(command, _)| command)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(command, _)| *command == self)
            .map_or("", |&(_, name)| name)
    }

    /// A number for it, never 0, to send it in a message.
    pub fn code(self) -> usize {
        if let Command::RecentPick(n) = self {
            return RECENT_CODES + n as usize;
        }
        if let Command::SessionPick(n) = self {
            return SESSION_CODES + n as usize;
        }
        if let Command::Jump(n) = self {
            return JUMP_CODES + n as usize;
        }
        NAMES
            .iter()
            .position(|(command, _)| *command == self)
            .map_or(0, |place| place + 1)
    }

    /// The command of a [`Command::code`].
    pub fn from_code(code: usize) -> Option<Self> {
        if let Some(n) = code.checked_sub(RECENT_CODES) {
            return u32::try_from(n).ok().map(Command::RecentPick);
        }
        if let Some(n) = code.checked_sub(SESSION_CODES) {
            return u32::try_from(n).ok().map(Command::SessionPick);
        }
        if let Some(n) = code.checked_sub(JUMP_CODES) {
            return u32::try_from(n).ok().map(Command::Jump);
        }
        NAMES.get(code.checked_sub(1)?).map(|&(command, _)| command)
    }

    /// The group it is listed under, and what it is called there: the words
    /// of the menus and of the palette.
    pub fn title(self) -> (&'static str, &'static str) {
        use y_editor::Command as Editing;
        match self {
            Command::New => ("File", "New tab"),
            Command::Open => ("File", "Open\u{2026}"),
            Command::Save => ("File", "Save"),
            Command::SaveAs => ("File", "Save As\u{2026}"),
            Command::Reload => ("File", "Reload"),
            Command::ReadOnly => ("File", "Read-only"),
            Command::Follow => ("File", "Follow end of file"),
            Command::CloseTab => ("File", "Close tab"),
            Command::CloseOthers => ("Tabs", "Close others"),
            Command::CloseRight => ("Tabs", "Close to the right"),
            Command::CloseAll => ("Tabs", "Close all"),
            Command::PinTab => ("Tabs", "Pin or unpin tab"),
            Command::ReopenTab => ("Tabs", "Reopen closed tab"),
            Command::CopyPath => ("File", "Copy path"),
            Command::CopyName => ("File", "Copy file name"),
            Command::ShowInExplorer => ("File", "Show in Explorer"),
            Command::NextTab => ("Tabs", "Next tab"),
            Command::PreviousTab => ("Tabs", "Previous tab"),
            Command::Find => ("Search", "Find\u{2026}"),
            Command::Replace => ("Search", "Replace\u{2026}"),
            Command::FindNext => ("Search", "Find next"),
            Command::FindPrevious => ("Search", "Find previous"),
            Command::GoToLine => ("Search", "Go to line or offset\u{2026}"),
            Command::Bookmarks => ("Bookmarks", "List\u{2026}"),
            Command::Jump(_) => ("Bookmarks", "Jump"),
            Command::SessionSave => ("Sessions", "Save as\u{2026}"),
            Command::SessionLoad => ("Sessions", "Load\u{2026}"),
            Command::SessionRename => ("Sessions", "Rename\u{2026}"),
            Command::SessionDelete => ("Sessions", "Delete\u{2026}"),
            Command::SessionPick(_) => ("Sessions", "Choose"),
            Command::Recent => ("File", "Open recent\u{2026}"),
            Command::RecentPick(_) => ("File", "Open"),
            Command::ClearRecent => ("File", "Clear recent files"),
            Command::Preview => ("View", "Markdown preview beside"),
            Command::PreviewOnly => ("View", "Markdown preview alone"),
            Command::ShowAs(BinaryView::Hex) => ("View", "Hex view"),
            Command::ShowAs(BinaryView::Binary) => ("View", "Binary view"),
            Command::ShowAs(BinaryView::Plain) => ("View", "Plain view"),
            Command::NextView => ("View", "Next binary view"),
            Command::ClipboardPanel => ("Edit", "Internal clipboard"),
            Command::PasteSystem => ("Edit", "Paste from Windows"),
            Command::LineNumbers => ("View", "Line numbers"),
            Command::WordWrap => ("View", "Word wrap"),
            Command::SpecialCharacters => ("View", "Special characters"),
            Command::ZoomIn => ("View", "Zoom in"),
            Command::ZoomOut => ("View", "Zoom out"),
            Command::ZoomReset => ("View", "Reset zoom"),
            Command::Zoom(50) => ("View", "Zoom 50%"),
            Command::Zoom(75) => ("View", "Zoom 75%"),
            Command::Zoom(125) => ("View", "Zoom 125%"),
            Command::Zoom(150) => ("View", "Zoom 150%"),
            Command::Zoom(200) => ("View", "Zoom 200%"),
            Command::Zoom(_) => ("View", "Zoom"),
            Command::Settings => ("Application", "Settings"),
            Command::Menu => ("Application", "Menu"),
            Command::Palette => ("Application", "Command palette\u{2026}"),
            Command::Exit => ("Application", "Exit"),
            Command::Reopen(encoding) => ("Reopen with encoding", charset(encoding, false)),
            Command::Encode(encoding, bom) => ("Change encoding", charset(encoding, bom)),
            Command::Breaks(ending) => (
                "Line endings",
                match ending {
                    LineEnding::CrLf => "CRLF (Windows)",
                    LineEnding::Lf => "LF (Unix)",
                    LineEnding::Cr => "CR (old Mac)",
                },
            ),
            Command::Language(language) => ("Language", language.name()),
            Command::IndentSpaces(false) => ("Indentation", "Tabs"),
            Command::IndentSpaces(true) => ("Indentation", "Spaces"),
            Command::TabWidth(2) => ("Indentation", "Width 2"),
            Command::TabWidth(4) => ("Indentation", "Width 4"),
            Command::TabWidth(_) => ("Indentation", "Width 8"),
            Command::Edit(editing) => match editing {
                Editing::Undo => ("Edit", "Undo"),
                Editing::Redo => ("Edit", "Redo"),
                Editing::Cut => ("Edit", "Cut"),
                Editing::Copy => ("Edit", "Copy"),
                Editing::Paste => ("Edit", "Paste"),
                Editing::SelectAll => ("Edit", "Select all"),
                Editing::Duplicate => ("Edit", "Duplicate"),
                Editing::SelectNext => ("Edit", "Select next occurrence"),
                Editing::MoveLinesUp => ("Lines", "Move up"),
                Editing::MoveLinesDown => ("Lines", "Move down"),
                Editing::DeleteLines => ("Lines", "Delete"),
                Editing::JoinLines => ("Lines", "Join"),
                Editing::ToggleComment => ("Lines", "Toggle comment"),
                Editing::SortLines => ("Lines", "Sort"),
                Editing::RemoveDuplicateLines => ("Lines", "Remove duplicates"),
                Editing::TrimSpaces => ("Lines", "Trim trailing spaces"),
                Editing::UpperCase => ("Convert", "UPPER CASE"),
                Editing::LowerCase => ("Convert", "lower case"),
                Editing::TabsToSpaces => ("Convert", "Tabs to spaces"),
                Editing::SpacesToTabs => ("Convert", "Indent spaces to tabs"),
                Editing::ToggleBookmark => ("Bookmarks", "Toggle"),
                Editing::NextBookmark => ("Bookmarks", "Next"),
                Editing::PreviousBookmark => ("Bookmarks", "Previous"),
                Editing::ClearBookmarks => ("Bookmarks", "Clear all"),
                Editing::Markdown(markup) => ("Markdown", markup_title(markup)),
            },
        }
    }
}

fn markup_title(markup: Markup) -> &'static str {
    match markup {
        Markup::Bold => "Bold",
        Markup::Italic => "Italic",
        Markup::Strike => "Strikethrough",
        Markup::Code => "Code",
        Markup::Link => "Link",
        Markup::Image => "Image\u{2026}",
        Markup::Heading(0) => "Plain text",
        Markup::Heading(1) => "Heading 1",
        Markup::Heading(2) => "Heading 2",
        Markup::Heading(3) => "Heading 3",
        Markup::Heading(4) => "Heading 4",
        Markup::Heading(5) => "Heading 5",
        Markup::Heading(_) => "Heading 6",
        Markup::List => "Bulleted list",
        Markup::Numbered => "Numbered list",
        Markup::Task => "Task list",
        Markup::Quote => "Quote",
        Markup::Table => "Table\u{2026}",
        Markup::AlignTable => "Align table",
        Markup::Cells(CellEdit::RowAbove) => "Insert row above",
        Markup::Cells(CellEdit::RowBelow) => "Insert row below",
        Markup::Cells(CellEdit::RowDelete) => "Delete row",
        Markup::Cells(CellEdit::RowUp) => "Move row up",
        Markup::Cells(CellEdit::RowDown) => "Move row down",
        Markup::Cells(CellEdit::ColumnLeft) => "Insert column left",
        Markup::Cells(CellEdit::ColumnRight) => "Insert column right",
        Markup::Cells(CellEdit::ColumnDelete) => "Delete column",
        Markup::Cells(CellEdit::ColumnMoveLeft) => "Move column left",
        Markup::Cells(CellEdit::ColumnMoveRight) => "Move column right",
    }
}

/// An encoding as it is listed. UTF-16 is written with its mark.
fn charset(encoding: Encoding, bom: bool) -> &'static str {
    match (encoding, bom) {
        (Encoding::Utf8, false) => "UTF-8",
        (Encoding::Utf8, true) => "UTF-8 BOM",
        (Encoding::Utf16Le, false) => "UTF-16 LE",
        (Encoding::Utf16Le, true) => "UTF-16 LE BOM",
        (Encoding::Utf16Be, false) => "UTF-16 BE",
        (Encoding::Utf16Be, true) => "UTF-16 BE BOM",
        (Encoding::Ansi, _) => "ANSI",
    }
}

/// The default keys; the first of a command's is the one the menus show.
fn defaults() -> Vec<(Keys, Command)> {
    let letter = |c: u8| u16::from(c);
    let edit = Command::Edit;
    use y_editor::Command as Editing;
    vec![
        (Keys::ctrl(letter(b'N')), Command::New),
        (Keys::ctrl(letter(b'T')), Command::New),
        (Keys::ctrl(letter(b'O')), Command::Open),
        (Keys::ctrl(letter(b'R')), Command::Recent),
        (Keys::ctrl(letter(b'S')), Command::Save),
        (Keys::ctrl_shift(letter(b'S')), Command::SaveAs),
        (Keys::plain(VK_F5.0), Command::Reload),
        (Keys::plain(VK_F10.0), Command::Menu),
        (Keys::ctrl(letter(b'W')), Command::CloseTab),
        (Keys::ctrl_shift(letter(b'T')), Command::ReopenTab),
        (Keys::ctrl(VK_TAB.0), Command::NextTab),
        (Keys::ctrl_shift(VK_TAB.0), Command::PreviousTab),
        (Keys::ctrl(letter(b'F')), Command::Find),
        (Keys::ctrl(letter(b'H')), Command::Replace),
        (Keys::plain(VK_F3.0), Command::FindNext),
        (
            Keys {
                shift: true,
                ..Keys::plain(VK_F3.0)
            },
            Command::FindPrevious,
        ),
        (Keys::ctrl(letter(b'G')), Command::GoToLine),
        #[cfg(feature = "bookmarks")]
        (Keys::ctrl(VK_F2.0), edit(Editing::ToggleBookmark)),
        #[cfg(feature = "bookmarks")]
        (Keys::plain(VK_F2.0), edit(Editing::NextBookmark)),
        #[cfg(feature = "bookmarks")]
        (
            Keys {
                shift: true,
                ..Keys::plain(VK_F2.0)
            },
            edit(Editing::PreviousBookmark),
        ),
        (Keys::ctrl(letter(b'P')), Command::Preview),
        (Keys::ctrl_shift(letter(b'H')), Command::NextView),
        (Keys::ctrl_shift(letter(b'V')), Command::ClipboardPanel),
        (
            Keys {
                alt: true,
                ..Keys::ctrl(letter(b'V'))
            },
            Command::PasteSystem,
        ),
        (Keys::ctrl_shift(letter(b'P')), Command::Palette),
        (Keys::alt(letter(b'Z')), Command::WordWrap),
        (Keys::ctrl(VK_OEM_COMMA.0), Command::Settings),
        (Keys::ctrl(letter(b'B')), markdown(Markup::Bold)),
        (Keys::ctrl(letter(b'I')), markdown(Markup::Italic)),
        (Keys::ctrl(letter(b'K')), markdown(Markup::Link)),
        (Keys::ctrl(letter(b'Z')), edit(Editing::Undo)),
        (Keys::ctrl(letter(b'Y')), edit(Editing::Redo)),
        (Keys::ctrl_shift(letter(b'Z')), edit(Editing::Redo)),
        (Keys::ctrl(letter(b'X')), edit(Editing::Cut)),
        (Keys::ctrl(letter(b'C')), edit(Editing::Copy)),
        (Keys::ctrl(letter(b'V')), edit(Editing::Paste)),
        (Keys::ctrl(letter(b'A')), edit(Editing::SelectAll)),
        (Keys::ctrl(letter(b'D')), edit(Editing::Duplicate)),
        (Keys::ctrl_shift(letter(b'D')), edit(Editing::SelectNext)),
        (Keys::alt(VK_UP.0), edit(Editing::MoveLinesUp)),
        (Keys::alt(VK_DOWN.0), edit(Editing::MoveLinesDown)),
        (Keys::ctrl_shift(letter(b'K')), edit(Editing::DeleteLines)),
        (Keys::ctrl(letter(b'J')), edit(Editing::JoinLines)),
        // `/` on a US keyboard, `:` on a French one.
        (Keys::ctrl(VK_OEM_2.0), edit(Editing::ToggleComment)),
        (Keys::ctrl(VK_DIVIDE.0), edit(Editing::ToggleComment)),
        (Keys::ctrl_shift(letter(b'U')), edit(Editing::UpperCase)),
        (Keys::ctrl(letter(b'U')), edit(Editing::LowerCase)),
        (Keys::ctrl(VK_OEM_PLUS.0), Command::ZoomIn),
        (Keys::ctrl(VK_ADD.0), Command::ZoomIn),
        (Keys::ctrl(VK_OEM_MINUS.0), Command::ZoomOut),
        (Keys::ctrl(VK_SUBTRACT.0), Command::ZoomOut),
        (Keys::ctrl(letter(b'0')), Command::ZoomReset),
        (Keys::ctrl(VK_NUMPAD0.0), Command::ZoomReset),
    ]
}

/// The defaults with the file's entries over them.
pub fn table(given: &[KeyEntry<Command>]) -> (KeyTable<Command>, Vec<Clash<Command>>) {
    KeyTable::new(&defaults(), given)
}

/// The keys menus show for `command`, empty if it has none.
pub fn hint(keys: &KeyTable<Command>, command: Command) -> String {
    keys.keys_of(command)
        .next()
        .map(|k| k.label())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_a_name_that_reads_back() {
        for &(command, name) in NAMES {
            assert_eq!(command.name(), name);
            assert_eq!(Command::from_code(command.code()), Some(command));
            assert_eq!(Command::from_name(name), Some(command));
        }
        assert!(
            defaults()
                .iter()
                .all(|(_, command)| !command.name().is_empty())
        );
    }
}
