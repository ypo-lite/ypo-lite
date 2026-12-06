//! The text of a result row, decided without drawing it: how a title splits
//! into matched and unmatched stretches, what a heading says, and what the
//! second line of a row says. Pure, so the window only has to paint.

use std::ops::Range;

use crate::model::{ConfigTree, NodeId, NodeKind};

use super::commands::{Command, Line, PREFIXES};
use super::files::{CAP, Progress};
use super::index::{Entry, Field, Kind, Source};
use super::keycheck::Availability;
use super::matcher::plain;
use super::results::Heading;

/// A stretch of a title, in UTF-16 units (what
/// `y_core::overlay::Font::caret_offsets` is indexed by), drawn in one style.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Run {
    pub units: Range<usize>,
    /// Letters the query matched, to be emphasized.
    pub matched: bool,
}

/// `text` cut into alternating unmatched and matched stretches. `positions`
/// are the character indices the matcher found, ascending (as
/// [`super::query::Searcher::highlight`] returns them).
pub fn runs(text: &str, positions: &[usize]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut unit = 0;
    let mut next = positions.iter().copied().peekable();

    for (index, c) in text.chars().enumerate() {
        let matched = next.next_if_eq(&index).is_some();
        let end = unit + c.len_utf16();
        match runs.last_mut() {
            Some(last) if last.matched == matched => last.units.end = end,
            _ => runs.push(Run {
                units: unit..end,
                matched,
            }),
        }
        unit = end;
    }
    runs
}

/// The small caption above a group of results.
pub fn heading(heading: Heading) -> &'static str {
    match heading {
        Heading::Recent => "RECENT",
        Heading::Browse => "BROWSE",
        Heading::Hotkeys => "HOTKEYS",
        Heading::Prefixes => "PREFIXES",
        Heading::TopHit => "TOP HIT",
        Heading::Apps => "APPS",
        Heading::StartMenu => "START MENU",
        Heading::MenusAndGroups => "MENUS AND GROUPS",
        Heading::Folders => "FOLDERS",
        Heading::Files => "FILES",
        Heading::Commands => "COMMANDS",
        Heading::All => "",
    }
}

/// What a [`Line`] needs to be worded: facts only the window can read.
#[derive(Clone, Copy, Default)]
pub struct LineContext<'a> {
    /// Whether y-pop starts with Windows now.
    pub startup: bool,
    /// The search hotkey, written out.
    pub search_hotkey: Option<&'a str>,
    /// The combination `#` is checking and what the system said of it; `None`
    /// for the answer while it is still being asked.
    pub check: Option<(&'a str, Option<Availability>)>,
    /// How the listing of `/` is going.
    pub scan: Progress,
}

/// The words of one row of a prefixed list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LineText {
    pub title: String,
    pub subtitle: String,
    /// At the right end, in the dim hotkey style.
    pub trailing: Option<String>,
}

/// The title, second line and right-hand text of `line`.
pub fn line_text(line: Line, context: &LineContext) -> LineText {
    let plain = |title: &str, subtitle: &str| LineText {
        title: title.to_owned(),
        subtitle: subtitle.to_owned(),
        trailing: None,
    };
    match line {
        Line::Command(command) => LineText {
            trailing: (command == Command::StartWithWindows)
                .then(|| if context.startup { "On" } else { "Off" }.to_owned()),
            ..plain(command.label(), command.description())
        },
        Line::Prefix(prefix) => {
            let info = PREFIXES.iter().find(|info| info.prefix == prefix);
            LineText {
                title: format!("{prefix}  {}", info.map_or("", |info| info.name)),
                subtitle: info.map_or("", |info| info.description).to_owned(),
                trailing: None,
            }
        }
        Line::SearchHotkey => LineText {
            trailing: context.search_hotkey.map(str::to_owned),
            ..plain("Open Search", "The search hotkey")
        },
        Line::Scan => {
            let Progress {
                listing,
                folders,
                skipped,
                found,
                capped,
                ..
            } = context.scan;
            let left_out = match skipped {
                0 => String::new(),
                1 => "1 network folder skipped: index=\"true\" includes it".to_owned(),
                n => format!("{n} network folders skipped: index=\"true\" includes them"),
            };
            if listing {
                plain(&format!("Listing folders… {found} found"), &left_out)
            } else if capped {
                plain(
                    &format!("Only the first {CAP} files are searched"),
                    &left_out,
                )
            } else if skipped > 0 {
                let title = left_out.split(':').next().unwrap_or_default();
                plain(title, "index=\"true\" on a folder lists it anyway")
            } else if folders == 0 {
                plain(
                    "No browsed folders",
                    "/ searches the folders that have browse=\"true\"",
                )
            } else {
                plain("", "")
            }
        }
        Line::Check => {
            let Some((typed, availability)) = context.check else {
                return plain("Checking…", "");
            };
            let key = y_core::hotkey::Hotkey::parse(typed)
                .map_or_else(|| typed.to_owned(), |hotkey| hotkey.to_string());
            match availability {
                None => plain(&format!("Checking {key}…"), ""),
                Some(Availability::Free) => plain(
                    &format!("{key} is free"),
                    "No other program holds it. Enter opens the settings to assign it.",
                ),
                Some(Availability::Reserved(owner)) => plain(
                    &format!("{key} is taken by {owner}"),
                    "Windows keeps it. override=\"true\" could still claim it with the low-level hook.",
                ),
                Some(Availability::Taken) => plain(
                    &format!("{key} is taken"),
                    "Another program holds it (Windows does not say which). override=\"true\" could still claim it.",
                ),
            }
        }
    }
}

