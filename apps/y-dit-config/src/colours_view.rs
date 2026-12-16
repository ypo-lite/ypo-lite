//! The Colours screen: the theme of each side, then what `<colors>` changes in
//! a scope, a swatch for each entry with its picker, and the preview.

use std::rc::Rc;

use windows_reactor::*;
use y_core::paint::Rgba;
use y_editor::config::Settings;
use y_editor::config::theme::{ColorsRule, Marks, NAMES, STYLED, painted};
use y_editor::sample;
use y_textedit::{Language, Theme};
use ypo_ui::prelude::*;

use crate::colours::{Change, Scope, chooses, color_in, marks_in};
use crate::edit::Edit;
use crate::preview::{Look, Preview};
use crate::problems;
use crate::themes::Themes;
use crate::{ConfigApp, Msg};

/// The title of each of [`NAMES`].
const TITLES: [&str; NAMES.len()] = [
    "Keywords",
    "Strings",
    "Comments",
    "Numbers",
    "Headings",
    "Links",
    "Code",
    "Strong",
    "Emphasis",
    "Background",
    "Text",
    "Caret",
    "Line numbers",
    "Spaces and breaks",
    "Selection",
    "Search matches",
    "Current line",
    "Matching brackets",
    "Scrollbar",
    "Scrollbar thumb",
    "Bookmarks",
    "Unsaved line",
];

/// The entries that are laid over the text, and so may be see-through.
const SEE_THROUGH: [&str; 4] = ["selection", "found", "current-line", "bracket"];

const SIDES: [(Option<bool>, &str); 3] =
    [(None, "Both"), (Some(false), "Light"), (Some(true), "Dark")];

/// The narrowest the settings and the preview are side by side.
const SETTINGS_WIDTH: f64 = 420.0;
const PREVIEW_WIDTH: f64 = 360.0;
/// The narrowest a swatch is.
const SWATCH_WIDTH: f64 = 110.0;

/// What the screen is drawn from.
pub struct Shown<'a> {
    pub settings: &'a Settings,
    pub scope: Scope,
    /// The entry whose picker is open.
    pub editing: Option<usize>,
    /// The themes there are.
    pub themes: &'a Themes,
    pub preview: &'a Preview,
}

/// The message a change to an entry is.
pub type Edited = Rc<dyn Fn(usize, Change) -> Msg>;

/// Swatches to choose from: of the settings, or of a theme file.
pub struct Palette<'a> {
    /// The `<colors>` that are changed.
    pub rules: &'a [ColorsRule],
    pub scope: Scope,
    /// The entry whose picker is open.
    pub editing: Option<usize>,
    /// What is painted now.
    pub theme: &'a Theme,
    /// What an entry with nothing chosen is called.
    pub unset: &'static str,
    pub edit: Edited,
}

impl Shown<'_> {
    /// The side of the window the colours are seen in.
    pub fn dark(&self) -> bool {
        self.scope.dark.unwrap_or(self.preview.dark)
    }

    /// The language they are seen in.
    pub fn language(&self) -> Language {
        self.scope
            .language
            .unwrap_or_else(|| self.preview.language())
    }

    /// What is painted now, and the side its colours are of.
    pub fn painted(&self) -> (bool, Theme) {
        let config = self.themes.config(self.settings);
        sample::painted_with(&config, self.language(), self.dark())
    }
}

fn hex(Rgba(r, g, b, a): Rgba) -> String {
    match a {
        255 => format!("#{r:02X}{g:02X}{b:02X}"),
        _ => format!("#{r:02X}{g:02X}{b:02X}{a:02X}"),
    }
}

fn to_ui(Rgba(r, g, b, a): Rgba) -> Color {
    Color { r, g, b, a }
}

/// How a button says to take a choice back.
fn undo_words(unset: &str) -> &'static str {
    match unset {
        "default" => "by default",
        _ => "as inherited",
    }
}

/// What a swatch says under it.
fn said(palette: &Palette<'_>, at: usize) -> String {
    let (color, marks) = painted(palette.theme, at);
    let set = color_in(palette.rules, palette.scope, at);
    let styled = marks_in(palette.rules, palette.scope, at);
    let mut words = match set {
        Some(own) if own.0 == color.0 && own.1 == color.1 && own.2 == color.2 => hex(color),
        Some(own) => format!("{}, not shown", hex(own)),
        None => palette.unset.to_owned(),
    };
    let names = ["bold", "italic", "underline"].into_iter().zip(marks);
    for (name, _) in names.filter(|(_, on)| *on && at < STYLED) {
        words.push(' ');
        words.push_str(name);
    }
    if set.is_none() && styled.is_some() {
        words = words.replacen(palette.unset, "styled", 1);
    }
    words
}

