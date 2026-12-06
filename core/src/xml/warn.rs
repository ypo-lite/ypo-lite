//! The reading half of the severity split every settings file follows: a
//! malformed document aborts the load with a line number, and anything else
//! that is recognised but wrong is a *warning*, collected with the line of
//! its element while the rest of the file still loads.
//!
//! A reader holds its warnings in a `Vec<String>` and implements [`Warn`] by
//! handing that list over; the checks every reader needs then come for free.

use std::fmt;
use std::ops::RangeInclusive;

use super::Element;

/// A reader that collects warnings.
///
/// Only [`Warn::warnings_mut`] is required; the rest is the scaffold the
/// readers of `y-snap`, `y-pop` and `y-coustic` used to write each for itself.
pub trait Warn {
    /// The warnings collected so far, each `line N: message`.
    fn warnings_mut(&mut self) -> &mut Vec<String>;

    /// Records `message` about `element`, with its line.
    fn warn(&mut self, element: Element<'_>, message: impl fmt::Display) {
        let line = element.line();
        self.warnings_mut().push(format!("line {line}: {message}"));
    }

    /// Reports attributes of `element` that are not in `known`: almost always
    /// a typo, and silently ignoring one means a setting that visibly does
    /// nothing.
    fn check(&mut self, element: Element<'_>, known: &[&str]) {
        let tag = element.name();
        for (name, _) in element.attributes() {
            if !known.contains(&name) {
                self.warn(element, format!("<{tag}> has no {name} attribute"));
            }
        }
    }

    /// Reports `element`, a repeat of the section `<name>`:
    /// [`Element::child`] reads only the first, so whatever a later one holds
    /// is ignored with nothing else in a position to notice.
    fn warn_second(&mut self, element: Element<'_>, name: &str) {
        self.warn(
            element,
            format!("a second <{name}> is ignored — only the first one is read"),
        );
    }

    /// A `true` or `false` attribute, `default` when absent; anything else is
    /// warned and also gives `default`.
    fn flag(&mut self, element: Element<'_>, name: &str, default: bool) -> bool {
        match element
            .attr(name)
            .map(|text| text.trim().to_ascii_lowercase())
        {
            None => default,
            Some(text) if text == "true" => true,
            Some(text) if text == "false" => false,
            Some(text) => {
                self.warn(element, format!("{name}={text:?} is not true or false"));
                default
            }
        }
    }

    /// An integer attribute clamped to `range`, `default` when absent or not a
    /// number; both of the latter two but absence are warned, and so is a
    /// value clamped.
    fn number(
        &mut self,
        element: Element<'_>,
        name: &str,
        range: &RangeInclusive<u32>,
        default: u32,
    ) -> u32 {
        let Some(text) = element.attr(name) else {
            return default;
        };
        let Ok(value) = text.trim().parse::<u32>() else {
            self.warn(element, format!("{name}={text:?} is not a number"));
            return default;
        };
        let clamped = value.clamp(*range.start(), *range.end());
        if clamped != value {
            let (low, high) = (range.start(), range.end());
            self.warn(
                element,
                format!("{name}={value} is outside {low}..{high}, using {clamped}"),
            );
        }
        clamped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Document;

    #[derive(Default)]
    struct Reader(Vec<String>);

    impl Warn for Reader {
        fn warnings_mut(&mut self) -> &mut Vec<String> {
            &mut self.0
        }
    }

    fn element(text: &str) -> (Document, Reader) {
        (Document::parse(text).expect("valid"), Reader::default())
    }

    #[test]
    fn a_warning_carries_the_line_of_its_element() {
        let (document, mut reader) = element("<a>\n  <b/>\n</a>");
        let b = document.root().child("b").expect("present");
        reader.warn(b, "odd");
        assert_eq!(reader.0, ["line 2: odd"]);
    }

    #[test]
    fn check_names_each_attribute_nobody_reads() {
        let (document, mut reader) = element(r#"<a x="1" y="2" z="3"/>"#);
        reader.check(document.root(), &["x"]);
        assert_eq!(
            reader.0,
            [
                "line 1: <a> has no y attribute",
                "line 1: <a> has no z attribute"
            ]
        );
    }

    #[test]
    fn warn_second_says_which_section_is_ignored() {
        let (document, mut reader) = element("<r><s/>\n<s/></r>");
        let second = document.root().children_named("s").nth(1).expect("two");
        reader.warn_second(second, "s");
        assert_eq!(
            reader.0,
            ["line 2: a second <s> is ignored — only the first one is read"]
        );
    }

    #[test]
    fn a_flag_is_read_trimmed_and_warned_when_neither_value() {
        let (document, mut reader) = element(r#"<a on=" TRUE " off="false" bad="maybe"/>"#);
        let a = document.root();
        assert!(reader.flag(a, "on", false));
        assert!(!reader.flag(a, "off", true));
        assert!(reader.flag(a, "missing", true));
        assert!(reader.0.is_empty());
        assert!(!reader.flag(a, "bad", false));
        assert_eq!(reader.0, [r#"line 1: bad="maybe" is not true or false"#]);
    }

    #[test]
    fn a_number_is_clamped_and_warned_when_outside_or_not_a_number() {
        let (document, mut reader) = element(r#"<a ok="5" big="99" bad="x"/>"#);
        let a = document.root();
        assert_eq!(reader.number(a, "ok", &(1..=10), 3), 5);
        assert_eq!(reader.number(a, "missing", &(1..=10), 3), 3);
        assert!(reader.0.is_empty());
        assert_eq!(reader.number(a, "big", &(1..=10), 3), 10);
        assert_eq!(reader.number(a, "bad", &(1..=10), 3), 3);
        assert_eq!(
            reader.0,
            [
                "line 1: big=99 is outside 1..10, using 10",
                r#"line 1: bad="x" is not a number"#
            ]
        );
    }
}
