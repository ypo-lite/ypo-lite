//! The File list screen (plan, Phase 5.1 and 5.2): `<list>`,
//! `<file-types>` and `<second-pane>` (two panes, what gives way in a narrow
//! window). The icons, the folder colour and the programs' own icons;
//! the layout, picture size and spacing a **new** tab starts with; and the
//! file types, a table that only glyphs use.
//!
//! A file type's extensions are typed in a box: what is typed is kept as typed
//! while the box is in use ([`Typing`]), since the model holds only the
//! extensions read from it (`rs ` is `rs`, and giving the box `rs` back would
//! eat the space before the next one).
//!
//! The folder colour and each file type's icon and colour are chosen by sight
//! (`pickers`), the picker opening under the field.

use windows_reactor::*;
use y_plore::ipc::Screen;
use y_plore::look::ListIcons;
use y_plore::model::display::{Layout, Spacing};
use y_plore::settings::{AddressBar, Narrow, Settings};

use crate::edit::{self, Edit, TextField, Typing, shown};
use crate::pickers::{
    Pick, Pictures, color_choices, color_field_button, icon_choices, icon_field_button,
};
use crate::simple::{ICONS, choice, number_setting, switch_setting};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};
use y_plore::settings::edit::ADDRESS_MIN;

/// What the screen reads besides the settings.
pub struct ListContext<'a> {
    pub problems: &'a crate::problems::Problems,
    pub typing: &'a Typing,
    pub picking: Option<Pick>,
    pub pictures: Pictures<'a>,
}

const SPACING: &[(Spacing, &str)] = &[(Spacing::Compact, "Compact"), (Spacing::Normal, "Normal")];

const NARROW: &[(Narrow, &str)] = &[
    (Narrow::Sidebar, "The sidebar"),
    (Narrow::Second, "The second pane"),
    (Narrow::Nothing, "Nothing"),
];

const ADDRESS_BAR: &[(AddressBar, &str)] = &[
    (AddressBar::Focus, "The pane with the focus"),
    (AddressBar::Split, "Both: split the bar"),
    (AddressBar::Main, "The first pane"),
];

/// Extensions, icon, colour, then ↑ ↓ ✕.
const COLUMNS: [Column; 4] = [
    Column::flex("Extensions", 220.0),
    Column::flex("Icon", 130.0),
    Column::flex("Colour", 120.0),
    Column::actions(THREE_ICON_BUTTONS),
];

