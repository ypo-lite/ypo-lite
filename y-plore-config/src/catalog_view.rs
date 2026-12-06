//! The Icons and colours screen (plan, Phase 6.1 and 6.2): `<icons>` and
//! `<colors>`, the catalog the other screens and the favourites pick from by
//! name.
//!
//! Each list is a table: ↑ ↓ ✕, *Add*, and *Put back the defaults* (with
//! Undo). Under each entry: where its name is used, in both files, and what
//! y-plore would say about it. A name used somewhere that no entry has (left
//! behind by a rename or a removal) is listed above the table.
//!
//! An icon is a glyph of the icon font, picked in a grid ([`glyph_grid`]) or
//! typed as its code, or an icon of a file: a path typed or chosen with
//! *Browse…*, and the icon in it chosen among the file's icons, read in the
//! background (`file_icons`). A colour has a value for the light theme and
//! one for the dark theme, each set with WinUI's `ColorPicker` inline; *Use
//! for both* makes them one.

use windows_reactor::*;
use y_plore::folders::Folders;
use y_plore::ipc::Screen;
use y_plore::look::{ColorDef, Source};
use y_plore::settings::edit::{Draft, List, glyph_of, name_problem};

use crate::edit::{Edit, IconKind, Shade, TextField, Typing, shown};
use crate::file_icons::{FileIcon, picture_or, resolve};
use crate::pickers::{PICTURE, Pictures, icon_picture, swatch};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// The file icons shown at once in the picker.
pub const FILE_PAGE: usize = 60;

/// System files offered as sources: (button, path as written).
pub const SYSTEM_FILES: [(&str, &str); 3] = [
    ("imageres.dll", r"%SystemRoot%\System32\imageres.dll"),
    ("shell32.dll", r"%SystemRoot%\System32\shell32.dll"),
    ("ddores.dll", r"%SystemRoot%\System32\ddores.dll"),
];

/// The screen's open editors.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct CatalogUi {
    pub color: Option<ColorEdit>,
    pub icon: Option<IconEdit>,
}

/// The colour whose picker is open: which, which value, and the colour as it
/// was, for Cancel.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorEdit {
    pub index: usize,
    pub shade: Shade,
    pub original: ColorDef,
}

/// The icon whose picker is open, and the page it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconEdit {
    pub index: usize,
    pub page: usize,
}

pub enum CatalogMsg {
    OpenColor(usize, Shade),
    /// Done, or Cancel (`revert`).
    CloseColor {
        revert: bool,
    },
    /// Opens (or closes, if open) the picker of an icon.
    ToggleIcon(usize),
    Page(usize),
    /// The file dialog, for an icon's file.
    Browse(usize),
}

const ICON_COLUMNS: [Column; 5] = [
    Column::fixed("Icon", 48.0),
    Column::flex("Name", 130.0),
    Column::flex("Kind", 150.0),
    Column::flex("Glyph's code or file", 200.0),
    Column::actions(FOUR_ICON_BUTTONS),
];

const COLOR_COLUMNS: [Column; 4] = [
    Column::fixed("Light", 64.0),
    Column::fixed("Dark", 64.0),
    Column::flex("Name", 180.0),
    Column::actions(THREE_ICON_BUTTONS),
];

const KINDS: [(IconKind, &str); 2] = [(IconKind::Glyph, "Glyph"), (IconKind::File, "File")];

/// What the screen reads besides the settings.
pub struct CatalogContext<'a> {
    pub problems: &'a crate::problems::Problems,
    pub folders: &'a Folders,
    pub typing: &'a Typing,
    pub ui: &'a CatalogUi,
    pub pictures: Pictures<'a>,
}

pub fn catalog_view(
    draft: &Draft,
    with: CatalogContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let body = Stack::vertical(space::XL)
        .child(
            "icons",
            section("Icons", icons(draft, &with, viewport, context)),
        )
        .child(
            "colors",
            section("Colours", colors(draft, &with, viewport, context)),
        );
    page(
        crate::screens::title(Screen::Catalog),
        crate::screens::lede(Screen::Catalog),
        body,
    )
}

/// Where `name` is used, as a caption line; `None` when nowhere.
fn uses_line(uses: &[String]) -> View {
    let text = match uses.len() {
        0 => "Not used.".to_owned(),
        1 => format!("Used by {}.", uses[0]),
        n => format!("Used by {n}: {}.", uses.join(", ")),
    };
    text::caption(text).opacity(emphasis::SUBTLE).into()
}

