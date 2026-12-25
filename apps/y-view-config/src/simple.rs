//! The screens that are forms: General, Browser, Picture, Memory and Mouse.
//! Each is a function of the settings and a `Viewport`; a control reports an
//! [`Edit`], which `ConfigApp::update` applies.

use std::path::Path;

use windows_reactor::*;
use y_view::config::{
    Background, Config, FileStart, ReadAhead, SIDEBAR_WIDTH, StripSide, TabMode, Transparency,
    Underlay, WheelAction, percents,
};
use y_view::decode::Depth;
use y_view::folder::{Kinds, SortKey};

use crate::edit::{Edit, Held};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

type Context = ViewContext<ConfigApp>;

fn toggle(context: &Context, on: bool, make: fn(bool) -> Edit) -> View {
    switch(on, context.callback(move |on| Msg::Edit(make(on))))
}

/// A short row of exclusive values.
fn pick<T: Copy + PartialEq + 'static>(
    context: &Context,
    options: &'static [(T, &'static str)],
    current: T,
    make: fn(T) -> Edit,
) -> View {
    let picked = context.callback(move |value| Msg::Edit(make(value)));
    segmented_of(options, current, picked)
}

/// The same as a combo box, for longer names.
fn choose<T: Copy + PartialEq + 'static>(
    context: &Context,
    options: &'static [(T, &'static str)],
    current: T,
    make: impl Fn(T) -> Edit + 'static,
) -> View {
    let picked = context.callback(move |value| Msg::Edit(make(value)));
    combo_of(options, current, picked)
}

const NEW_TAB: &[(bool, &str)] = &[(false, "Same tab"), (true, "New tab")];

/// The window's own look.
fn window_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "background",
            setting(
                "Background",
                "Around the picture. System follows Windows.",
                pick(
                    context,
                    &[
                        (Background::System, "System"),
                        (Background::Dark, "Dark"),
                        (Background::Light, "Light"),
                    ],
                    config.background,
                    Edit::Background,
                ),
                viewport,
            ),
        )
        .child(
            "status",
            setting(
                "Status bar",
                "The picture's name, size and place in its folder, and the zoom or View button.",
                toggle(context, config.status_bar, Edit::StatusBar),
                viewport,
            ),
        )
        .into()
}

/// Where what is opened goes.
fn opening_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "open",
            setting(
                "A file opened from Explorer",
                "Where it goes when Y-View is already open.",
                pick(
                    context,
                    &[(false, "New window"), (true, "New tab")],
                    config.open_in_tab,
                    Edit::OpenInTab,
                ),
                viewport,
            ),
        )
        .child(
            "tabs",
            setting(
                "Browsing",
                "Any tab shows the grid of its folder, or one tab is the browser and the others \
                 each show a picture.",
                pick(
                    context,
                    &[
                        (TabMode::Browsers, "Every tab"),
                        (TabMode::OneBrowser, "One browser tab"),
                    ],
                    config.tabs,
                    Edit::Tabs,
                ),
                viewport,
            ),
        )
        .into()
}

/// What comes back at a start.
fn session_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "restore",
            setting(
                "Restore the tabs",
                "Started on its own, Y-View shows the tabs it had, pasted pictures that are not \
                 saved with them. Closing that window then asks nothing.",
                toggle(context, config.restore_session, Edit::RestoreSession),
                viewport,
            ),
        )
        .child(
            "with-file",
            setting(
                "Started with a file",
                "What comes back beside the file.",
                pick(
                    context,
                    &[
                        (FileStart::File, "Nothing"),
                        (FileStart::Unsaved, "Unsaved pictures"),
                        (FileStart::Everything, "Every tab"),
                    ],
                    config.with_file,
                    Edit::WithFile,
                ),
                viewport,
            ),
        )
        .into()
}

