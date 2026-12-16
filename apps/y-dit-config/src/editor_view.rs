//! The Editor screen: `<editor>` (but the themes, which are on Colours) and
//! `<show>`, with the preview of what they make.

use windows_reactor::*;
use y_editor::config::theme::ThemeFile;
use y_editor::config::{FONT_SIZE, FONT_WEIGHT, LETTER_SPACING, LINE_HEIGHT, Settings, TAB_WIDTH};
use y_textedit::WrapIndent;
use ypo_ui::prelude::*;

use crate::edit::Edit;
use crate::preview::{Look, Preview};
use crate::problems;
use crate::widgets::{decimal, range, row, toggle};
use crate::{ConfigApp, Msg};

const INDENTS: &[(bool, &str)] = &[(false, "Tabs"), (true, "Spaces")];

const WRAP_INDENTS: &[(WrapIndent, &str)] = &[
    (WrapIndent::Auto, "Automatic"),
    (WrapIndent::Indent, "Under the indent"),
    (WrapIndent::Left, "At the left"),
];

fn face(
    settings: &Settings,
    faces: &[String],
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let face = &settings.editor.face;
    let typed = context.callback(|name: String| Msg::Edit(Edit::Font(name)));
    let picked = {
        let faces = faces.to_vec();
        context.callback(move |index: Option<usize>| {
            match index.and_then(|index| faces.get(index)) {
                Some(name) => Msg::Edit(Edit::Font(name.clone())),
                None => Msg::Ignored,
            }
        })
    };
    let font = AutoGrid::new(FONT_FIELD)
        .max_columns(2)
        .items([
            (
                "typed",
                field("Name", text_box(&face.font, "Consolas", typed)),
            ),
            (
                "installed",
                field(
                    "Installed monospaced fonts",
                    combo(
                        faces.iter().cloned(),
                        faces.iter().position(|name| *name == face.font),
                        picked,
                    ),
                ),
            ),
        ])
        .build(viewport.inset(CARD_INSET));
    Stack::vertical(space::M)
        .child(
            "font",
            setting_wide("Font", "The face of the text, monospaced.", font),
        )
        .maybe("font-problem", problems::face(faces, &face.font).map(note))
        .child(
            "size",
            setting_wide(
                "Size",
                "In device-independent pixels.",
                range(
                    context,
                    face.size as usize,
                    (*FONT_SIZE.start() as usize, *FONT_SIZE.end() as usize),
                    Edit::FontSize,
                ),
            ),
        )
        .child(
            "weight",
            setting_wide(
                "Weight",
                "100 is thin, 400 the usual one, 700 bold.",
                range(
                    context,
                    usize::from(face.weight),
                    (*FONT_WEIGHT.start() as usize, *FONT_WEIGHT.end() as usize),
                    Edit::Weight,
                ),
            ),
        )
        .child(
            "line-height",
            setting_wide(
                "Line height",
                "Times the size.",
                decimal(context, face.line_height, LINE_HEIGHT, Edit::LineHeight),
            ),
        )
        .child(
            "spacing",
            setting_wide(
                "Letter spacing",
                "Pixels added to each character.",
                decimal(context, face.letter_spacing, LETTER_SPACING, Edit::Spacing),
            ),
        )
        .into()
}

/// The narrowest a font's name is usable at.
const FONT_FIELD: f64 = 220.0;

/// A yes-or-no setting: its key, title, description, value and edit.
type Switch<'a> = (&'a str, &'a str, &'a str, bool, fn(bool) -> Edit);