/// The names used that no entry has, as a warning above a table.
fn unknown_names(unknown: &[(String, Vec<String>)], what: &str) -> Option<View> {
    if unknown.is_empty() {
        return None;
    }
    let lines: Vec<String> = unknown
        .iter()
        .map(|(name, uses)| format!("⚠ \"{name}\": {}", uses.join(", ")))
        .collect();
    Some(note(format!(
        "Used, but no {what} has that name: y-plore draws these without one. Give an entry the name, or choose \
         another where it is used.\n{}",
        lines.join("\n")
    )))
}

/// The lines under an entry: what y-plore would say, then where it is used.
fn detail(problems: Vec<String>, uses: &[String], editor: Option<View>) -> View {
    let mut lines = Stack::vertical(space::XS);
    for (at, problem) in problems.into_iter().enumerate() {
        lines = lines.child(format!("problem-{at}"), text::caption(problem));
    }
    lines
        .child("uses", uses_line(uses))
        .maybe("editor", editor)
        .into()
}

/// Whether an entry before `index` has `name` (case does not count).
fn taken_before<'a>(names: impl Iterator<Item = &'a str>, index: usize, name: &str) -> bool {
    names.take(index).any(|n| n.eq_ignore_ascii_case(name))
}

fn row_actions(
    index: usize,
    count: usize,
    choose: Option<(Symbol, &str, bool)>,
    context: &ViewContext<ConfigApp>,
    make: fn(usize, Option<bool>) -> Msg,
) -> View {
    let mut actions = Stack::horizontal(space::XS);
    if let Some((symbol, tooltip, open)) = choose {
        let toggle: View = Button::new()
            .style(if open {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Subtle
            })
            .min_width(0.0)
            .vertical_alignment(VerticalAlignment::Center)
            .on_click(context.callback(move |()| Msg::Catalog(CatalogMsg::ToggleIcon(index))))
            .content(SymbolIcon::new().symbol(symbol))
            .tooltip(tooltip);
        actions = actions.child("choose", toggle);
    }
    actions
        .child(
            "up",
            arrow_button(
                true,
                "Move up: the pickers show the entries in this order",
                index > 0,
                context.callback(move |()| make(index, Some(false))),
            ),
        )
        .child(
            "down",
            arrow_button(
                false,
                "Move down",
                index + 1 < count,
                context.callback(move |()| make(index, Some(true))),
            ),
        )
        .child(
            "remove",
            icon_button(
                Symbol::Delete,
                "Remove (Undo gives it back)",
                context.callback(move |()| make(index, None)),
            ),
        )
        .into()
}

// ---------------------------------------------------------------- Icons

