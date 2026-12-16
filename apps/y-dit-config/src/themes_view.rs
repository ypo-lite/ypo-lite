//! The Themes screen: the themes there are, the one shown with its colours to
//! change if it is yours, and how it looks alone.

use std::rc::Rc;

use windows_reactor::*;
use y_editor::config::theme::{ThemeFile, ThemeText};
use y_editor::config::{Config, Settings};
use y_editor::sample::painted_with;
use y_textedit::Language;
use ypo_ui::prelude::*;

use crate::colours::{Change, Scope, chooses};
use crate::colours_view::{Palette, language_choice, swatch_groups};
use crate::preview::{Look, Preview};
use crate::themes::{Origin, ThemeEdit, Themes};
use crate::{ConfigApp, Msg, Undo};

/// The narrowest the themes and the preview are side by side.
const SETTINGS_WIDTH: f64 = 420.0;
const PREVIEW_WIDTH: f64 = 360.0;

/// What is shown, what is typed, and what is asked.
#[derive(Clone, Debug, Default)]
pub struct ThemesUi {
    /// The theme shown; `None` or gone: the one in use.
    pub shown: Option<String>,
    /// What is typed as its new name.
    pub name: Option<String>,
    /// The language whose colours are changed; `None`: all of them.
    pub language: Option<Language>,
    /// A theme in use, to be deleted if confirmed.
    pub confirm: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ThemesMsg {
    Show(String),
    Name(String),
    Language(Option<Language>),
    /// Delete, after asking if the settings name it.
    Delete(String),
    Keep,
    Edit(ThemeEdit),
}

/// The theme the screen shows.
pub fn shown(settings: &Settings, themes: &Themes, ui: &ThemesUi, dark: bool) -> Option<String> {
    let used = settings.theme_names[usize::from(dark)].as_ref();
    let names = themes.names();
    let there = |name: &&String| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    ui.shown
        .as_ref()
        .filter(there)
        .or_else(|| used.filter(there))
        .or_else(|| names.first())
        .cloned()
}

/// The sides of the window `name` is chosen for.
fn used_as(settings: &Settings, name: &str) -> Option<&'static str> {
    let [light, dark] = settings.theme_names.each_ref().map(|side| {
        side.as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    });
    match (light, dark) {
        (true, true) => Some("Used for light and dark"),
        (true, false) => Some("Used while Windows is light"),
        (false, true) => Some("Used while Windows is dark"),
        (false, false) => None,
    }
}

/// The settings, the theme alone over them: your own colours would hide its.
fn alone(settings: &Settings, theme: &ThemeText) -> (Settings, [Option<ThemeFile>; 2]) {
    let mut settings = settings.clone();
    settings.color_rules.clear();
    let file = Some(ThemeFile::from(theme));
    (settings, [file.clone(), file])
}

impl ConfigApp {
    pub(crate) fn themes_msg(&mut self, message: ThemesMsg) {
        let ui = &mut self.themes_ui;
        match message {
            ThemesMsg::Show(name) => {
                (ui.shown, ui.name, ui.confirm) = (Some(name), None, None);
                self.editing = None;
            }
            ThemesMsg::Name(name) => ui.name = Some(name),
            ThemesMsg::Language(language) => {
                ui.language = language;
                self.editing = None;
            }
            ThemesMsg::Delete(name) => {
                let used = self
                    .file
                    .as_ref()
                    .is_ok_and(|file| used_as(&file.settings, &name).is_some());
                match used {
                    true => ui.confirm = Some(name),
                    false => self.apply_theme_edit(ThemeEdit::Delete(name)),
                }
            }
            ThemesMsg::Keep => ui.confirm = None,
            ThemesMsg::Edit(edit) => self.apply_theme_edit(edit),
        }
    }

    pub(crate) fn apply_theme_edit(&mut self, edit: ThemeEdit) {
        let Ok(file) = &mut self.file else {
            return;
        };
        let removed = match edit {
            ThemeEdit::Delete(_) => Some("Deleted a theme"),
            ThemeEdit::Clear(..) => Some("Took a theme's colours away"),
            _ => None,
        };
        let before = removed.map(|label| Undo {
            label,
            file: file.clone(),
            themes: self.themes.clone(),
        });
        // Another theme than the one shown, or its name, from here on.
        let moves = matches!(
            edit,
            ThemeEdit::Duplicate(_) | ThemeEdit::Rename(..) | ThemeEdit::Delete(_)
        );
        let Some(name) = self.themes.apply(file, edit) else {
            return;
        };
        self.dirty = true;
        self.applied = None;
        if before.is_some() {
            self.undo = before;
        }
        if moves {
            (self.editing, self.themes_ui.confirm, self.themes_ui.name) = (None, None, None);
            self.themes_ui.shown = Some(name);
        }
    }

