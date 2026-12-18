//! Problem markers (plan, 11.1): what y-plore would say about the settings
//! **as they are being edited**, each on its screen and, for a line of a list,
//! on that line.
//!
//! The settings are written as Save would write them and read back by
//! y-plore's own reader (`y_plore::settings::problems`), which gives each
//! warning the element it is about; here that element becomes a screen and a
//! row. Recomputed after every change ([`Problems::of`]), so a marker goes the
//! moment the value is fixed. The banner above every screen keeps saying what
//! is wrong in the files **on disk**: an entry y-plore cannot read at all is
//! not in the model, and so has no row.
//!
//! Where a screen already checks a line itself (a file type, an icon, a
//! colour: by the reader's own rules, made public for it), the reader's words
//! for that line are shown only when the screen found nothing, so a problem is
//! never said twice.

use y_plore::ipc::Screen;
use y_plore::settings::edit::Draft;
use y_plore::settings::problems::{Problem, Step, problems};
use y_plore::vcs::status::State;
use y_plore::vcs::style::state_named;

/// A line of a list that a problem can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    FileType(usize),
    Icon(usize),
    Color(usize),
    State(State),
}

/// The screen an element of `y-plore.xml` is edited on.
fn screen_of(place: &[Step]) -> Screen {
    let first = place.first().map(|step| step.element.as_str());
    let second = place.get(1).map(|step| step.element.as_str());
    match (first, second) {
        (Some("tabs" | "start-page"), _) => Screen::Tabs,
        (Some("sidebar" | "quick-jump" | "path-bar"), _) => Screen::Sidebar,
        (Some("list" | "file-types" | "second-pane"), _) => Screen::FileList,
        (Some("marks"), _) => Screen::Marks,
        (Some("open-with"), _) => Screen::OpenWith,
        (Some("icons" | "colors"), _) => Screen::Catalog,
        (Some("keys"), _) => Screen::Keys,
        (Some("git"), Some("folder")) => Screen::GitTrust,
        (Some("git"), _) => Screen::Git,
        (Some("favourites"), _) => Screen::Favourites,
        (Some("looks"), _) => Screen::Looks,
        (Some("places"), _) => Screen::Places,
        // `<operations>`, `<instance>`, `<session>`, `<recent>`, the root, and
        // what is not known: General, which shows where the file is.
        _ => Screen::General,
    }
}

/// The line of a list an element is, if it is one.
fn line_of(place: &[Step]) -> Option<Line> {
    let (first, second) = (place.first()?, place.get(1)?);
    match (first.element.as_str(), second.element.as_str()) {
        ("file-types", "file-type") => Some(Line::FileType(second.rank)),
        ("icons", "icon") => Some(Line::Icon(second.rank)),
        ("colors", "color") => Some(Line::Color(second.rank)),
        ("git", "state") => second
            .name
            .as_deref()
            .and_then(state_named)
            .map(Line::State),
        _ => None,
    }
}

/// The problems of the settings being edited, by screen and line.
#[derive(Debug, Default)]
pub struct Problems(Vec<(Screen, Option<Line>, String)>);

impl Problems {
    pub fn of(draft: &Draft) -> Problems {
        Problems::from_problems(problems(&draft.to_xml()))
    }

    fn from_problems(found: Vec<Problem>) -> Problems {
        Problems(
            found
                .into_iter()
                .map(|problem| {
                    (
                        screen_of(&problem.place),
                        line_of(&problem.place),
                        problem.message,
                    )
                })
                .collect(),
        )
    }

    /// What is said about `screen` but not about one of its lines.
    pub fn on_screen(&self, screen: Screen) -> Vec<String> {
        self.0
            .iter()
            .filter(|(s, line, _)| *s == screen && line.is_none())
            .map(|(_, _, message)| message.clone())
            .collect()
    }

    /// What is said about `line`.
    pub fn on_line(&self, line: Line) -> Vec<String> {
        self.0
            .iter()
            .filter(|(_, l, _)| *l == Some(line))
            .map(|(_, _, message)| format!("⚠ {message}"))
            .collect()
    }

    /// How many problems `screen` has, lines included: for the pane.
    pub fn count(&self, screen: Screen) -> usize {
        self.0.iter().filter(|(s, _, _)| *s == screen).count()
    }

    /// `own` (what a screen found itself), else the reader's words for `line`.
    pub fn or_line(&self, own: Vec<String>, line: Line) -> Vec<String> {
        if own.is_empty() {
            self.on_line(line)
        } else {
            own
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_plore::settings::Settings;

    fn draft(text: &str) -> Draft {
        Draft::from(Settings::parse(text))
    }

    #[test]
    fn the_shipped_file_has_none() {
        let problems = Problems::of(&draft(y_plore::settings::DEFAULT_XML));
        assert!(problems.0.is_empty(), "{:?}", problems.0);
    }

    #[test]
    fn a_problem_goes_to_its_screen_and_line() {
        let problems = Problems::from_problems(vec![
            Problem {
                message: "a".into(),
                place: vec![Step {
                    element: "tabs".into(),
                    rank: 0,
                    name: None,
                }],
            },
            Problem {
                message: "b".into(),
                place: vec![
                    Step {
                        element: "git".into(),
                        rank: 0,
                        name: None,
                    },
                    Step {
                        element: "state".into(),
                        rank: 2,
                        name: Some("modified".into()),
                    },
                ],
            },
            Problem {
                message: "c".into(),
                place: Vec::new(),
            },
        ]);
        assert_eq!(problems.on_screen(Screen::Tabs), ["a"]);
        assert!(
            problems.on_screen(Screen::Git).is_empty(),
            "b is on its line"
        );
        assert_eq!(problems.on_line(Line::State(State::Modified)), ["⚠ b"]);
        assert_eq!(problems.count(Screen::Git), 1);
        assert_eq!(problems.on_screen(Screen::General), ["c"]);
        assert_eq!(
            problems.or_line(vec!["own".into()], Line::State(State::Modified)),
            ["own"]
        );
    }
}
