//! What a list of the commands calls them: a group, and words there. For the
//! settings app, which shows every command a key can be given to.

use super::{Command, NAMES, Step};
use crate::config::{ReadAhead, StripSide, Underlay};
use crate::decode::Depth;
use crate::folder::{Kinds, SortKey};
use crate::orientation::Orientation;
use crate::view::Mode;

/// The groups, in the order they are listed.
pub const GROUPS: [&str; 9] = [
    "Go", "Zoom", "Turn", "View", "Grid", "Files", "Tabs", "Memory", "Window",
];

/// Every command a `<key>` can name.
pub fn all() -> impl Iterator<Item = Command> {
    NAMES.iter().map(|&(_, command)| command)
}

impl Command {
    /// Its group (one of [`GROUPS`]) and what it does.
    pub fn title(self) -> (&'static str, &'static str) {
        match self {
            Command::Start => ("Go", "The start page"),
            Command::Go(Step::Previous) => ("Go", "Previous picture"),
            Command::Go(Step::Next) => ("Go", "Next picture"),
            Command::Go(Step::First) => ("Go", "First picture"),
            Command::Go(Step::Last) => ("Go", "Last picture"),
            Command::Page(by) if by < 0 => ("Go", "A screen back, or the picture before"),
            Command::Page(_) => ("Go", "A screen forward, or the picture after"),
            Command::Arrow(-1, _) => ("Go", "Left"),
            Command::Arrow(1, _) => ("Go", "Right"),
            Command::Arrow(_, -1) => ("Go", "Up"),
            Command::Arrow(..) => ("Go", "Down"),
            Command::GoBack => ("Go", "Back to where the tab was"),
            Command::GoForward => ("Go", "Forward again"),
            Command::GoUp => ("Go", "The folder above"),
            Command::TypePath => ("Go", "Type a path"),
            Command::ZoomIn => ("Zoom", "Zoom in"),
            Command::ZoomOut => ("Zoom", "Zoom out"),
            Command::Look(Mode::Width) => ("Zoom", "Fit the width"),
            Command::Look(Mode::Fill) => ("Zoom", "Fill the window"),
            Command::Look(Mode::Zoom(_)) => ("Zoom", "Actual size"),
            Command::Look(_) => ("Zoom", "Fit the window"),
            Command::ViewMenu => ("Zoom", "The zoom slider, or the View popup on the grid"),
            Command::KeepZoom => ("Zoom", "Keep for the next picture"),
            Command::Smooth => ("Zoom", "Smooth when enlarged"),
            Command::Turn(Orientation::RIGHT) => ("Turn", "Turn right"),
            Command::Turn(Orientation::LEFT) => ("Turn", "Turn left"),
            Command::Turn(Orientation::MIRROR) => ("Turn", "Flip horizontally"),
            Command::Turn(_) => ("Turn", "Flip vertically"),
            Command::FullScreen => ("View", "Full screen"),
            Command::Browse => ("View", "Between the picture and the grid"),
            Command::Strip => ("View", "Thumbnail strip"),
            Command::StripSide(StripSide::Bottom) => ("View", "Thumbnails at the bottom"),
            Command::StripSide(StripSide::Left) => ("View", "Thumbnails at the left"),
            Command::StripSide(StripSide::Right) => ("View", "Thumbnails at the right"),
            Command::Sidebar => ("View", "Sidebar"),
            Command::StatusBar => ("View", "Status bar"),
            Command::Open => ("Grid", "Open what is selected; from a picture, to the grid"),
            Command::OpenNewTab => ("Grid", "Open in a new tab"),
            Command::Filter => ("Grid", "Filter"),
            Command::Show(Kinds::Pictures) => ("Grid", "List pictures only"),
            Command::Show(Kinds::Folders) => ("Grid", "List pictures and folders"),
            Command::Show(Kinds::All) => ("Grid", "List all files and folders"),
            Command::HiddenFiles => ("Grid", "Hidden files"),
            Command::Names => ("Grid", "File names"),
            Command::SortBy(SortKey::Name) => ("Grid", "Sort by name"),
            Command::SortBy(SortKey::Date) => ("Grid", "Sort by date"),
            Command::SortBy(SortKey::Size) => ("Grid", "Sort by size"),
            Command::SortBy(SortKey::Type) => ("Grid", "Sort by type"),
            Command::Descending => ("Grid", "Descending order"),
            Command::OpenWith => ("Files", "Open with…"),
            Command::Copy => ("Files", "Copy the file"),
            Command::CopyPicture => ("Files", "Copy the picture"),
            Command::CopyPath => ("Files", "Copy the path"),
            Command::PastePicture => ("Files", "Paste a picture in a new tab"),
            Command::SavePicture => ("Files", "Save a pasted picture as PNG"),
            Command::Rename => ("Files", "Rename"),
            Command::Delete => ("Files", "Delete to the recycle bin"),
            Command::DeletePermanently => ("Files", "Delete permanently"),
            Command::ShowInExplorer => ("Files", "Show in Explorer"),
            Command::ShowInPlore => ("Files", "Show in Y-Plore"),
            Command::Properties => ("Files", "Properties"),
            Command::NewTab => ("Tabs", "New tab"),
            Command::CloseTab => ("Tabs", "Close the tab"),
            Command::NextTab(by) if by < 0 => ("Tabs", "Previous tab"),
            Command::NextTab(_) => ("Tabs", "Next tab"),
            Command::PinTab => ("Tabs", "Pin the tab"),
            Command::OneBrowser => ("Tabs", "One browser tab"),
            Command::OpenInTab => ("Tabs", "Explorer files open in a tab"),
            Command::ReadAhead(ReadAhead::None) => ("Memory", "Read nothing ahead"),
            Command::ReadAhead(ReadAhead::Next) => ("Memory", "Read the next picture ahead"),
            Command::ReadAhead(ReadAhead::Both) => ("Memory", "Read next and previous ahead"),
            Command::Depth(Depth::Bits24) => ("Memory", "24 bits a pixel"),
            Command::Depth(Depth::Bits32) => ("Memory", "32 bits a pixel"),
            Command::Underlay(Underlay::None) => ("Memory", "Dragging: blank edges"),
            Command::Underlay(Underlay::Soft) => ("Memory", "Dragging: soft edges"),
            Command::Underlay(Underlay::Full) => ("Memory", "Dragging: full edges"),
            Command::Settings => ("Window", "All settings"),
            Command::Escape => ("Window", "Back: leave full screen or the grid, else close"),
            Command::Close => ("Window", "Close the window"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_in_a_group_under_words_of_its_own() {
        let mut said = Vec::new();
        for command in all() {
            let title = command.title();
            assert!(GROUPS.contains(&title.0), "{title:?}");
            assert!(!said.contains(&title), "twice: {title:?}");
            said.push(title);
        }
    }
}