    /// The entry `at` as the shown theme paints it, and which theme that is.
    pub(crate) fn theme_painted(
        &self,
        settings: &Settings,
        at: usize,
    ) -> Option<(String, y_core::paint::Rgba)> {
        let name = shown(settings, &self.themes, &self.themes_ui, self.preview.dark)?;
        let text = self.themes.text(&name)?;
        let language = self
            .themes_ui
            .language
            .unwrap_or_else(|| self.preview.language());
        let (settings, pair) = alone(settings, &text);
        let mut config = Config::from(settings);
        config.themes = pair;
        let theme = painted_with(&config, language, text.dark).1;
        Some((name, y_editor::config::theme::painted(&theme, at).0))
    }
}

/// What the screen is drawn from.
pub struct Shown<'a> {
    pub settings: &'a Settings,
    pub themes: &'a Themes,
    pub ui: &'a ThemesUi,
    /// The entry whose picker is open.
    pub editing: Option<usize>,
    pub preview: &'a Preview,
}

fn send(context: &ViewContext<ConfigApp>, message: ThemesMsg) -> Callback<()> {
    context.callback(move |()| Msg::Themes(message.clone()))
}

fn said(origin: Origin) -> &'static str {
    match origin {
        Origin::Shipped => "Shipped",
        Origin::Own => "Yours",
        Origin::Over => "Yours, in place of the shipped one",
        Origin::Broken => "Not XML: left as it is",
    }
}

fn row(shown: &Shown<'_>, name: &str, current: bool, context: &ViewContext<ConfigApp>) -> Row {
    let origin = shown.themes.origin(name).unwrap_or(Origin::Broken);
    let mine = matches!(origin, Origin::Own | Origin::Over);
    let title: View = match current {
        true => text::strong(name).into(),
        false => text::body(name).into(),
    };
    let mut what = Stack::vertical(space::XXS).child("name", title);
    if let Some(used) = used_as(shown.settings, name) {
        what = what.child("used", text::caption(used).opacity(emphasis::SUBTLE));
    }
    let owned = name.to_owned();
    let actions = Stack::horizontal(space::XS)
        .child(
            "show",
            icon_button_enabled(
                if mine { Symbol::Edit } else { Symbol::Find },
                if mine { "Change it" } else { "Look at it" },
                true,
                send(context, ThemesMsg::Show(owned.clone())),
            ),
        )
        .child(
            "copy",
            icon_button_enabled(
                Symbol::Copy,
                "Duplicate",
                origin != Origin::Broken,
                send(
                    context,
                    ThemesMsg::Edit(ThemeEdit::Duplicate(owned.clone())),
                ),
            ),
        )
        .child(
            "delete",
            icon_button_enabled(
                Symbol::Delete,
                "Delete",
                mine,
                send(context, ThemesMsg::Delete(owned)),
            ),
        );
    Row::new(
        name.to_owned(),
        vec![
            what.into(),
            text::caption(said(origin)).into(),
            actions.into(),
        ],
    )
}

fn list(
    shown: &Shown<'_>,
    current: Option<&str>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let columns = [
        Column::flex("Theme", 160.0),
        Column::flex("", 140.0),
        Column::actions(3.0 * size::ICON_BUTTON + 2.0 * space::XS),
    ];
    let rows: Vec<Row> = shown
        .themes
        .names()
        .iter()
        .map(|name| row(shown, name, current == Some(name.as_str()), context))
        .collect();
    let table = Table::new(&columns)
        .rows(rows)
        .build(viewport.inset(CARD_INSET));
    card().content(table).into()
}

fn question(name: &str, context: &ViewContext<ConfigApp>) -> View {
    let delete = ThemesMsg::Edit(ThemeEdit::Delete(name.to_owned()));
    let answers = Stack::horizontal(space::S)
        .child("yes", button("Delete", true, true, send(context, delete)))
        .child(
            "no",
            button("Keep it", false, true, send(context, ThemesMsg::Keep)),
        );
    Stack::vertical(space::S)
        .child(
            "ask",
            note(format!(
                "y-dit.xml uses \"{name}\". Deleting it takes the name out: that side gets the window's colours."
            )),
        )
        .child("answers", answers)
        .into()
}

/// The name, to be changed.
fn name_field(
    shown: &Shown<'_>,
    name: &str,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let typed = shown.ui.name.as_deref().unwrap_or(name);
    let refusal = shown.themes.refusal(name, typed);
    let rename = ThemesMsg::Edit(ThemeEdit::Rename(name.to_owned(), typed.to_owned()));
    let entry = text_box(
        typed,
        "The theme's name",
        context.callback(|text: String| Msg::Themes(ThemesMsg::Name(text))),
    );
    let mut field = Stack::vertical(space::S).child(
        "name",
        setting(
            "Name",
            "y-dit.xml follows a new name, where it uses this theme.",
            entry,
            viewport,
        ),
    );
    if let Some(why) = refusal {
        field = field.child("why", note(why));
    }
    field
        .child(
            "rename",
            button(
                "Rename",
                false,
                refusal.is_none() && typed != name,
                send(context, rename),
            ),
        )
        .into()
}

