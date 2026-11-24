//! A folder's look (phase 4, D11; `docs/design/icons.md`): every folder
//! shows the same folder glyph, so a pinned tab (icon only) cannot be told
//! from another. A folder can be given **its own look**: an icon of the
//! [`Catalog`] (a glyph, or an icon of a file) and, for a glyph, one of its
//! colours. The look is **per folder**: wherever the folder shows (a tab,
//! the shelf, a favourite, a quick-jump row) it has that look.
//!
//! A favourite's look is written in `y-plore.xml`, `<folder path="…"
//! icon="star" color="red"/>`; any other folder's is kept in the state file.
//! Both write a look as the same two names, [`Look::icon_text`] and
//! [`Look::color_text`], and read it back with [`Look::parse`].
//!
//! No window, no disk (unit tested): the painting is the UI's.

use std::collections::HashMap;
use std::sync::Arc;

use crate::state::shelf::same_folder;

pub mod catalog;
pub mod list;

pub use catalog::{Catalog, ColorDef, IconDef, Source};
pub use list::{FileType, ListIcons, ListStyle, OTHERS};

/// The icon name that means the folder's own.
const FOLDER: &str = "folder";

/// A folder's look: the names of its icon and of its colour in the
/// [`Catalog`] (none: the folder glyph, in the text's colour). A name the
/// catalog does not have is kept, and shows as none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub icon: Option<Arc<str>>,
    /// For a glyph: a file's icon has its own colours.
    pub color: Option<Arc<str>>,
}

impl Look {
    /// No look of its own.
    pub fn is_default(&self) -> bool {
        self.icon.is_none() && self.color.is_none()
    }

    /// The icon as written (`icon="…"`); `None` for the folder's.
    pub fn icon_text(&self) -> Option<&str> {
        self.icon.as_deref()
    }

    /// The colour as written (`color="…"`).
    pub fn color_text(&self) -> Option<&str> {
        self.color.as_deref()
    }

    /// A look from the two texts: an empty one, or the icon `folder`, is
    /// none. The names are not looked up here: the catalog may change.
    pub fn parse(icon: Option<&str>, color: Option<&str>) -> Look {
        let name = |text: Option<&str>| -> Option<Arc<str>> {
            text.map(str::trim).filter(|t| !t.is_empty()).map(Arc::from)
        };
        Look {
            icon: name(icon).filter(|n| !n.eq_ignore_ascii_case(FOLDER)),
            color: name(color),
        }
    }
}

/// The looks of the folders **directly in** `dir`, for the file list: by name,
/// in ASCII lower case (how [`same_folder`] compares). `all` gives the folders
/// that have a look; of two for one folder, the first counts.
pub fn looks_in<'a>(
    dir: &str,
    all: impl Iterator<Item = &'a (String, Look)>,
) -> HashMap<String, Look> {
    let mut found = HashMap::new();
    for (folder, look) in all {
        let Some((parent, name)) = folder.trim_end_matches('\\').rsplit_once('\\') else {
            continue;
        };
        if !name.is_empty() && same_folder(parent, dir) {
            found
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| look.clone());
        }
    }
    found
}

/// The folders that have a look of their own and are not favourites (a
/// favourite's is in `y-plore.xml`), in the order they were given: kept in
/// the state file. A default look is never kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    pub list: Vec<(String, Look)>,
}

impl Looks {
    /// How many are kept at most (the oldest go): a look is a few bytes, and
    /// nobody dresses five hundred folders.
    pub const KEEP: usize = 500;

    /// The look of `folder`, if it has one.
    pub fn get(&self, folder: &str) -> Option<&Look> {
        self.list
            .iter()
            .find(|(f, _)| same_folder(f, folder))
            .map(|(_, look)| look)
    }

    /// `folder` given `look` (the default one takes its look away). True if
    /// something changed.
    pub fn set(&mut self, folder: &str, look: Look) -> bool {
        let at = self.list.iter().position(|(f, _)| same_folder(f, folder));
        match (at, look.is_default()) {
            (Some(at), true) => {
                self.list.remove(at);
                true
            }
            (None, true) => false,
            (Some(at), false) => {
                if self.list[at].1 == look {
                    return false;
                }
                self.list[at].1 = look;
                true
            }
            (None, false) => {
                if folder.is_empty() {
                    return false;
                }
                self.list.push((folder.to_string(), look));
                if self.list.len() > Self::KEEP {
                    self.list.remove(0);
                }
                true
            }
        }
    }

