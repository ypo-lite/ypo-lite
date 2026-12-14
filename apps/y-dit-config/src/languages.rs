//! The Languages screen: the `<language>` elements, a row each with its editor.
//! What an editor leaves empty is as on the Editor screen.

use windows_reactor::*;
use y_editor::config::{
    FONT_SIZE, FONT_WEIGHT, LETTER_SPACING, LINE_HEIGHT, Settings, SettingsFile,
};
use y_textedit::{Face, Language, LanguageFont};
use ypo_ui::prelude::*;

use crate::edit::{Edit, LanguageEdit, shown, unused_languages};
use crate::problems;
use crate::themes::Themes;
use crate::widgets::whole;
use crate::{ConfigApp, Msg};

/// The row whose editor is open, and what to go back to if it is cancelled.
pub struct Editing {
    pub at: usize,
    pub before: SettingsFile,
    pub themes: Themes,
    /// Whether there was anything to save before it opened.
    pub dirty: bool,
}

const COLUMNS: [Column; 4] = [
    Column::flex("Language", 120.0),
    Column::flex("Font", 160.0),
    Column::flex("Size", 60.0),
    Column::actions(ACTIONS_WIDTH),
];
const ACTIONS_WIDTH: f64 = 2.0 * size::ICON_BUTTON + space::XS;
/// The narrowest a field of the editor is usable at.
const FIELD: f64 = 180.0;

fn edit(at: usize, change: LanguageEdit) -> Msg {
    Msg::Edit(Edit::Language(at, change))
}

/// A number that may be left to the Editor screen: an empty box.
fn optional(
    context: &ViewContext<ConfigApp>,
    at: usize,
    value: Option<f64>,
    (low, high): (f64, f64),
    make: fn(Option<f64>) -> LanguageEdit,
) -> NumberBox {
    number_box(
        value,
        low,
        high,
        context.callback(move |value: Option<f64>| edit(at, make(value))),
    )
}

/// The fields of one language's face.
fn fields(
    at: usize,
    own: &LanguageFont,
    settings: &Settings,
    faces: &[String],
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let base: &Face = &settings.editor.face;
    let offered: Vec<Language> = Language::all()
        .filter(|&language| {
            language == own.language || unused_languages(settings).any(|free| free == language)
        })
        .collect();
    let language = combo(
        offered.iter().map(|language| language.name()),
        offered
            .iter()
            .position(|&language| language == own.language),
        {
            let offered = offered.clone();
            context.callback(move |index: Option<usize>| {
                match index.and_then(|index| offered.get(index)) {
                    Some(&language) => edit(at, LanguageEdit::Language(language)),
                    None => Msg::Ignored,
                }
            })
        },
    );
    // The first entry takes the font away again.
    let installed: Vec<String> = std::iter::once("As on Editor".to_owned())
        .chain(faces.iter().cloned())
        .collect();
    let chosen = match &own.font {
        None => Some(0),
        Some(name) => faces.iter().position(|face| face == name).map(|at| at + 1),
    };
    let picked = {
        let faces = faces.to_vec();
        context.callback(move |index: Option<usize>| match index {
            Some(0) => edit(at, LanguageEdit::Font(None)),
            Some(index) => match faces.get(index - 1) {
                Some(name) => edit(at, LanguageEdit::Font(Some(name.clone()))),
                None => Msg::Ignored,
            },
            None => Msg::Ignored,
        })
    };
    let typed = text_box(
        own.font.as_deref().unwrap_or_default(),
        &base.font,
        context.callback(move |name: String| edit(at, LanguageEdit::Font(Some(name)))),
    );
    let mut items = vec![
        ("language", field("Language", language)),
        ("font", field("Font", typed)),
        (
            "installed",
            field("Installed fonts", combo(installed, chosen, picked)),
        ),
    ];
    items.extend(numbers(at, own, base, context));
    AutoGrid::new(FIELD)
        .max_columns(3)
        .items(items)
        .build(viewport)
}

