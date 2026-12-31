//! `y-plore.xml` written back from [`Settings`] and its [`Kept`] (Phase 1 of
//! `apps/y-plore-config/docs/design/architecture.md`): for the settings app, never for
//! y-plore itself.
//!
//! **What is written.** Every section, in the shipped file's order. In a
//! section, the attributes the shipped file writes are always written (it
//! shows every setting at its default); the others only when they are not the
//! default (most of `<git>`'s). The entries of the lists are all written.
//! Then what the file had besides: the comments, each before what it went
//! with, and the attributes y-plore does not read, at the end of their tag.
//!
//! **The words are the reader's.** An enum's word is found by asking the
//! reader which of its words gives the value ([`word`]): there is one table
//! of words, the reader's, and a value the writer has no word for is a test
//! failure, not a file y-plore cannot read.
//!
//! The layout is the writer's: tabs, one tag on one line. A hand-wrapped tag
//! or aligned columns of the shipped file become plain on the first save; the
//! comments stay.

use y_core::xml::Writer;
use y_core::xml::kept::{open_entry, write_extra, write_notes};

use super::git::{GIT_ATTRS, GitView};
use super::kept::{Kept, SECTIONS};
use super::keys::{KEY_ATTRS, key_list_text};
use super::marks::{Bar, MARK_ATTRS, MarkColor, MarkIcon, MarkStyle, STYLES};
use super::{AddressBar, CloseButton, InstanceOpen, Narrow, NewTab, Restore, Settings};
use crate::look::{ListIcons, Source};
use crate::quickjump::Sources;
use crate::tree::Reveal;
use crate::vcs::badge::{BadgeLook, DeletedFade, Edge, FolderBadge};
use crate::vcs::git::EngineChoice;
use crate::vcs::marks::Shape;
use crate::vcs::status::{Priority, State};
use crate::vcs::style::{GitStyle, StateStyle, Symbol, state_named};

/// The attributes each section reads, in the order they are written. What a
/// tag has besides is kept as it is ([`Kept`]). `free-space` of `<sidebar>`
/// is known (it is gone, and said so): it is not kept.
pub(super) fn attributes(section: &str) -> &'static [&'static str] {
    match section {
        "operations" => &["confirm-delete", "confirm-permanent-delete"],
        "tabs" => &[
            "new-tab",
            "close-button",
            "pinned",
            "pinned-width",
            "pinned-mark",
            "pinned-divider",
            "icons",
        ],
        "start-page" => &["title", "icon", "color"],
        "session" => &["restore", "tree"],
        "instance" => &["open"],
        "recent" => &["keep"],
        "sidebar" => &[
            "tree-reveal",
            "tree-network",
            "tree-max-folders",
            "tree-dot-folders",
            "places-icons",
            "tree-icons",
            "free-space",
        ],
        "quick-jump" => &["sources", "max", "icons"],
        "path-bar" => &["icons"],
        "list" => &[
            "icons",
            "folder-color",
            "program-icons",
            "layout",
            "size",
            "spacing",
            "folders-first",
        ],
        "git" => GIT_ATTRS,
        "second-pane" => &["enabled", "narrow", "address-bar", "address-min"],
        "open-with" => &["ask-above", "launch"],
        _ => &[],
    }
}

/// The text of `y-plore.xml` for `settings`, with what `kept` holds.
pub fn to_xml(settings: &Settings, kept: &Kept) -> String {
    let mut w = Writer::new();
    w.declaration();
    write_notes(&mut w, &kept.prolog);
    w.open("y-plore");
    for &name in SECTIONS {
        let section = kept.section(name);
        let part = section.map(|section| &section.part);
        open_entry(&mut w, name, part);
        for (attribute, value) in values(settings, name) {
            w.attr(attribute, &value);
        }
        write_extra(&mut w, part);
        entries(&mut w, settings, kept, name);
        if let Some(section) = section {
            write_notes(&mut w, &section.tail);
        }
        w.close();
    }
    write_notes(&mut w, &kept.root_tail);
    w.close();
    write_notes(&mut w, &kept.epilog);
    w.finish()
}

/// The word of the reader's `words` that `parse` reads as `value`.
pub(super) fn word<T: PartialEq>(
    value: &T,
    words: &[&'static str],
    parse: impl Fn(&str) -> Option<T>,
) -> &'static str {
    let found = words.iter().find(|w| parse(w).as_ref() == Some(value));
    debug_assert!(found.is_some(), "no word for {:?}", words);
    found.copied().unwrap_or(words[0])
}

