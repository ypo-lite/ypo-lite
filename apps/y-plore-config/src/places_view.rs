//! The *Places* screen: the order of the sidebar's groups and what is left
//! out of them (`<places>` of `y-plore-folders.xml`, written at once). The
//! start page follows it.

use windows_reactor::*;
use y_plore::arrange::{Arrangement, Entry, Group};
use y_plore::ipc::Screen;

use crate::folders_edit::FolderEdit;
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

fn written(arrangement: Arrangement, context: &ViewContext<ConfigApp>) -> Callback<()> {
    context.callback(move |()| Msg::Folder(FolderEdit::Places(arrangement)))
}

/// A group's card: earlier, later, shown or not.
fn group_setting(
    group: Group,
    arrangement: Arrangement,
    enabled: bool,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let moved = |up: bool, label: &str| {
        let mut after = arrangement;
        let possible = after.move_group(group, up, |_| true);
        button(label, false, enabled && possible, written(after, context))
    };
    let shown = switch_enabled(
        arrangement.shows_group(group),
        enabled,
        context.callback(move |on: bool| {
            let mut after = arrangement;
            after.show_group(group, on);
            Msg::Folder(FolderEdit::Places(after))
        }),
    );
    let description = match group {
        Group::Favourites => "The folders of the Favourites screen.",
        Group::ThisPc => "The start page, your folders and the drives: chosen below.",
        Group::Wsl => "The Linux distributions installed.",
        Group::Shelf => "The folders put aside with Ctrl+S.",
    };
    setting(
        group.title(),
        description,
        Stack::horizontal(space::S)
            .child("up", moved(true, "Move up"))
            .child("down", moved(false, "Move down"))
            .child("shown", shown),
        viewport,
    )
}

fn entry_setting(
    entry: Entry,
    arrangement: Arrangement,
    enabled: bool,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let shown = switch_enabled(
        arrangement.shows(entry),
        enabled,
        context.callback(move |on: bool| {
            let mut after = arrangement;
            after.show(entry, on);
            Msg::Folder(FolderEdit::Places(after))
        }),
    );
    let description = match entry {
        Entry::StartPage => "The way back to the start page.",
        Entry::Drives => "Every drive.",
        _ => "Not listed here while it is a favourite.",
    };
    setting(entry.title(), description, shown, viewport)
}

pub fn places_view(
    arrangement: Arrangement,
    broken: bool,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !broken;
    let mut body = Stack::vertical(space::L).child(
        "about",
        text::body(
            "The sidebar's Places, top to bottom; the start page follows the same order. A heading's \
             right-click menu in Y-Plore does the same.",
        ),
    );
    for group in arrangement.order() {
        body = body.child(
            group.name(),
            group_setting(group, arrangement, enabled, viewport, context),
        );
    }
    body = body.child("entries", text::body("Shown under This PC"));
    for entry in Entry::ALL {
        body = body.child(
            entry.name(),
            entry_setting(entry, arrangement, enabled, viewport, context),
        );
    }
    page(
        crate::screens::title(Screen::Places),
        crate::screens::lede(Screen::Places),
        body,
    )
}