fn icons(
    draft: &Draft,
    with: &CatalogContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let catalog = &draft.settings.catalog;
    let count = catalog.icons.len();
    let names = || catalog.icons.iter().map(|icon| &*icon.name);
    let table_viewport = viewport.inset(CARD_INSET);
    let table = Table::new(&ICON_COLUMNS);
    let detail_viewport = table.detail_viewport(table_viewport);
    let rows: Vec<Row> = catalog
        .icons
        .iter()
        .enumerate()
        .map(|(index, icon)| {
            let kind = IconKind::of(&icon.source);
            let open = with.ui.icon.filter(|edit| edit.index == index);
            let name_text = shown(
                with.typing,
                TextField::IconName(index),
                icon.name.to_string(),
            );
            let name: View = text_box(
                name_text,
                "star",
                context.callback(move |text: String| Msg::Edit(Edit::IconName(index, text))),
            )
            .into();
            let kinds: Vec<Choice<'_>> =
                KINDS.iter().map(|(_, label)| Choice::new(label)).collect();
            let kind_choice = segmented(
                &kinds,
                KINDS.iter().position(|(k, _)| *k == kind),
                context.callback(move |at: usize| match KINDS.get(at) {
                    Some((kind, _)) => Msg::Edit(Edit::IconKind(index, *kind)),
                    None => Msg::Ignored,
                }),
            );
            let (value, typed_code): (View, Option<String>) = match &icon.source {
                Source::Glyph(glyph) => {
                    let text = shown(with.typing, TextField::IconCode(index), glyph_code(*glyph));
                    let view = text_box(
                        text.clone(),
                        "E734",
                        context
                            .callback(move |text: String| Msg::Edit(Edit::IconCode(index, text))),
                    )
                    .into();
                    (view, Some(text))
                }
                Source::File { path, .. } => {
                    let text = shown(with.typing, TextField::IconFile(index), path.clone());
                    let view = text_box(
                        text,
                        r"%SystemRoot%\System32\imageres.dll",
                        context
                            .callback(move |text: String| Msg::Edit(Edit::IconFile(index, text))),
                    )
                    .into();
                    (view, None)
                }
            };
            let choose = match kind {
                IconKind::Glyph => (Symbol::Emoji2, "Choose the glyph", open.is_some()),
                IconKind::File => (
                    Symbol::OpenFile,
                    "Choose the file and its icon",
                    open.is_some(),
                ),
            };
            let actions = row_actions(index, count, Some(choose), context, |index, step| {
                Msg::Edit(match step {
                    Some(down) => Edit::MoveIcon(index, down),
                    None => Edit::RemoveIcon(index),
                })
            });

            let mut problems = Vec::new();
            let icon_name = &*icon.name;
            if let Some(why) = name_problem(
                List::Icons,
                icon_name,
                taken_before(names(), index, icon_name),
            ) {
                problems.push(format!("⚠ This icon {why}."));
            }
            if let Some(code) = typed_code.filter(|code| glyph_of(code.trim()).is_none()) {
                problems.push(format!(
                    "⚠ \"{code}\" is not a glyph's code, as E734: the glyph shown is kept."
                ));
            }
            if let Source::File { path, index: at } = &icon.source {
                let file_icon = FileIcon {
                    path: resolve(path, with.pictures.base),
                    index: *at,
                };
                if path.trim().is_empty() {
                    problems.push("⚠ No file yet: y-plore leaves this icon out.".to_owned());
                } else if with.pictures.icons.is_missing(&file_icon) {
                    problems.push(format!(
                        "⚠ No icon could be read from {} (icon {at}).",
                        file_icon.path.display()
                    ));
                }
            }
            let uses = draft.uses_of_icon(icon_name, with.folders);
            let editor =
                open.map(|edit| icon_editor(icon, index, edit, with, detail_viewport, context));
            Row::new(
                format!("icon-{index}"),
                vec![
                    icon_picture(&icon.source, with.pictures, PICTURE),
                    name,
                    kind_choice,
                    value,
                    actions,
                ],
            )
            .detail(Some(detail(
                with.problems
                    .or_line(problems, crate::problems::Line::Icon(index)),
                &uses,
                editor,
            )))
        })
        .collect();

    let unknown = unknown_names(&draft.unknown_icons(with.folders), "icon");
    let buttons = Stack::horizontal(space::S)
        .child(
            "add",
            add_button(
                "Add an icon",
                context.callback(|()| Msg::Edit(Edit::AddIcon)),
            ),
        )
        .child(
            "reset",
            button(
                "Put back the 25 icons",
                false,
                true,
                context.callback(|()| Msg::Edit(Edit::ResetIcons)),
            ),
        );
    card().content(
        Stack::vertical(space::M)
            .child(
                "about",
                text::caption(
                    "What a folder, a file type, the start page or a git state can be given, by name. Renaming \
                     or removing one leaves its uses naming one that is not there: they are listed above the \
                     table.",
                ),
            )
            .maybe("unknown", unknown)
            .child(
                "table",
                table
                    .empty_message("No icon: the pickers offer none. Put back the 25 to start again.")
                    .rows(rows)
                    .build(table_viewport),
            )
            .child("buttons", buttons),
    ).into()
}

/// Under an icon: the glyph grid, or the file's sources and icons.
fn icon_editor(
    icon: &y_plore::look::IconDef,
    index: usize,
    edit: IconEdit,
    with: &CatalogContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let close = context.callback(move |()| Msg::Catalog(CatalogMsg::ToggleIcon(index)));
    let inner = viewport.inset(CARD_INSET);
    let body: View = match &icon.source {
        Source::Glyph(glyph) => glyph_grid(
            icon_font_glyphs(),
            Some(*glyph),
            edit.page,
            inner,
            GlyphGridEvents {
                on_pick: context
                    .callback(move |glyph: char| Msg::Edit(Edit::IconGlyph(index, glyph))),
                on_page: context.callback(|page: usize| Msg::Catalog(CatalogMsg::Page(page))),
            },
        ),
        Source::File {
            path,
            index: chosen,
        } => file_editor(path, *chosen, index, edit.page, with, inner, context),
    };
    panel(
        format!("Choose the icon {}", icon.name),
        Some(button("Done", true, true, close)),
        body,
    )
}

