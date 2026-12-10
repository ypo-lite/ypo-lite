//! The Git screen (plan, Phase 7): the attributes of `<git>` and its seven
//! `<state>`s. Which folders git may run in is not here: that is Git trust,
//! in `y-plore-folders.xml` (D8).
//!
//! Three sections: *Running* (on or off, the program, the engine, the time
//! limit, ignored files), *Where it shows* (the panel, the list's column,
//! badges and deleted rows), and *States*: a row per state in the order of
//! urgency (↑ ↓ reorder it, `priority`), each with its shape, or an icon of
//! the catalog, its colour, and whether the list marks it.
//!
//! No preview of a badge yet: the shapes are y-plore's own painting (Phase 10
//! would bring its painter here).

use std::path::Path;

use windows_reactor::*;
use y_plore::ipc::Screen;
use y_plore::settings::Settings;
use y_plore::settings::edit::{GIT_TIMEOUT, SHAPE_WORDS, is_full_path};
use y_plore::settings::git::GitView;
use y_plore::vcs::badge::{BadgeLook, DeletedFade, Edge, FolderBadge};
use y_plore::vcs::git::EngineChoice;
use y_plore::vcs::marks::{Shape, mark};
use y_plore::vcs::status::State;
use y_plore::vcs::style::Symbol;

use crate::edit::{Edit, TextField, Typing, shown};
use crate::pickers::{
    Pick, Pictures, color_choices, color_field_button, icon_choices, icon_field_button,
};
use crate::simple::{choice, switch_setting};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// What the screen reads besides the settings.
pub struct GitContext<'a> {
    pub problems: &'a crate::problems::Problems,
    pub typing: &'a Typing,
    pub picking: Option<Pick>,
    pub pictures: Pictures<'a>,
}

const ENGINES: &[(EngineChoice, &str)] = &[
    (EngineChoice::Auto, "Auto"),
    (EngineChoice::Git, "git"),
    (EngineChoice::Libgit2, "libgit2"),
];

const VIEWS: &[(GitView, &str)] = &[
    (GitView::Both, "Both"),
    (GitView::List, "The file list"),
    (GitView::Panel, "The panel"),
];

const TEXTS: &[(bool, &str)] = &[(false, "Symbols"), (true, "Words")];

const FADES: &[(DeletedFade, &str)] = &[
    (DeletedFade::Windows, "As a cut file"),
    (DeletedFade::Own, "y-plore's"),
    (DeletedFade::None, "None"),
];

const EDGES: &[(Edge, &str)] = &[
    (Edge::Window, "Ring"),
    (Edge::White, "White"),
    (Edge::Black, "Black"),
    (Edge::Disc, "Disc"),
    (Edge::None, "None"),
];

const FOLDER_BADGES: &[(FolderBadge, &str)] = &[
    (FolderBadge::Smaller, "Smaller"),
    (FolderBadge::Same, "The same"),
    (FolderBadge::Hollow, "Hollow"),
];

/// State, shape, icon, colour, shown, then ↑ ↓.
const STATE_COLUMNS: [Column; 6] = [
    Column::flex("State", 90.0),
    Column::flex("Shape", 130.0),
    Column::flex("Icon", 140.0),
    Column::flex("Colour", 130.0),
    Column::fixed("Marked", 56.0),
    Column::actions(TWO_ICON_BUTTONS),
];

/// A state as the screen names it.
pub fn state_title(state: State) -> &'static str {
    match state {
        State::Conflict => "Conflict",
        State::Deleted => "Deleted",
        State::Modified => "Modified",
        State::Renamed => "Renamed",
        State::Staged => "Staged",
        State::Untracked => "Untracked",
        State::Ignored => "Ignored",
    }
}

/// The shapes, with their words, in the file's order.
fn shapes() -> impl Iterator<Item = (Shape, &'static str)> {
    SHAPE_WORDS
        .iter()
        .filter_map(|word| Shape::parse(word).map(|shape| (shape, *word)))
}

/// A shape's word (`dot`).
fn shape_word(shape: Shape) -> &'static str {
    shapes()
        .find(|(s, _)| *s == shape)
        .map_or("", |(_, word)| word)
}

/// What a symbol is called in a list of choices.
fn symbol_word(symbol: &Symbol) -> String {
    match symbol {
        Symbol::Shape(shape) => shape_word(*shape).to_owned(),
        Symbol::Nothing => "nothing".to_owned(),
        Symbol::Icon(name) => format!("the icon {name}"),
    }
}