fn yes(on: bool) -> String {
    if on { "yes" } else { "no" }.to_string()
}

fn icons(style: ListIcons) -> String {
    word(&style, &["windows", "glyphs"], ListIcons::parse).to_string()
}

fn reveal(reveal: Reveal) -> String {
    word(&reveal, &["list", "path"], |w| match w {
        "list" => Some(Reveal::List),
        "path" => Some(Reveal::Path),
        _ => None,
    })
    .to_string()
}

fn sources(sources: &Sources) -> String {
    let on = [
        ("tabs", sources.tabs),
        ("favourites", sources.favourites),
        ("shelf", sources.shelf),
        ("recent", sources.recent),
        ("drives", sources.drives),
        ("history", sources.history),
    ];
    let words: Vec<&str> = on.iter().filter(|(_, on)| *on).map(|(w, _)| *w).collect();
    debug_assert!(Sources::parse(&words.join(" ")).as_ref() == Ok(sources));
    words.join(" ")
}

pub const SHAPE_WORDS: [&str; 10] = [
    "dot", "square", "ring", "triangle", "plus", "minus", "check", "question", "diamond", "dotted",
];

pub const STATE_WORDS: [&str; 7] = [
    "conflict",
    "deleted",
    "modified",
    "renamed",
    "staged",
    "untracked",
    "ignored",
];

pub(super) fn state_word(state: State) -> &'static str {
    word(&state, &STATE_WORDS, state_named)
}

/// A `shape` value: `None` for an icon (written as `icon`).
fn shape(symbol: &Symbol) -> Option<String> {
    match symbol {
        Symbol::Nothing => Some("none".to_string()),
        Symbol::Shape(shape) => Some(word(shape, &SHAPE_WORDS, Shape::parse).to_string()),
        Symbol::Icon(_) => None,
    }
}

/// The attributes of section `name`, in [`attributes`]' order.
fn values(s: &Settings, name: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    match name {
        "operations" => {
            out.push(("confirm-delete", yes(s.confirm_delete)));
            out.push(("confirm-permanent-delete", yes(s.confirm_permanent_delete)));
        }
        "tabs" => {
            let new_tab = match &s.new_tab {
                NewTab::SameFolder => "same-folder".to_string(),
                NewTab::Home => "home".to_string(),
                NewTab::Start => "start".to_string(),
                NewTab::Path(path) => path.clone(),
            };
            let close = match s.close_button {
                CloseButton::All => "all",
                CloseButton::Active => "active",
            };
            out.push(("new-tab", new_tab));
            out.push(("close-button", close.to_string()));
            out.push(("pinned", s.pinned.show.name().to_string()));
            out.push(("pinned-width", s.pinned.width.name()));
            out.push(("pinned-mark", s.pinned.mark.name().to_string()));
            out.push(("pinned-divider", yes(s.pinned.divider)));
            out.push(("icons", icons(s.tab_icons)));
        }
        "start-page" => {
            out.push(("title", s.start_page.title.clone()));
            if let Some(icon) = s.start_page.look.icon_text() {
                out.push(("icon", icon.to_string()));
            }
            if let Some(color) = s.start_page.look.color_text() {
                out.push(("color", color.to_string()));
            }
        }
        "session" => {
            let restore = match s.restore {
                Restore::Yes => "yes",
                Restore::Pinned => "pinned",
                Restore::No => "no",
            };
            out.push(("restore", restore.to_string()));
            out.push(("tree", yes(s.session_tree)));
        }
        "instance" => {
            let open = match s.instance_open {
                InstanceOpen::Auto => "auto",
                InstanceOpen::Tab => "tab",
                InstanceOpen::Window => "window",
            };
            out.push(("open", open.to_string()));
        }
        "recent" => out.push(("keep", s.recent_keep.to_string())),
        "sidebar" => {
            out.push(("tree-reveal", reveal(s.tree_reveal)));
            out.push(("tree-network", reveal(s.tree_network)));
            out.push(("tree-max-folders", s.tree_max_folders.to_string()));
            let dots = if s.tree_hide_dots { "hide" } else { "show" };
            out.push(("tree-dot-folders", dots.to_string()));
            out.push(("places-icons", icons(s.places_icons)));
            out.push(("tree-icons", icons(s.tree_icons)));
        }
        "quick-jump" => {
            out.push(("sources", sources(&s.quick_jump.sources)));
            out.push(("max", s.quick_jump.max.to_string()));
            out.push(("icons", icons(s.jump_icons)));
        }
        "path-bar" => out.push(("icons", icons(s.path_bar_icons))),
        "open-with" => {
            out.push(("ask-above", s.open_ask_above.to_string()));
            out.push(("launch", s.open_launch.name().to_string()));
        }
        "second-pane" => {
            let narrow = match s.second_pane_narrow {
                Narrow::Sidebar => "sidebar",
                Narrow::Second => "second",
                Narrow::Nothing => "nothing",
            };
            out.push(("enabled", yes(s.second_pane_enabled)));
            out.push(("narrow", narrow.to_string()));
            let address = match s.second_pane_address {
                AddressBar::Main => "main",
                AddressBar::Focus => "focus",
                AddressBar::Split => "split",
            };
            out.push(("address-bar", address.to_string()));
            out.push(("address-min", s.second_pane_address_min.to_string()));
        }
        "list" => {
            let display = &s.new_tab_display;
            out.push(("icons", icons(s.list.icons)));
            let folder = s.list.folder.color_text().unwrap_or("");
            out.push(("folder-color", folder.to_string()));
            out.push(("program-icons", yes(s.list.program_icons)));
            out.push(("layout", display.layout.word().to_string()));
            out.push(("size", display.size().to_string()));
            out.push(("spacing", display.spacing.word().to_string()));
            out.push(("folders-first", yes(s.folders_first)));
        }
        "git" => git_values(s, &mut out),
        _ => {}
    }
    out
}

