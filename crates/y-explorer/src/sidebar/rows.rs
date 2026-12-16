//! The rows of the sidebar: built from the places or the tree, only those
//! on screen kept ([`Screen`]), and where a folder's row is.

use super::*;

/// A row of the sidebar.
#[derive(Clone, Debug)]
pub(super) enum Row {
    Heading {
        title: &'static str,
        collapsed: bool,
    },
    Place(Place),
    /// A folder of the tree (the Folders view).
    Node(NodeRow),
}

/// A row of the folder tree.
#[derive(Clone, Debug)]
pub(super) struct NodeRow {
    pub(super) depth: u16,
    pub(super) name: String,
    pub(super) path: String,
    pub(super) kind: Kind,
    pub(super) expander: Expander,
    /// `Some` for a row that is not a folder.
    pub(super) note: Option<Note>,
}

/// The rows on screen, kept (`docs/design/folder-tree.md`, §1.4): built
/// again only when the sidebar scrolls, is resized, changes view, or
/// [`Sidebar::invalidate`] says what it shows changed; a paint, the hover
/// and a drag read them as they are. Only the rows on screen: a few KB,
/// whatever the size of the tree.
#[derive(Default)]
pub(super) struct Screen {
    pub(super) rows: Vec<Row>,
    /// What `rows` are: the view (true: the Folders), the first row, how
    /// many; `None`: to build again.
    pub(super) key: Option<(bool, usize, usize)>,
}

impl Row {
    /// The folder the row opens, if it is one.
    pub(super) fn path(&self) -> Option<&str> {
        match self {
            Row::Place(place) => Some(&place.path),
            Row::Node(node) if node.note.is_none() => Some(&node.path),
            _ => None,
        }
    }
}

/// The title of the shelf's section.
pub(super) const SHELF: &str = "Shelf";

/// The first and last rows of the shelf's entries, from the sections as
/// (title, number of places, folded): no row is built.
pub(super) fn shelf_range(
    sections: impl IntoIterator<Item = (&'static str, usize, bool)>,
) -> Option<(usize, usize)> {
    let mut index = 0;
    for (title, places, folded) in sections {
        index += 1; // its heading
        let shown = if folded { 0 } else { places };
        if title == SHELF && shown > 0 {
            return Some((index, index + shown - 1));
        }
        index += shown;
    }
    None
}

impl Sidebar {
    /// The rows `from..from + count` (fewer at the end), built from the tree
    /// or the places: only those are copied.
    pub(super) fn build_rows(&self, from: usize, count: usize) -> Vec<Row> {
        let end = from.saturating_add(count);
        if self.pane.folders {
            let rows = self.tree.rows();
            let end = end.min(rows.len());
            if from >= end {
                return Vec::new();
            }
            return FOLDERS.with_borrow(|cache| {
                (from..end)
                    .map(|index| {
                        let row = &rows[index];
                        Row::Node(NodeRow {
                            depth: row.depth,
                            name: self.tree.name(index, cache),
                            path: self.tree.path(index, cache),
                            kind: self.tree.kind(index),
                            expander: row.expander,
                            note: row.note,
                        })
                    })
                    .collect()
            });
        }
        SHARED.with_borrow(|shared| {
            let mut rows = Vec::with_capacity(count.min(64));
            let mut index = 0;
            for section in &shared.sections {
                if index >= end {
                    break;
                }
                let collapsed = self.collapsed.contains(&section.title);
                if index >= from {
                    rows.push(Row::Heading {
                        title: section.title,
                        collapsed,
                    });
                }
                index += 1;
                if collapsed {
                    continue;
                }
                let places = section.places.len();
                let lo = from.saturating_sub(index).min(places);
                let hi = end.saturating_sub(index).min(places);
                rows.extend(section.places[lo..hi].iter().cloned().map(Row::Place));
                index += places;
            }
            rows
        })
    }

    /// The rows on screen, built again first if they are not what is shown.
    pub(super) fn screen(&self) -> std::cell::Ref<'_, Screen> {
        let geometry = self.geometry();
        let count = geometry
            .visible()
            .min(geometry.rows.saturating_sub(self.first));
        let key = Some((self.pane.folders, self.first, count));
        if self.screen.borrow().key != key {
            let rows = self.build_rows(self.first, count);
            *self.screen.borrow_mut() = Screen { rows, key };
        }
        self.screen.borrow()
    }

    /// `f` on row `index`: read from the rows on screen (nothing copied), or
    /// built alone if it is not on screen (the keyboard's mark, rarely).
    pub(super) fn with_row<R>(&self, index: usize, f: impl FnOnce(&Row) -> R) -> Option<R> {
        {
            let screen = self.screen();
            if let Some((_, first, _)) = screen.key
                && let Some(row) = index.checked_sub(first).and_then(|at| screen.rows.get(at))
            {
                return Some(f(row));
            }
        }
        self.build_rows(index, 1).first().map(f)
    }

    /// The row that shows the folder `path`, if one does (no row is built).
    pub(super) fn row_of(&self, path: &str) -> Option<usize> {
        if self.pane.folders {
            return FOLDERS.with_borrow(|cache| self.tree.row_of(path, cache));
        }
        SHARED.with_borrow(|shared| {
            let mut index = 0;
            for section in &shared.sections {
                index += 1; // its heading
                if self.collapsed.contains(&section.title) {
                    continue;
                }
                if let Some(at) = section
                    .places
                    .iter()
                    .position(|p| same_folder(&p.path, path))
                {
                    return Some(index + at);
                }
                index += section.places.len();
            }
            None
        })
    }

    /// The first and last rows of the shelf's entries (none in the Folders).
    pub(super) fn shelf_rows(&self) -> Option<(usize, usize)> {
        if self.pane.folders {
            return None;
        }
        SHARED.with_borrow(|shared| {
            shelf_range(
                shared
                    .sections
                    .iter()
                    .map(|s| (s.title, s.places.len(), self.collapsed.contains(&s.title))),
            )
        })
    }

    pub(super) fn row_count(&self) -> usize {
        if self.pane.folders {
            return self.tree.rows().len();
        }
        SHARED.with_borrow(|shared| {
            shared
                .sections
                .iter()
                .map(|s| {
                    1 + if self.collapsed.contains(&s.title) {
                        0
                    } else {
                        s.places.len()
                    }
                })
                .sum()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shelf_rows_are_found_among_the_others() {
        // Favourites: a heading and one place, then the Shelf's heading.
        let with = |shelf: usize, folded: bool| {
            shelf_range([("Favourites", 1, false), (SHELF, shelf, folded)])
        };
        assert_eq!(with(3, false), Some((3, 5)));
        assert_eq!(with(0, false), None, "a heading with no entry");
        assert_eq!(with(1, false), Some((3, 3)), "a single entry");
        assert_eq!(with(3, true), None, "folded");
        assert_eq!(
            shelf_range([("Favourites", 2, true), (SHELF, 2, false)]),
            Some((2, 3)),
            "a folded section above takes only its heading"
        );
    }
}
