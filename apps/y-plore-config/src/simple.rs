//! The three small screens of Phase 4: General, Tabs, and Sidebar and
//! navigation, and the helpers the other screens share (a choice, a switch,
//! the catalog's colour names). Each screen is a function of the settings and a `Viewport`;
//! every control reports an [`Edit`], which `ConfigApp::update` applies. The
//! ranges are the reader's (`y_plore::settings::edit`).

use std::path::Path;
use std::sync::Arc;

use windows_reactor::*;
use y_plore::look::ListIcons;
use y_plore::settings::edit::{QUICK_JUMP_MAX, RECENT_KEEP, TREE_MAX_FOLDERS};
use y_plore::settings::{
    CloseButton, InstanceOpen, NewTab, PINNED_PIXELS, PINNED_SHARE, PinnedMark, PinnedShow,
    PinnedWidth, Restore, Settings,
};
use y_plore::tree::Reveal;

use crate::edit::{Edit, IconsOf, JumpSource, NewTabKind, Whole, whole};
use crate::pickers::{
    Pick, Pictures, color_choices, color_field_button, icon_choices, icon_field_button,
};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// The narrowest a field of the start page's card is usable at.
pub(crate) const FIELD_MIN: f64 = 170.0;
/// The narrowest a source chip of quick jump is usable at.
const CHIP_MIN: f64 = 110.0;

/// A control that reports a float: its whole number, as an edit.
fn number<T: Whole>(
    context: &ViewContext<ConfigApp>,
    make: fn(T) -> Edit,
) -> (Callback<f64>, Callback<Option<f64>>) {
    (
        context.callback(move |value: f64| Msg::Edit(make(whole(value)))),
        context.callback(move |value: Option<f64>| match value {
            Some(value) => Msg::Edit(make(whole(value))),
            None => Msg::Ignored,
        }),
    )
}

/// A bounded number as a slider and a box, in a wide setting card.
pub(crate) fn number_setting<T: Whole>(
    title: &str,
    description: &str,
    value: T,
    range: &std::ops::RangeInclusive<T>,
    step: f64,
    context: &ViewContext<ConfigApp>,
    make: fn(T) -> Edit,
) -> View {
    let (slide, type_in) = number(context, make);
    setting_wide(
        title,
        description,
        range_input(
            value.to_f64(),
            range.start().to_f64(),
            range.end().to_f64(),
            step,
            slide,
            type_in,
        ),
    )
}

/// The number of the pinned width, in the unit chosen above it.
fn pinned_width(width: PinnedWidth, context: &ViewContext<ConfigApp>) -> View {
    let (title, description, value, range) = match width {
        PinnedWidth::Share(percent) => (
            "Pinned width, percent",
            "Of another tab's width.",
            percent,
            &PINNED_SHARE,
        ),
        PinnedWidth::Pixels(pixels) => (
            "Pinned width, pixels",
            "At 100 % scaling.",
            pixels,
            &PINNED_PIXELS,
        ),
    };
    number_setting(
        title,
        description,
        usize::from(value),
        range,
        5.0,
        context,
        Edit::PinnedWidth,
    )
}

/// A row of exclusive choices over `options`: the chosen one as an edit.
pub(crate) fn choice<T: Copy + PartialEq + 'static>(
    context: &ViewContext<ConfigApp>,
    options: &'static [(T, &'static str)],
    current: T,
    make: impl Fn(T) -> Edit + 'static,
) -> View {
    let choices: Vec<Choice<'_>> = options
        .iter()
        .map(|(_, label)| Choice::new(label))
        .collect();
    segmented(
        &choices,
        options.iter().position(|(option, _)| *option == current),
        context.callback(move |index: usize| match options.get(index) {
            Some((value, _)) => Msg::Edit(make(*value)),
            None => Msg::Ignored,
        }),
    )
}

