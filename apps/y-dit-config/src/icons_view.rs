//! The tab icons, on the Tabs screen: a row for each rule with its editor.

use windows_reactor::*;
use y_editor::config::Settings;
use y_editor::config::tabicons::{self, IconRule, Target};
use ypo_ui::prelude::*;

use crate::edit::Edit;
use crate::icons::{IconChange, Kind, free_languages, look, problem};
use crate::{ConfigApp, Msg};

const COLUMNS: [Column; 3] = [
    Column::flex("For", 180.0),
    Column::flex("Icon", 140.0),
    Column::actions(ACTIONS_WIDTH),
];
const ACTIONS_WIDTH: f64 = 2.0 * size::ICON_BUTTON + space::XS;
/// The narrowest a choice of symbol or colour is usable at.
const CHOICE: f64 = 120.0;
/// The font of the symbols; the second is Windows 10's.
const SYMBOL_FONT: &str = "Segoe Fluent Icons, Segoe MDL2 Assets";
/// What a custom colour starts as.
const CUSTOM: &str = "#808080";

const KINDS: [(Kind, &str); 3] = [
    (Kind::Language, "A language"),
    (Kind::Extension, "Extensions"),
    (Kind::Name, "A file name"),
];

/// What the screen is drawn from.
pub struct Shown<'a> {
    pub settings: &'a Settings,
    /// The rule whose editor is open.
    pub editing: Option<usize>,
    /// What is typed in that editor.
    pub draft: &'a str,
    /// Whether the window is dark: a named colour has a value for each side.
    pub dark: bool,
}

fn icon_edit(at: usize, change: IconChange) -> Msg {
    Msg::Edit(Edit::Icon(at, change))
}

fn colour(rgb: u32) -> Color {
    Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn symbol(character: char, rgb: u32) -> View {
    TextBlock::new()
        .text(character.to_string())
        .font_family(SYMBOL_FONT)
        .foreground(colour(rgb))
        .vertical_alignment(VerticalAlignment::Center)
        .into()
}

fn dot(rgb: u32) -> View {
    Border::new()
        .width(space::L)
        .height(space::L)
        .corner_radius(CornerRadius::uniform(radius::CONTROL))
        .background(colour(rgb))
        .vertical_alignment(VerticalAlignment::Center)
        .into()
}

fn labelled(picture: View, name: &str) -> View {
    Stack::horizontal(space::S)
        .child("picture", picture)
        .child(
            "name",
            text::body(name)
                .text_wrapping(TextWrapping::NoWrap)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .vertical_alignment(VerticalAlignment::Center),
        )
        .into()
}

/// What a rule is for, in words.
fn targets(rule: &IconRule) -> String {
    let words: Vec<String> = rule
        .on
        .iter()
        .map(|target| match target {
            Target::Language(own) => own.name().to_owned(),
            Target::Extension(own) => format!(".{own}"),
            Target::Name(own) => own.clone(),
        })
        .collect();
    words.join(" ")
}

/// A button of a grid of choices, making `change` to the rule at `at`.
fn choice(
    shown: View,
    chosen: bool,
    (at, change): (usize, IconChange),
    context: &ViewContext<ConfigApp>,
) -> View {
    Button::new()
        .style(if chosen {
            ButtonStyle::Accent
        } else {
            ButtonStyle::Default
        })
        .min_width(0.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .on_click(context.callback(move |()| icon_edit(at, change.clone())))
        .content(shown)
        .into()
}

fn what_for(
    shown: &Shown<'_>,
    at: usize,
    rule: &IconRule,
    context: &ViewContext<ConfigApp>,
) -> View {
    let kind = Kind::of(rule);
    let choices: Vec<Choice<'_>> = KINDS.iter().map(|(_, label)| Choice::new(label)).collect();
    let kinds = segmented(
        &choices,
        KINDS.iter().position(|(own, _)| *own == kind),
        context.callback(move |index: usize| match KINDS.get(index) {
            Some(&(kind, _)) => icon_edit(at, IconChange::Kind(kind)),
            None => Msg::Ignored,
        }),
    );
    let value: View = match kind {
        Kind::Language => {
            let free: Vec<_> = free_languages(shown.settings, at).collect();
            let chosen = free
                .iter()
                .position(|&own| rule.on.contains(&Target::Language(own)));
            let labels: Vec<&str> = free.iter().map(|own| own.name()).collect();
            let picked = context.callback(move |index: Option<usize>| {
                match index.and_then(|index| free.get(index)) {
                    Some(&own) => icon_edit(at, IconChange::Language(own)),
                    None => Msg::Ignored,
                }
            });
            field("Language", combo(labels, chosen, picked))
        }
        Kind::Extension | Kind::Name => {
            let (label, example) = match kind {
                Kind::Extension => ("Extensions, with spaces between", "log txt"),
                _ => ("File name", "Cargo.lock"),
            };
            let typed = context.callback(|text: String| Msg::Draft(text));
            field(label, text_box(shown.draft, example, typed))
        }
    };
    let wrong = (kind != Kind::Language)
        .then(|| problem(shown.settings, at, kind, shown.draft))
        .flatten()
        .map(note);
    Stack::vertical(space::S)
        .child("kind", kinds)
        .child(kind_key(kind), value)
        .maybe("problem", wrong)
        .into()
}

/// A control of its own for each kind.
fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Language => "language",
        Kind::Extension => "extension",
        Kind::Name => "name",
    }
}