    /// One state-file line's value for each look: `icon`, `color` and the
    /// folder, tab-separated, `-` for what is not there.
    pub fn lines(&self) -> impl Iterator<Item = String> + '_ {
        self.list.iter().map(|(folder, look)| {
            format!(
                "{}\t{}\t{folder}",
                look.icon_text().unwrap_or("-"),
                look.color_text().unwrap_or("-")
            )
        })
    }

    /// Reads what [`Looks::lines`] wrote (one value); a line that is not one
    /// is skipped.
    pub fn read_line(&mut self, value: &str) {
        let mut parts = value.splitn(3, '\t');
        let (Some(icon), Some(color), Some(folder)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let none = |text| if text == "-" { None } else { Some(text) };
        self.set(folder, Look::parse(none(icon), none(color)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(icon: Option<&str>, color: Option<&str>) -> Look {
        Look::parse(icon, color)
    }

    #[test]
    fn a_look_is_read_from_its_two_texts_and_written_back_as_they_are() {
        let star = look(Some(" Star "), Some("red"));
        assert_eq!(
            (star.icon_text(), star.color_text()),
            (Some("Star"), Some("red"))
        );
        assert!(!star.is_default());
        assert!(look(None, None).is_default());
        assert!(look(Some("Folder"), Some(" ")).is_default());
        // A name the catalog may not have is kept.
        assert_eq!(look(Some("rust"), None).icon_text(), Some("rust"));
    }

    #[test]
    fn looks_are_set_replaced_and_taken_away_by_folder() {
        let mut looks = Looks::default();
        let star = look(Some("star"), None);
        assert!(looks.set(r"C:\Dev", star.clone()));
        assert!(!looks.set(r"c:\dev\", star.clone()), "the same look again");
        assert_eq!(looks.get(r"C:\DEV"), Some(&star));
        let red = look(Some("star"), Some("red"));
        assert!(looks.set(r"C:\Dev", red.clone()));
        assert_eq!(looks.list.len(), 1, "replaced");
        assert!(!looks.set(r"D:\x", Look::default()), "nothing to take away");
        assert!(looks.set(r"C:\Dev", Look::default()));
        assert!(looks.list.is_empty() && looks.get(r"C:\Dev").is_none());
        assert!(!looks.set("", red), "no folder");
    }

    #[test]
    fn the_looks_of_a_folders_children_are_found_by_name() {
        let star = look(Some("star"), None);
        let heart = look(Some("heart"), None);
        let all = [
            (r"C:\Dev".to_string(), star.clone()),
            (r"c:\dev\Rust\".to_string(), heart.clone()),
            (r"C:\DEV\rust".to_string(), star.clone()),
            (r"C:\Dev\Rust\deep".to_string(), star.clone()),
            (r"D:\".to_string(), star.clone()),
        ];
        let inside = looks_in(r"C:\Dev", all.iter());
        assert_eq!(inside.len(), 1, "only the children");
        assert_eq!(inside.get("rust"), Some(&heart), "the first of the two");
        let root = looks_in(r"C:\", all.iter());
        assert_eq!(root.get("dev"), Some(&star), "a drive's root");
        assert_eq!(root.len(), 1);
        assert!(
            looks_in(r"D:\", all.iter()).is_empty(),
            "a root is no child"
        );
    }

    #[test]
    fn only_the_latest_are_kept() {
        let mut looks = Looks::default();
        let star = look(Some("star"), None);
        for n in 0..Looks::KEEP + 3 {
            looks.set(&format!(r"C:\{n}"), star.clone());
        }
        assert_eq!(looks.list.len(), Looks::KEEP);
        assert!(looks.get(r"C:\0").is_none() && looks.get(r"C:\502").is_some());
    }

    #[test]
    fn looks_survive_the_trip_through_state_lines() {
        let mut looks = Looks::default();
        looks.set(r"C:\My Docs", look(Some("book"), Some("teal")));
        looks.set(r"D:\", look(None, Some("pink")));
        looks.set(r"E:\x", look(Some("my own icon"), None));
        let mut back = Looks::default();
        for line in looks.lines() {
            back.read_line(&line);
        }
        assert_eq!(back, looks);
        for bad in ["", "star", "star\tred", "-\t-\tC:\\x", "\t\t"] {
            back.read_line(bad);
        }
        assert_eq!(back, looks, "lines that are not looks are skipped");
    }
}