/// A yes/no setting.
pub(crate) fn switch_setting(
    title: &str,
    description: &str,
    on: bool,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
    make: fn(bool) -> Edit,
) -> View {
    setting(
        title,
        description,
        switch(on, context.callback(move |on: bool| Msg::Edit(make(on)))),
        viewport,
    )
}

pub(crate) const ICONS: &[(ListIcons, &str)] = &[
    (ListIcons::Windows, "Windows icons"),
    (ListIcons::Glyphs, "Glyphs"),
];

/// *Windows icons* or *Glyphs* for one of the five places that draw folders.
fn icons_setting(
    title: &str,
    description: &str,
    of: IconsOf,
    settings: &Settings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    setting(
        title,
        description,
        choice(context, ICONS, of.get(settings), move |icons| {
            Edit::Icons(of, icons)
        }),
        viewport,
    )
}

/// The catalog's colour names, in its order.
pub(crate) fn color_names(settings: &Settings) -> Vec<Arc<str>> {
    settings
        .catalog
        .colors
        .iter()
        .map(|color| color.name.clone())
        .collect()
}

// ---------------------------------------------------------------- General

const INSTANCE: &[(InstanceOpen, &str)] = &[
    (InstanceOpen::Auto, "Auto"),
    (InstanceOpen::Tab, "A new tab"),
    (InstanceOpen::Window, "A new window"),
];

const RESTORE: &[(Restore, &str)] = &[
    (Restore::Yes, "Everything"),
    (Restore::Pinned, "Pinned tabs"),
    (Restore::No, "Nothing"),
];

pub fn general_view(
    settings: &Settings,
    path: &Path,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let deleting = Stack::vertical(space::S)
        .child(
            "recycle",
            switch_setting(
                "Ask before moving to the Recycle Bin",
                "Delete asks first.",
                settings.confirm_delete,
                viewport,
                context,
                Edit::ConfirmDelete,
            ),
        )
        .child(
            "permanent",
            switch_setting(
                "Ask before deleting for good",
                "Shift+Delete asks first. What it deletes cannot be brought back.",
                settings.confirm_permanent_delete,
                viewport,
                context,
                Edit::ConfirmPermanentDelete,
            ),
        );

    let starting = Stack::vertical(space::S)
        .child(
            "instance",
            setting(
                "A folder opened while Y-Plore runs",
                "Where it opens. Auto: a new tab if there is one window, else a new window.",
                choice(context, INSTANCE, settings.instance_open, Edit::InstanceOpen),
                viewport,
            ),
        )
        .child(
            "restore",
            setting(
                "What a start brings back",
                "Started without a folder, Y-Plore brings back the windows and tabs of last time, the pinned \
                 tabs only, or nothing. Read when Y-Plore starts.",
                choice(context, RESTORE, settings.restore, Edit::Restore),
                viewport,
            ),
        )
        .child(
            "tree",
            switch_setting(
                "Bring back the open folders of the tree",
                "Each tab's open folders of the folder tree are kept, and come back with the tab. Read when \
                 Y-Plore starts.",
                settings.session_tree,
                viewport,
                context,
                Edit::SessionTree,
            ),
        );

    let recent = number_setting(
        "Recent folders remembered",
        "For quick jump and the start page. 0: none, and those remembered are forgotten at once.",
        settings.recent_keep,
        &RECENT_KEEP,
        1.0,
        context,
        Edit::RecentKeep,
    );

    let files = Stack::vertical(space::S)
        .child(
            "path",
            text::caption(path.display().to_string()).opacity(emphasis::SUBTLE),
        )
        .child(
            "buttons",
            AutoGrid::new(FIELD_MIN)
                .max_columns(2)
                .keep_columns()
                .items([
                    (
                        "folder",
                        button(
                            "Open folder",
                            false,
                            path.parent().is_some_and(Path::is_dir),
                            context.callback(|()| Msg::OpenConfigFolder),
                        ),
                    ),
                    (
                        "xml",
                        button(
                            "Edit XML…",
                            false,
                            path.is_file(),
                            context.callback(|()| Msg::EditConfigXml),
                        ),
                    ),
                ])
                .build(viewport),
        );

    let body = Stack::vertical(space::XL)
        .child("deleting", section("Deleting", deleting))
        .child("starting", section("Starting", starting))
        .child("recent", section("Recent folders", recent))
        .child("files", section("The file", files));
    page(
        crate::screens::title(y_plore::ipc::Screen::General),
        crate::screens::lede(y_plore::ipc::Screen::General),
        body,
    )
}