/// Where the settings are, and the ways to them.
fn file_section(path: &Path, viewport: Viewport, context: &Context) -> View {
    setting(
        "Settings file",
        &path.display().to_string(),
        Stack::horizontal(space::S)
            .child(
                "folder",
                button(
                    "Open folder",
                    false,
                    path.parent().is_some_and(Path::is_dir),
                    context.callback(|()| Msg::OpenConfigFolder),
                ),
            )
            .child(
                "edit",
                button(
                    "Edit XML…",
                    false,
                    path.is_file(),
                    context.callback(|()| Msg::EditConfigXml),
                ),
            ),
        viewport,
    )
}

pub fn general_view(config: &Config, path: &Path, viewport: Viewport, context: &Context) -> View {
    let window = window_section(config, viewport, context);
    let opening = opening_section(config, viewport, context);
    let session = session_section(config, viewport, context);
    let delete = setting(
        "Confirm before deleting",
        "Asks before a delete to the recycle bin. A permanent delete always asks.",
        toggle(context, config.confirm_delete, Edit::ConfirmDelete),
        viewport,
    );
    let unsaved = setting(
        "Confirm before losing a pasted picture",
        "Asks to save a pasted picture before its tab, or a window that does not keep its tabs, \
         closes.",
        toggle(context, config.confirm_unsaved, Edit::ConfirmUnsaved),
        viewport,
    );
    let asked = Stack::vertical(space::S)
        .child("delete", delete)
        .child("unsaved", unsaved);
    let file = file_section(path, viewport, context);
    page(
        "General",
        "The window: its look, where files open, what is asked first.",
        Stack::vertical(space::XL)
            .child("window", section("Window", window))
            .child("opening", section("Opening", opening))
            .child("session", section("Next start", session))
            .child("delete", section("Files", asked))
            .child("file", section("Settings", file)),
    )
}

/// The places and folders beside the grid.
fn sidebar_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    let (least, most) = SIDEBAR_WIDTH;
    let width = |value: f64| Msg::Edit(Edit::SidebarWidth(value.round() as u16));
    Stack::vertical(space::M)
        .child(
            "shown",
            setting(
                "Sidebar",
                "The places and folders beside the grid.",
                toggle(context, config.sidebar, Edit::Sidebar),
                viewport,
            ),
        )
        .child(
            "view",
            setting(
                "What it shows",
                "The places, or the folder tree.",
                pick(
                    context,
                    &[(false, "Places"), (true, "Folders")],
                    config.sidebar_folders,
                    Edit::SidebarFolders,
                ),
                viewport,
            ),
        )
        .child(
            "width",
            setting_wide(
                "Its width",
                "In pixels at 100 % scaling. Dragging its edge in Y-View changes it too.",
                range_input(
                    f64::from(config.sidebar_width.clamp(least, most)),
                    f64::from(least),
                    f64::from(most),
                    10.0,
                    context.callback(width),
                    context.callback(move |value: Option<f64>| value.map_or(Msg::Ignored, width)),
                ),
            ),
        )
        .into()
}

/// What the grid lists, and in what order.
fn listed_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "show",
            setting(
                "Listed",
                "Previous and next go by pictures only, whatever the grid lists.",
                choose(
                    context,
                    &[
                        (Kinds::Pictures, "Pictures only"),
                        (Kinds::Folders, "Pictures and folders"),
                        (Kinds::All, "All files and folders"),
                    ],
                    config.show.kinds,
                    Edit::Show,
                ),
                viewport,
            ),
        )
        .child(
            "hidden",
            setting(
                "Hidden files",
                "Lists hidden and system entries too.",
                toggle(context, config.show.hidden, Edit::Hidden),
                viewport,
            ),
        )
        .child(
            "names",
            setting(
                "Names under the pictures",
                "Automatic shows them when folders or files are listed too.",
                pick(
                    context,
                    &[
                        (None, "Automatic"),
                        (Some(true), "Shown"),
                        (Some(false), "Hidden"),
                    ],
                    config.names,
                    Edit::Names,
                ),
                viewport,
            ),
        )
        .child(
            "sort",
            setting(
                "Sorted by",
                "The order of the grid, and of previous and next.",
                pick(
                    context,
                    &[
                        (SortKey::Name, "Name"),
                        (SortKey::Date, "Date"),
                        (SortKey::Size, "Size"),
                        (SortKey::Type, "Type"),
                    ],
                    config.sort.key,
                    Edit::SortKey,
                ),
                viewport,
            ),
        )
        .child(
            "order",
            setting(
                "Order",
                "A to Z and oldest first, or the other way.",
                pick(
                    context,
                    &[(false, "Ascending"), (true, "Descending")],
                    config.sort.descending,
                    Edit::Descending,
                ),
                viewport,
            ),
        )
        .into()
}

