//! The folders screens (plan, Phase 8): Favourites, Folder looks and Git
//! trust, over `y-plore-folders.xml`. Every action is written at once
//! ([`crate::folders_edit`]); what is drawn is the file as last read, read
//! again whenever it changes (ours or y-plore's).
//!
//! Favourites is a list of previews (picture, name, folder, key); a click
//! opens one favourite's fields under its row, one at a time.
//!
//! A folder is chosen with the folder dialog, never typed: a path that is not
//! there is the clean-up's business (Phase 9), not a typo's.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use windows_reactor::*;
use y_plore::folders::Folders;
use y_plore::folders::check::FolderState;
use y_plore::ipc::Screen;
use y_plore::look::{Look, Source};
use y_plore::settings::Settings;
use y_plore::settings::favourites::{Favourite, Keys, default_name, same_folder};
use y_plore::shortcuts::{KeyTable, favourite_keys};
use y_plore::vcs::trust::Entry;

use crate::edit::{TextField, Typing, shown};
use crate::favourite_key::{KeyMsg, key_problem};
use crate::folders_edit::{FolderEdit, FolderKind};
use crate::pickers::{
    Pick, Pictures, color_choices, color_field_button, icon_choices, icon_field_button,
    icon_picture, swatch,
};
use crate::ui::keys_screen::labels;
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// Which list a folder is added to or changed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderList {
    Favourites,
    Looks,
    Trust,
}

/// What the folders screens read besides the file.
pub struct FoldersContext<'a> {
    pub settings: &'a Settings,
    pub typing: &'a Typing,
    pub picking: Option<Pick>,
    pub pictures: Pictures<'a>,
    /// The line whose fields are open, by its folder (one per screen).
    pub open_row: Option<&'a str>,
    /// The file has a mistake: nothing can be written until it is fixed.
    pub broken: bool,
    /// What the check found of each folder (`folder_key`), so far.
    pub states: &'a HashMap<String, FolderState>,
    /// A check is running.
    pub checking: bool,
    /// Missing folders: the entries selected for removal (`folder_key`).
    pub selected: &'a HashSet<(FolderKind, String)>,
}

impl FoldersContext<'_> {
    /// What the check found of `path`, once it has.
    fn state(&self, path: &str) -> Option<&FolderState> {
        self.states.get(&folder_key(path))
    }
}

/// A folder as the check's results are kept: lower case, no ending `\`.
pub fn folder_key(path: &str) -> String {
    path.trim().trim_end_matches('\\').to_lowercase()
}

/// A favourite's preview, then ↑ ↓ ✕; its fields open under it.
const FAVOURITE_COLUMNS: [Column; 2] = [
    Column::flex("Favourite", 240.0),
    Column::actions(THREE_ICON_BUTTONS),
];

/// A look's line, then ✕; its fields open under it.
const LOOK_COLUMNS: [Column; 2] = [
    Column::flex("Folder look", 240.0),
    Column::actions(ONE_ICON_BUTTON),
];

/// A git entry's line, then ✕; its fields open under it.
const TRUST_COLUMNS: [Column; 2] = [
    Column::flex("Folder", 240.0),
    Column::actions(ONE_ICON_BUTTON),
];

/// The width one icon button takes in an actions column.
const ONE_ICON_BUTTON: f64 = size::ICON_BUTTON;

/// A button showing a folder's path; it opens the folder dialog to choose
/// another.
fn folder_button(
    path: &str,
    list: FolderList,
    enabled: bool,
    context: &ViewContext<ConfigApp>,
) -> View {
    let from = path.to_owned();
    Button::new()
        .is_enabled(enabled)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .on_click(context.callback(move |()| Msg::ChangeFolder(list, from.clone())))
        .content(
            text::body(path)
                .text_wrapping(TextWrapping::NoWrap)
                .text_trimming(TextTrimming::CharacterEllipsis),
        )
        .tooltip(format!("{path}\nClick to choose another folder"))
}

fn remove_button(
    tooltip: &str,
    enabled: bool,
    edit: FolderEdit,
    context: &ViewContext<ConfigApp>,
) -> View {
    icon_button_enabled(
        Symbol::Delete,
        tooltip,
        enabled,
        context.callback(move |()| Msg::Folder(edit.clone())),
    )
}

fn add_button(
    label: &str,
    list: FolderList,
    enabled: bool,
    context: &ViewContext<ConfigApp>,
) -> View {
    button(
        label,
        false,
        enabled,
        context.callback(move |()| Msg::AddFolder(list)),
    )
}

