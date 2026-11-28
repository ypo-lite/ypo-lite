//! What a row of the list shows of git (`docs/design/git-plan.md`, G1, G4 and
//! G5): the states of the rows of one folder, and the symbol of each state.
//! No window, no disk.

use std::sync::Arc;

use super::status::{Priority, RepoStatus, Side, State, Totals};

/// The states of the rows of one folder of a repository.
#[derive(Debug, Clone)]
pub struct RowStates {
    status: Arc<RepoStatus>,
    /// The folder from the repository's root, with `/` and ending with one;
    /// empty for the root.
    prefix: String,
}

/// The same status of the same folder: nothing to draw or sort again.
impl PartialEq for RowStates {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.status, &other.status) && self.prefix == other.prefix
    }
}

impl RowStates {
    /// `None` when `folder` is not the repository's `root` or under it (by
    /// the text, case ignored).
    pub fn new(root: &str, folder: &str, status: Arc<RepoStatus>) -> Option<Self> {
        let mut parts = folder.trim_end_matches('\\').split('\\');
        for part in root.trim_end_matches('\\').split('\\') {
            if parts.next()?.to_lowercase() != part.to_lowercase() {
                return None;
            }
        }
        let prefix = parts.map(|part| format!("{part}/")).collect();
        Some(Self { status, prefix })
    }

    /// What the row called `name` says; `None`: nothing.
    pub fn row(&self, name: &str) -> Option<Totals> {
        // git's own folder has no indicator, even inside an untracked one.
        if name.eq_ignore_ascii_case(".git") {
            return None;
        }
        self.status.row(&format!("{}{name}", self.prefix))
    }

    /// What git says was deleted in the folder, staged or not: the names, and
    /// whether each leads to deeper paths (a folder). **Whether they are gone
    /// from the folder is for its listing to say.** By name.
    pub fn deleted(&self) -> Vec<(String, bool)> {
        let inside: Vec<String> = self
            .prefix
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_lowercase)
            .collect();
        let mut found = std::collections::BTreeMap::new();
        for change in self.status.changes() {
            if !Side::BOTH
                .map(|side| change.on(side))
                .contains(&Some(State::Deleted))
            {
                continue;
            }
            let mut parts = change.path.split('/');
            let here = inside
                .iter()
                .all(|folder| parts.next().is_some_and(|p| p.to_lowercase() == *folder));
            let Some(name) = parts.next().filter(|_| here) else {
                continue;
            };
            if name.eq_ignore_ascii_case(".git") {
                continue;
            }
            let is_dir = parts.next().is_some();
            let entry = found
                .entry(name.to_lowercase())
                .or_insert_with(|| (name.to_string(), is_dir));
            entry.1 |= is_dir;
        }
        found.into_values().collect()
    }

    /// What the row called `name` was renamed or copied from.
    pub fn original(&self, name: &str) -> Option<&str> {
        let change = self.status.change(&format!("{}{name}", self.prefix))?;
        change.original.as_deref()
    }

    /// What the row called `name` shows: [`row`](Self::row), but a folder's
    /// is only what it says of itself unless `folders` (`<git folders>`).
    pub fn totals(&self, name: &str, is_dir: bool, folders: bool) -> Option<Totals> {
        if !is_dir || folders {
            return self.row(name);
        }
        if name.eq_ignore_ascii_case(".git") {
            return None;
        }
        self.status.own_row(&format!("{}{name}", self.prefix))
    }

    /// The two places of the status column: staged, then not staged.
    pub fn column(totals: Option<Totals>, priority: &Priority) -> [Option<State>; 2] {
        let totals = totals.unwrap_or_default();
        Side::BOTH.map(|side| totals.most_urgent(side, priority))
    }

    /// Where the row goes when sorted on the status column: 0 is the most
    /// urgent state; rows with none come last.
    pub fn rank(totals: Option<Totals>, priority: &Priority) -> u8 {
        let order = priority.order();
        let place = totals
            .and_then(|totals| totals.badge(priority))
            .and_then(|badge| order.iter().position(|&state| state == badge));
        place.unwrap_or(order.len()) as u8
    }
}

/// The shape of a symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Dot,
    Square,
    Ring,
    Triangle,
    Plus,
    Minus,
    Check,
    Question,
    Diamond,
    /// A ring of dots.
    Dotted,
}