fn file_editor(
    written: &str,
    chosen: i32,
    index: usize,
    page: usize,
    with: &CatalogContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let mut sources = Stack::horizontal(space::S).child(
        "browse",
        button(
            "Browse…",
            false,
            true,
            context.callback(move |()| Msg::Catalog(CatalogMsg::Browse(index))),
        ),
    );
    for (label, path) in SYSTEM_FILES {
        sources = sources.child(
            label,
            button(
                label,
                written.eq_ignore_ascii_case(path),
                true,
                context.callback(move |()| Msg::Edit(Edit::IconFile(index, path.to_owned()))),
            ),
        );
    }
    let path = resolve(written, with.pictures.base);
    let icons: View = if written.trim().is_empty() {
        text::caption("Choose a file: an icon (.ico), a program or a library holding icons.").into()
    } else {
        match with.pictures.icons.count(&path) {
            None => text::caption("Reading the file…").into(),
            Some(0) => text::caption(format!("{} holds no icon.", path.display())).into(),
            Some(count) => {
                let count = count as usize;
                let pages = count.div_ceil(FILE_PAGE).max(1);
                let page = page.min(pages - 1);
                let shown = page * FILE_PAGE..((page + 1) * FILE_PAGE).min(count);
                let grid = AutoGrid::new(size::ICON_CHOICE)
                    .max_columns(20)
                    .gap(space::XS, space::XS)
                    .keep_columns()
                    .items(shown.map(|at| {
                        let file_icon = FileIcon {
                            path: path.clone(),
                            index: at as i32,
                        };
                        let picture = picture_or(
                            with.pictures.icons.image(&file_icon, 32.0),
                            Symbol::Pictures,
                            32.0,
                        );
                        let view: View =
                            Button::new()
                                .style(if at as i32 == chosen {
                                    ButtonStyle::Accent
                                } else {
                                    ButtonStyle::Default
                                })
                                .min_width(0.0)
                                .horizontal_alignment(HorizontalAlignment::Stretch)
                                .on_click(context.callback(move |()| {
                                    Msg::Edit(Edit::IconIndex(index, at as i32))
                                }))
                                .content(picture)
                                .tooltip(format!("Icon {at}"));
                        (at, view)
                    }))
                    .build(viewport);
                let pager = Stack::horizontal(space::S)
                    .child(
                        "back",
                        arrow_button(
                            true,
                            "Previous page",
                            page > 0,
                            context.callback(move |()| {
                                Msg::Catalog(CatalogMsg::Page(page.saturating_sub(1)))
                            }),
                        ),
                    )
                    .child(
                        "where",
                        text::caption(format!("Page {} of {pages} · {count} icons", page + 1))
                            .vertical_alignment(VerticalAlignment::Center),
                    )
                    .child(
                        "next",
                        arrow_button(
                            false,
                            "Next page",
                            page + 1 < pages,
                            context.callback(move |()| Msg::Catalog(CatalogMsg::Page(page + 1))),
                        ),
                    );
                Stack::vertical(space::S)
                    .child("grid", grid)
                    .child("pager", pager)
                    .into()
            }
        }
    };
    Stack::vertical(space::M)
        .child("sources", sources)
        .child(
            "about",
            text::caption(format!(
                "Icon {chosen} of the file. A path may hold %VARIABLES%; a relative one starts at the folder of \
                 y-plore.xml."
            )),
        )
        .child("icons", icons)
        .into()
}

// ---------------------------------------------------------------- Colours