/// The note above a screen whose file cannot be written.
fn broken_note(broken: bool) -> Option<View> {
    broken.then(|| {
        note(
            "y-plore-folders.xml has a mistake (see the banner above): nothing here can be changed until it is \
             fixed by hand, so that no entry Y-Plore could not read is lost.",
        )
    })
}

// ---------------------------------------------------------------- Favourites

pub fn favourites_view(
    folders: &Folders,
    with: FoldersContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !with.broken;
    let list = &folders.favourites;
    let count = list.len();
    let table = KeyTable::new(&with.settings.keys).0;
    let (effective, _) = favourite_keys(list, &table);
    let table_viewport = viewport.inset(CARD_INSET);
    let table = Table::new(&FAVOURITE_COLUMNS);
    let detail_viewport = table.detail_viewport(table_viewport);
    let rows: Vec<Row> = list
        .iter()
        .enumerate()
        .map(|(index, favourite)| {
            let path = favourite.path.clone();
            let open = is_open(&with, &favourite.path);
            let key_text = match (favourite.key, effective[index]) {
                (Some(keys), Some(_)) => Some((labels(keys).join("+"), false)),
                (Some(keys), None) => {
                    Some((format!("⚠ {} not used", labels(keys).join("+")), false))
                }
                (None, Some(keys)) => Some((labels(keys).join("+"), true)),
                (None, None) => None,
            };
            let preview = line_button(
                line_content(
                    look_marks(&favourite.look, &with),
                    favourite.name.clone(),
                    &favourite.path,
                    key_text,
                    with.state(&favourite.path),
                ),
                open,
                &path,
                "Click to change its folder, name, key, icon or colour",
                context,
            );
            let (up_path, down_path) = (path.clone(), path.clone());
            let actions: View = Stack::horizontal(space::XS)
                .child(
                    "up",
                    arrow_button(
                        true,
                        "Move up: the order of the sidebar, and of Alt+1 to Alt+9",
                        enabled && index > 0,
                        context.callback(move |()| {
                            Msg::Folder(FolderEdit::MoveFavourite(up_path.clone(), false))
                        }),
                    ),
                )
                .child(
                    "down",
                    arrow_button(
                        false,
                        "Move down",
                        enabled && index + 1 < count,
                        context.callback(move |()| {
                            Msg::Folder(FolderEdit::MoveFavourite(down_path.clone(), true))
                        }),
                    ),
                )
                .child(
                    "remove",
                    remove_button(
                        "No longer a favourite (its look stays the folder's; Undo gives it back)",
                        enabled,
                        FolderEdit::RemoveFavourite(path.clone()),
                        context,
                    ),
                )
                .into();
            let editor = open.then(|| {
                favourite_editor(
                    list,
                    index,
                    effective[index],
                    &with,
                    detail_viewport,
                    context,
                )
            });
            Row::new(favourite.path.to_lowercase(), vec![preview, actions]).detail(editor)
        })
        .collect();

    let table: View = if rows.is_empty() {
        text::body("No favourite yet: Add, or Ctrl+D in Y-Plore.").into()
    } else {
        table.rows(rows).build(table_viewport)
    };
    let body = Stack::vertical(space::L)
        .maybe("broken", broken_note(with.broken))
        .child(
            "list",
            card().content(Stack::vertical(space::M).child("table", table).child(
                "add",
                add_button("Add a favourite…", FolderList::Favourites, enabled, context),
            )),
        );
    page(
        crate::screens::title(Screen::Favourites),
        crate::screens::lede(Screen::Favourites),
        body,
    )
}

/// The size of a picture on a line of a list.
const PREVIEW_PICTURE: f64 = 24.0;
/// Segoe Fluent Icons' folder: a folder without an icon of its own.
const FOLDER_GLYPH: char = '\u{E8B7}';

/// Whether the line of `path` has its fields open.
fn is_open(with: &FoldersContext<'_>, path: &str) -> bool {
    with.open_row.is_some_and(|open| same_folder(open, path))
}