impl Shape {
    /// The value of a `shape` setting.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "dot" => Self::Dot,
            "square" => Self::Square,
            "ring" => Self::Ring,
            "triangle" => Self::Triangle,
            "plus" => Self::Plus,
            "minus" => Self::Minus,
            "check" => Self::Check,
            "question" => Self::Question,
            "diamond" => Self::Diamond,
            "dotted" => Self::Dotted,
            _ => return None,
        })
    }
}

/// A state's symbol by default: a shape, and the name of a colour of
/// `<colors>` (`None`: grey). What the settings say is `style`'s.
pub fn mark(state: State) -> (Shape, Option<&'static str>) {
    match state {
        State::Conflict => (Shape::Triangle, Some("red")),
        State::Deleted => (Shape::Minus, Some("red")),
        State::Modified => (Shape::Dot, Some("orange")),
        State::Renamed => (Shape::Ring, Some("blue")),
        State::Staged => (Shape::Check, Some("green")),
        // Not a plus, which says "added".
        State::Untracked => (Shape::Question, Some("teal")),
        State::Ignored => (Shape::Ring, None),
    }
}

/// Points tried across and down a pixel.
const SAMPLES: usize = 4;

/// Whether the point (`x`, `y`) of the unit square is in `shape`.
fn inside(shape: Shape, x: f32, y: f32) -> bool {
    let (dx, dy) = (x - 0.5, y - 0.5);
    let radius = (dx * dx + dy * dy).sqrt();
    let bar = |along: f32, across: f32| along.abs() <= 0.45 && across.abs() <= 0.12;
    match shape {
        Shape::Dot => radius <= 0.40,
        Shape::Square => dx.abs() <= 0.36 && dy.abs() <= 0.36,
        Shape::Ring => (0.24..=0.44).contains(&radius),
        // Point up: as wide at `y` as it has come down.
        Shape::Triangle => (0.06..=0.90).contains(&y) && dx.abs() <= (y - 0.06) / 0.84 * 0.48,
        Shape::Plus => bar(dx, dy) || bar(dy, dx),
        Shape::Minus => bar(dx, dy),
        // Two strokes: down to the right, then up.
        Shape::Check => {
            near((x, y), (0.14, 0.52), (0.40, 0.78), 0.13)
                || near((x, y), (0.40, 0.78), (0.86, 0.24), 0.13)
        }
        Shape::Diamond => dx.abs() + dy.abs() <= 0.46,
        // Six dots on a circle.
        Shape::Dotted => DOTS.iter().any(|&(at_x, at_y)| {
            let (off_x, off_y) = (dx - at_x, dy - at_y);
            off_x * off_x + off_y * off_y <= 0.12 * 0.12
        }),
        // A hook (an arc from the left over the top to the lower right), a
        // stem back to the middle, and a dot under it.
        Shape::Question => {
            let (across, down) = (dx, y - 0.30);
            let from_centre = (across * across + down * down).sqrt();
            let hook = (0.10..=0.31).contains(&from_centre)
                && down.atan2(across) <= std::f32::consts::FRAC_PI_4;
            hook || near((x, y), (0.645, 0.445), (0.50, 0.56), 0.105)
                || near((x, y), (0.50, 0.56), (0.50, 0.58), 0.105)
                || dx * dx + (y - 0.865) * (y - 0.865) <= 0.125 * 0.125
        }
    }
}

/// Where the dotted ring's dots are, from the middle: 0.36 away, every
/// sixth of a turn.
const DOTS: [(f32, f32); 6] = [
    (0.36, 0.0),
    (0.18, 0.312),
    (-0.18, 0.312),
    (-0.36, 0.0),
    (-0.18, -0.312),
    (0.18, -0.312),
];

/// Whether a point is within `reach` of the line from `from` to `to`.
fn near((x, y): (f32, f32), from: (f32, f32), to: (f32, f32), reach: f32) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let along = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (off_x, off_y) = (x - from.0 - along * dx, y - from.1 - along * dy);
    off_x * off_x + off_y * off_y <= reach * reach
}

/// The question mark of 6 pixels, a folder's by default at 100 %: drawn from
/// the shape, its dot would run into its stem.
const QUESTION_6: [&str; 6] = [".####.", "##..##", "...##.", "..##..", "......", "..##.."];