fn swatch(palette: &Palette<'_>, at: usize, context: &ViewContext<ConfigApp>) -> View {
    let (color, _) = painted(palette.theme, at);
    let chip: View = Border::new()
        .height(size::SWATCH_HEIGHT)
        .corner_radius(CornerRadius::uniform(radius::CONTROL))
        .border_thickness(Thickness::uniform(size::STROKE))
        .border_brush(ThemeBrush::CardStroke)
        .background(to_ui(color))
        .into();
    let line = |words: String| {
        text::caption(words)
            .text_wrapping(TextWrapping::NoWrap)
            .text_trimming(TextTrimming::CharacterEllipsis)
    };
    let body = Stack::vertical(space::XS)
        .child("title", line(TITLES[at].to_owned()))
        .child("chip", chip)
        .child("said", line(said(palette, at)).opacity(emphasis::SUBTLE));
    Button::new()
        .style(if palette.editing == Some(at) {
            ButtonStyle::Accent
        } else {
            ButtonStyle::Default
        })
        .fill()
        .horizontal_content_alignment(HorizontalAlignment::Stretch)
        .on_click(context.callback(move |()| Msg::OpenEditor(at)))
        .content(body)
        .tooltip(TITLES[at])
}

/// The styles of a text entry, and the way back from them.
fn styles(palette: &Palette<'_>, at: usize, context: &ViewContext<ConfigApp>) -> View {
    let (_, marks) = painted(palette.theme, at);
    let flip = |bit: usize, name: &str| {
        let edit = palette.edit.clone();
        labeled_switch(
            name,
            marks[bit],
            context.callback(move |on: bool| {
                let mut flipped: Marks = marks;
                flipped[bit] = on;
                edit(at, Change::Marks(Some(flipped)))
            }),
        )
    };
    let reset = marks_in(palette.rules, palette.scope, at)
        .is_some()
        .then(|| {
            let edit = palette.edit.clone();
            button(
                &format!("Styles {}", undo_words(palette.unset)),
                false,
                true,
                context.callback(move |()| edit(at, Change::Marks(None))),
            )
        });
    Stack::horizontal(space::L)
        .child("bold", flip(0, "Bold"))
        .child("italic", flip(1, "Italic"))
        .child("underline", flip(2, "Underline"))
        .maybe("reset", reset)
        .into()
}

/// The picker of the open entry. Cancel puts it back; Done keeps it.
fn picker(palette: &Palette<'_>, context: &ViewContext<ConfigApp>) -> Option<View> {
    let at = palette.editing.filter(|&at| at < NAMES.len())?;
    let (color, _) = painted(palette.theme, at);
    let picker: View = ColorPicker::new()
        .color(to_ui(color))
        .is_alpha_enabled(SEE_THROUGH.contains(&NAMES[at]))
        .on_color_changed(context.callback(|c: Color| Msg::Picked(Rgba(c.r, c.g, c.b, c.a))))
        .into();
    let reset = color_in(palette.rules, palette.scope, at)
        .is_some()
        .then(|| {
            let edit = palette.edit.clone();
            button(
                &format!("Colour {}", undo_words(palette.unset)),
                false,
                true,
                context.callback(move |()| edit(at, Change::Color(None))),
            )
        });
    let mut body = Stack::vertical(space::M).child("picker", picker);
    body = body.maybe("reset", reset);
    if at < STYLED {
        body = body.child("styles", styles(palette, at, context));
    }
    Some(editor(
        TITLES[at],
        body,
        context.callback(|()| Msg::CloseEditor { keep: false }),
        context.callback(|()| Msg::CloseEditor { keep: true }),
    ))
}

/// The swatches of the entries `range`, with the picker under them if the open
/// one is among them.
fn group(
    palette: &Palette<'_>,
    range: std::ops::Range<usize>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let open = palette.editing.is_some_and(|at| range.contains(&at));
    let swatches = AutoGrid::new(SWATCH_WIDTH)
        .max_columns(5)
        .items(range.map(|at| (NAMES[at], swatch(palette, at, context))))
        .build(viewport.inset(CARD_INSET));
    let picker = open.then(|| picker(palette, context)).flatten();
    card()
        .content(
            Stack::vertical(space::M)
                .child("swatches", swatches)
                .maybe("picker", picker),
        )
        .into()
}