pub fn file_list_view(
    settings: &Settings,
    with: ListContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let list = &settings.list;
    let glyphs = list.icons == ListIcons::Glyphs;

    let icons = Stack::vertical(space::S)
        .child(
            "style",
            setting(
                "Icons in the list",
                "The usual Windows icons, or simple glyphs from Icons and colours: the same look everywhere. \
                 A file's glyph comes from its type, below.",
                choice(context, ICONS, list.icons, Edit::ListIcons),
                viewport,
            ),
        )
        .child(
            "folder",
            setting(
                "Folder colour",
                if glyphs {
                    "The colour of a folder that has no look of its own."
                } else {
                    "With glyphs: the colour of a folder that has no look of its own."
                },
                color_field_button(
                    settings,
                    list.folder.color_text(),
                    "The text's",
                    Pick::FolderColor,
                    with.picking == Some(Pick::FolderColor),
                    glyphs,                    with.pictures,
                    context,
                ),
                viewport,
            ),
        )
        .maybe(
            "folder-colors",
            (glyphs && with.picking == Some(Pick::FolderColor)).then(|| {
                color_choices(
                    settings,
                    list.folder.color_text(),
                    "The text's",
                    with.pictures,
                    viewport,
                    context,
                    |color| Msg::Picked(Edit::FolderColor(color)),
                )
            }),
        )
        .child(
            "programs",
            switch_setting(
                "Programs show their own icon",
                "A program (.exe), an icon (.ico) and a shortcut (.lnk), in both styles. Not on network \
                 folders and WSL, nor for a file that is only online.",
                list.program_icons,
                viewport,
                context,
                Edit::ProgramIcons,
            ),
        );

    let display = settings.new_tab_display;
    let layouts: Vec<Choice<'_>> = Layout::ALL
        .iter()
        .map(|layout| Choice::new(layout.title()))
        .collect();
    let layout = segmented(
        &layouts,
        Layout::ALL.iter().position(|l| *l == display.layout),
        context.callback(|index: usize| match Layout::ALL.get(index) {
            Some(layout) => Msg::Edit(Edit::Layout(*layout)),
            None => Msg::Ignored,
        }),
    );
    let sizes = display.layout.sizes();
    let size_labels: Vec<String> = sizes.iter().map(|size| size.to_string()).collect();
    let size_choices: Vec<Choice<'_>> =
        size_labels.iter().map(|label| Choice::new(label)).collect();
    let size = segmented(
        &size_choices,
        sizes.iter().position(|s| *s == display.size()),
        context.callback(move |index: usize| match sizes.get(index) {
            Some(size) => Msg::Edit(Edit::Size(*size)),
            None => Msg::Ignored,
        }),
    );
    let new_tab = Stack::vertical(space::S)
        .child(
            "layout",
            setting(
                "Layout",
                "Details: rows with columns. List: small pictures, down then across. Content: full-width \
                 rows, the name large. Grid: pictures with the names under them.",
                layout,
                viewport,
            ),
        )
        .child(
            "size",
            setting(
                "Picture size",
                "At 100 %, among the sizes of the layout chosen.",
                size,
                viewport,
            ),
        )
        .child(
            "spacing",
            setting(
                "Spacing",
                "Compact: as tight as Y-Plore always was. Normal: more room between the items.",
                choice(context, SPACING, display.spacing, Edit::Spacing),
                viewport,
            ),
        )
        .child(
            "folders-first",
            switch_setting(
                "Folders first",
                "The folders are listed before the files, each sorted the same way. Off, folders and \
                 files are sorted together.",
                settings.folders_first,
                viewport,
                context,
                Edit::FoldersFirst,
            ),
        );
    let new_tab = Stack::vertical(space::S)
        .child(
            "about",
            text::caption(
                "What a new tab (Ctrl+T, a new window) starts with. Each tab then changes with the View \
                 button at the right of the status bar (Alt+V), and keeps its own.",
            ),
        )
        .child("settings", new_tab);

    let two_panes = Stack::vertical(space::S)
        .child(
            "enabled",
            switch_setting(
                "Two panes",
                "A tab can show a second tab beside it, for copying and moving between two folders: the \
                 tab menu's pair entries and Open in second pane. Off, the pairs of a session are split \
                 into tabs.",
                settings.second_pane_enabled,
                viewport,
                context,
                Edit::SecondPaneEnabled,
            ),
        )
        .child(
        "narrow",
        setting(
            "In a narrow window, hide first",
            "When the window is too narrow for the sidebar and both panes. The sidebar: then the second \
             pane, if that is not enough. The second pane: the sidebar only shrinks. Nothing: both panes \
             stop at their least. Only for lack of room: wide again, it is back.",
            choice(context, NARROW, settings.second_pane_narrow, Edit::SecondPaneNarrow),
            viewport,
        ),
    )
    .child(
        "address-bar",
        setting(
            "The address bar and the buttons follow",
            "Which pane the address bar, the back, forward and up buttons and the sidebar act on. The \
             pane with the focus: they follow your clicks. Both: the same, and the bar shows the two \
             paths, the focused one in full and the other shortened. The first pane: always the first, \
             whatever pane you work in.",
            choice(context, ADDRESS_BAR, settings.second_pane_address, Edit::SecondPaneAddress),
            viewport,
        ),
    )
    .child(
        "address-min",
        number_setting(
            "Least room for the other path (%)",
            "With the split bar: the least share of the address box the other pane's path keeps, so it \
             stays readable. It takes more when the focused path is short. Hover it to see its whole path.",
            usize::from(settings.second_pane_address_min),
            &(usize::from(*ADDRESS_MIN.start())..=usize::from(*ADDRESS_MIN.end())),
            1.0,
            context,
            Edit::SecondPaneAddressMin,
        ),
    );

    let body = Stack::vertical(space::XL)
        .child("two-panes", section("Two panes", two_panes))
        .child("icons", section("Icons", icons))
        .child("new-tab", section("A new tab", new_tab))
        .child(
            "types",
            section(
                "File types",
                file_types(settings, glyphs, &with, viewport, context),
            ),
        );
    page(
        crate::screens::title(Screen::FileList),
        crate::screens::lede(Screen::FileList),
        body,
    )
}