/// How much of each pixel of a `size`×`size` picture `shape` covers, 0 to
/// 255, top row first.
pub fn coverage(shape: Shape, size: usize) -> Vec<u8> {
    if shape == Shape::Question && size == QUESTION_6.len() {
        return QUESTION_6
            .iter()
            .flat_map(|row| row.bytes())
            .map(|pixel| if pixel == b'#' { 255 } else { 0 })
            .collect();
    }
    let step = 1.0 / (size * SAMPLES) as f32;
    let mut pixels = Vec::with_capacity(size * size);
    for row in 0..size {
        for column in 0..size {
            let mut hits = 0;
            for down in 0..SAMPLES {
                for across in 0..SAMPLES {
                    let x = ((column * SAMPLES + across) as f32 + 0.5) * step;
                    let y = ((row * SAMPLES + down) as f32 + 0.5) * step;
                    hits += usize::from(inside(shape, x, y));
                }
            }
            pixels.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }
    pixels
}

/// `coverage` painted in `rgb` (0xRRGGBB): `0xAARRGGBB` words with the
/// colour already multiplied by the alpha, as `AlphaBlend` takes them.
pub fn tint(coverage: &[u8], rgb: u32) -> Vec<u32> {
    let [_, red, green, blue] = rgb.to_be_bytes();
    coverage
        .iter()
        .map(|&alpha| {
            let part = |value: u8| (u32::from(value) * u32::from(alpha) / 255) as u8;
            u32::from_be_bytes([alpha, part(red), part(green), part(blue)])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(output: &str) -> Arc<RepoStatus> {
        Arc::new(RepoStatus::parse(output.replace('\n', "\0").as_bytes()))
    }

    #[test]
    fn rows_are_found_from_the_folder_shown() {
        let status =
            status("1 MM N... 1 1 1 a b src/ui/App.rs\n? new/\n1 .D N... 1 1 1 a b gone\n");
        let priority = Priority::default();
        let root = RowStates::new(r"C:\Dev\R", r"c:\dev\r\", status.clone()).expect("the root");
        assert_eq!(
            RowStates::column(root.row("src"), &priority),
            [Some(State::Staged), Some(State::Modified)]
        );
        assert_eq!(
            RowStates::column(root.row("gone"), &priority),
            [None, Some(State::Deleted)]
        );
        assert_eq!(
            RowStates::column(root.row("clean.txt"), &priority),
            [None, None]
        );

        let ui = RowStates::new(r"C:\Dev\R", r"C:\Dev\R\SRC\ui", status.clone()).expect("under");
        assert!(ui.row("app.rs").is_some() && ui.row("src").is_none());

        // All of an untracked folder is untracked, git's own folder apart.
        let new = RowStates::new(r"C:\Dev\R", r"C:\Dev\R\new", status.clone()).expect("under");
        assert_eq!(
            RowStates::column(new.row("a"), &priority),
            [None, Some(State::Untracked)]
        );
        assert!(new.row(".GIT").is_none());

        for outside in [r"C:\Dev", r"C:\Dev\Rx", r"D:\Dev\R"] {
            assert!(RowStates::new(r"C:\Dev\R", outside, status.clone()).is_none());
        }
        // A repository that is a whole drive.
        let drive = RowStates::new(r"D:\", r"D:\src\ui", status).expect("under");
        assert!(drive.row("App.rs").is_some());
    }

    #[test]
    fn the_deleted_names_of_a_folder_are_found_files_and_folders() {
        let status = status(
            "1 .D N... 1 1 1 a b src/gone.rs\n1 D. N... 1 1 1 a b src/staged.rs\n\
             1 .D N... 1 1 1 a b src/Old/a\n1 D. N... 1 1 1 a b src/old/deep/b\n\
             1 .M N... 1 1 1 a b src/changed.rs\n1 .D N... 1 1 1 a b top\n\
             2 R. N... 1 1 1 a b R100 src/new.rs\nsrc/was.rs\n",
        );
        let at = |folder: &str| {
            RowStates::new(r"C:\r", folder, status.clone())
                .expect("under")
                .deleted()
        };
        let named = |name: &str, is_dir| (name.to_string(), is_dir);
        assert_eq!(
            at(r"C:\r\SRC"),
            [
                named("gone.rs", false),
                named("Old", true),
                named("staged.rs", false),
            ],
            "a rename leaves nothing for the old name"
        );
        assert_eq!(at(r"C:\r"), [named("src", true), named("top", false)]);
        assert_eq!(
            at(r"C:\r\src\old"),
            [named("a", false), named("deep", true)]
        );
        assert!(at(r"C:\r\other").is_empty());
        let rows = RowStates::new(r"C:\r", r"C:\r\src", status).expect("under");
        assert_eq!(rows.original("NEW.rs"), Some("src/was.rs"));
        assert_eq!(rows.original("gone.rs"), None);
    }

    #[test]
    fn the_most_urgent_state_ranks_first_and_clean_rows_last() {
        let status = status("1 M. N... 1 1 1 a b s\n1 MD N... 1 1 1 a b d\n? u\n");
        let rows = RowStates::new(r"C:\r", r"C:\r", status).expect("the root");
        let priority = Priority::default();
        let rank = |name| RowStates::rank(rows.row(name), &priority);
        assert!(rank("d") < rank("s") && rank("s") < rank("u"));
        assert!(rank("u") < rank("clean"));
        assert_eq!(rank("clean"), State::ALL.len() as u8);
    }

    #[test]
    fn without_folders_a_folder_says_only_what_is_its_own() {
        let status = status("1 .M N... 1 1 1 a b src/ui/a\n? new/\n1 .D N... 1 1 1 a b gone\n");
        let at = |folder: &str| RowStates::new(r"C:\r", folder, status.clone()).expect("under");
        let root = at(r"C:\r");
        assert!(root.totals("src", true, true).is_some());
        assert!(
            root.totals("src", true, false).is_none(),
            "only what is under it"
        );
        assert!(
            root.totals("new", true, false).is_some(),
            "untracked itself"
        );
        assert!(root.totals("gone", false, false).is_some(), "a file");
        assert!(
            at(r"C:\r\new").totals("sub", true, false).is_some(),
            "in an untracked one"
        );
    }

    #[test]
    fn two_are_the_same_for_the_same_status_and_folder() {
        let one = status("? a\n");
        let rows = |folder, status: &Arc<RepoStatus>| {
            RowStates::new(r"C:\r", folder, status.clone()).expect("under")
        };
        assert_eq!(rows(r"C:\r\x", &one), rows(r"C:\r\x", &one));
        assert_ne!(rows(r"C:\r\x", &one), rows(r"C:\r\y", &one));
        assert_ne!(rows(r"C:\r\x", &one), rows(r"C:\r\x", &status("? a\n")));
    }

    #[test]
    fn the_symbols_differ_at_the_sizes_drawn() {
        let shapes = [
            Shape::Dot,
            Shape::Square,
            Shape::Ring,
            Shape::Triangle,
            Shape::Plus,
            Shape::Minus,
            Shape::Check,
            Shape::Question,
            Shape::Diamond,
            Shape::Dotted,
        ];
        for size in [10, 12, 15, 20] {
            let drawn: Vec<Vec<u8>> = shapes.iter().map(|&s| coverage(s, size)).collect();
            for (at, one) in drawn.iter().enumerate() {
                assert_eq!(one.len(), size * size);
                assert!(one.iter().any(|&alpha| alpha > 200), "{:?}", shapes[at]);
                assert_eq!(one[0], 0, "the corner stays empty: {:?}", shapes[at]);
                assert!(!drawn[at + 1..].contains(one), "{:?}", shapes[at]);
            }
            let middle = size / 2 * size + size / 2;
            assert_eq!(coverage(Shape::Ring, size)[middle], 0, "a ring is hollow");
        }
    }

    #[test]
    fn the_question_mark_s_dot_stays_apart() {
        for size in [6, 8, 10, 12, 16, 20] {
            let rows: Vec<u32> = coverage(Shape::Question, size)
                .chunks(size)
                .map(|row| row.iter().map(|&alpha| u32::from(alpha)).sum())
                .collect();
            // A row clearly fainter than one further down: the gap.
            let gap = (size / 2..size - 1).any(|at| {
                let below = rows[at + 1..].iter().max().copied().unwrap_or(0);
                rows[at] * 10 < below * 6
            });
            assert!(gap, "{size}: {rows:?}");
        }
    }

    #[test]
    fn the_colour_is_multiplied_by_the_alpha() {
        assert_eq!(tint(&[0, 255, 51], 0xFF8000), [0, 0xFFFF_8000, 0x3333_1900]);
    }
}