/// The entries of code, then those of the editor.
pub fn swatch_groups(
    palette: &Palette<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> [View; 2] {
    [0..STYLED, STYLED..NAMES.len()].map(|range| group(palette, range, viewport, context))
}

/// A combo of all languages and each one.
pub fn language_choice(
    current: Option<Language>,
    chosen: impl Fn(Option<Language>) -> Msg + 'static,
    context: &ViewContext<ConfigApp>,
) -> View {
    let languages: Vec<Language> = Language::all().collect();
    let labels: Vec<&str> = std::iter::once("All languages")
        .chain(languages.iter().map(|language| language.name()))
        .collect();
    let at = match current {
        None => Some(0),
        Some(own) => languages.iter().position(|&l| l == own).map(|at| at + 1),
    };
    let picked = context.callback(move |index: Option<usize>| match index {
        Some(0) => chosen(None),
        Some(index) => languages
            .get(index - 1)
            .map_or(Msg::Ignored, |&language| chosen(Some(language))),
        None => Msg::Ignored,
    });
    combo(labels, at, picked).into()
}

fn theme_choice(shown: &Shown<'_>, side: usize, context: &ViewContext<ConfigApp>) -> View {
    let chosen = shown.settings.theme_names[side].as_deref();
    let mut names = shown.themes.names();
    // One the file names and that is not there is still what is chosen.
    if let Some(name) = chosen
        && !names.iter().any(|n| n.eq_ignore_ascii_case(name))
    {
        names.push(name.to_owned());
    }
    let at = match chosen {
        None => Some(0),
        Some(name) => names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name))
            .map(|at| at + 1),
    };
    let labels: Vec<String> = std::iter::once("None: the window's colours".to_owned())
        .chain(names.iter().cloned())
        .collect();
    let picked = context.callback(move |index: Option<usize>| match index {
        Some(0) => Msg::Edit(Edit::Theme(side, None)),
        Some(index) => match names.get(index - 1) {
            Some(name) => Msg::Edit(Edit::Theme(side, Some(name.clone()))),
            None => Msg::Ignored,
        },
        None => Msg::Ignored,
    });
    combo(labels, at, picked).into()
}

fn scope_choice(shown: &Shown<'_>, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let scope = shown.scope;
    let choices: Vec<Choice<'_>> = SIDES.iter().map(|(_, label)| Choice::new(label)).collect();
    let side = segmented(
        &choices,
        SIDES.iter().position(|(dark, _)| *dark == scope.dark),
        context.callback(move |at: usize| match SIDES.get(at) {
            Some(&(dark, _)) => Msg::Scope(Scope { dark, ..scope }),
            None => Msg::Ignored,
        }),
    );
    let language = language_choice(
        scope.language,
        move |language| Msg::Scope(Scope { language, ..scope }),
        context,
    );
    Stack::vertical(space::M)
        .child(
            "side",
            setting(
                "For",
                "Light colours, dark colours, or the same for both.",
                side,
                viewport,
            ),
        )
        .child(
            "language",
            setting(
                "In",
                "A language's colours are over those of all languages.",
                language,
                viewport,
            ),
        )
        .into()
}

/// The theme choices, the scope and the swatches.
fn settings_column(
    shown: &Shown<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let themes = Stack::vertical(space::M)
        .child(
            "light",
            setting(
                "Light theme",
                "Used while Windows is light.",
                theme_choice(shown, 0, context),
                viewport,
            ),
        )
        .child(
            "dark",
            setting(
                "Dark theme",
                "Used while Windows is dark.",
                theme_choice(shown, 1, context),
                viewport,
            ),
        );
    let mut themes = themes;
    for (at, key) in [(0, "light-problem"), (1, "dark-problem")] {
        if let Some(why) = problems::theme(shown.settings, shown.themes, at) {
            themes = themes.child(key, note(why));
        }
    }
    let (side, theme) = shown.painted();
    let mut changes =
        Stack::vertical(space::M).child("scope", scope_choice(shown, viewport, context));
    if shown.scope.dark.is_some_and(|dark| dark != side) {
        changes = changes.child(
            "other-side",
            note("The theme of this side is made for the other one: these colours are not used with it."),
        );
    }
    if !shown.settings.editor.colours {
        changes = changes.child(
            "no-colours",
            note("Code is not coloured (the Editor screen): the colours of code are not seen."),
        );
    }
    let scope = shown.scope;
    let palette = Palette {
        rules: &shown.settings.color_rules,
        scope,
        editing: shown.editing,
        theme: &theme,
        unset: "inherited",
        edit: Rc::new(move |at, change| Msg::Edit(Edit::Colour(scope, at, change))),
    };
    let [code, editor] = swatch_groups(&palette, viewport, context);
    let reset = chooses(&shown.settings.color_rules, scope).then(|| {
        button(
            "All of these as inherited",
            false,
            true,
            context.callback(move |()| Msg::Edit(Edit::ClearColours(scope))),
        )
    });
    changes = changes
        .child("code", code)
        .child("editor", editor)
        .maybe("reset", reset);
    Stack::vertical(space::XL)
        .child("themes", section("Themes", themes))
        .child("changes", section("Your changes", changes))
        .into()
}

pub fn view(shown: &Shown<'_>, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let split = Split::new(viewport)
        .min_widths(SETTINGS_WIDTH, PREVIEW_WIDTH)
        .weights(1.0, 1.0);
    let controls = settings_column(shown, split.primary(), context);
    let look = Look::of_colours(shown);
    let pane = shown.preview.pane(
        shown.settings,
        shown.themes.pair(shown.settings),
        look,
        split.secondary(),
        context,
    );
    let body: View = if split.is_side_by_side() {
        split.build(controls, pane)
    } else {
        Stack::vertical(space::XL)
            .child("preview", pane)
            .child("controls", controls)
            .into()
    };
    page(
        "Colours",
        "The theme of each side, and your own changes over it.",
        body,
    )
}
