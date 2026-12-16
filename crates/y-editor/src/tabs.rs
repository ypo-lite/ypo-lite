//! The menu of the title bar's arrow: the open tabs, to go to one, and the
//! files closed lately, to open one again. No window.

use std::path::Path;

use y_core::popmenu::{Entry, Item, Submenu};

/// The ids of the rows: the tab's document, and the closed file's place.
const ID_TAB: u32 = 10_000;
const ID_CLOSED: u32 = 1_000_000;
/// The most tabs one level lists: the menu does not scroll.
const PER_LEVEL: usize = 20;

/// A tab as the menu shows it.
pub(crate) struct Tab<'a> {
    /// The id of its document.
    pub id: usize,
    pub title: &'a str,
    pub path: Option<&'a Path>,
    pub active: bool,
    pub pinned: bool,
    pub modified: bool,
}

/// What was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    /// The tab of the document with this id.
    Tab(usize),
    /// The closed file at this place of those listed.
    Closed(usize),
}

pub(crate) fn picked(id: u32) -> Option<Picked> {
    match id {
        ID_CLOSED.. => Some(Picked::Closed((id - ID_CLOSED) as usize)),
        ID_TAB.. => Some(Picked::Tab((id - ID_TAB) as usize)),
        _ => None,
    }
}

/// The name of the folder a file is in, to tell files of one name apart.
fn folder(path: Option<&Path>) -> String {
    path.and_then(Path::parent)
        .and_then(Path::file_name)
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn entry(id: u32, glyph: Option<char>, label: String, hint: String) -> Item {
    Item::Entry(Entry {
        id,
        label,
        hint,
        glyph,
        enabled: true,
        chevron: false,
    })
}

fn submenu(label: &str, items: Vec<Item>) -> Item {
    Item::Submenu(Submenu {
        label: label.into(),
        glyph: None,
        items,
    })
}

/// `rows`, those past what one level holds in a sub-menu of their own.
fn in_levels(mut rows: Vec<Item>) -> Vec<Item> {
    if rows.len() > PER_LEVEL {
        let rest = in_levels(rows.split_off(PER_LEVEL));
        rows.push(submenu("More", rest));
    }
    rows
}

/// The menu of `tabs`, in their order, and of the `closed` files, the latest
/// first.
pub(crate) fn items(tabs: &[Tab<'_>], closed: &[&Path]) -> Vec<Item> {
    let rows = tabs
        .iter()
        .map(|tab| {
            let glyph = match (tab.active, tab.pinned) {
                (true, _) => Some('\u{E73E}'),
                (false, true) => Some('\u{E718}'),
                (false, false) => None,
            };
            let dot = if tab.modified { " \u{25CF}" } else { "" };
            let label = format!("{}{dot}", tab.title);
            entry(ID_TAB + tab.id as u32, glyph, label, folder(tab.path))
        })
        .collect();
    let mut items = in_levels(rows);
    if !closed.is_empty() {
        let rows = closed
            .iter()
            .enumerate()
            .map(|(place, path)| {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy();
                let id = ID_CLOSED + place as u32;
                entry(id, None, name.into_owned(), folder(Some(path)))
            })
            .collect();
        items.push(Item::Separator);
        items.push(submenu("Recently closed", rows));
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: usize) -> Tab<'static> {
        Tab {
            id,
            title: "a.txt",
            path: Some(Path::new(r"C:\notes\a.txt")),
            active: id == 1,
            pinned: false,
            modified: id == 2,
        }
    }

    #[test]
    fn a_tab_says_where_it_is_and_whether_it_is_shown_or_unsaved() {
        let items = items(&[tab(1), tab(2)], &[Path::new(r"C:\old\b.rs")]);
        let [
            Item::Entry(first),
            Item::Entry(second),
            Item::Separator,
            Item::Submenu(closed),
        ] = items.as_slice()
        else {
            panic!("two tabs, a line, the closed ones");
        };
        assert_eq!(
            (first.label.as_str(), first.hint.as_str(), first.glyph),
            ("a.txt", "notes", Some('\u{E73E}'))
        );
        assert_eq!(
            (second.label.as_str(), second.glyph),
            ("a.txt \u{25CF}", None)
        );
        assert_eq!(picked(second.id), Some(Picked::Tab(2)));
        let Item::Entry(old) = &closed.items[0] else {
            panic!("a file");
        };
        assert_eq!(
            (old.label.as_str(), picked(old.id)),
            ("b.rs", Some(Picked::Closed(0)))
        );
        assert_eq!(picked(150), None);
    }

    #[test]
    fn many_tabs_go_down_levels() {
        let tabs: Vec<Tab<'_>> = (1..=45).map(tab).collect();
        let top = items(&tabs, &[]);
        assert_eq!(top.len(), PER_LEVEL + 1);
        let Some(Item::Submenu(more)) = top.last() else {
            panic!("the rest");
        };
        assert_eq!(more.items.len(), PER_LEVEL + 1);
    }
}