/// The colours of one of yours.
fn changes(
    shown: &Shown<'_>,
    name: &str,
    theme: &ThemeText,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let language = shown.ui.language;
    let scope = Scope {
        dark: None,
        language,
    };
    let base = [Choice::new("Light"), Choice::new("Dark")];
    let owned = name.to_owned();
    let side = segmented(
        &base,
        Some(usize::from(theme.dark)),
        context.callback(move |at: usize| {
            Msg::Themes(ThemesMsg::Edit(ThemeEdit::Base(owned.clone(), at == 1)))
        }),
    );
    let languages = language_choice(
        language,
        |language| Msg::Themes(ThemesMsg::Language(language)),
        context,
    );
    let (settings, pair) = alone(shown.settings, theme);
    let mut config = Config::from(settings);
    config.themes = pair;
    let seen = language.unwrap_or_else(|| shown.preview.language());
    let painted = painted_with(&config, seen, theme.dark).1;
    let owned = name.to_owned();
    let palette = Palette {
        rules: &theme.rules,
        scope,
        editing: shown.editing,
        theme: &painted,
        unset: "default",
        edit: Rc::new(move |at, change: Change| {
            let edit = ThemeEdit::Colour(owned.clone(), scope, at, change);
            Msg::Themes(ThemesMsg::Edit(edit))
        }),
    };
    let [code, editor] = swatch_groups(&palette, viewport, context);
    let reset = chooses(&theme.rules, scope).then(|| {
        let clear = ThemeEdit::Clear(name.to_owned(), scope);
        button(
            "All of these by default",
            false,
            true,
            send(context, ThemesMsg::Edit(clear)),
        )
    });
    let mut body = Stack::vertical(space::M)
        .child(
            "base",
            setting(
                "Made for",
                "The window's colours it goes with, whatever side it is chosen for.",
                side,
                viewport,
            ),
        )
        .child(
            "language",
            setting(
                "In",
                "A language's colours are over those of all languages.",
                languages,
                viewport,
            ),
        );
    if theme.rules.iter().any(|rule| rule.language.is_some()) && language.is_none() {
        body = body.child(
            "own-languages",
            note(
                "Some languages have colours of their own here: choose one in \"In\" to see them.",
            ),
        );
    }
    body.child("code", code)
        .child("editor", editor)
        .maybe("reset", reset)
        .into()
}

/// The shown theme: its colours if it is yours, else what can be done with it.
fn details(
    shown: &Shown<'_>,
    name: &str,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let origin = shown.themes.origin(name);
    let text = shown.themes.text(name);
    let body: View = match (origin, &text) {
        (Some(Origin::Own | Origin::Over), Some(theme)) => Stack::vertical(space::L)
            .child("name", name_field(shown, name, viewport, context))
            .child("changes", changes(shown, name, theme, viewport, context))
            .into(),
        (Some(Origin::Shipped), _) => {
            let copy = ThemesMsg::Edit(ThemeEdit::Duplicate(name.to_owned()));
            Stack::vertical(space::M)
                .child(
                    "why",
                    note("A shipped theme is not changed: duplicate it to make your own."),
                )
                .child(
                    "copy",
                    button("Duplicate", false, true, send(context, copy)),
                )
                .into()
        }
        _ => note("This file is not XML. Correct it in a text editor, then Reload."),
    };
    section(name, body)
}

fn preview(
    shown: &Shown<'_>,
    name: &str,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let Some(theme) = shown.themes.text(name) else {
        return ypo_ui::layout::empty();
    };
    let selected = shown
        .editing
        .is_some_and(|at| y_editor::config::theme::NAMES.get(at) == Some(&"selection"));
    let look = Look::of_theme(theme.dark, shown.ui.language, selected, shown.editing);
    let (settings, pair) = alone(shown.settings, &theme);
    let pane = shown.preview.pane(&settings, pair, look, viewport, context);
    Stack::vertical(space::S)
        .child("pane", pane)
        .child(
            "alone",
            text::caption("The theme alone, without the changes of Colours."),
        )
        .into()
}

pub fn view(shown_now: &Shown<'_>, viewport: Viewport, context: &ViewContext<ConfigApp>) -> View {
    let current = shown(
        shown_now.settings,
        shown_now.themes,
        shown_now.ui,
        shown_now.preview.dark,
    );
    let split = Split::new(viewport)
        .min_widths(SETTINGS_WIDTH, PREVIEW_WIDTH)
        .weights(1.0, 1.0);
    let primary = split.primary();
    let mut column = Stack::vertical(space::L);
    if let Some(name) = &shown_now.ui.confirm {
        column = column.child("question", question(name, context));
    }
    column = column.child(
        "list",
        list(shown_now, current.as_deref(), primary, context),
    );
    if let Some(name) = &current {
        column = column.child(
            format!("theme/{name}"),
            details(shown_now, name, primary, context),
        );
    }
    let pane = current
        .as_deref()
        .map(|name| preview(shown_now, name, split.secondary(), context));
    let pane = pane.unwrap_or_else(ypo_ui::layout::empty);
    let body: View = if split.is_side_by_side() {
        split.build(column.into(), pane)
    } else {
        Stack::vertical(space::XL)
            .child("preview", pane)
            .child("themes", column)
            .into()
    };
    page(
        "Themes",
        "Your own themes, and the shipped ones to copy. Nothing is written until Save.",
        body,
    )
}