/// `<git>`: `enabled` and `program` always, the rest when not the default.
fn git_values(s: &Settings, out: &mut Vec<(&'static str, String)>) {
    let (git, default) = (&s.git, super::GitSettings::default());
    out.push(("enabled", yes(git.enabled)));
    out.push(("program", git.program.clone()));
    push_if(
        out,
        "engine",
        git.engine != default.engine,
        word(
            &git.engine,
            &["auto", "git", "libgit2"],
            EngineChoice::parse,
        )
        .to_string(),
    );
    push_if(
        out,
        "show-deleted",
        git.show_deleted != default.show_deleted,
        yes(git.show_deleted),
    );
    push_if(
        out,
        "deleted-fade",
        git.deleted_fade != default.deleted_fade,
        word(
            &git.deleted_fade,
            &["windows", "own", "none"],
            DeletedFade::parse,
        )
        .to_string(),
    );
    style_values(&git.style, &default.style, out);
    push_if(
        out,
        "ignored",
        git.ignored != default.ignored,
        yes(git.ignored),
    );
    push_if(
        out,
        "timeout",
        git.timeout != default.timeout,
        git.timeout.to_string(),
    );
    let view = match git.view {
        GitView::List => "list",
        GitView::Panel => "panel",
        GitView::Both => "both",
    };
    push_if(out, "view", git.view != default.view, view.to_string());
    push_if(
        out,
        "overlay",
        git.overlay != default.overlay,
        yes(git.overlay),
    );
    badge_values(&git.badge, &default.badge, out);
}

/// `<git>`'s look of the changes, when not `plain`'s (the default).
fn style_values(style: &GitStyle, plain: &GitStyle, out: &mut Vec<(&'static str, String)>) {
    push_if(
        out,
        "shape",
        style.shape != plain.shape,
        style.shape.as_ref().and_then(shape).unwrap_or_default(),
    );
    push_if(
        out,
        "priority",
        style.order != Priority::default(),
        style
            .order
            .order()
            .iter()
            .map(|&state| state_word(state))
            .collect::<Vec<_>>()
            .join(" "),
    );
    push_if(
        out,
        "name-color",
        style.name_color != plain.name_color,
        yes(style.name_color),
    );
    push_if(
        out,
        "column",
        style.column != plain.column,
        yes(style.column),
    );
    push_if(
        out,
        "status-text",
        style.words != plain.words,
        if style.words { "words" } else { "symbols" }.to_string(),
    );
    push_if(
        out,
        "folders",
        style.folders != plain.folders,
        yes(style.folders),
    );
}

/// `<git>`'s badges, when not `plain`'s (the default).
fn badge_values(badge: &BadgeLook, plain: &BadgeLook, out: &mut Vec<(&'static str, String)>) {
    push_if(
        out,
        "badge-size",
        badge.size != plain.size,
        badge.size.to_string(),
    );
    push_if(
        out,
        "badge-edge",
        badge.edge != plain.edge,
        word(
            &badge.edge,
            &["none", "window", "white", "black", "disc"],
            Edge::parse,
        )
        .to_string(),
    );
    push_if(
        out,
        "folder-badge",
        badge.folder != plain.folder,
        word(
            &badge.folder,
            &["same", "smaller", "hollow"],
            FolderBadge::parse,
        )
        .to_string(),
    );
}

/// Adds `name` = `value` to `out` when it `differs` from the default.
fn push_if(
    out: &mut Vec<(&'static str, String)>,
    name: &'static str,
    differs: bool,
    value: String,
) {
    if differs {
        out.push((name, value));
    }
}

/// The children of section `name`, each with its part.
fn entries(w: &mut Writer, s: &Settings, kept: &Kept, name: &str) {
    match name {
        "keys" => key_entries(w, s, kept),
        "open-with" => open_with_entries(w, s, kept),
        "file-types" => file_type_entries(w, s, kept),
        "icons" => icon_entries(w, s, kept),
        "colors" => color_entries(w, s, kept),
        "marks" => mark_entries(w, s, kept),
        "git" => state_entries(w, s, kept),
        _ => {}
    }
}

/// `<keys>`: a `<key>` per binding.
fn key_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for (at, entry) in s.keys.iter().enumerate() {
        let part = kept.keys.get(at);
        open_entry(w, "key", part);
        w.attr(KEY_ATTRS[0], entry.action.name().unwrap_or_default());
        w.attr(KEY_ATTRS[1], &key_list_text(&entry.keys));
        write_extra(w, part);
        w.close();
    }
}

/// `<open-with>`: a `<program>`, `<no-extension>` or `<unknown>` per rule.
fn open_with_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for (at, rule) in s.open_with.iter().enumerate() {
        let part = kept.open_with.get(at);
        open_entry(w, rule.target.element(), part);
        if let super::Target::Extensions(list) = &rule.target {
            w.attr("extensions", &list.join(" "));
        }
        w.attr("path", &rule.program.path);
        if !rule.program.args.is_empty() {
            w.attr("args", &rule.program.args);
        }
        if !rule.confirm {
            w.attr("confirm", "no");
        }
        write_extra(w, part);
        w.close();
    }
}

/// `<file-types>`: a `<file-type>` per rule.
fn file_type_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for (at, rule) in s.list.types.iter().enumerate() {
        let part = kept.file_types.get(at);
        open_entry(w, "file-type", part);
        w.attr("extensions", &rule.extensions.join(" "));
        if let Some(icon) = rule.look.icon_text() {
            w.attr("icon", icon);
        }
        if let Some(color) = rule.look.color_text() {
            w.attr("color", color);
        }
        write_extra(w, part);
        w.close();
    }
}

/// `<icons>`: an `<icon>` per icon of the catalog.
fn icon_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for (at, icon) in s.catalog.icons.iter().enumerate() {
        let part = kept.icons.get(at);
        open_entry(w, "icon", part);
        w.attr("name", &icon.name);
        match &icon.source {
            Source::Glyph(glyph) => w.attr("glyph", &format!("{:04X}", *glyph as u32)),
            Source::File { path, index } => {
                w.attr("file", path);
                if *index != 0 {
                    w.attr("index", &index.to_string());
                }
            }
        }
        write_extra(w, part);
        w.close();
    }
}