/// A card for each of them.
fn switches<const N: usize>(
    list: [Switch<'_>; N],
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> Vec<(String, View)> {
    list.into_iter()
        .map(|(key, title, description, on, make)| {
            let card = setting(title, description, toggle(context, on, make), viewport);
            (key.to_owned(), card)
        })
        .collect()
}

fn indentation(settings: &Settings, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let options = &settings.editor;
    let more = switches(
        [
            (
                "detect",
                "Follow a file's own indentation",
                "A code file is indented as its own lines are.",
                options.detect_indent,
                Edit::DetectIndent,
            ),
            (
                "auto-indent",
                "Enter keeps the indentation",
                "Shift+Enter does not. Off: the other way round.",
                options.auto_indent,
                Edit::AutoIndent,
            ),
            (
                "auto-close",
                "Close brackets and quotes",
                "An opening one brings its closing one.",
                options.auto_close,
                Edit::AutoClose,
            ),
        ],
        viewport,
        context,
    );
    let mut cards = Stack::vertical(space::M)
        .child(
            "width",
            setting_wide(
                "Tab width",
                "The cells a tab takes, and the width of one indent.",
                range(
                    context,
                    options.tab_width,
                    (*TAB_WIDTH.start() as usize, *TAB_WIDTH.end() as usize),
                    Edit::TabWidth,
                ),
            ),
        )
        .child(
            "indent",
            setting(
                "Indent with",
                "What Tab and the indent of a block write.",
                row(context, INDENTS, options.indent_spaces, Edit::IndentSpaces),
                viewport,
            ),
        );
    for (key, card) in more {
        cards = cards.child(key, card);
    }
    cards.into()
}

fn wrapping(settings: &Settings, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let options = &settings.editor;
    let choices: Vec<Choice<'_>> = WRAP_INDENTS
        .iter()
        .map(|(_, label)| match options.wrap {
            true => Choice::new(label),
            false => Choice::disabled(label, "Long lines are not wrapped"),
        })
        .collect();
    let starts = segmented(
        &choices,
        crate::widgets::position(WRAP_INDENTS, options.wrap_indent),
        context.callback(|index: usize| match WRAP_INDENTS.get(index) {
            Some((value, _)) => Msg::Edit(Edit::WrapIndent(*value)),
            None => Msg::Ignored,
        }),
    );
    Stack::vertical(space::M)
        .child(
            "wrap",
            setting(
                "Wrap long lines",
                "They go on the next rows rather than off the window.",
                toggle(context, options.wrap, Edit::Wrap),
                viewport,
            ),
        )
        .child(
            "wrap-indent",
            setting(
                "The next rows start",
                "Automatic: under the indent in code, at the left in text and Markdown.",
                starts,
                viewport,
            ),
        )
        .into()
}

fn shown(settings: &Settings, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let options = &settings.editor;
    let first = switches(
        [
            (
                "colours",
                "Colour the code",
                "By the file's language.",
                options.colours,
                Edit::Colours,
            ),
            (
                "line-numbers",
                "Line numbers",
                "In a margin left of the text.",
                options.line_numbers,
                Edit::LineNumbers,
            ),
            (
                "changed-lines",
                "Mark unsaved lines",
                "A bar in the margin, until the file is saved.",
                options.changed_lines,
                Edit::ChangedLines,
            ),
            (
                "current-line",
                "Mark the caret's line",
                "A band behind it.",
                options.current_line,
                Edit::CurrentLine,
            ),
        ],
        viewport,
        context,
    );
    let second = switches(
        [
            (
                "whitespace",
                "Spaces and tabs",
                "Shown as dots and arrows.",
                options.show_whitespace,
                Edit::Whitespace,
            ),
            (
                "eol",
                "Line breaks",
                "Shown at the end of each line.",
                options.show_eol,
                Edit::Eol,
            ),
            (
                "control",
                "Control characters",
                "Control and invisible characters are shown.",
                options.show_control,
                Edit::Control,
            ),
        ],
        viewport,
        context,
    );
    let mut cards = Stack::vertical(space::M);
    for (key, card) in first.into_iter().chain(second) {
        cards = cards.child(key, card);
    }
    cards.into()
}

/// The narrowest the settings and the preview are side by side.
const SETTINGS_WIDTH: f64 = 420.0;
const PREVIEW_WIDTH: f64 = 360.0;

fn settings_column(
    settings: &Settings,
    faces: &[String],
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    Stack::vertical(space::XL)
        .child(
            "face",
            section("Face", face(settings, faces, viewport, context)),
        )
        .child(
            "indent",
            section("Indentation", indentation(settings, viewport, context)),
        )
        .child(
            "wrap",
            section("Wrapping", wrapping(settings, viewport, context)),
        )
        .child(
            "shown",
            section("Shown", shown(settings, viewport, context)),
        )
        .into()
}

/// The screen; the preview comes with the themes of each side.
pub fn view(
    settings: &Settings,
    faces: &[String],
    (preview, themes): (&Preview, [Option<ThemeFile>; 2]),
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let split = Split::new(viewport)
        .min_widths(SETTINGS_WIDTH, PREVIEW_WIDTH)
        .weights(1.0, 1.0);
    let controls = settings_column(settings, faces, split.primary(), context);
    let pane = preview.pane(
        settings,
        themes,
        Look::default(),
        split.secondary(),
        context,
    );
    // Stacked, the preview comes first, so that a change is seen without
    // scrolling past every setting.
    let body: View = if split.is_side_by_side() {
        split.build(controls, pane)
    } else {
        Stack::vertical(space::XL)
            .child("preview", pane)
            .child("controls", controls)
            .into()
    };
    page(
        "Editor",
        "The face, indentation, wrapping and what is shown.",
        body,
    )
}