/// What a click on the grid opens.
fn clicks_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "double",
            setting(
                "Double-click on a picture",
                "With one browser tab, Same tab is the picture tab last shown.",
                pick(
                    context,
                    NEW_TAB,
                    config.double_click_new_tab,
                    Edit::DoubleClickNewTab,
                ),
                viewport,
            ),
        )
        .child(
            "middle",
            setting(
                "Middle-click on a picture",
                "A new tab opens behind the one shown.",
                pick(
                    context,
                    NEW_TAB,
                    config.middle_click_new_tab,
                    Edit::MiddleClickNewTab,
                ),
                viewport,
            ),
        )
        .into()
}

pub fn browser_view(config: &Config, viewport: Viewport, context: &Context) -> View {
    let sidebar = sidebar_section(config, viewport, context);
    let listed = listed_section(config, viewport, context);
    let clicks = clicks_section(config, viewport, context);
    page(
        "Browser",
        "The grid of a folder: the sidebar, what is listed and how.",
        Stack::vertical(space::XL)
            .child("sidebar", section("Sidebar", sidebar))
            .child("listed", section("The grid", listed))
            .child("clicks", section("Opening from the grid", clicks)),
    )
}

/// How the picture is drawn.
fn display_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "transparency",
            setting(
                "Behind a transparent picture",
                "Plain is the colour of the background.",
                pick(
                    context,
                    &[
                        (Transparency::Checkerboard, "Checkerboard"),
                        (Transparency::Plain, "Plain"),
                    ],
                    config.transparency,
                    Edit::Transparency,
                ),
                viewport,
            ),
        )
        .child(
            "enlarge",
            setting(
                "An enlarged picture",
                "Square pixels show what is in the file; smooth is easier on the eye.",
                pick(
                    context,
                    &[(false, "Square pixels"), (true, "Smooth")],
                    config.smooth,
                    Edit::Smooth,
                ),
                viewport,
            ),
        )
        .into()
}

/// The thumbnails beside the picture.
fn strip_section(config: &Config, viewport: Viewport, context: &Context) -> View {
    Stack::vertical(space::M)
        .child(
            "shown",
            setting(
                "Thumbnail strip",
                "The folder's pictures beside the one shown.",
                toggle(context, config.strip, Edit::Strip),
                viewport,
            ),
        )
        .child(
            "side",
            setting(
                "Where it is",
                "The side of the picture.",
                pick(
                    context,
                    &[
                        (StripSide::Bottom, "Bottom"),
                        (StripSide::Left, "Left"),
                        (StripSide::Right, "Right"),
                    ],
                    config.strip_side,
                    Edit::StripSide,
                ),
                viewport,
            ),
        )
        .into()
}

/// The zoom: kept or not, and the sizes it goes through. `stops` is as for
/// [`picture_view`].
fn zoom_section(
    config: &Config,
    stops: Option<&str>,
    viewport: Viewport,
    context: &Context,
) -> View {
    let written = stops.map_or_else(
        || {
            let sizes: Vec<String> = config.zoom_stops.iter().map(f64::to_string).collect();
            sizes.join(" ")
        },
        str::to_owned,
    );
    let wrong = percents(&written).is_none();
    let box_and_default = Stack::vertical(space::S)
        .child(
            "text",
            text_box(
                &written,
                "25 50 100 200",
                context.callback(Msg::ZoomStopsTyped),
            ),
        )
        .maybe(
            "wrong",
            wrong.then(|| {
                note("Sizes in percent, separated by spaces. The last valid list is kept.")
            }),
        )
        .child(
            "default",
            button(
                "Default",
                false,
                true,
                context.callback(|()| Msg::Edit(Edit::DefaultZoomStops)),
            ),
        );
    Stack::vertical(space::M)
        .child(
            "keep",
            setting(
                "Keep the zoom",
                "For the next picture, instead of fitting each one.",
                toggle(context, config.keep_zoom, Edit::KeepZoom),
                viewport,
            ),
        )
        .child(
            "stops",
            setting_wide(
                "Sizes a notch or a key goes through",
                "In percent. Fit, width and fill are stops as well.",
                box_and_default,
            ),
        )
        .into()
}

