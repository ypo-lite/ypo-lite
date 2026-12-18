//! Changing one value in the text of the settings file, for what is chosen in
//! the application: the rest of the file, comments and layout, stays as it is.

/// `text` with `name` of the first element `element` set to `value`, the
/// attribute or the element added if absent. None if `text` has no place for
/// it (no closing root tag, an unfinished tag).
pub(super) fn set(text: &str, element: &str, name: &str, value: &str) -> Option<String> {
    let Some(start) = find_tag(text, element) else {
        let end = text.rfind("</")?;
        let line = format!("  <{element} {name}=\"{value}\"/>\n");
        return Some(format!("{}{line}{}", &text[..end], &text[end..]));
    };
    let after = start + 1 + element.len();
    let end = after + tag_end(&text[after..])?;
    let inside = &text[after..end];
    let wanted = format!(" {name}=\"");
    // Attributes may be on lines of their own.
    let spaced = inside.replace(['\n', '\r', '\t'], " ");
    let (from, to, new) = match spaced.find(&wanted) {
        Some(at) => {
            let from = after + at + wanted.len();
            let to = from + text[from..end].find('"')?;
            (from, to, value.to_string())
        }
        None => (after, after, format!(" {name}=\"{value}\"")),
    };
    Some(format!("{}{new}{}", &text[..from], &text[to..]))
}

/// Where `<element` begins, comments passed over.
fn find_tag(text: &str, element: &str) -> Option<usize> {
    let mut at = 0;
    while let Some(found) = text[at..].find('<') {
        let start = at + found;
        let rest = &text[start + 1..];
        if rest.starts_with("!--") {
            at = start + text[start..].find("-->")? + 3;
            continue;
        }
        let named = rest.strip_prefix(element).is_some_and(|after| {
            after.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>')
        });
        if named {
            return Some(start);
        }
        at = start + 1;
    }
    None
}

/// Where the tag that `text` continues ends: its `/` or `>`.
fn tag_end(text: &str) -> Option<usize> {
    let mut quoted = false;
    for (at, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '/' | '>' if !quoted => return Some(at),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "<y-view>\n  <!-- <folder ahead=\"x\"/> -->\n  <folder sort=\"name\"\n      ahead=\"none\"/>\n</y-view>\n";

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
        assert!(
            new.ends_with("  <picture bits=\"32\"/>\n</y-view>\n"),
            "{new}"
        );
        assert_eq!(set("<y-view", "picture", "bits", "32"), None);
    }
}