/// A line of a list: the button that opens its fields (or closes them).
fn line_button(
    content: View,
    open: bool,
    path: &str,
    tooltip: &str,
    context: &ViewContext<ConfigApp>,
) -> View {
    let toggle_path = path.to_owned();
    Button::new()
        .style(if open {
            ButtonStyle::Accent
        } else {
            ButtonStyle::Subtle
        })
        .min_width(0.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Stretch)
        .on_click(context.callback(move |()| Msg::OpenRow((!open).then(|| toggle_path.clone()))))
        .content(content)
        .tooltip(if open { "Close" } else { tooltip })
}

/// A look's picture: its icon (the folder's when it has none) and a dot of
/// its colour (a glyph cannot take a colour here).
fn look_marks(look: &Look, with: &FoldersContext<'_>) -> View {
    let source = look
        .icon
        .as_deref()
        .and_then(|name| with.settings.catalog.icon(name));
    let picture = match source {
        Some(source) => icon_picture(source, with.pictures, PREVIEW_PICTURE),
        None => icon_picture(&Source::Glyph(FOLDER_GLYPH), with.pictures, PREVIEW_PICTURE),
    };
    let color: Option<View> = look
        .color
        .as_deref()
        .and_then(|name| with.settings.catalog.color(name))
        .map(|color| swatch(color, with.pictures.dark, 10.0));
    Stack::horizontal(space::XS)
        .child("picture", picture)
        .maybe("color", color)
        .into()
}

/// What a line shows: a picture, a name over its folder, and a note at the
/// right (greyed when `.1`).
///
/// A folder found missing (`state`) gets a mark before its picture and says
/// why after its path: red when it is not found, amber when it cannot be
/// reached (a disk not plugged in, a share not answering).
fn line_content(
    marks: View,
    name: String,
    path: &str,
    right: Option<(String, bool)>,
    state: Option<&FolderState>,
) -> View {
    let missing = match state {
        Some(FolderState::NotFound) => Some((NOT_FOUND, "not found".to_owned())),
        Some(FolderState::Unreachable(why)) => Some((UNREACHABLE, why.clone())),
        _ => None,
    };
    let path_line = text::caption(match &missing {
        Some((_, why)) => format!("{path} — {why}"),
        None => path.to_owned(),
    })
    .text_wrapping(TextWrapping::NoWrap)
    .text_trimming(TextTrimming::CharacterEllipsis);
    let path_line: View = match &missing {
        Some(((r, g, b), _)) => path_line.foreground(Color::rgb(*r, *g, *b)).into(),
        None => path_line.opacity(emphasis::SUBTLE).into(),
    };
    let words = Stack::vertical(0.0)
        .child(
            "name",
            text::body(name)
                .text_wrapping(TextWrapping::NoWrap)
                .text_trimming(TextTrimming::CharacterEllipsis),
        )
        .child("path", path_line);
    let marks: View = match missing {
        Some(((r, g, b), _)) => Stack::horizontal(space::XS)
            .child(
                "missing",
                text::body("⚠")
                    .foreground(Color::rgb(r, g, b))
                    .vertical_alignment(VerticalAlignment::Center),
            )
            .child("marks", marks)
            .into(),
        None => marks,
    };
    let right: View = match right {
        Some((text, subtle)) => {
            let caption = text::caption(text).vertical_alignment(VerticalAlignment::Center);
            if subtle {
                caption.opacity(emphasis::SUBTLE).into()
            } else {
                caption.into()
            }
        }
        None => ypo_ui::layout::empty(),
    };
    Grid::new()
        .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
        .column_spacing(space::M)
        .keyed_children(ypo_ui::layout::keyed_views([
            (
                "picture",
                cell(
                    Border::new()
                        .vertical_alignment(VerticalAlignment::Center)
                        .content(marks),
                    0,
                    0,
                ),
            ),
            ("words", cell(words, 0, 1)),
            ("right", cell(right, 0, 2)),
        ]))
        .into()
}

/// The colours of a folder not found, and of one that cannot be reached:
/// readable on the light and the dark theme alike.
const NOT_FOUND: (u8, u8, u8) = (0xD1, 0x34, 0x38);
const UNREACHABLE: (u8, u8, u8) = (0xC2, 0x7C, 0x0E);

/// One field of the editor: its label over its control.
fn field(label: &str, control: View) -> View {
    Stack::vertical(space::XXS)
        .child("label", text::caption(label))
        .child("control", control)
        .into()
}