// ---------------------------------------------------------------- Tabs

const NEW_TAB: &[(NewTabKind, &str)] = &[
    (NewTabKind::SameFolder, "Same folder"),
    (NewTabKind::Home, "Your folder"),
    (NewTabKind::Start, "Start page"),
    (NewTabKind::Folder, "A folder"),
];

const CLOSE: &[(CloseButton, &str)] = &[
    (CloseButton::All, "Every tab"),
    (CloseButton::Active, "The current tab"),
];

const PINNED_SHOW: &[(PinnedShow, &str)] = &[
    (PinnedShow::Name, "Icon and name"),
    (PinnedShow::Icon, "Icon only"),
];

const PINNED_UNIT: &[(bool, &str)] = &[(false, "Share of a tab"), (true, "Fixed")];

const PINNED_DIVIDER: &[(bool, &str)] = &[(true, "Shown"), (false, "Hidden")];

const PINNED_MARK: &[(PinnedMark, &str)] = &[
    (PinnedMark::Line, "Top border"),
    (PinnedMark::Pin, "Pin"),
    (PinnedMark::Both, "Both"),
    (PinnedMark::None, "Nothing"),
];

/// The folder a new *A folder* starts at: the user's own.
fn home() -> String {
    std::env::var("USERPROFILE").unwrap_or_default()
}