/// The file types' table, enabled only with glyphs.
fn file_types(
    settings: &Settings,
    glyphs: bool,
    with: &ListContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let types = &settings.list.types;
    let count = types.len();
    let table_viewport = viewport.inset(CARD_INSET);
    let detail_viewport = Table::new(&COLUMNS).detail_viewport(table_viewport);
    let rows: Vec<Row> = types
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let typed = shown(
                with.typing,
                TextField::Extensions(index),
                rule.extensions.join(" "),
            );
            let extensions: View = text_box(
                typed.clone(),
                "rs toml",
                context.callback(move |text: String| Msg::Edit(Edit::TypeExtensions(index, text))),
            )
            .is_enabled(glyphs)
            .into();
            let (icon_pick, color_pick) = (Pick::TypeIcon(index), Pick::TypeColor(index));
            let icon: View = icon_field_button(
                settings,
                rule.look.icon_text(),
                "A plain page",
                icon_pick,
                with.picking == Some(icon_pick),
                glyphs,
                with.pictures,
                context,
            );
            let color: View = color_field_button(
                settings,
                rule.look.color_text(),
                "The text's",
                color_pick,
                with.picking == Some(color_pick),
                glyphs,
                with.pictures,
                context,
            );
            let picker: Option<View> = match with.picking {
                Some(pick) if glyphs && pick == icon_pick => Some(icon_choices(
                    settings,
                    rule.look.icon_text(),
                    "A plain page",
                    with.pictures,
                    detail_viewport,
                    context,
                    move |icon| Msg::Picked(Edit::TypeIcon(index, icon)),
                )),
                Some(pick) if glyphs && pick == color_pick => Some(color_choices(
                    settings,
                    rule.look.color_text(),
                    "The text's",
                    with.pictures,
                    detail_viewport,
                    context,
                    move |color| Msg::Picked(Edit::TypeColor(index, color)),
                )),
                _ => None,
            };
            let actions: View = Stack::horizontal(space::XS)
                .child(
                    "up",
                    arrow_button(
                        true,
                        "Move up: of two lines with one extension, the first counts",
                        glyphs && index > 0,
                        context.callback(move |()| Msg::Edit(Edit::MoveType(index, false))),
                    ),
                )
                .child(
                    "down",
                    arrow_button(
                        false,
                        "Move down",
                        glyphs && index + 1 < count,
                        context.callback(move |()| Msg::Edit(Edit::MoveType(index, true))),
                    ),
                )
                .child(
                    "remove",
                    icon_button_enabled(
                        Symbol::Delete,
                        "Remove this file type",
                        glyphs,
                        context.callback(move |()| Msg::Edit(Edit::RemoveType(index))),
                    ),
                )
                .into();
            let problems = with.problems.or_line(
                problems(settings, index, &typed),
                crate::problems::Line::FileType(index),
            );
            let detail = (!problems.is_empty() || picker.is_some()).then(|| {
                Stack::vertical(space::XS)
                    .children(
                        problems
                            .into_iter()
                            .enumerate()
                            .map(|(at, problem)| (at.to_string(), text::caption(problem))),
                    )
                    .maybe("picker", picker)
                    .into()
            });
            Row::new(
                format!("type-{index}"),
                vec![extensions, icon, color, actions],
            )
            .detail(detail)
        })
        .collect();

    let table = Table::new(&COLUMNS)
        .empty_message("No file type: every file is a plain page.")
        .rows(rows)
        .build(table_viewport);
    let about = if glyphs {
        "Which glyph a file gets, by its extension: \"*\" is every file no other line names. Of two lines \
         with one extension, the first counts. Only the last part of a name counts: a.tar.gz is gz."
    } else {
        "Used with glyphs only: choose Glyphs under Icons above to change them."
    };
    card()
        .content(
            Stack::vertical(space::M)
                .child("about", text::caption(about))
                .child("table", table)
                .child(
                    "add",
                    button(
                        "Add a file type",
                        false,
                        glyphs,
                        context.callback(|()| Msg::Edit(Edit::AddType)),
                    ),
                ),
        )
        .into()
}

/// What is wrong with file type `index`, in y-plore's terms, one line each;
/// `typed`: its box's text.
pub fn problems(settings: &Settings, index: usize, typed: &str) -> Vec<String> {
    let types = &settings.list.types;
    let Some(rule) = types.get(index) else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    let (_, bad) = edit::extensions(typed);
    if !bad.is_empty() {
        problems.push(format!(
            "⚠ Not an extension, left out: {}. Write rs, not *.rs or a.rs.",
            bad.join(" ")
        ));
    }
    if rule.extensions.is_empty() {
        problems.push("⚠ No extension yet: Y-Plore skips this line.".to_owned());
    }
    let duplicates = edit::duplicates(types, index);
    if !duplicates.is_empty() {
        let words: Vec<String> = duplicates
            .iter()
            .map(|(extension, at)| format!("{extension} (line {})", at + 1))
            .collect();
        problems.push(format!(
            "⚠ Already in an earlier line, which counts: {}.",
            words.join(", ")
        ));
    }
    if rule.look.is_default() {
        problems.push("⚠ Neither an icon nor a colour: Y-Plore skips this line.".to_owned());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_plore::settings::edit::Draft;

    #[test]
    fn a_line_says_what_y_plore_would_skip_or_ignore() {
        let mut draft = Draft::from(Settings::parse(y_plore::settings::DEFAULT_XML));
        assert!(problems(&draft.settings, 0, "txt md").is_empty());
        assert!(edit::apply(&mut draft, Edit::AddType));
        let new = draft.settings.list.types.len() - 2;
        assert!(edit::apply(&mut draft, Edit::TypeIcon(new, None)));
        let said = problems(&draft.settings, new, "");
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(edit::apply(
            &mut draft,
            Edit::TypeExtensions(new, "md a.b".into())
        ));
        let said = problems(&draft.settings, new, "md a.b");
        assert!(said[0].contains("a.b"), "{said:?}");
        assert!(said[1].contains("md (line 1)"), "{said:?}");
    }
}