/// The open favourite's fields, under its row: folder, name, key, icon,
/// colour, and a picker's choices when one is open.
fn favourite_editor(
    list: &[Favourite],
    index: usize,
    effective: Option<Keys>,
    with: &FoldersContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !with.broken;
    let favourite = &list[index];
    let path = favourite.path.clone();
    let name_text = shown(
        with.typing,
        TextField::FavouriteName(index),
        favourite.name.clone(),
    );
    let name_path = path.clone();
    let name: View = text_box(
        name_text,
        "The folder's name",
        context.callback(move |text: String| {
            Msg::FolderTyped(index, FolderEdit::FavouriteName(name_path.clone(), text))
        }),
    )
    .is_enabled(enabled)
    .into();

    let (key_shown, key_tip): (View, String) = match (favourite.key, effective) {
        (Some(keys), Some(_)) => (keycaps(&labels(keys), false), "Choose the key".into()),
        (Some(keys), None) => (
            text::caption(format!("⚠ {} (not used)", labels(keys).join("+"))).into(),
            key_problem(&KeyTable::new(&with.settings.keys).0, list, &path, keys)
                .unwrap_or_else(|| "Y-Plore does not use it".into()),
        ),
        (None, Some(keys)) => (
            text::caption(format!("{} by its place", labels(keys).join("+")))
                .opacity(emphasis::SUBTLE)
                .into(),
            "The first nine favourites without a key of their own get Alt+1 to Alt+9. Click to give it \
             its own."
                .into(),
        ),
        (None, None) => (
            text::caption("No key").opacity(emphasis::SUBTLE).into(),
            "Click to give it a key".into(),
        ),
    };
    let (open_path, clear_path) = (path.clone(), path.clone());
    let key = key_field(
        key_shown,
        &key_tip,
        context.callback(move |()| Msg::Key(KeyMsg::Open(open_path.clone()))),
        Some((
            "Back to the key of its place",
            enabled && favourite.key.is_some(),
            context.callback(move |()| {
                Msg::Folder(FolderEdit::FavouriteKey(clear_path.clone(), None))
            }),
        )),
    );

    let (icon_pick, color_pick) = (Pick::FavouriteIcon(index), Pick::FavouriteColor(index));
    let icon = icon_field_button(
        with.settings,
        favourite.look.icon.as_deref(),
        "The folder's",
        icon_pick,
        with.picking == Some(icon_pick),
        enabled,
        with.pictures,
        context,
    );
    let color = color_field_button(
        with.settings,
        favourite.look.color.as_deref(),
        "None",
        color_pick,
        with.picking == Some(color_pick),
        enabled,
        with.pictures,
        context,
    );
    let fields = AutoGrid::new(240.0)
        .max_columns(2)
        .gap(space::L, space::M)
        .item(
            "folder",
            field(
                "Folder",
                folder_button(&favourite.path, FolderList::Favourites, enabled, context),
            ),
        )
        .item("name", field("Name", name))
        .item("key", field("Key", key))
        .item("icon", field("Icon", icon))
        .item("color", field("Colour", color))
        .build(viewport);
    let choices = match with.picking {
        Some(pick) if pick == icon_pick => Some(icon_choices(
            with.settings,
            favourite.look.icon.as_deref(),
            "The folder's",
            with.pictures,
            viewport,
            context,
            move |icon| Msg::PickedFolder(FolderEdit::FavouriteIcon(path.clone(), icon)),
        )),
        Some(pick) if pick == color_pick => Some(color_choices(
            with.settings,
            favourite.look.color.as_deref(),
            "None",
            with.pictures,
            viewport,
            context,
            move |color| Msg::PickedFolder(FolderEdit::FavouriteColor(path.clone(), color)),
        )),
        _ => None,
    };
    Stack::vertical(space::M)
        .child("fields", fields)
        .maybe("choices", choices)
        .into()
}

// ---------------------------------------------------------------- Folder looks

/// The look a folder starts with: the catalog's first icon.
pub fn first_look(settings: &Settings) -> Look {
    let icon = settings.catalog.icons.first().map(|icon| &*icon.name);
    let color = settings.catalog.colors.first().map(|color| &*color.name);
    match icon {
        Some(icon) => Look::parse(Some(icon), None),
        None => Look::parse(None, color),
    }
}

