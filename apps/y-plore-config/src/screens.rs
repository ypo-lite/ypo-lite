//! What the navigation pane lists: the screens of `y_plore::ipc::
//! Screen` (one table, shared with y-plore's `--screen`), each with a title, a
//! symbol and a lede, in two groups by the file they edit.

use windows_reactor::*;
use y_plore::ipc::Screen;

/// The navigation pane's two groups: the tag of the parent item, its title, its
/// symbol, and whether a screen belongs to it.
pub const GROUPS: [(&str, &str, Symbol, bool); 2] = [
    ("group-settings", "Settings", Symbol::Setting, false),
    ("group-folders", "Folders", Symbol::Folder, true),
];

pub fn title(screen: Screen) -> &'static str {
    match screen {
        Screen::General => "General",
        Screen::Tabs => "Tabs",
        Screen::Sidebar => "Sidebar and navigation",
        Screen::FileList => "File list",
        Screen::OpenWith => "Open with",
        Screen::Marks => "Cut and copy",
        Screen::Catalog => "Icons and colours",
        Screen::Git => "Git",
        Screen::Keys => "Keys",
        Screen::Favourites => "Favourites",
        Screen::Looks => "Folder looks",
        Screen::GitTrust => "Git trust",
        Screen::Missing => "Missing folders",
        Screen::Places => "Places",
    }
}

pub fn symbol(screen: Screen) -> Symbol {
    match screen {
        Screen::General => Symbol::Home,
        Screen::Tabs => Symbol::NewWindow,
        Screen::Sidebar => Symbol::Map,
        Screen::FileList => Symbol::List,
        Screen::OpenWith => Symbol::OpenWith,
        Screen::Marks => Symbol::Cut,
        Screen::Catalog => Symbol::FontColor,
        Screen::Git => Symbol::Sync,
        Screen::Keys => Symbol::Keyboard,
        Screen::Favourites => Symbol::Favorite,
        Screen::Looks => Symbol::Pictures,
        Screen::GitTrust => Symbol::Permissions,
        Screen::Missing => Symbol::Important,
        Screen::Places => Symbol::AllApps,
    }
}

/// What the screen edits, in a sentence, under its title.
pub fn lede(screen: Screen) -> &'static str {
    match screen {
        Screen::General => {
            "Deleting, a second launch, what Y-Plore restores, and the folders the start page remembers."
        }
        Screen::Tabs => {
            "What a new tab opens, its close button and icons, and the start page's card."
        }
        Screen::Sidebar => {
            "The folder tree, quick jump, and the icons of the places, the tree, the tabs and the path bar."
        }
        Screen::FileList => {
            "Two panes side by side, what a new tab's list looks like, and the colours and icons of file types."
        }
        Screen::OpenWith => {
            "The programs that open files in place of the ones Windows has, and what opens a file with no extension or an unknown one."
        }
        Screen::Marks => "How a file that was cut or copied is marked in the list.",
        Screen::Catalog => {
            "The icons and colours the other screens, and the favourites, pick from."
        }
        Screen::Git => {
            "Whether Y-Plore shows git status, the git it runs, and how each state is drawn."
        }
        Screen::Places => "What the sidebar lists, and in which order.",
        Screen::Keys => "The keys of Y-Plore's commands: change, add or remove them.",
        Screen::Favourites => {
            "The folders in the sidebar's favourites: their names, keys, icons and colours."
        }
        Screen::Looks => "The icons and colours given to folders that are not favourites.",
        Screen::GitTrust => {
            "The folders where Y-Plore may run git, and what each repository was allowed."
        }
        Screen::Missing => {
            "Entries of the folders file whose folder is not there, to remove the ones that are gone for good."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_is_described_and_belongs_to_one_group() {
        for screen in Screen::ALL {
            assert!(!title(screen).is_empty() && !lede(screen).is_empty());
            let groups = GROUPS
                .iter()
                .filter(|(_, _, _, folders)| *folders == screen.is_folders())
                .count();
            assert_eq!(groups, 1);
            // A group's tag never reads as a screen.
            for (tag, ..) in GROUPS {
                assert_eq!(Screen::parse(tag), None);
            }
        }
    }
}
