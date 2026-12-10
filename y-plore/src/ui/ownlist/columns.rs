//! The columns: which there are, in what order and how wide. No window, tested
//! alone.
//!
//! Name, then **Git when the folder is in a repository that shows it** (after
//! the name, as Windows' list view shows it), then Modified and Size. A column is
//! known by its kind, not by a number: the git column comes and goes, and the
//! numbers of the others would move with it.
//!
//! The user may hide a column (the header's menu, own list plan N2), **never
//! the name**. A hidden column keeps its width and its place in the order, for
//! when it is shown again.

use y_plore::controls::text::scale;
use y_plore::listing::SortKey;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Name,
    Git,
    Modified,
    Size,
}

impl Column {
    pub fn title(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Git => "Git",
            Column::Modified => "Modified",
            Column::Size => "Size",
        }
    }

    /// The sort a click on this column's title asks for.
    pub fn sort_key(self) -> SortKey {
        match self {
            Column::Name => SortKey::Name,
            Column::Git => SortKey::Git,
            Column::Modified => SortKey::Modified,
            Column::Size => SortKey::Size,
        }
    }

    /// The column a sort is by.
    pub fn of_key(key: SortKey) -> Column {
        match key {
            SortKey::Name => Column::Name,
            SortKey::Git => Column::Git,
            SortKey::Modified => Column::Modified,
            SortKey::Size => Column::Size,
        }
    }

    /// The width at 100 %: the former `ListView`'s, and its git
    /// column's, which holds two symbols or, in words, more.
    fn base(self, words: bool) -> i32 {
        match self {
            Column::Name => 320,
            Column::Git if words => 150,
            Column::Git => 52,
            Column::Modified => 140,
            Column::Size => 90,
        }
    }

    fn slot(self) -> usize {
        self as usize
    }

    /// The columns a user may hide, in their first order.
    pub const OPTIONAL: [Column; 3] = [Column::Git, Column::Modified, Column::Size];

    /// Its word in the state file.
    pub fn key(self) -> &'static str {
        match self {
            Column::Name => "name",
            Column::Git => "git",
            Column::Modified => "modified",
            Column::Size => "size",
        }
    }

    pub fn of_word(word: &str) -> Option<Column> {
        [Column::Name, Column::Git, Column::Modified, Column::Size]
            .into_iter()
            .find(|column| column.key() == word)
    }
}

/// The widths, in pixels, and whether the git column is there (`Some(words)`).
#[derive(Clone, Copy, Debug)]
pub struct Columns {
    widths: [i32; 4],
    git: Option<bool>,
    /// The order they are shown in (git, if it is not there, is skipped).
    order: [Column; 4],
    /// Hidden by the user, by slot; never the name.
    hidden: [bool; 4],
}

impl Columns {
    pub fn new(dpi: u32, git: Option<bool>) -> Self {
        let words = git == Some(true);
        let width = |column: Column| scale(column.base(words), dpi);
        Self {
            widths: [
                width(Column::Name),
                width(Column::Git),
                width(Column::Modified),
                width(Column::Size),
            ],
            git,
            order: [Column::Name, Column::Git, Column::Modified, Column::Size],
            hidden: [false; 4],
        }
    }