pub fn looks_view(
    folders: &Folders,
    with: FoldersContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !with.broken;
    let table_viewport = viewport.inset(CARD_INSET);
    let table = Table::new(&LOOK_COLUMNS);
    let detail_viewport = table.detail_viewport(table_viewport);
    let rows: Vec<Row> = folders
        .looks
        .list
        .iter()
        .enumerate()
        .map(|(index, (path, look))| {
            let open = is_open(&with, path);
            let line = line_button(
                line_content(
                    look_marks(look, &with),
                    default_name(path),
                    path,
                    None,
                    with.state(path),
                ),
                open,
                path,
                "Click to change its folder, icon or colour",
                context,
            );
            let editor =
                open.then(|| look_editor(index, path, look, &with, detail_viewport, context));
            Row::new(
                path.to_lowercase(),
                vec![
                    line,
                    remove_button(
                        "Remove its look (Undo gives it back)",
                        enabled,
                        FolderEdit::RemoveLook(path.clone()),
                        context,
                    ),
                ],
            )
            .detail(editor)
        })
        .collect();
    let table: View = if rows.is_empty() {
        text::body("No folder has a look of its own: Add, or Folder look… in Y-Plore.").into()
    } else {
        table.rows(rows).build(table_viewport)
    };
    let body = Stack::vertical(space::L)
        .maybe("broken", broken_note(with.broken))
        .child(
            "about",
            note(
                "A favourite's look is on the Favourites screen. A folder left with neither icon nor colour has no \
                 look, and leaves this list.",
            ),
        )
        .child(
            "list",
            card().content(
                Stack::vertical(space::M)
                    .child("table", table)
                    .child("add", add_button("Give a folder a look…", FolderList::Looks, enabled, context)),
            ),
        );
    page(
        crate::screens::title(Screen::Looks),
        crate::screens::lede(Screen::Looks),
        body,
    )
}

/// The open look's fields: folder, icon, colour, and a picker's choices.
fn look_editor(
    index: usize,
    path: &str,
    look: &Look,
    with: &FoldersContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !with.broken;
    let (icon_pick, color_pick) = (Pick::LookIcon(index), Pick::LookColor(index));
    let icon = icon_field_button(
        with.settings,
        look.icon.as_deref(),
        "The folder's",
        icon_pick,
        with.picking == Some(icon_pick),
        enabled,
        with.pictures,
        context,
    );
    let color = color_field_button(
        with.settings,
        look.color.as_deref(),
        "None",
        color_pick,
        with.picking == Some(color_pick),
        enabled,
        with.pictures,
        context,
    );
    let fields = AutoGrid::new(240.0)
        .max_columns(3)
        .gap(space::L, space::M)
        .item(
            "folder",
            field(
                "Folder",
                folder_button(path, FolderList::Looks, enabled, context),
            ),
        )
        .item("icon", field("Icon", icon))
        .item("color", field("Colour", color))
        .build(viewport);
    let path = path.to_owned();
    let choices = match with.picking {
        Some(pick) if pick == icon_pick => Some(icon_choices(
            with.settings,
            look.icon.as_deref(),
            "The folder's",
            with.pictures,
            viewport,
            context,
            move |icon: Option<Arc<str>>| {
                Msg::PickedFolder(FolderEdit::LookIcon(path.clone(), icon))
            },
        )),
        Some(pick) if pick == color_pick => Some(color_choices(
            with.settings,
            look.color.as_deref(),
            "None",
            with.pictures,
            viewport,
            context,
            move |color| Msg::PickedFolder(FolderEdit::LookColor(path.clone(), color)),
        )),
        _ => None,
    };
    Stack::vertical(space::M)
        .child("fields", fields)
        .maybe("choices", choices)
        .into()
}

// ---------------------------------------------------------------- Git trust

const TRUSTS: [(Option<bool>, &str); 3] = [
    (Some(true), "Yes"),
    (Some(false), "No"),
    (None, "As the folder above"),
];

/// A combo of yes / no / as above, `make` giving the edit.
fn three_way(
    current: Option<bool>,
    enabled: bool,
    context: &ViewContext<ConfigApp>,
    make: impl Fn(Option<bool>) -> FolderEdit + 'static,
) -> View {
    let chosen = TRUSTS.iter().position(|(value, _)| *value == current);
    combo(
        TRUSTS.iter().map(|(_, label)| *label),
        chosen,
        context.callback(
            move |index: Option<usize>| match index.and_then(|i| TRUSTS.get(i)) {
                Some((value, _)) if *value != current => Msg::Folder(make(*value)),
                _ => Msg::Ignored,
            },
        ),
    )
    .is_enabled(enabled)
    .into()
}