pub fn tabs_view(
    settings: &Settings,
    picking: Option<Pick>,
    pictures: Pictures<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let kind = NewTabKind::of(&settings.new_tab);
    let kinds = choice(context, NEW_TAB, kind, |kind| {
        Edit::NewTabKind(kind, home())
    });
    let folder: Option<View> = match &settings.new_tab {
        NewTab::Path(path) => {
            let gone = !Path::new(path.trim()).is_dir();
            let field_box: View = text_box(
                path.clone(),
                "D:\\Work",
                context.callback(|text: String| Msg::Edit(Edit::NewTabFolder(text))),
            )
            .into();
            Some(
                Stack::vertical(space::XS)
                    .child("box", field("Folder", field_box))
                    .maybe(
                        "gone",
                        gone.then(|| {
                            text::caption(
                                "⚠ This folder does not exist: a new tab opens in your folder.",
                            )
                            .into()
                        }),
                    )
                    .into(),
            )
        }
        _ => None,
    };
    let new_tab = card().content(
        Stack::vertical(space::M)
            .child(
                "words",
                Stack::vertical(space::XXS)
                    .child("title", text::body("Where a new tab opens"))
                    .child(
                        "description",
                        text::caption(
                            "Ctrl+T and the + button. The start page shows your places, the drives with their free \
                             space and recent folders. A folder is used as written: %VARIABLES% are not replaced.",
                        ),
                    ),
            )
            .child("kinds", kinds)
            .maybe("folder", folder),
    );

    let look = &settings.start_page.look;
    let is_start = kind == NewTabKind::Start;
    let fields = AutoGrid::new(FIELD_MIN).max_columns(3).items([
        (
            "title",
            field(
                "Title",
                text_box(
                    settings.start_page.title.clone(),
                    "Start",
                    context.callback(|text: String| Msg::Edit(Edit::StartTitle(text))),
                )
                .is_enabled(is_start),
            ),
        ),
        (
            "icon",
            field(
                "Icon",
                icon_field_button(
                    settings,
                    look.icon_text(),
                    "A house",
                    Pick::StartIcon,
                    picking == Some(Pick::StartIcon),
                    is_start,
                    pictures,
                    context,
                ),
            ),
        ),
        (
            "color",
            field(
                "Colour",
                color_field_button(
                    settings,
                    look.color_text(),
                    "None",
                    Pick::StartColor,
                    picking == Some(Pick::StartColor),
                    is_start,
                    pictures,
                    context,
                ),
            ),
        ),
    ]);
    let card_viewport = viewport.inset(CARD_INSET);
    let start = card().content(
        Stack::vertical(space::M)
            .child(
                "words",
                text::caption(if is_start {
                    "The tab's text (and the window's title while it shows), its icon and colour. The icons and \
                     colours are those of Icons and colours."
                } else {
                    "Used when a new tab opens on the start page: choose Start page above to set them."
                }),
            )
            .child("fields", fields.build(card_viewport))
            .maybe("picker", match picking {
                Some(Pick::StartIcon) if is_start => Some(icon_choices(
                    settings,
                    look.icon_text(),
                    "A house",
                    pictures,
                    card_viewport,
                    context,
                    |icon| Msg::Picked(Edit::StartIcon(icon)),
                )),
                Some(Pick::StartColor) if is_start => Some(color_choices(
                    settings,
                    look.color_text(),
                    "None",
                    pictures,
                    card_viewport,
                    context,
                    |color| Msg::Picked(Edit::StartColor(color)),
                )),
                _ => None,
            }),
    );

    let look_of_tabs = Stack::vertical(space::S)
        .child(
            "close",
            setting(
                "Close button",
                "On every tab, or only on the current one and the one under the pointer.",
                choice(context, CLOSE, settings.close_button, Edit::CloseButton),
                viewport,
            ),
        )
        .child(
            "pinned",
            setting(
                "Pinned tabs",
                "What a pinned tab shows. It comes first and has no close button.",
                choice(context, PINNED_SHOW, settings.pinned.show, Edit::PinnedShow),
                viewport,
            ),
        )
        .child(
            "pinned-unit",
            setting(
                "Pinned width",
                "A share of another tab's width, or a fixed size. A share does not change a tab that shows \
                 its icon only.",
                choice(
                    context,
                    PINNED_UNIT,
                    matches!(settings.pinned.width, PinnedWidth::Pixels(_)),
                    Edit::PinnedWidthInPixels,
                ),
                viewport,
            ),
        )
        .child("pinned-width", pinned_width(settings.pinned.width, context))
        .child(
            "pinned-mark",
            setting(
                "Pinned mark",
                "What tells a pinned tab from the others: a border round its top, a pin after the name, both, \
                 or nothing. A tab with its icon only has no room for a pin.",
                choice(context, PINNED_MARK, settings.pinned.mark, Edit::PinnedMark),
                viewport,
            ),
        )
        .child(
            "pinned-divider",
            setting(
                "Pinned divider",
                "A thin upright line between the pinned tabs and the others.",
                choice(context, PINNED_DIVIDER, settings.pinned.divider, Edit::PinnedDivider),
                viewport,
            ),
        )
        .child(
            "icons",
            icons_setting(
                "Tab icons",
                "The Windows icon of what the folder is, or a glyph. A folder with a look of its own shows it \
                 in both.",
                IconsOf::Tabs,
                settings,
                viewport,
                context,
            ),
        );

    let body = Stack::vertical(space::XL)
        .child("new", section("New tab", new_tab))
        .child("look", section("Tabs", look_of_tabs))
        .child("start", section("Start page", start));
    page(
        crate::screens::title(y_plore::ipc::Screen::Tabs),
        crate::screens::lede(y_plore::ipc::Screen::Tabs),
        body,
    )
}

// ---------------------------------------------------------------- Sidebar

const REVEAL: &[(Reveal, &str)] = &[
    (Reveal::List, "Every level"),
    (Reveal::Path, "The way only"),
];