/// How long ago something was, in a few words: `just now`, `2 min ago`,
/// `3 h ago`, `yesterday`, `5 days ago`.
pub fn ago(seconds: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    match seconds {
        s if s < MINUTE => "just now".to_owned(),
        s if s < HOUR => format!("{} min ago", s / MINUTE),
        s if s < DAY => format!("{} h ago", s / HOUR),
        s if s < 2 * DAY => "yesterday".to_owned(),
        s => format!("{} days ago", s / DAY),
    }
}

/// The path to put on the clipboard for `entry` (Ctrl+C): the program or
/// folder it runs, `%variables%` already expanded by the reader; for a Store
/// app, the `shell:AppsFolder\…` address that opens it. `None` for a group or
/// a command, which have none.
pub fn target(tree: &ConfigTree, entry: &Entry) -> Option<String> {
    let NodeKind::App(app) = &tree.node(entry.node()?).kind else {
        return None;
    };
    match (&app.exe, &app.app_id) {
        (Some(exe), _) => Some(exe.to_string()),
        (None, Some(id)) => Some(format!(r"shell:AppsFolder\{id}")),
        (None, None) => None,
    }
}

/// The file or folder `entry` runs, for showing it in Explorer (Shift+Enter).
/// `None` for a Store app, which is not a file, and for anything that is not
/// an app.
pub fn file_of(tree: &ConfigTree, entry: &Entry) -> Option<String> {
    match &tree.node(entry.node()?).kind {
        NodeKind::App(app) => app.exe.as_ref().map(|exe| exe.to_string()),
        _ => None,
    }
}

/// The second line of a result row. Found by its name, it says where the
/// thing is — the menus it sits in and the program behind it; found by
/// anything else, it says what matched (spec §2.6).
pub fn subtitle(tree: &ConfigTree, entry: &Entry, matched: Field) -> String {
    let Some(id) = entry.node() else {
        // The item of the history says it itself: see `history::Item::detail`.
        return String::new();
    };
    let node = tree.node(id);
    match matched {
        Field::Keywords => {
            if let Some(keywords) = &node.keywords {
                return format!("Keywords: {keywords}");
            }
        }
        Field::Exe => {
            if let NodeKind::App(app) = &node.kind
                && let Some(exe) = &app.exe
            {
                let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
                return format!("Program: {file}");
            }
        }
        Field::Tooltip => {
            if let Some(tooltip) = &node.tooltip {
                return tooltip.to_string();
            }
        }
        Field::Hotkey => {
            if let Some(binding) = node.hotkeys.first() {
                return format!("Hotkey: {}", binding.hotkey);
            }
        }
        // The path is part of the default line.
        Field::Name | Field::Path => {}
    }
    location(tree, id, entry)
}

/// The lines of text of the details pane of a column (spec §2.4), under the
/// name: where it is, what it runs, its hotkeys, its tooltip, and what `→` does
/// on a folder. Nothing for an entry that is not a node: see `Files::detail`.
pub fn details(tree: &ConfigTree, entry: &Entry) -> Vec<String> {
    let Some(id) = entry.node() else {
        return Vec::new();
    };
    let node = tree.node(id);
    let mut lines = Vec::new();
    if !entry.ancestors.is_empty() {
        let path: Vec<&str> = entry
            .ancestors
            .iter()
            .map(|&id| tree.node(id).name.as_ref())
            .collect();
        lines.push(plain(&path.join(" › ")));
    }
    if let Some(target) = target(tree, entry) {
        lines.push(target);
    }
    if entry.kind == Kind::Command {
        lines.push("Command".to_owned());
    }
    for binding in &node.hotkeys {
        lines.push(binding.hotkey.to_string());
    }
    if let Some(tooltip) = &node.tooltip {
        lines.push(tooltip.to_string());
    }
    if entry.facts.browsable {
        lines.push(FOLDER_HINT.to_owned());
    }
    lines
}

/// What the details of a folder say, as nothing has been read from it yet.
pub const FOLDER_HINT: &str = "→ lists what is inside";

/// Where an entry is: `Only in search · Work › Servers · C:\Windows\mstsc.exe`.
fn location(tree: &ConfigTree, id: NodeId, entry: &Entry) -> String {
    let node = tree.node(id);
    let mut parts: Vec<String> = Vec::new();

    if entry.source == Source::SearchOnly {
        parts.push("Only in search".to_owned());
    }
    if !entry.ancestors.is_empty() {
        let path: Vec<&str> = entry
            .ancestors
            .iter()
            .map(|&id| tree.node(id).name.as_ref())
            .collect();
        parts.push(plain(&path.join(" › ")));
    }
    match (&node.kind, entry.kind) {
        (NodeKind::App(app), _) => {
            if let Some(target) = app.exe.as_deref().or(app.app_id.as_deref()) {
                parts.push(target.to_owned());
            }
        }
        (_, Kind::Group) => {
            let count = tree.children(id).count();
            parts.push(match count {
                1 => "1 item".to_owned(),
                count => format!("{count} items"),
            });
        }
        (_, Kind::Command) => parts.push("Command".to_owned()),
        _ => {}
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests;