fn allows_detail(entry: &Entry, enabled: bool, context: &ViewContext<ConfigApp>) -> View {
    let mut list = Stack::vertical(space::S).child(
        "about",
        text::caption(
            "What this repository's own configuration asks to run, accepted in Y-Plore's dialog. Removing one \
             stops git here until Y-Plore asks again. Only Y-Plore adds them, from what the repository really \
             says.",
        ),
    );
    for (at, allowed) in entry.allow.iter().enumerate() {
        let line: View = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(space::S)
            .keyed_children(ypo_ui::layout::keyed_views([
                (
                    "text",
                    cell(
                        Stack::vertical(space::XXS)
                            .child(
                                "setting",
                                text::body(format!("{} = {}", allowed.key, allowed.value))
                                    .text_wrapping(TextWrapping::Wrap),
                            )
                            .child(
                                "file",
                                text::caption(format!("in {}", allowed.file))
                                    .opacity(emphasis::SUBTLE),
                            ),
                        0,
                        0,
                    ),
                ),
                (
                    "remove",
                    cell(
                        remove_button(
                            "Remove: git stops here until Y-Plore asks again",
                            enabled,
                            FolderEdit::RemoveAllow(entry.path.clone(), allowed.clone()),
                            context,
                        ),
                        0,
                        1,
                    ),
                ),
            ]))
            .into();
        list = list.child(format!("allow-{at}"), line);
    }
    list.into()
}

/// Segoe Fluent Icons: a check (git may run), a cross (it may not), a
/// folder (as the folder above says).
const TRUSTED_GLYPH: char = '\u{E73E}';
const UNTRUSTED_GLYPH: char = '\u{E711}';

/// What an entry says, in a few words.
fn trust_summary(entry: &Entry) -> String {
    let mut words = vec![
        match entry.trust {
            Some(true) => "Git may run",
            Some(false) => "Git may not run",
            None => "As the folder above",
        }
        .to_owned(),
    ];
    if entry.subfolders {
        words.push("and under it".to_owned());
    }
    match entry.show {
        Some(true) => words.push("shown".to_owned()),
        Some(false) => words.push("hidden".to_owned()),
        None => {}
    }
    if !entry.allow.is_empty() {
        words.push(format!("{} accepted", entry.allow.len()));
    }
    words.join(" · ")
}

pub fn trust_view(
    folders: &Folders,
    with: FoldersContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !with.broken;
    let table_viewport = viewport.inset(CARD_INSET);
    let table = Table::new(&TRUST_COLUMNS);
    let detail_viewport = table.detail_viewport(table_viewport);
    let rows: Vec<Row> = folders
        .trust
        .0
        .iter()
        .map(|entry| {
            let open = is_open(&with, &entry.path);
            let glyph = match entry.trust {
                Some(true) => TRUSTED_GLYPH,
                Some(false) => UNTRUSTED_GLYPH,
                None => FOLDER_GLYPH,
            };
            let marks = icon_picture(&Source::Glyph(glyph), with.pictures, PREVIEW_PICTURE);
            let line = line_button(
                line_content(
                    marks,
                    default_name(&entry.path),
                    &entry.path,
                    Some((trust_summary(entry), entry.trust.is_none())),
                    with.state(&entry.path),
                ),
                open,
                &entry.path,
                "Click to change it, or see what was accepted in its repository",
                context,
            );
            let editor = open.then(|| trust_editor(entry, enabled, detail_viewport, context));
            Row::new(
                entry.path.to_lowercase(),
                vec![
                    line,
                    remove_button(
                        "Remove this entry: the folder above decides again (Undo gives it back)",
                        enabled,
                        FolderEdit::RemoveTrust(entry.path.clone()),
                        context,
                    ),
                ],
            )
            .detail(editor)
        })
        .collect();
    let table: View = if rows.is_empty() {
        text::body("Git runs in no folder. Add one, or press Ctrl+G in a repository in Y-Plore.")
            .into()
    } else {
        table.rows(rows).build(table_viewport)
    };
    let body = Stack::vertical(space::L)
        .maybe("broken", broken_note(with.broken))
        .child(
            "about",
            note(
                "Reading a git status can run programs that a repository's own configuration names. A folder \
                 says whether git may run in it (and, with Subfolders, in all under it) and whether git shows \
                 there when it opens; the closest folder that says something decides. Trusting a folder asks \
                 first.",
            ),
        )
        .child(
            "list",
            card().content(
                Stack::vertical(space::M)
                    .child("table", table)
                    .child("add", add_button("Trust a folder…", FolderList::Trust, enabled, context)),
            ),
        );
    page(
        crate::screens::title(Screen::GitTrust),
        crate::screens::lede(Screen::GitTrust),
        body,
    )
}