/// `stops` is what is typed in the box of zoom sizes, while it differs from the
/// settings' own.
pub fn picture_view(
    config: &Config,
    stops: Option<&str>,
    viewport: Viewport,
    context: &Context,
) -> View {
    let shown = display_section(config, viewport, context);
    let zoom = zoom_section(config, stops, viewport, context);
    let strip = strip_section(config, viewport, context);
    page(
        "Picture",
        "How a picture is shown, zoomed and followed by its thumbnails.",
        Stack::vertical(space::XL)
            .child("shown", section("Display", shown))
            .child("zoom", section("Zoom", zoom))
            .child("strip", section("Thumbnails", strip)),
    )
}

pub fn memory_view(config: &Config, viewport: Viewport, context: &Context) -> View {
    let settings = Stack::vertical(space::M)
        .child(
            "ahead",
            setting(
                "Read ahead",
                "Makes moving to a neighbour immediate. Each one read is held in memory.",
                choose(
                    context,
                    &[
                        (ReadAhead::None, "Nothing (lightest)"),
                        (ReadAhead::Next, "The next picture"),
                        (ReadAhead::Both, "Next and previous"),
                    ],
                    config.ahead,
                    Edit::Ahead,
                ),
                viewport,
            ),
        )
        .child(
            "depth",
            setting(
                "Bits held for each pixel",
                "24 takes a quarter less memory than 32, which spares a conversion.",
                pick(
                    context,
                    &[(Depth::Bits24, "24"), (Depth::Bits32, "32")],
                    config.depth,
                    Edit::Depth,
                ),
                viewport,
            ),
        )
        .child(
            "underlay",
            setting(
                "Edges while dragging a zoomed picture",
                "A copy of the whole picture, seen where a drag outruns the reading. It is held \
                 while zoomed; the soft one takes a quarter of the full one's memory.",
                choose(
                    context,
                    &[
                        (Underlay::None, "Blank (no copy)"),
                        (Underlay::Soft, "Soft"),
                        (Underlay::Full, "Full"),
                    ],
                    config.underlay,
                    Edit::Underlay,
                ),
                viewport,
            ),
        );
    page(
        "Memory",
        "What is held in memory to make things faster.",
        settings,
    )
}

pub fn mouse_view(config: &Config, viewport: Viewport, context: &Context) -> View {
    const ACTIONS: &[(WheelAction, &str)] = &[
        (WheelAction::Zoom, "Zoom at the pointer"),
        (WheelAction::Rotate, "Turn the picture"),
        (WheelAction::Picture, "Next or previous picture"),
        (WheelAction::None, "Nothing"),
    ];
    let row = |title: &str, held: Held, current: WheelAction| {
        setting(
            title,
            "Over the picture. Over the thumbnails it scrolls them.",
            choose(context, ACTIONS, current, move |action| {
                Edit::Wheel(held, action)
            }),
            viewport,
        )
    };
    let wheel = Stack::vertical(space::M)
        .child("plain", row("Wheel", Held::Nothing, config.wheel.plain))
        .child("ctrl", row("Ctrl + wheel", Held::Ctrl, config.wheel.ctrl))
        .child(
            "shift",
            row("Shift + wheel", Held::Shift, config.wheel.shift),
        );
    page("Mouse", "What the wheel does over a picture.", wheel)
}