/// `<colors>`: a `<color>` per colour of the catalog.
fn color_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for (at, color) in s.catalog.colors.iter().enumerate() {
        let part = kept.colors.get(at);
        open_entry(w, "color", part);
        w.attr("name", &color.name);
        if color.light == color.dark {
            w.attr("value", &format!("#{:06X}", color.light));
        } else {
            w.attr("light", &format!("#{:06X}", color.light));
            w.attr("dark", &format!("#{:06X}", color.dark));
        }
        write_extra(w, part);
        w.close();
    }
}

/// `<marks>`: the cut mark, then the copy mark.
fn mark_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for cut in [true, false] {
        let part = kept.mark(cut);
        open_entry(w, "mark", part);
        let mark = if cut { &s.marks.cut } else { &s.marks.copied };
        w.attr("kind", if cut { "cut" } else { "copy" });
        for (attribute, value) in mark_values(mark, cut) {
            w.attr(attribute, &value);
        }
        write_extra(w, part);
        w.close();
    }
}

/// `<git>`: a `<state>` the file had, or that changes a state's look.
fn state_entries(w: &mut Writer, s: &Settings, kept: &Kept) {
    for state in State::ALL {
        let style = s.git.style.of(state);
        let part = kept.state(state);
        // A state is written if the file had it, or if it changes it.
        if part.is_none() && *style == StateStyle::default() {
            continue;
        }
        open_entry(w, "state", part);
        w.attr("name", state_word(state));
        match &style.symbol {
            Some(Symbol::Icon(icon)) => w.attr("icon", icon),
            Some(symbol) => w.attr("shape", &shape(symbol).unwrap_or_default()),
            None => {}
        }
        if let Some(color) = &style.color {
            w.attr("color", color);
        }
        if style.hidden {
            w.attr("show", "no");
        }
        write_extra(w, part);
        w.close();
    }
}