/// The open entry's fields, and the settings accepted in its repository.
fn trust_editor(
    entry: &Entry,
    enabled: bool,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let (trust_path, sub_path, show_path) =
        (entry.path.clone(), entry.path.clone(), entry.path.clone());
    let trust = three_way(entry.trust, enabled, context, move |value| {
        FolderEdit::Trust(trust_path.clone(), value)
    });
    let subfolders = switch_enabled(
        entry.subfolders,
        enabled,
        context.callback(move |on: bool| Msg::Folder(FolderEdit::Subfolders(sub_path.clone(), on))),
    );
    let show = three_way(entry.show, enabled, context, move |value| {
        FolderEdit::Show(show_path.clone(), value)
    });
    let fields = AutoGrid::new(200.0)
        .max_columns(3)
        .gap(space::L, space::M)
        .item("trust", field("Git may run", trust))
        .item(
            "subfolders",
            field("Also in every folder under it", subfolders),
        )
        .item("show", field("Shown when a tab opens it", show))
        .build(viewport);
    let accepted = (!entry.allow.is_empty()).then(|| allows_detail(entry, enabled, context));
    Stack::vertical(space::M)
        .child("fields", fields)
        .maybe("accepted", accepted)
        .into()
}

// ---------------------------------------------------------------- Missing folders

/// An entry of the file whose folder the check did not find.
#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub kind: FolderKind,
    pub path: String,
    pub name: String,
    pub state: FolderState,
}

impl Missing {
    /// How the selection names it.
    pub fn key(&self) -> (FolderKind, String) {
        (self.kind, folder_key(&self.path))
    }
}

