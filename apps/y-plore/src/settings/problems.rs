//! What y-plore would say about a settings text, each message with the place
//! it is about: for the settings app's problem markers
//! (`apps/y-plore-config/docs/design/architecture.md`, 11.1). No window, no disk.
//!
//! The reader's warnings end with `(line N)`: the element that opens on that
//! line is the one they are about. Its place is the way to it from the root,
//! each step an element's name and its rank among the siblings of that name
//! (`<file-types>`, then the third `<file-type>`), so a row can be found
//! without the reader knowing anything about screens.

use y_core::xml::{Document, Element};

use super::Settings;

/// One step of a place: an element, its rank among its siblings of the same
/// name, and its `name` attribute if it has one (`<state name="modified">`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub element: String,
    pub rank: usize,
    pub name: Option<String>,
}

/// A warning, without the file's name and the line (the line of a text that
/// is not on disk would mislead), and what it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    /// From under the root; empty when the warning names no line, or the root.
    pub place: Vec<Step>,
}

/// The line a warning points at, and the warning without it and without the
/// file's name.
fn split(warning: &str) -> (String, Option<u32>) {
    let mut message = warning.trim();
    for prefix in [
        concat!("y-plore.xml", ": "),
        concat!("y-plore-folders.xml", ": "),
    ] {
        message = message.strip_prefix(prefix).unwrap_or(message);
    }
    if let Some(open) = message.rfind("(line ")
        && message.ends_with(')')
        && let Ok(line) = message[open + 6..message.len() - 1].parse()
    {
        return (message[..open].trim_end().to_owned(), Some(line));
    }
    (message.to_owned(), None)
}

/// The way from under `element` to the deepest element opening on `line`.
fn way_to(element: Element<'_>, line: u32, way: &mut Vec<Step>) -> bool {
    let mut ranks: Vec<(&str, usize)> = Vec::new();
    // The children in order; the one to go into is the last opening at or
    // before the line.
    let mut best: Option<(Element<'_>, usize)> = None;
    for child in element.children() {
        let rank = match ranks.iter_mut().find(|(name, _)| *name == child.name()) {
            Some((_, count)) => {
                *count += 1;
                *count - 1
            }
            None => {
                ranks.push((child.name(), 1));
                0
            }
        };
        if child.line() <= line {
            best = Some((child, rank));
        }
    }
    let Some((child, rank)) = best else {
        return false;
    };
    way.push(Step {
        element: child.name().to_owned(),
        rank,
        name: child.attr("name").map(str::to_owned),
    });
    if child.line() == line {
        // A child of it may open on the same line (`<a><b/></a>`): deepest.
        let depth = way.len();
        if !way_to(child, line, way) {
            way.truncate(depth);
        }
        return true;
    }
    if way_to(child, line, way) {
        return true;
    }
    way.pop();
    false
}

/// What y-plore would say about the settings text `text`, each with its place.
pub fn problems(text: &str) -> Vec<Problem> {
    let warnings = Settings::parse(text).warnings;
    let document = Document::parse(text).ok();
    warnings
        .iter()
        .map(|warning| {
            let (message, line) = split(warning);
            let mut place = Vec::new();
            if let (Some(document), Some(line)) = (&document, line) {
                way_to(document.root(), line, &mut place);
            }
            Problem { message, place }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_is_split_from_its_file_and_line() {
        assert_eq!(
            split("y-plore.xml: unknown setting \"x\" in <list> (line 12)"),
            ("unknown setting \"x\" in <list>".to_owned(), Some(12))
        );
        assert_eq!(split("no line here"), ("no line here".to_owned(), None));
    }

    #[test]
    fn each_warning_finds_its_element() {
        let text = "<y-plore>\n\
                    <list layout=\"nope\"/>\n\
                    <file-types>\n\
                    <file-type extensions=\"rs\"/>\n\
                    <file-type extensions=\"md\" icon=\"x\" bogus=\"1\"/>\n\
                    </file-types>\n\
                    <git>\n\
                    <state name=\"modified\" shape=\"blob\"/>\n\
                    </git>\n\
                    </y-plore>";
        let problems = problems(text);
        let step = |p: &Problem, i: usize| {
            p.place
                .get(i)
                .map(|s| (s.element.clone(), s.rank, s.name.clone()))
        };
        let of = |word: &str| {
            problems
                .iter()
                .find(|p| p.message.contains(word))
                .unwrap_or_else(|| panic!("{word}: {problems:?}"))
        };
        assert_eq!(step(of("nope"), 0), Some(("list".into(), 0, None)));
        let bogus = of("bogus");
        assert_eq!(step(bogus, 0), Some(("file-types".into(), 0, None)));
        assert_eq!(step(bogus, 1), Some(("file-type".into(), 1, None)));
        assert!(!bogus.message.contains("line"));
        let blob = of("blob");
        assert_eq!(
            step(blob, 1),
            Some(("state".into(), 0, Some("modified".into())))
        );
    }
}