/// A combo of symbols: `first` (meaning `None`), the ten shapes, *Nothing*.
fn symbol_combo(
    first: String,
    current: Option<&Symbol>,
    context: &ViewContext<ConfigApp>,
    make: impl Fn(Option<Symbol>) -> Edit + 'static,
) -> ComboBox {
    let mut options: Vec<Option<Symbol>> = vec![None];
    options.extend(shapes().map(|(shape, _)| Some(Symbol::Shape(shape))));
    options.push(Some(Symbol::Nothing));
    let labels: Vec<String> = options
        .iter()
        .map(|option| match option {
            None => first.clone(),
            Some(Symbol::Nothing) => "Nothing".to_owned(),
            Some(symbol) => symbol_word(symbol),
        })
        .collect();
    // An icon is none of these: the combo shows nothing chosen.
    let chosen = options.iter().position(|option| option.as_ref() == current);
    combo(
        labels,
        chosen,
        context.callback(move |index: Option<usize>| {
            match index.and_then(|index| options.get(index)) {
                Some(option) => Msg::Edit(make(option.clone())),
                None => Msg::Ignored,
            }
        }),
    )
}

/// What is wrong with `program`, if anything.
pub fn program_problem(program: &str) -> Option<&'static str> {
    if program.is_empty() {
        None
    } else if !is_full_path(program) {
        Some(
            "⚠ Not a full path: y-plore runs no git until it is one, as C:\\Program Files\\Git\\cmd\\git.exe.",
        )
    } else if !program.starts_with(r"\\") && !Path::new(program).is_file() {
        // A share is not looked at: it could hang the window.
        Some("⚠ There is no such file.")
    } else {
        None
    }
}

pub fn git_view(
    settings: &Settings,
    with: GitContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let git = &settings.git;
    let body = Stack::vertical(space::XL)
        .child(
            "trust",
            note(
                "Git runs in no folder until Git trust says it may: y-plore asks when you press Ctrl+G in a \
                 repository, because reading a status can run programs that a repository's own configuration \
                 names.",
            ),
        )
        .child("running", section("Running", running(git, &with, viewport, context)))
        .child("shows", section("Where it shows", shows(git, viewport, context)))
        .child("states", section("States", states(settings, &with, viewport, context)));
    page(
        crate::screens::title(Screen::Git),
        crate::screens::lede(Screen::Git),
        body,
    )
}

fn running(
    git: &y_plore::settings::GitSettings,
    with: &GitContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let typed = shown(with.typing, TextField::GitProgram, git.program.clone());
    let program_box: View = text_box(
        typed,
        "The one of the PATH",
        context.callback(|text: String| Msg::Edit(Edit::GitProgram(text))),
    )
    .into();
    let browse = button(
        "Browse…",
        false,
        true,
        context.callback(|()| Msg::BrowseGit),
    );
    let program_row: View = Grid::new()
        .columns([GridLength::STAR, GridLength::Auto])
        .column_spacing(space::S)
        .keyed_children(ypo_ui::layout::keyed_views([
            ("box", cell(program_box, 0, 0)),
            ("browse", cell(browse, 0, 1)),
        ]))
        .into();
    let program = card().content(
        Stack::vertical(space::M)
            .child(
                "words",
                Stack::vertical(space::XXS)
                    .child("title", text::body("The git program"))
                    .child(
                        "description",
                        text::caption(
                            "The full path of git.exe, when it is not the one of the PATH. Git 2.38 or later.",
                        ),
                    ),
            )
            .child("row", program_row)
            .maybe(
                "problem",
                program_problem(&git.program).map(|problem| text::caption(problem).into()),
            ),
    );
    let timeout = setting_wide(
        "Time limit",
        "Seconds git may take before it is ended.",
        range_input(
            git.timeout as f64,
            *GIT_TIMEOUT.start() as f64,
            *GIT_TIMEOUT.end() as f64,
            1.0,
            context.callback(|value: f64| Msg::Edit(Edit::GitTimeout(crate::edit::whole(value)))),
            context.callback(|value: Option<f64>| match value {
                Some(value) => Msg::Edit(Edit::GitTimeout(crate::edit::whole(value))),
                None => Msg::Ignored,
            }),
        ),
    );
    Stack::vertical(space::S)
        .child(
            "enabled",
            switch_setting(
                "Git",
                "Off: nothing of git is done, anywhere.",
                git.enabled,
                viewport,
                context,
                Edit::GitEnabled,
            ),
        )
        .child("program", program)
        .child(
            "engine",
            setting(
                "What reads a status",
                "Auto: git when it is found, else libgit2. libgit2 is only in a y-plore built with it; it runs \
                 no program, and does not do all git does (Git LFS files may look modified).",
                choice(context, ENGINES, git.engine, Edit::GitEngine),
                viewport,
            ),
        )
        .child("timeout", timeout)
        .child(
            "ignored",
            switch_setting(
                "Ignored files",
                "Asked for and marked. It makes a status slower in a large repository.",
                git.ignored,
                viewport,
                context,
                Edit::GitIgnored,
            ),
        )
        .into()
}