/// Every entry of `folders` the check found not there, in the file's order:
/// favourites, looks, git trust.
pub fn missing_entries(folders: &Folders, states: &HashMap<String, FolderState>) -> Vec<Missing> {
    let favourites = folders
        .favourites
        .iter()
        .map(|f| (FolderKind::Favourite, &f.path, f.name.clone()));
    let looks = folders
        .looks
        .list
        .iter()
        .map(|(path, _)| (FolderKind::Look, path, default_name(path)));
    let trust = folders
        .trust
        .0
        .iter()
        .map(|entry| (FolderKind::Trust, &entry.path, default_name(&entry.path)));
    favourites
        .chain(looks)
        .chain(trust)
        .filter_map(|(kind, path, name)| match states.get(&folder_key(path)) {
            Some(state) if *state != FolderState::There => Some(Missing {
                kind,
                path: path.clone(),
                name,
                state: state.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// The picture of a missing entry's line: as its own screen shows it.
fn missing_marks(folders: &Folders, entry: &Missing, with: &FoldersContext<'_>) -> View {
    let glyph = |glyph| icon_picture(&Source::Glyph(glyph), with.pictures, PREVIEW_PICTURE);
    match entry.kind {
        FolderKind::Favourite => match folders.favourite(&entry.path) {
            Some(favourite) => look_marks(&favourite.look, with),
            None => glyph(FOLDER_GLYPH),
        },
        FolderKind::Look => match folders.looks.get(&entry.path) {
            Some(look) => look_marks(look, with),
            None => glyph(FOLDER_GLYPH),
        },
        FolderKind::Trust => glyph(TRUSTED_GLYPH),
    }
}

pub fn missing_view(
    folders: &Folders,
    with: FoldersContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let enabled = !with.broken;
    let entries = missing_entries(folders, with.states);
    let selected = entries
        .iter()
        .filter(|entry| with.selected.contains(&entry.key()))
        .count();
    let any_not_found = entries.iter().any(|e| e.state == FolderState::NotFound);
    let tools: View = Stack::horizontal(space::S)
        .child(
            "again",
            button(
                if with.checking {
                    "Checking…"
                } else {
                    "Check again"
                },
                false,
                !with.checking,
                context.callback(|()| Msg::CheckAgain),
            ),
        )
        .child(
            "select",
            button(
                "Select every one not found",
                false,
                enabled && any_not_found,
                context.callback(|()| Msg::SelectNotFound),
            ),
        )
        .child(
            "remove",
            button(
                &format!("Remove the selected ({selected})"),
                true,
                enabled && selected > 0,
                context.callback(|()| Msg::RemoveSelected),
            ),
        )
        .into();

    let group = |title: &str, about: &str, not_found: bool| -> Option<View> {
        let mut list = Stack::vertical(space::S).child("about", text::caption(about));
        let mut any = false;
        for entry in entries
            .iter()
            .filter(|e| (e.state == FolderState::NotFound) == not_found)
        {
            any = true;
            let key = entry.key();
            let checked = with.selected.contains(&key);
            let line = line_content(
                missing_marks(folders, entry, &with),
                entry.name.clone(),
                &entry.path,
                Some((entry.kind.title().to_owned(), true)),
                Some(&entry.state),
            );
            let (kind, select_key) = key.clone();
            let check: View = CheckBox::new()
                .is_checked(checked)
                .is_enabled(enabled)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .on_is_checked_changed(context.callback(move |on: Option<bool>| {
                    Msg::SelectMissing(kind, select_key.clone(), on.unwrap_or(false))
                }))
                .content(line)
                .into();
            let remove = remove_button(
                "Remove this entry now (Undo gives it back)",
                enabled,
                FolderEdit::RemoveEntries(vec![(entry.kind, entry.path.clone())]),
                context,
            );
            let row: View = Grid::new()
                .columns([GridLength::STAR, GridLength::Auto])
                .column_spacing(space::S)
                .keyed_children(ypo_ui::layout::keyed_views([
                    ("line", cell(check, 0, 0)),
                    ("remove", cell(remove, 0, 1)),
                ]))
                .into();
            list = list.child(format!("{}-{}", entry.kind.title(), key.1), row);
        }
        any.then(|| section(title, card().content(list)))
    };
    let not_found = group(
        "Not found",
        "Their drive or share answers, and the folder is not in it.",
        true,
    );
    let unreachable = group(
        "Cannot be reached",
        "Their disk is not plugged in, or their share or WSL distribution did not answer: they may come back. \
         Check again once it is there; nothing here is selected for you.",
        false,
    );
    let nothing: Option<View> = entries.is_empty().then(|| {
        note(if with.checking {
            "Checking the folders…"
        } else {
            "Every folder of y-plore-folders.xml is there."
        })
    });
    let _ = viewport;
    let body = Stack::vertical(space::L)
        .maybe("broken", broken_note(with.broken))
        .child("tools", tools)
        .maybe("nothing", nothing)
        .maybe("not-found", not_found)
        .maybe("unreachable", unreachable);
    page(
        crate::screens::title(Screen::Missing),
        crate::screens::lede(Screen::Missing),
        body,
    )
}

/// The question asked before an edit that gives trust (D8). `Some` while
/// one is pending.
pub fn trust_modal(
    pending: &FolderEdit,
    window: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let (path, subfolders) = match pending {
        FolderEdit::AddTrust(path, subfolders) => (path.as_str(), Some(*subfolders)),
        FolderEdit::Trust(path, _) => (path.as_str(), None),
        _ => ("", None),
    };
    crate::ui::editor::modal(
        window,
        "Let git run here?",
        |_viewport| {
            let mut body = Stack::vertical(space::M)
                .child("path", text::strong(path))
                .child(
                    "sentence",
                    text::body(
                        "Reading a Git status can run programs that the repository names. Trust only folders whose \
                         repositories you know: Y-Plore will then read their status without asking.",
                    )
                    .text_wrapping(TextWrapping::Wrap),
                );
            if let Some(on) = subfolders {
                body = body.child(
                    "subfolders",
                    Stack::horizontal(space::S)
                        .child("switch", switch(on, context.callback(Msg::TrustSubfolders)))
                        .child(
                            "label",
                            text::body("And every folder under it")
                                .vertical_alignment(VerticalAlignment::Center),
                        ),
                );
            }
            body.into()
        },
        true,
        context.callback(|()| Msg::ConfirmTrust(false)),
        context.callback(|()| Msg::ConfirmTrust(true)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_summed_up_in_a_few_words() {
        let mut entry = Entry {
            path: r"C:\Dev".into(),
            trust: Some(true),
            subfolders: true,
            show: Some(false),
            allow: Vec::new(),
        };
        assert_eq!(trust_summary(&entry), "Git may run · and under it · hidden");
        entry.trust = None;
        entry.subfolders = false;
        entry.show = None;
        assert_eq!(trust_summary(&entry), "As the folder above");
    }
}