fn source_label(source: JumpSource) -> &'static str {
    match source {
        JumpSource::Tabs => "Tabs",
        JumpSource::Favourites => "Favourites",
        JumpSource::Shelf => "Shelf",
        JumpSource::Recent => "Recent",
        JumpSource::Drives => "Drives",
        JumpSource::History => "History",
    }
}

pub fn sidebar_view(
    settings: &Settings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let tree = Stack::vertical(space::S)
        .child(
            "reveal",
            setting(
                "The way to the current folder",
                "Every level on the way shows all its folders, or only the way shows, and nothing else is read \
                 until you open it.",
                choice(context, REVEAL, settings.tree_reveal, Edit::TreeReveal),
                viewport,
            ),
        )
        .child(
            "network",
            setting(
                "The same, on the network",
                "For shares, network drives and WSL, where reading a level can be slow.",
                choice(context, REVEAL, settings.tree_network, Edit::TreeNetwork),
                viewport,
            ),
        )
        .child(
            "max",
            number_setting(
                "Largest folder listed in full",
                "A folder with more subfolders than this is not listed in full. 0: no limit.",
                settings.tree_max_folders,
                &TREE_MAX_FOLDERS,
                10.0,
                context,
                Edit::TreeMaxFolders,
            ),
        )
        .child(
            "dots",
            switch_setting(
                "Hide dot folders",
                "A folder such as .git shows only when you go into it.",
                settings.tree_hide_dots,
                viewport,
                context,
                Edit::TreeHideDots,
            ),
        );

    let card_viewport = viewport.inset(CARD_INSET);
    let chips = AutoGrid::new(CHIP_MIN)
        .max_columns(6)
        .items(JumpSource::ALL.map(|source| {
            (
                source_label(source),
                chip(
                    source_label(source),
                    source.get(settings),
                    true,
                    context.callback(move |on: bool| Msg::Edit(Edit::JumpSource(source, on))),
                ),
            )
        }));
    let sources = card().content(
        Stack::vertical(space::M)
            .child(
                "words",
                Stack::vertical(space::XXS)
                    .child("title", text::body("What Ctrl+P searches"))
                    .child(
                        "description",
                        text::caption(
                            "History: closed tabs, closed windows and previous sessions.",
                        ),
                    ),
            )
            .child("chips", chips.build(card_viewport)),
    );
    let jump = Stack::vertical(space::S).child("sources", sources).child(
        "max",
        number_setting(
            "Rows shown",
            "How many rows quick jump shows at most.",
            settings.quick_jump.max,
            &QUICK_JUMP_MAX,
            1.0,
            context,
            Edit::JumpMax,
        ),
    );

    let icons = Stack::vertical(space::S)
        .child(
            "places",
            icons_setting(
                "Places",
                "Favourites, This PC, WSL and the shelf. Windows icons: a drive by its type, Desktop, Documents, \
                 Downloads and the like; any other folder, the plain folder.",
                IconsOf::Places,
                settings,
                viewport,
                context,
            ),
        )
        .child(
            "tree",
            icons_setting(
                "Folder tree",
                "The same, for the folders of the tree.",
                IconsOf::Tree,
                settings,
                viewport,
                context,
            ),
        )
        .child(
            "jump",
            icons_setting(
                "Quick jump",
                "Windows icons: a folder's own; glyphs: a symbol that says where the row comes from.",
                IconsOf::Jump,
                settings,
                viewport,
                context,
            ),
        )
        .child(
            "path-bar",
            icons_setting(
                "Path bar suggestions",
                "The folders suggested under the go-to box (Ctrl+L).",
                IconsOf::PathBar,
                settings,
                viewport,
                context,
            ),
        );

    let body = Stack::vertical(space::XL)
        .child("tree", section("Folder tree", tree))
        .child("jump", section("Quick jump", jump))
        .child("icons", section("Icons", icons));
    page(
        crate::screens::title(y_plore::ipc::Screen::Sidebar),
        crate::screens::lede(y_plore::ipc::Screen::Sidebar),
        body,
    )
}