fn shows(
    git: &y_plore::settings::GitSettings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let style = &git.style;
    let badges_on = git.overlay;
    let badge_size = setting_wide(
        "Badge size",
        "On a 16 px icon; it grows with the icons on a scaled display.",
        range_input(
            git.badge.size as f64,
            *BadgeLook::SIZES.start() as f64,
            *BadgeLook::SIZES.end() as f64,
            1.0,
            context.callback(|value: f64| Msg::Edit(Edit::BadgeSize(crate::edit::whole(value)))),
            context.callback(|value: Option<f64>| match value {
                Some(value) => Msg::Edit(Edit::BadgeSize(crate::edit::whole(value))),
                None => Msg::Ignored,
            }),
        ),
    );
    let mut list = Stack::vertical(space::S)
        .child(
            "view",
            setting(
                "Where git shows",
                "The file list (its column and badges), the panel (Ctrl+Shift+G: the changes of the whole \
                 repository), or both.",
                choice(context, VIEWS, git.view, Edit::GitView),
                viewport,
            ),
        )
        .child(
            "column",
            switch_setting(
                "Status column",
                "A column in the details layout.",
                style.column,
                viewport,
                context,
                Edit::GitColumn,
            ),
        )
        .child(
            "words",
            setting(
                "In the column",
                "The states' symbols, or their names.",
                choice(context, TEXTS, style.words, Edit::GitWords),
                viewport,
            ),
        )
        .child(
            "name-color",
            switch_setting(
                "Names in their state's colour",
                "A changed file's name takes the colour of its state.",
                style.name_color,
                viewport,
                context,
                Edit::GitNameColor,
            ),
        )
        .child(
            "folders",
            switch_setting(
                "Folders show what changed under them",
                "Off: a folder shows only what is its own, as a new untracked folder.",
                style.folders,
                viewport,
                context,
                Edit::GitFolders,
            ),
        )
        .child(
            "deleted",
            switch_setting(
                "Rows for deleted files",
                "Dimmed and struck through. They are not on disk: only their path can be copied.",
                git.show_deleted,
                viewport,
                context,
                Edit::GitShowDeleted,
            ),
        );
    if git.show_deleted {
        list = list.child(
            "fade",
            setting(
                "A deleted row's icon",
                "Faded as Windows fades a cut file, y-plore's own fading, or as it is.",
                choice(context, FADES, git.deleted_fade, Edit::GitDeletedFade),
                viewport,
            ),
        );
    }
    list = list.child(
        "overlay",
        switch_setting(
            "Badges on the icons",
            "On a changed file or folder, for its most urgent state.",
            git.overlay,
            viewport,
            context,
            Edit::GitOverlay,
        ),
    );
    if badges_on {
        list = list
            .child("size", badge_size)
            .child(
                "edge",
                setting(
                    "Around the badge",
                    "A ring in the list's background colour, a white or black ring, a white disc, or nothing.",
                    choice(context, EDGES, git.badge.edge, Edit::BadgeEdge),
                    viewport,
                ),
            )
            .child(
                "folder-badge",
                setting(
                    "A folder's badge",
                    "Smaller than a file's, the same, or its outline only.",
                    choice(context, FOLDER_BADGES, git.badge.folder, Edit::FolderBadge),
                    viewport,
                ),
            );
    }
    list.into()
}