/// A mark's attributes after `kind`: the ready-made `style` it differs least
/// from (the first of them on a tie), then what it changes of it, in
/// [`MARK_ATTRS`]' order.
fn mark_values(mark: &MarkStyle, cut: bool) -> Vec<(&'static str, String)> {
    let mut best: Option<Vec<(&'static str, String)>> = None;
    for style in STYLES {
        let Some(preset) = MarkStyle::preset(style, cut) else {
            continue;
        };
        let mut values = vec![("style", style.to_string())];
        values.extend(mark_changes(&preset, mark));
        if best.as_ref().is_none_or(|b| values.len() < b.len()) {
            best = Some(values);
        }
    }
    let mut values = best.unwrap_or_default();
    values.sort_by_key(|(name, _)| MARK_ATTRS.iter().position(|a| a == name));
    values
}

/// What `mark` changes of `preset`.
fn mark_changes(preset: &MarkStyle, mark: &MarkStyle) -> Vec<(&'static str, String)> {
    let color = |color: &Option<MarkColor>| match color {
        None => "none".to_string(),
        Some(MarkColor::Accent) => "accent".to_string(),
        Some(MarkColor::Named(name)) => name.to_string(),
    };
    let mut changes = Vec::new();
    if mark.bar != preset.bar {
        let bar = match mark.bar {
            Bar::None => "none",
            Bar::Solid => "solid",
            Bar::Dashed => "dashed",
            Bar::Dotted => "dotted",
        };
        changes.push(("bar", bar.to_string()));
    }
    if mark.color != preset.color {
        changes.push(("color", color(&Some(mark.color.clone()))));
    }
    if mark.background != preset.background {
        changes.push(("background", color(&mark.background)));
    }
    if mark.opacity != preset.opacity {
        changes.push(("opacity", mark.opacity.to_string()));
    }
    if mark.text != preset.text {
        changes.push(("text-color", color(&mark.text)));
    }
    if mark.icon != preset.icon {
        let icon = match mark.icon {
            MarkIcon::Normal => "normal",
            MarkIcon::Faded => "faded",
            MarkIcon::Own => "own",
        };
        changes.push(("icon", icon.to_string()));
    }
    changes
}

/// Whether this process has already kept the original file as a backup.
static BACKED_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Saves `settings` (with `kept`) to `path`, for the settings app: written
/// whole to a temporary file next to it, then moved over it, so a crash never
/// leaves half a file. The first save of a process also keeps what was there
/// as `y-plore.xml.bak`.
pub fn save(path: &std::path::Path, settings: &Settings, kept: &Kept) -> std::io::Result<()> {
    use std::sync::atomic::Ordering;
    let backup = path.is_file() && !BACKED_UP.swap(true, Ordering::Relaxed);
    save_to(path, settings, kept, backup)
}

/// [`save`] with the backup decided by the caller.
fn save_to(
    path: &std::path::Path,
    settings: &Settings,
    kept: &Kept,
    backup: bool,
) -> std::io::Result<()> {
    if backup {
        let mut copy = path.as_os_str().to_owned();
        copy.push(".bak");
        std::fs::copy(path, copy)?;
    }
    y_core::file::replace(path, to_xml(settings, kept))
}

#[cfg(test)]
mod tests;