    /// The columns shown, in the order they are shown.
    pub fn shown(&self) -> impl Iterator<Item = Column> + '_ {
        self.order.into_iter().filter(|&column| {
            (column != Column::Git || self.git.is_some()) && !self.hidden[column.slot()]
        })
    }

    pub fn is_hidden(&self, column: Column) -> bool {
        self.hidden[column.slot()]
    }

    /// Hides exactly the columns of `hidden` (the name is never hidden).
    /// Whether that changed anything.
    pub fn set_hidden(&mut self, hidden: &[Column]) -> bool {
        let mut new = [false; 4];
        for &column in hidden.iter().filter(|&&c| c != Column::Name) {
            new[column.slot()] = true;
        }
        let changed = new != self.hidden;
        self.hidden = new;
        changed
    }

    /// The columns as at first at `dpi`: widths, order, none hidden. Git stays
    /// as it is.
    pub fn reset(&mut self, dpi: u32) {
        *self = Columns::new(dpi, self.git);
    }

    /// A new DPI: every width follows it, the user's own widths included.
    pub fn rescale(&mut self, from: u32, to: u32) {
        for width in &mut self.widths {
            *width = (i64::from(*width) * i64::from(to) / i64::from(from.max(1))) as i32;
        }
    }

    /// The git column comes, goes, or changes between symbols and words. What
    /// the user did to the other columns stays; git comes **right after the
    /// name**.
    pub fn set_git(&mut self, dpi: u32, git: Option<bool>) {
        if git == self.git {
            return;
        }
        let appearing = self.git.is_none();
        let changes_kind = (self.git == Some(true)) != (git == Some(true));
        self.git = git;
        if git.is_some() && (appearing || changes_kind) {
            self.widths[Column::Git.slot()] = scale(Column::Git.base(git == Some(true)), dpi);
        }
        if appearing && git.is_some() {
            self.put_git_after_the_name();
        }
    }

    fn put_git_after_the_name(&mut self) {
        let mut rest: Vec<Column> = self
            .order
            .into_iter()
            .filter(|&column| column != Column::Git)
            .collect();
        let after = rest.iter().position(|&column| column == Column::Name);
        rest.insert(after.map_or(0, |at| at + 1), Column::Git);
        self.order = [rest[0], rest[1], rest[2], rest[3]];
    }

    /// The user moved the column shown at `from` to `to` (places among those
    /// shown). **The name stays first**: false, and nothing moves, if that is
    /// what was asked, or a place that is not there. The columns not shown
    /// keep their places among the others (git comes back after the name
    /// anyway, [`set_git`](Self::set_git)).
    pub fn move_shown(&mut self, from: usize, to: usize) -> bool {
        let shown: Vec<Column> = self.shown().collect();
        if from == 0 || to == 0 || from >= shown.len() || to >= shown.len() {
            return false;
        }
        if from == to {
            return true;
        }
        let (column, target) = (shown[from], shown[to]);
        let mut order: Vec<Column> = self.order.into_iter().filter(|&c| c != column).collect();
        let at = order.iter().position(|&c| c == target).unwrap_or(1);
        // Moved right: after the one it lands on; left: before it.
        order.insert(if to > from { at + 1 } else { at }, column);
        self.order = [order[0], order[1], order[2], order[3]];
        true
    }

    pub fn count(&self) -> usize {
        self.shown().count()
    }

    /// The column in the `place`th position shown.
    pub fn at(&self, place: usize) -> Option<Column> {
        self.shown().nth(place)
    }

    pub fn has_git(&self) -> bool {
        self.git.is_some()
    }

    pub fn width(&self, column: Column) -> i32 {
        self.widths[column.slot()]
    }

    pub fn set_width(&mut self, column: Column, width: i32) {
        self.widths[column.slot()] = width.max(0);
    }

    /// Where a column starts, from the left of the rows.
    pub fn left(&self, column: Column) -> i32 {
        self.shown()
            .take_while(|&shown| shown != column)
            .map(|shown| self.width(shown))
            .sum()
    }

    /// The width of all of them.
    pub fn total(&self) -> i32 {
        self.shown().map(|column| self.width(column)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_git_there_are_three_columns_and_with_it_git_is_after_the_name() {
        let plain = Columns::new(96, None);
        assert_eq!(
            plain.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Modified, Column::Size]
        );
        assert_eq!(plain.count(), 3);
        assert_eq!(plain.total(), 320 + 140 + 90);

        let git = Columns::new(96, Some(false));
        assert_eq!(
            git.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Git, Column::Modified, Column::Size]
        );
        assert_eq!(git.at(1), Some(Column::Git));
        assert_eq!(git.at(4), None);
        assert_eq!(git.left(Column::Git), 320);
        assert_eq!(git.left(Column::Modified), 320 + 52);
        assert_eq!(git.left(Column::Size), 320 + 52 + 140);
        assert_eq!(git.total(), 320 + 52 + 140 + 90);
    }

    #[test]
    fn the_git_column_is_wider_in_words_and_every_width_follows_the_dpi() {
        assert_eq!(Columns::new(96, Some(true)).width(Column::Git), 150);
        assert_eq!(Columns::new(192, Some(true)).width(Column::Git), 300);
        assert_eq!(Columns::new(144, None).width(Column::Name), 480);
    }

    #[test]
    fn a_width_changed_by_the_user_moves_what_is_after_it() {
        let mut columns = Columns::new(96, Some(false));
        columns.set_width(Column::Name, 400);
        assert_eq!(columns.left(Column::Git), 400);
        assert_eq!(columns.left(Column::Size), 400 + 52 + 140);
        columns.set_width(Column::Size, -5);
        assert_eq!(columns.width(Column::Size), 0, "never below nothing");
    }

    #[test]
    fn a_column_moved_by_the_user_keeps_the_name_first_and_git_comes_after_it() {
        let mut columns = Columns::new(96, None);
        // Size to the place of Modified.
        assert!(columns.move_shown(2, 1));
        assert_eq!(
            columns.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Size, Column::Modified]
        );
        assert_eq!(columns.left(Column::Modified), 320 + 90);
        // The name does not move, and nothing goes before it.
        assert!(!columns.move_shown(0, 1));
        assert!(!columns.move_shown(1, 0));
        assert!(!columns.move_shown(1, 7));
        // Git comes after the name, whatever the others were made to be.
        columns.set_git(96, Some(false));
        assert_eq!(
            columns.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Git, Column::Size, Column::Modified]
        );
        // With it there, a move counts the places shown.
        assert!(columns.move_shown(3, 2));
        assert_eq!(
            columns.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Git, Column::Modified, Column::Size]
        );
        // And gone, then back: after the name again.
        columns.set_git(96, None);
        assert!(columns.move_shown(2, 1));
        columns.set_git(96, Some(false));
        assert_eq!(columns.at(1), Some(Column::Git));
    }

    #[test]
    fn what_the_user_did_to_the_widths_stays_when_git_comes_and_when_the_dpi_changes() {
        let mut columns = Columns::new(96, None);
        columns.set_width(Column::Name, 400);
        columns.set_git(96, Some(false));
        assert_eq!(columns.width(Column::Name), 400, "git came: the name stays");
        assert_eq!(columns.width(Column::Git), 52);
        columns.set_git(96, Some(true));
        assert_eq!(columns.width(Column::Git), 150, "words are wider");
        columns.set_git(96, None);
        assert_eq!(columns.width(Column::Name), 400);
        columns.rescale(96, 192);
        assert_eq!(
            columns.width(Column::Name),
            800,
            "twice the dpi, twice the width"
        );
        assert_eq!(columns.width(Column::Modified), 280);
    }

    #[test]
    fn a_hidden_column_is_not_shown_and_comes_back_with_its_width_and_place() {
        let mut columns = Columns::new(96, Some(false));
        columns.set_width(Column::Modified, 200);
        assert!(columns.move_shown(3, 2), "Size before Modified");
        assert!(columns.set_hidden(&[Column::Modified, Column::Name]));
        assert_eq!(
            columns.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Git, Column::Size],
            "the name is never hidden"
        );
        assert!(!columns.is_hidden(Column::Name));
        assert_eq!(columns.total(), 320 + 52 + 90);
        // A move among those shown leaves the hidden one where it was.
        assert!(columns.move_shown(2, 1));
        assert!(!columns.set_hidden(&[Column::Modified]), "the same");
        assert!(columns.set_hidden(&[]));
        assert_eq!(
            columns.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Size, Column::Git, Column::Modified]
        );
        assert_eq!(columns.width(Column::Modified), 200);
        // Git hidden by the user stays hidden when it comes and goes.
        columns.set_hidden(&[Column::Git]);
        columns.set_git(96, None);
        columns.set_git(96, Some(true));
        assert_eq!(columns.count(), 3);
    }

    #[test]
    fn reset_is_as_at_first_with_git_as_it_is() {
        let mut columns = Columns::new(96, Some(false));
        columns.set_width(Column::Name, 500);
        columns.move_shown(3, 1);
        columns.set_hidden(&[Column::Size]);
        columns.reset(144);
        assert_eq!(
            columns.shown().collect::<Vec<_>>(),
            [Column::Name, Column::Git, Column::Modified, Column::Size]
        );
        assert_eq!(columns.width(Column::Name), 480);
        assert_eq!(Column::of_word("size"), Some(Column::Size));
        assert_eq!(Column::of_word("Size"), None);
    }

    #[test]
    fn a_sort_and_its_column_are_each_others() {
        for column in [Column::Name, Column::Git, Column::Modified, Column::Size] {
            assert_eq!(Column::of_key(column.sort_key()), column);
        }
    }
}