fn states(
    settings: &Settings,
    with: &GitContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let style = &settings.git.style;
    let order = style.order.order();
    let count = order.len();
    let table_viewport = viewport.inset(CARD_INSET);
    let detail_viewport = Table::new(&STATE_COLUMNS).detail_viewport(table_viewport);
    let rows: Vec<Row> = order
        .iter()
        .enumerate()
        .map(|(at, &state)| {
            let own = style.of(state);
            let (default_shape, default_color) = mark(state);
            let shared = style
                .shape
                .as_ref()
                .map_or_else(|| shape_word(default_shape).to_owned(), symbol_word);
            let symbol = own.symbol.as_ref();
            let shape = symbol_combo(
                format!("As all: {shared}"),
                symbol,
                context,
                move |symbol| Edit::StateSymbol(state, symbol),
            );
            let icon_name = match symbol {
                Some(Symbol::Icon(name)) => Some(name.as_str()),
                _ => None,
            };
            let (icon_pick, color_pick) = (Pick::StateIcon(state), Pick::StateColor(state));
            let icon = icon_field_button(
                settings,
                icon_name,
                "None: the shape",
                icon_pick,
                with.picking == Some(icon_pick),
                true,
                with.pictures,
                context,
            );
            let none_color = match default_color {
                Some(name) => format!("Default: {name}"),
                None => "Default: grey".to_owned(),
            };
            let color = color_field_button(
                settings,
                own.color.as_deref(),
                &none_color,
                color_pick,
                with.picking == Some(color_pick),
                true,
                with.pictures,
                context,
            );
            let show = switch(
                !own.hidden,
                context.callback(move |on: bool| Msg::Edit(Edit::StateShow(state, on))),
            );
            let moves = Stack::horizontal(space::XS)
                .child(
                    "up",
                    arrow_button(
                        true,
                        "More urgent: where only one state can show, the higher wins",
                        at > 0,
                        context.callback(move |()| Msg::Edit(Edit::MovePriority(state, false))),
                    ),
                )
                .child(
                    "down",
                    arrow_button(
                        false,
                        "Less urgent",
                        at + 1 < count,
                        context.callback(move |()| Msg::Edit(Edit::MovePriority(state, true))),
                    ),
                )
                .into();
            let picker = match with.picking {
                Some(pick) if pick == icon_pick => Some(icon_choices(
                    settings,
                    icon_name,
                    "None: the shape",
                    with.pictures,
                    detail_viewport,
                    context,
                    move |icon| Msg::Picked(Edit::StateIcon(state, icon)),
                )),
                Some(pick) if pick == color_pick => Some(color_choices(
                    settings,
                    own.color.as_deref(),
                    &none_color,
                    with.pictures,
                    detail_viewport,
                    context,
                    move |color| Msg::Picked(Edit::StateColor(state, color)),
                )),
                _ => None,
            };
            Row::new(
                state_title(state),
                vec![
                    text::body(state_title(state)).into(),
                    shape.into(),
                    icon,
                    color,
                    show,
                    moves,
                ],
            )
            .detail({
                let said = with.problems.on_line(crate::problems::Line::State(state));
                (!said.is_empty() || picker.is_some()).then(|| {
                    Stack::vertical(space::XS)
                        .children(
                            said.into_iter()
                                .enumerate()
                                .map(|(at, problem)| (at.to_string(), text::caption(problem))),
                        )
                        .maybe("picker", picker)
                        .into()
                })
            })
        })
        .collect();

    let shared = setting(
        "One shape for every state",
        "So that colour alone tells them apart. A state's own shape or icon wins.",
        symbol_combo(
            "Each state's own".to_owned(),
            style.shape.as_ref(),
            context,
            Edit::GitShape,
        ),
        viewport,
    );
    let table = card().content(
        Stack::vertical(space::M)
            .child(
                "about",
                text::caption(
                    "In the order of urgency: where only one state can show (a badge, a folder), the higher \
                     wins. An icon wins over the shape: a glyph takes the state's colour, a file's icon shows \
                     as it is. Unmarked: the list marks nothing for it; the panel and the status bar still count \
                     it.",
                ),
            )
            .child(
                "table",
                Table::new(&STATE_COLUMNS).rows(rows).build(table_viewport),
            ),
    );
    Stack::vertical(space::S)
        .child("shared", shared)
        .child("table", table)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_has_its_word_and_a_program_is_judged() {
        assert_eq!(shapes().count(), SHAPE_WORDS.len());
        assert_eq!(shape_word(Shape::Diamond), "diamond");
        assert_eq!(program_problem(""), None);
        assert!(program_problem("git.exe").is_some_and(|p| p.contains("full path")));
        assert!(program_problem(r"C:\no\such\git.exe").is_some_and(|p| p.contains("no such")));
        assert_eq!(
            program_problem(r"\\server\tools\git.exe"),
            None,
            "not looked at"
        );
    }
}