fn colors(
    draft: &Draft,
    with: &CatalogContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let catalog = &draft.settings.catalog;
    let count = catalog.colors.len();
    let names = || catalog.colors.iter().map(|color| &*color.name);
    let rows: Vec<Row> = catalog
        .colors
        .iter()
        .enumerate()
        .map(|(index, color)| {
            let open = with.ui.color.as_ref().filter(|edit| edit.index == index);
            let swatch_button = |shade: Shade, dark: bool| -> View {
                let is_open = open.is_some_and(|edit| edit.shade == shade);
                Button::new()
                    .style(if is_open {
                        ButtonStyle::Accent
                    } else {
                        ButtonStyle::Default
                    })
                    .min_width(0.0)
                    .on_click(
                        context
                            .callback(move |()| Msg::Catalog(CatalogMsg::OpenColor(index, shade))),
                    )
                    .content(swatch(color, dark, PICTURE))
                    .tooltip(format!(
                        "{} theme: #{:06X}. Click to change it.",
                        if dark { "Dark" } else { "Light" },
                        color.rgb(dark)
                    ))
            };
            let name_text = shown(
                with.typing,
                TextField::ColorName(index),
                color.name.to_string(),
            );
            let name: View = text_box(
                name_text,
                "amber",
                context.callback(move |text: String| Msg::Edit(Edit::ColorName(index, text))),
            )
            .into();
            let actions = row_actions(index, count, None, context, |index, step| {
                Msg::Edit(match step {
                    Some(down) => Edit::MoveColor(index, down),
                    None => Edit::RemoveColor(index),
                })
            });
            let mut problems = Vec::new();
            let name_now = &*color.name;
            if let Some(why) = name_problem(
                List::Colors,
                name_now,
                taken_before(names(), index, name_now),
            ) {
                problems.push(format!("⚠ This colour {why}."));
            }
            let uses = draft.uses_of_color(name_now, with.folders);
            let editor = open.map(|edit| color_editor(color, edit, context));
            Row::new(
                format!("color-{index}"),
                vec![
                    swatch_button(Shade::Light, false),
                    swatch_button(Shade::Dark, true),
                    name,
                    actions,
                ],
            )
            .detail(Some(detail(
                with.problems
                    .or_line(problems, crate::problems::Line::Color(index)),
                &uses,
                editor,
            )))
        })
        .collect();

    let unknown = unknown_names(&draft.unknown_colors(with.folders), "colour");
    let buttons = Stack::horizontal(space::S)
        .child(
            "add",
            add_button(
                "Add a colour",
                context.callback(|()| Msg::Edit(Edit::AddColor)),
            ),
        )
        .child(
            "reset",
            button(
                "Put back the 8 colours",
                false,
                true,
                context.callback(|()| Msg::Edit(Edit::ResetColors)),
            ),
        );
    card().content(
        Stack::vertical(space::M)
            .child(
                "about",
                text::caption(
                    "What a glyph can be drawn in, by name: one value for the light theme, one for the dark. \
                     Click a swatch to change it.",
                ),
            )
            .maybe("unknown", unknown)
            .child(
                "table",
                Table::new(&COLOR_COLUMNS)
                    .empty_message("No colour: the pickers offer none. Put back the 8 to start again.")
                    .rows(rows)
                    .build(viewport.inset(CARD_INSET)),
            )
            .child("buttons", buttons),
    ).into()
}

/// The picker of one value of a colour. It changes the colour as it moves;
/// Cancel puts back the colour as it was when it opened.
fn color_editor(color: &ColorDef, edit: &ColorEdit, context: &ViewContext<ConfigApp>) -> View {
    let (index, shade) = (edit.index, edit.shade);
    let rgb = color.rgb(shade == Shade::Dark);
    let picker: View = ColorPicker::new()
        .color(Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
        // y-plore draws a glyph's colour opaque.
        .is_alpha_enabled(false)
        .on_color_changed(context.callback(move |picked: Color| {
            let rgb = ((picked.r as u32) << 16) | ((picked.g as u32) << 8) | picked.b as u32;
            Msg::Edit(Edit::ColorRgb(index, shade, rgb))
        }))
        .into();
    let both = button(
        "Use for both themes",
        false,
        color.light != color.dark,
        context.callback(move |()| Msg::Edit(Edit::ColorRgb(index, Shade::Both, rgb))),
    );
    let title = format!(
        "{}: {} theme",
        color.name,
        if shade == Shade::Dark {
            "dark"
        } else {
            "light"
        }
    );
    editor(
        title,
        Stack::vertical(space::M)
            .child("picker", picker)
            .child("both", both),
        context.callback(|()| Msg::Catalog(CatalogMsg::CloseColor { revert: true })),
        context.callback(|()| Msg::Catalog(CatalogMsg::CloseColor { revert: false })),
    )
}