fn symbols(
    shown: &Shown<'_>,
    at: usize,
    rule: &IconRule,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let rgb = look(shown.settings, rule).rgb(shown.dark);
    let own = rule.symbol.as_deref();
    let mut items = Vec::new();
    // Not without a colour: the rule would give nothing.
    if rule.color.is_some() {
        let none = text::body("The language's").into();
        let pick = (at, IconChange::Symbol(None));
        items.push(("-none", choice(none, own.is_none(), pick, context)));
    }
    for (name, character) in tabicons::symbols() {
        let chosen = own.is_some_and(|own| own.eq_ignore_ascii_case(name));
        let pick = (at, IconChange::Symbol(Some(name.to_owned())));
        let shown = labelled(symbol(character, rgb), name);
        items.push((name, choice(shown, chosen, pick, context)));
    }
    AutoGrid::new(CHOICE)
        .max_columns(6)
        .gap(space::XS, space::XS)
        .items(items)
        .build(viewport)
}

fn colours(
    shown: &Shown<'_>,
    at: usize,
    rule: &IconRule,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let own = rule.color.as_deref();
    let custom = own.filter(|written| written.starts_with('#'));
    let mut items = Vec::new();
    if rule.symbol.is_some() {
        let none = text::body("The language's").into();
        let pick = (at, IconChange::Color(None));
        items.push(("-none", choice(none, own.is_none(), pick, context)));
    }
    for (name, light, dark) in tabicons::colours() {
        let chosen = own.is_some_and(|own| own.eq_ignore_ascii_case(name));
        let pick = (at, IconChange::Color(Some(name.to_owned())));
        let shown = labelled(dot(if shown.dark { dark } else { light }), name);
        items.push((name, choice(shown, chosen, pick, context)));
    }
    let other = custom.unwrap_or(CUSTOM);
    let rgb = tabicons::colour_of(other).map_or(0, |(light, _)| light);
    let pick = (at, IconChange::Color(Some(other.to_owned())));
    let shown_other = labelled(dot(rgb), "Another");
    items.push((
        "-other",
        choice(shown_other, custom.is_some(), pick, context),
    ));
    let grid = AutoGrid::new(CHOICE)
        .max_columns(6)
        .gap(space::XS, space::XS)
        .items(items)
        .build(viewport);
    let picker = custom.map(|written| -> View {
        let was = colour(tabicons::colour_of(written).map_or(0, |(light, _)| light));
        ColorPicker::new()
            .color(was)
            .is_alpha_enabled(false)
            .on_color_changed(context.callback(move |c: Color| {
                // The picker reports the colour it was given when it opens.
                if (c.r, c.g, c.b) == (was.r, was.g, was.b) {
                    return Msg::Ignored;
                }
                let written = format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b);
                icon_edit(at, IconChange::Color(Some(written)))
            }))
            .into()
    });
    Stack::vertical(space::M)
        .child("grid", grid)
        .maybe("picker", picker)
        .into()
}

fn fields(
    shown: &Shown<'_>,
    at: usize,
    rule: &IconRule,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    Stack::vertical(space::L)
        .child("for", what_for(shown, at, rule, context))
        .child(
            "symbol",
            field("Symbol", symbols(shown, at, rule, viewport, context)),
        )
        .child(
            "colour",
            field("Colour", colours(shown, at, rule, viewport, context)),
        )
        .into()
}

fn row(
    shown: &Shown<'_>,
    at: usize,
    rule: &IconRule,
    inside: Viewport,
    context: &ViewContext<ConfigApp>,
) -> Row {
    let gives = look(shown.settings, rule);
    let words = match (&rule.symbol, &rule.color) {
        (Some(symbol), Some(colour)) => format!("{symbol}, {colour}"),
        (symbol, colour) => symbol
            .clone()
            .or_else(|| colour.clone())
            .unwrap_or_default(),
    };
    let icon = labelled(symbol(gives.symbol, gives.rgb(shown.dark)), &words);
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
                context.callback(move |()| Msg::Edit(Edit::RemoveIcon(at))),
            ),
        )
        .into();
    let detail = (shown.editing == Some(at)).then(|| {
        editor(
            format!("The icon of {}", targets(rule)),
            fields(shown, at, rule, inside, context),
            context.callback(|()| Msg::CloseEditor { keep: false }),
            context.callback(|()| Msg::CloseEditor { keep: true }),
        )
    });
    let cells = vec![text::body(targets(rule)).into(), icon, actions];
    Row::new(at.to_string(), cells).detail(detail)
}

pub fn view(shown: &Shown<'_>, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let table = Table::new(&COLUMNS).empty_message("Every tab has its language's icon.");
    let inside = table.detail_viewport(viewport).inset(CARD_INSET);
    let rows: Vec<Row> = shown
        .settings
        .icon_rules
        .iter()
        .enumerate()
        .map(|(at, rule)| row(shown, at, rule, inside, context))
        .collect();
    Stack::vertical(space::M)
        .child(
            "about",
            text::caption(
                "A tab has its language's symbol and colour. A rule changes them; one for a file name wins over one for an \
                 extension, which wins over one for a language.",
            ),
        )
        .child("table", table.rows(rows).build(viewport))
        .child(
            "add",
            add_button("Add an icon", context.callback(|()| Msg::AddIcon)),
        )
        .into()
}
