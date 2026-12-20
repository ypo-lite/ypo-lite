//! Changing the text of a settings file in place: the value of an attribute, or
//! one element and what it holds. The rest of the file, comments and layout,
//! stays as it is, unlike a file read and written again with [`super::Writer`].
//! The text given must be one that parses.

use std::ops::Range;

/// A tag of the text; comments and declarations are not tags.
struct Tag<'a> {
    name: &'a str,
    /// From its `<` to past its `>`.
    at: Range<usize>,
    /// `</name>`.
    closing: bool,
    /// `<name/>`.
    empty: bool,
}

fn tags(text: &str) -> Vec<Tag<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find('<').map(|at| from + at) {
        let rest = &text[start + 1..];
        if rest.starts_with("!--") {
            let Some(end) = text[start..].find("-->") else {
                break;
            };
            from = start + end + 3;
            continue;
        }
        let Some(end) = tag_end(rest).map(|at| start + 1 + at + 1) else {
            break;
        };
        from = end;
        if rest.starts_with(['?', '!']) {
            continue;
        }
        let closing = rest.starts_with('/');
        let name = &text[start + 1 + usize::from(closing)..end - 1];
        let length = name
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(name.len());
        found.push(Tag {
            name: &name[..length],
            at: start..end,
            closing,
            empty: text[..end - 1].ends_with('/'),
        });
    }
    found
}

/// Where the `>` is of the tag that `text` continues.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at),
            (Some(open), _) if open == c => quote = None,
            _ => {}
        }
    }
    None
}

/// An attribute of a start tag, as places in the whole text.
struct Attribute<'a> {
    name: &'a str,
    /// With the space before it.
    whole: Range<usize>,
    /// Between its quotes.
    value: Range<usize>,
    quote: char,
}

fn attributes<'a>(text: &'a str, tag: &Tag) -> Vec<Attribute<'a>> {
    let mut found = Vec::new();
    let end = tag.at.end - 1;
    let mut at = tag.at.start + 1 + tag.name.len();
    loop {
        let rest = &text[at..end];
        let Some(equals) = rest.find('=') else {
            return found;
        };
        let name = rest[..equals].trim();
        let after = at + equals + 1;
        let Some(open) = text[after..end].find(['"', '\'']) else {
            return found;
        };
        let from = after + open + 1;
        let quote = char::from(text.as_bytes()[from - 1]);
        let Some(length) = text[from..end].find(quote) else {
            return found;
        };
        found.push(Attribute {
            name,
            whole: at..from + length + 1,
            value: from..from + length,
            quote,
        });
        at = from + length + 1;
    }
}

fn escaped(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Where the closing tag of the root begins.
fn root_end(tags: &[Tag]) -> Option<usize> {
    tags.iter()
        .rev()
        .find(|tag| tag.closing)
        .map(|tag| tag.at.start)
}

/// `text` with `name` of the element `element` set to `value`, the attribute or
/// the element added if absent. Where the element is written more than once,
/// the last to state the attribute is the one read, and the one changed. None
/// if there is no place for it.
pub fn set(text: &str, element: &str, name: &str, value: &str) -> Option<String> {
    let tags = tags(text);
    let value = escaped(value);
    let elements = || tags.iter().filter(|t| !t.closing && t.name == element);
    let stated = elements()
        .flat_map(|tag| attributes(text, tag))
        .rfind(|a| a.name == name);
    let mut new = text.to_string();
    if let Some(attribute) = stated {
        new.replace_range(attribute.value, &value);
    } else if let Some(tag) = elements().next() {
        let after = tag.at.start + 1 + element.len();
        new.insert_str(after, &format!(" {name}=\"{value}\""));
    } else {
        let line = format!("  <{element} {name}=\"{value}\"/>\n");
        new.insert_str(root_end(&tags)?, &line);
    }
    Some(new)
}

/// `text` without the attribute `name` of any `element`.
pub fn remove(text: &str, element: &str, name: &str) -> String {
    let tags = tags(text);
    let mut new = text.to_string();
    // From the end, so that the places before stay right.
    for tag in tags.iter().rev() {
        if tag.closing || tag.name != element {
            continue;
        }
        for attribute in attributes(text, tag).into_iter().rev() {
            if attribute.name == name {
                debug_assert!(matches!(attribute.quote, '"' | '\''));
                new.replace_range(attribute.whole, "");
            }
        }
    }
    new
}

/// `text` with every element `element` and what it holds replaced by `block`,
/// written where the first was, or before the end of the root if there is none.
pub fn replace(text: &str, element: &str, block: &str) -> Option<String> {
    let tags = tags(text);
    let mut spans: Vec<Range<usize>> = Vec::new();
    let mut opened = None;
    for tag in tags.iter().filter(|t| t.name == element) {
        match (tag.closing, tag.empty) {
            (false, true) => spans.push(tag.at.clone()),
            (false, false) => opened = Some(tag.at.start),
            (true, _) => spans.push(opened.take()?..tag.at.end),
        }
    }
    let mut new = text.to_string();
    let Some((first, others)) = spans.split_first() else {
        new.insert_str(root_end(&tags)?, &format!("  {block}\n"));
        return Some(new);
    };
    for span in others.iter().rev() {
        new.replace_range(span.clone(), "");
    }
    new.replace_range(first.clone(), block);
    Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "<app>\n  <!-- <folder ahead=\"x\"/> -->\n  <folder sort=\"name\"\n      ahead=\"none\"/>\n</app>\n";

    #[test]
    fn a_value_is_changed_and_the_rest_left_alone() {
        let new = set(FILE, "folder", "ahead", "both").expect("set");
        assert_eq!(new, FILE.replace("ahead=\"none\"", "ahead=\"both\""));
    }

    #[test]
    fn what_is_missing_is_added() {
        let new = set(FILE, "folder", "order", "descending").expect("set");
        assert!(
            new.contains("<folder order=\"descending\" sort=\"name\""),
            "{new}"
        );
        let new = set(FILE, "picture", "bits", "32").expect("set");
        assert!(new.ends_with("  <picture bits=\"32\"/>\n</app>\n"), "{new}");
        assert_eq!(set("<app", "picture", "bits", "32"), None);
    }

    #[test]
    fn a_file_written_by_hand_is_followed() {
        let text = "<app><window strip = 'no' x='a>b'/><window strip='yes'/></app>";
        assert_eq!(
            set(text, "window", "strip", "no").expect("set"),
            "<app><window strip = 'no' x='a>b'/><window strip='no'/></app>"
        );
        assert_eq!(
            remove(text, "window", "strip"),
            "<app><window x='a>b'/><window/></app>"
        );
        let new = set(text, "window", "open", "a\"&b").expect("set");
        assert!(
            new.contains("<window open=\"a&quot;&amp;b\" strip"),
            "{new}"
        );
    }

    #[test]
    fn a_block_is_replaced_where_it_was() {
        let text = "<app>\n  <keys>\n    <!-- </keys> -->\n    <key/>\n  </keys>\n  <a/>\n  <keys/>\n</app>";
        assert_eq!(
            replace(text, "keys", "<keys/>").expect("replaced"),
            "<app>\n  <keys/>\n  <a/>\n  \n</app>"
        );
        assert_eq!(
            replace("<app>\n</app>", "keys", "<keys/>").expect("added"),
            "<app>\n  <keys/>\n</app>"
        );
    }
}