/// The fields of the numbers: empty where the Editor screen's one is used,
/// which the label says.
fn numbers(
    at: usize,
    own: &LanguageFont,
    base: &Face,
    context: &ViewContext<ConfigApp>,
) -> [(&'static str, View); 4] {
    let range =
        |range: std::ops::RangeInclusive<u32>| (f64::from(*range.start()), f64::from(*range.end()));
    let span = |(low, high): (f32, f32)| (f64::from(low), f64::from(high));
    let inherited = |what: &str, value: f64| format!("{what} (else {value})");
    [
        (
            "size",
            field(
                &inherited("Size", shown(base.size)),
                optional(
                    context,
                    at,
                    own.size.map(shown),
                    range(FONT_SIZE),
                    LanguageEdit::Size,
                ),
            ),
        ),
        (
            "weight",
            field(
                &inherited("Weight", f64::from(base.weight)),
                optional(
                    context,
                    at,
                    own.weight.map(f64::from),
                    range(FONT_WEIGHT),
                    LanguageEdit::Weight,
                ),
            ),
        ),
        (
            "line-height",
            field(
                &inherited("Line height", shown(base.line_height)),
                optional(
                    context,
                    at,
                    own.line_height.map(shown),
                    span(LINE_HEIGHT),
                    LanguageEdit::LineHeight,
                ),
            ),
        ),
        (
            "spacing",
            field(
                &inherited("Letter spacing", shown(base.letter_spacing)),
                optional(
                    context,
                    at,
                    own.letter_spacing.map(shown),
                    span(LETTER_SPACING),
                    LanguageEdit::Spacing,
                ),
            ),
        ),
    ]
}

/// What a row says of a language's face.
fn summary(own: &LanguageFont) -> (String, String) {
    let same = || "as on Editor".to_owned();
    let font = own.font.clone().unwrap_or_else(same);
    let size = own
        .size
        .map_or_else(same, |size| whole(f64::from(size)).to_string());
    (font, size)
}

pub fn view(
    settings: &Settings,
    faces: &[String],
    editing: Option<usize>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let table = Table::new(&COLUMNS).empty_message("No language has a face of its own.");
    let inside = table.detail_viewport(viewport).inset(CARD_INSET);
    let rows: Vec<Row> = settings
        .editor
        .fonts
        .iter()
        .enumerate()
        .map(|(at, own)| {
            let (font, size) = summary(own);
            let mut said = Stack::vertical(space::XXS).child("font", text::body(font));
            if let Some(why) = own
                .font
                .as_deref()
                .and_then(|name| problems::face(faces, name))
            {
                said = said.child("problem", text::caption(why));
            }
            let detail = (editing == Some(at)).then(|| {
                editor(
                    format!("The face of {}", own.language.name()),
                    fields(at, own, settings, faces, inside, context),
                    context.callback(|()| Msg::CloseEditor { keep: false }),
                    context.callback(|()| Msg::CloseEditor { keep: true }),
                )
            });
            let actions = Stack::horizontal(space::XS)
                .child(
                    "edit",
                    icon_button(
                        Symbol::Edit,
                        "Edit",
                        context.callback(move |()| Msg::OpenEditor(at)),
                    ),
                )
                .child(
                    "delete",
                    icon_button(
                        Symbol::Delete,
                        "Delete",
                        context.callback(move |()| Msg::Edit(Edit::RemoveLanguage(at))),
                    ),
                )
                .into();
            Row::new(
                at.to_string(),
                vec![
                    text::body(own.language.name()).into(),
                    said.into(),
                    text::body(size).into(),
                    actions,
                ],
            )
            .detail(detail)
        })
        .collect();
    let mut body = Stack::vertical(space::M).child("table", table.rows(rows).build(viewport));
    if unused_languages(settings).next().is_some() {
        body = body.child(
            "add",
            add_button("Add a language", context.callback(|()| Msg::AddLanguage)),
        );
    }
    page(
        "Languages",
        "A face of its own for a language. What is left empty is as on Editor.",
        body,
    )
}
