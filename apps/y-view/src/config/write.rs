//! Writing the settings: only what differs from what was read is changed in the
//! file's text (`edit`), and the file is replaced whole, never half written.

use std::path::{Path, PathBuf};

use y_core::keys::key_list_text;
use y_core::xml::Document;

use super::{Background, Config, FILE_NAME, SAMPLE, Transparency, WheelAction, edit};
use crate::decode::Depth;
use crate::folder::{Kinds, SortKey};

/// An attribute of the file and its value; none: not written.
type Attribute = (&'static str, &'static str, Option<String>);

/// Every setting but the keys, as the file writes it. A new field of
/// [`Config`] does not compile until it is here.
fn attributes(config: &Config) -> Vec<Attribute> {
    let Config {
        background,
        status_bar,
        strip,
        strip_side,
        double_click_new_tab,
        middle_click_new_tab,
        sidebar,
        sidebar_width,
        sidebar_folders,
        keys: _,
        tabs,
        open_in_tab,
        transparency,
        sort,
        ahead,
        depth,
        keep_zoom,
        zoom_stops,
        smooth,
        underlay,
        wheel,
        show,
        names,
        confirm_delete,
    } = config;
    let one = |yes: bool, a: &'static str, b: &'static str| if yes { a } else { b };
    let yes = |value: bool| one(value, "yes", "no");
    let click = |new_tab: bool| one(new_tab, "new-tab", "same-tab");
    let turned = |action: WheelAction| match action {
        WheelAction::Zoom => "zoom",
        WheelAction::Rotate => "rotate",
        WheelAction::Picture => "picture",
        WheelAction::None => "none",
    };
    let stops: Vec<String> = zoom_stops.iter().map(f64::to_string).collect();
    let text = |element, name, value: &str| (element, name, Some(value.to_string()));
    vec![
        text(
            "window",
            "background",
            match background {
                Background::System => "system",
                Background::Dark => "dark",
                Background::Light => "light",
            },
        ),
        text("window", "status-bar", yes(*status_bar)),
        text("window", "strip", yes(*strip)),
        text("window", "strip-side", strip_side.name()),
        text("window", "tabs", tabs.name()),
        text("window", "open", one(*open_in_tab, "tab", "window")),
        text("window", "sidebar", yes(*sidebar)),
        text(
            "window",
            "sidebar-view",
            one(*sidebar_folders, "folders", "places"),
        ),
        text("window", "sidebar-width", &sidebar_width.to_string()),
        text(
            "picture",
            "transparency",
            match transparency {
                Transparency::Checkerboard => "checkerboard",
                Transparency::Plain => "plain",
            },
        ),
        text(
            "picture",
            "bits",
            match depth {
                Depth::Bits24 => "24",
                Depth::Bits32 => "32",
            },
        ),
        text("picture", "zoom", one(*keep_zoom, "keep", "reset")),
        text("picture", "zoom-stops", &stops.join(" ")),
        text("picture", "enlarge", one(*smooth, "smooth", "pixels")),
        text("picture", "underlay", underlay.name()),
        text(
            "folder",
            "sort",
            match sort.key {
                SortKey::Name => "name",
                SortKey::Date => "date",
                SortKey::Size => "size",
                SortKey::Type => "type",
            },
        ),
        text(
            "folder",
            "order",
            one(sort.descending, "descending", "ascending"),
        ),
        text("folder", "ahead", ahead.name()),
        text(
            "folder",
            "show",
            match show.kinds {
                Kinds::Pictures => "pictures",
                Kinds::Folders => "folders",
                Kinds::All => "all",
            },
        ),
        text("folder", "hidden", yes(show.hidden)),
        ("folder", "names", names.map(|n| yes(n).to_string())),
        text("folder", "confirm-delete", yes(*confirm_delete)),
        text("mouse", "wheel", turned(wheel.plain)),
        text("mouse", "ctrl-wheel", turned(wheel.ctrl)),
        text("mouse", "shift-wheel", turned(wheel.shift)),
        text("mouse", "double-click", click(*double_click_new_tab)),
        text("mouse", "middle-click", click(*middle_click_new_tab)),
    ]
}

/// The `<keys>` element of `config`, indented as in the file.
fn keys_block(config: &Config) -> String {
    let mut block = String::from("<keys>\n");
    for entry in &config.keys {
        // Every command a `<key>` can hold has a name.
        if let Some(action) = entry.action.name() {
            let keys = key_list_text(&entry.keys);
            block.push_str(&format!("    <key action=\"{action}\" keys=\"{keys}\"/>\n"));
        }
    }
    block.push_str("  </keys>");
    block
}

/// `text` with what `edited` changed from `loaded`; the rest as it was. None if
/// the text has no place for it.
fn changed(text: &str, loaded: &Config, edited: &Config) -> Option<String> {
    let mut new = text.to_string();
    for (before, (element, name, value)) in attributes(loaded).into_iter().zip(attributes(edited)) {
        if before.2 == value {
            continue;
        }
        new = match value {
            Some(value) => edit::set(&new, element, name, &value)?,
            None => edit::remove(&new, element, name),
        };
    }
    if loaded.keys != edited.keys {
        new = edit::replace(&new, "keys", &keys_block(edited))?;
    }
    Some(new)
}

fn invalid(what: &str) -> std::io::Error {
    std::io::Error::other(format!("{FILE_NAME} {what}"))
}

/// The text of `path`, the sample's if there is no file; an error if it is not
/// well formed, since it cannot be changed safely.
fn current(path: &Path) -> std::io::Result<String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => SAMPLE.to_string(),
        Err(error) => return Err(error),
    };
    if let Err(error) = Document::parse(text.trim_start_matches('\u{feff}')) {
        return Err(invalid(&format!("is not well formed, {error}")));
    }
    Ok(text)
}

/// `path` followed by `suffix`.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Replaces `path` by `text`: a temporary file beside it, renamed over it.
fn replace_file(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    // Its own name: several windows may be writing.
    let temporary = beside(path, &format!(".{}.tmp", std::process::id()));
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

/// Writes to `path` what `edited` changed from `loaded`, a value written by
/// another meanwhile being kept unless it is one of those. `backup`: what was
/// there is kept as `y-view.xml.bak`.
///
/// # Errors
///
/// The file cannot be read or written, or is not well formed.
pub fn save_changes(
    path: &Path,
    loaded: &Config,
    edited: &Config,
    backup: bool,
) -> std::io::Result<()> {
    let text = current(path)?;
    let new = changed(&text, loaded, edited).ok_or_else(|| invalid("has no root element"))?;
    if backup && path.is_file() {
        std::fs::copy(path, beside(path, ".bak"))?;
    }
    replace_file(path, &new)
}

/// Writes one value chosen in the application to `path`.
pub(super) fn save_value(
    path: &Path,
    element: &str,
    name: &str,
    value: &str,
) -> std::io::Result<()> {
    let new = edit::set(&current(path)?, element, name, value)
        .ok_or_else(|| invalid("has no root element"))?;
    replace_file(path, &new)
}

#[cfg(test)]
mod tests;
