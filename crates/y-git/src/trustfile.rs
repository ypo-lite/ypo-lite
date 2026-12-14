//! `<git-trust>` as an application writes it in a file of its own: read, with
//! the warnings, written, and changed. No disk: the text is the caller's.
//!
//! ```xml
//! <git-trust>
//!   <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
//!   <folder path="C:\Dev\tool" trust="yes">
//!     <allow in=".git/config" key="core.fsmonitor" value="watch.sh"/>
//!   </folder>
//! </git-trust>
//! ```
//!
//! **What is wrong never grants trust.**

use y_core::xml::{Element, Writer};

use crate::trust::{Allowed, Change, Entry, TrustList, same_folder};

/// Whether `path` starts at a drive's root (`C:\`) or is a share's
/// (`\\server`).
pub fn is_full_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\")
        || path.starts_with(r"\\")
}

/// Reads the `<folder>` entries of `<git-trust>` (in the file `file`) into
/// `list`. **What is wrong never grants trust**: an entry with anything not
/// understood is read as not trusted, and a folder written twice too.
pub fn read_trust(
    element: Element<'_>,
    file: &str,
    list: &mut TrustList,
    warnings: &mut Vec<String>,
) {
    for (name, _) in element.attributes() {
        warnings.push(format!(
            "{file}: unknown setting \"{name}\" in <{}> (line {})",
            element.name(),
            element.line()
        ));
    }
    let mut entries = Vec::new();
    for child in element.children() {
        if child.name() == "folder" {
            entries.push(child);
        } else {
            warnings.push(format!(
                "{file}: <{}> is not expected in <{}>, <folder> is (line {})",
                child.name(),
                element.name(),
                child.line()
            ));
        }
    }
    read_trust_entries(entries, file, list, warnings);
}

/// Reads `<folder>` elements, entries of where git may run, into `list`.
fn read_trust_entries<'a>(
    entries: impl IntoIterator<Item = Element<'a>>,
    file: &str,
    list: &mut TrustList,
    warnings: &mut Vec<String>,
) {
    for child in entries {
        let Some(entry) = folder(child, file, warnings) else {
            continue;
        };
        match list
            .0
            .iter_mut()
            .find(|other| same_folder(&other.path, &entry.path))
        {
            Some(first) => {
                warnings.push(format!(
                    "{file}: {} is written twice: it is not trusted (line {})",
                    entry.path,
                    child.line()
                ));
                first.trust = Some(false);
                first.allow.clear();
            }
            None => list.0.push(entry),
        }
    }
}

/// One `<folder>`; `None` if it names no folder.
fn folder(element: Element<'_>, file: &str, warnings: &mut Vec<String>) -> Option<Entry> {
    let line = element.line();
    let mut entry = Entry::default();
    let mut faults = Vec::new();
    for (name, value) in element.attributes() {
        let yes_or_no = element.attr_bool(name);
        match name {
            "path" => entry.path = value.trim().replace('/', "\\"),
            "trust" | "subfolders" | "show" => match yes_or_no {
                Some(on) if name == "trust" => entry.trust = Some(on),
                Some(on) if name == "show" => entry.show = Some(on),
                Some(on) => entry.subfolders = on,
                None => faults.push(format!("\"{value}\" is not yes or no for {name}")),
            },
            _ => faults.push(format!("unknown setting \"{name}\" in <folder>")),
        }
    }
    if !is_full_path(&entry.path) || entry.path.split('\\').any(|part| part == "..") {
        warnings.push(format!(
            "{file}: a <folder> of where git may run needs a full path, not \"{}\" (line {line})",
            entry.path
        ));
        return None;
    }
    for child in element.children() {
        let attribute = |name: &str| child.attr(name).map(str::to_string);
        let known = child
            .attributes()
            .all(|(name, _)| matches!(name, "in" | "key" | "value"));
        match (
            child.name(),
            attribute("in"),
            attribute("key"),
            attribute("value"),
        ) {
            ("allow", Some(file), Some(key), Some(value)) if known => {
                entry.allow.push(Allowed { file, key, value });
            }
            _ => faults.push("an <allow> needs in, key and value, and no more".to_string()),
        }
    }
    if !faults.is_empty() {
        for fault in faults {
            warnings.push(format!(
                "{file}: {fault}: {} is not trusted (line {line})",
                entry.path
            ));
        }
        // The closest entry wins: this one says no.
        entry.trust = Some(false);
        entry.allow.clear();
    }
    Some(entry)
}

/// Writes `list` as `<git-trust>`; nothing if it is empty.
pub fn write_trust(out: &mut Writer, list: &TrustList) {
    if list.0.is_empty() {
        return;
    }
    let yes = |on: bool| if on { "yes" } else { "no" };
    out.open("git-trust");
    for entry in &list.0 {
        out.open("folder");
        out.attr("path", &entry.path);
        if let Some(trust) = entry.trust {
            out.attr("trust", yes(trust));
        }
        if entry.subfolders {
            out.attr("subfolders", "yes");
        }
        if let Some(show) = entry.show {
            out.attr("show", yes(show));
        }
        for allowed in &entry.allow {
            out.open("allow");
            out.attr("in", &allowed.file);
            out.attr("key", &allowed.key);
            out.attr("value", &allowed.value);
            out.close();
        }
        out.close();
    }
    out.close();
}

/// `list` with `change` made: an entry replaced in its place or added last,
/// or taken out. The error says why nothing changed; `file` is what it calls
/// the list's file.
///
/// # Errors
///
/// There is no entry to take out.
pub fn apply(list: &mut TrustList, change: &Change, file: &str) -> Result<(), String> {
    match change {
        Change::Set(entry) => {
            match list
                .0
                .iter_mut()
                .find(|other| same_folder(&other.path, &entry.path))
            {
                Some(other) => *other = entry.clone(),
                None => list.0.push(entry.clone()),
            }
            Ok(())
        }
        Change::Remove(path) => {
            let before = list.0.len();
            list.0.retain(|other| !same_folder(&other.path, path));
            if list.0.len() == before {
                return Err(format!("{path} has no entry in {file}"));
            }
            Ok(())
        }
    }
}
