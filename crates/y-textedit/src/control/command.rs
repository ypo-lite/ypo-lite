//! What the host can ask of the editor by name. Its keys are the host's: it
//! maps them to these, and shows them in its menus.

use windows::Win32::Foundation::HWND;

use super::TextEdit;
use crate::document::{Edited, Markup, Rewrite};

/// An editing command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    /// The word at the caret selected, then each time the next occurrence of
    /// the selection, with a caret of its own.
    SelectNext,
    /// The selection, or the caret's line, copied after itself.
    Duplicate,
    /// The lines of the selection, or the caret's, commented out, or back in.
    ToggleComment,
    /// The lines of the selection, or the caret's, above the one before.
    MoveLinesUp,
    /// And below the one after.
    MoveLinesDown,
    DeleteLines,
    /// The lines of the selection made one, or the caret's and the next.
    JoinLines,
    /// The lines of the selection in order, or those of the whole text; so
    /// are the four that follow on the same lines.
    SortLines,
    RemoveDuplicateLines,
    TrimSpaces,
    TabsToSpaces,
    /// The indents only.
    SpacesToTabs,
    /// The selection, or the word at the caret.
    UpperCase,
    LowerCase,
    /// The caret's line bookmarked, or its bookmark taken away.
    ToggleBookmark,
    /// The caret on the bookmarked line after, or before.
    NextBookmark,
    PreviousBookmark,
    ClearBookmarks,
    /// Writing helpers of Markdown documents; nothing in others.
    Markdown(Markup),
}

/// What a command did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// The text changed.
    Changed,
    /// The text is as it was (the caret or the selection may have moved).
    Same,
    /// More than the command rewrites at once ([`crate::REWRITE_MAX`]):
    /// nothing was done.
    TooBig,
    /// Nothing could be copied: the clipboard is held by another program, or
    /// the selection is over the limit. The text was not cut.
    CopyFailed,
}

impl TextEdit {
    /// Runs `command`; `owner` is the host's window, for the clipboard.
    pub fn run(&mut self, command: Command, owner: HWND) -> Ran {
        let changed = match command {
            Command::Undo => {
                self.view.undo();
                true
            }
            Command::Redo => {
                self.view.redo();
                true
            }
            Command::Copy | Command::Cut => {
                if !self.view.has_selection() {
                    return Ran::Same;
                }
                if !self.copy(owner) {
                    return Ran::CopyFailed;
                }
                command == Command::Cut && self.view.can_edit() && self.view.delete_selection()
            }
            Command::Paste => self.paste(),
            Command::Duplicate => self.view.duplicate(),
            Command::SelectNext => {
                // One caret on bytes.
                if !self.view.shows_bytes() {
                    self.view.select_next();
                }
                false
            }
            Command::SelectAll => {
                self.view.select_all();
                false
            }
            // Bookmarks mark lines: bytes have none.
            Command::ToggleBookmark
            | Command::ClearBookmarks
            | Command::NextBookmark
            | Command::PreviousBookmark
                if self.view.shows_bytes() =>
            {
                false
            }
            Command::ToggleBookmark => {
                self.view.toggle_bookmark();
                false
            }
            Command::ClearBookmarks => {
                self.view.clear_bookmarks();
                false
            }
            Command::NextBookmark | Command::PreviousBookmark => {
                self.view.next_bookmark(command == Command::NextBookmark);
                false
            }
            Command::MoveLinesUp => self.view.move_lines(true),
            Command::MoveLinesDown => self.view.move_lines(false),
            Command::DeleteLines => self.view.delete_lines(),
            Command::JoinLines => return ran(self.view.join_lines()),
            Command::ToggleComment => return ran(self.view.toggle_comment()),
            Command::SortLines => return ran(self.view.rewrite_lines(Rewrite::Sort)),
            Command::RemoveDuplicateLines => return ran(self.view.rewrite_lines(Rewrite::Unique)),
            Command::TrimSpaces => return ran(self.view.rewrite_lines(Rewrite::Trim)),
            Command::TabsToSpaces => {
                return ran(self.view.rewrite_lines(Rewrite::TabsToSpaces));
            }
            Command::SpacesToTabs => {
                return ran(self.view.rewrite_lines(Rewrite::SpacesToTabs));
            }
            Command::UpperCase => return ran(self.view.change_case(true)),
            Command::LowerCase => return ran(self.view.change_case(false)),
            Command::Markdown(markup) => return ran(self.view.markup(markup)),
        };
        if changed { Ran::Changed } else { Ran::Same }
    }
}

fn ran(edited: Edited) -> Ran {
    match edited {
        Edited::Changed => Ran::Changed,
        Edited::Same => Ran::Same,
        Edited::TooBig => Ran::TooBig,
    }
}
