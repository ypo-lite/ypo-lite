//! The Cut and copy screen (plan, Phase 5.3): `<marks>`, how the file list
//! marks the files cut or copied. One card per mark: a preview, the
//! ready-made style to start from, then each part, which changes it.
//!
//! The preview is an approximation (D5): WinUI draws it, not y-plore's
//! painter. The colours are the catalog's for the theme Windows uses now; the
//! accent is WinUI's.

use windows_reactor::*;
use y_plore::ipc::Screen;
use y_plore::settings::Settings;
use y_plore::settings::marks::{Bar, MarkColor, MarkIcon, MarkStyle, STYLES};

use crate::edit::{Edit, MarkKind};
use crate::simple::{FIELD_MIN, color_names};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

const STYLE_LABELS: [&str; 5] = ["Bar", "Tint", "Text", "Explorer", "None"];

const BARS: [(Bar, &str); 4] = [
    (Bar::None, "None"),
    (Bar::Solid, "Solid"),
    (Bar::Dashed, "Dashed"),
    (Bar::Dotted, "Dotted"),
];

const ICONS: [(MarkIcon, &str); 3] = [
    (MarkIcon::Normal, "Normal"),
    (MarkIcon::Faded, "Faded"),
    (MarkIcon::Own, "y-plore's fading"),
];

/// The preview row's height, about a file list row's.
const ROW_HEIGHT: f64 = 32.0;

pub fn marks_view(
    settings: &Settings,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let dark = y_core::theme::is_dark();
    let body = Stack::vertical(space::XL)
        .child(
            "about",
            text::caption(
                "While the clipboard holds them, wherever they were put there (Explorer too). Esc in the \
                 list cancels a cut. With high contrast, the system's colours are used instead.",
            ),
        )
        .child(
            "cut",
            section(
                "A file cut (Ctrl+X)",
                mark_card(MarkKind::Cut, settings, dark, viewport, context),
            ),
        )
        .child(
            "copy",
            section(
                "A file copied (Ctrl+C)",
                mark_card(MarkKind::Copy, settings, dark, viewport, context),
            ),
        );
    page(
        crate::screens::title(Screen::Marks),
        crate::screens::lede(Screen::Marks),
        body,
    )
}

/// The ready-made style `style` is, if it is one exactly.
pub fn preset_of(style: &MarkStyle, kind: MarkKind) -> Option<usize> {
    STYLES
        .iter()
        .position(|name| MarkStyle::preset(name, kind.is_cut()).as_ref() == Some(style))
}

fn mark_card(
    kind: MarkKind,
    settings: &Settings,
    dark: bool,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let style = kind.get(settings);
    let preset = preset_of(style, kind);
    let presets: Vec<Choice<'_>> = STYLE_LABELS
        .iter()
        .map(|label| Choice::new(label))
        .collect();
    let start = segmented(
        &presets,
        preset,
        context.callback(move |index: usize| match STYLES.get(index) {
            Some(name) => Msg::Edit(Edit::MarkPreset(kind, name)),
            None => Msg::Ignored,
        }),
    );
    let start_about = match preset {
        Some(_) => "A ready-made look. Changing a part below makes it your own.",
        None => {
            "Your own look: choosing a ready-made one replaces every part below (Undo gives it back)."
        }
    };

    let bars: Vec<Choice<'_>> = BARS.iter().map(|(_, label)| Choice::new(label)).collect();
    let bar = segmented(
        &bars,
        BARS.iter().position(|(bar, _)| *bar == style.bar),
        context.callback(move |index: usize| match BARS.get(index) {
            Some((bar, _)) => Msg::Edit(Edit::MarkBar(kind, *bar)),
            None => Msg::Ignored,
        }),
    );
    let icons: Vec<Choice<'_>> = ICONS.iter().map(|(_, label)| Choice::new(label)).collect();
    let icon = segmented(
        &icons,
        ICONS.iter().position(|(icon, _)| *icon == style.icon),
        context.callback(move |index: usize| match ICONS.get(index) {
            Some((icon, _)) => Msg::Edit(Edit::MarkIcon(kind, *icon)),
            None => Msg::Ignored,
        }),
    );

    let names = color_names(settings);
    let bar_color: View = color_combo(&names, false, Some(&style.color), context, move |color| {
        color.map(|color| Edit::MarkBarColor(kind, color))
    })
    .is_enabled(style.bar != Bar::None)
    .into();
    let fill: View = color_combo(
        &names,
        true,
        style.background.as_ref(),
        context,
        move |color| Some(Edit::MarkBackground(kind, color)),
    )
    .into();
    let opacity: View = number_box(
        Some(style.opacity as f64),
        5.0,
        60.0,
        context.callback(move |value: Option<f64>| match value {
            Some(value) => Msg::Edit(Edit::MarkOpacity(kind, crate::edit::whole(value))),
            None => Msg::Ignored,
        }),
    )
    .is_enabled(style.background.is_some())
    .into();
    let text_color: View = color_combo(&names, true, style.text.as_ref(), context, move |color| {
        Some(Edit::MarkText(kind, color))
    })
    .into();
    let card_viewport = viewport.inset(CARD_INSET);
    let colours = AutoGrid::new(FIELD_MIN).max_columns(4).items([
        ("bar-color", field("Bar colour", bar_color)),
        ("fill", field("Fill", fill)),
        ("opacity", field("Fill opacity (%)", opacity)),
        ("text", field("Name colour", text_color)),
    ]);

    card()
        .content(
            Stack::vertical(space::M)
                .child("preview", preview(style, settings, dark))
                .child(
                    "start",
                    Stack::vertical(space::XS)
                        .child("field", field("Start from", start))
                        .child("about", text::caption(start_about)),
                )
                .child("bar", field("Bar at the left edge", bar))
                .child("colours", colours.build(card_viewport))
                .child("icon", field("The file's icon", icon)),
        )
        .into()
}

/// A drop-down of the mark colours: the accent and the catalog's `names`,
/// with *None* first if `none`. `make` turns the choice into an edit.
fn color_combo(
    names: &[std::sync::Arc<str>],
    none: bool,
    current: Option<&MarkColor>,
    context: &ViewContext<ConfigApp>,
    make: impl Fn(Option<MarkColor>) -> Option<Edit> + 'static,
) -> ComboBox {
    let mut options: Vec<Option<MarkColor>> = Vec::new();
    if none {
        options.push(None);
    }
    options.push(Some(MarkColor::Accent));
    options.extend(
        names
            .iter()
            .map(|name| Some(MarkColor::Named(name.clone()))),
    );
    let labels: Vec<String> = options
        .iter()
        .map(|option| match option {
            None => "None".to_owned(),
            Some(MarkColor::Accent) => "Accent".to_owned(),
            Some(MarkColor::Named(name)) => name.to_string(),
        })
        .collect();
    let chosen = options.iter().position(|option| option.as_ref() == current);
    combo(
        labels,
        chosen,
        context.callback(move |index: Option<usize>| {
            match index
                .and_then(|index| options.get(index))
                .and_then(|option| make(option.clone()))
            {
                Some(edit) => Msg::Edit(edit),
                None => Msg::Ignored,
            }
        }),
    )
}

/// The brush of a mark colour: the catalog's colour for the theme, the accent
/// for the accent or a name the catalog has not (as y-plore draws it).
fn brush(color: &MarkColor, settings: &Settings, dark: bool, accent: ThemeBrush) -> Brush {
    match color {
        MarkColor::Named(name) => match settings.catalog.color(name) {
            Some(def) => {
                let rgb = def.rgb(dark);
                Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).into()
            }
            None => accent.into(),
        },
        MarkColor::Accent => accent.into(),
    }
}

/// A file list row with the mark, drawn by WinUI.
fn preview(style: &MarkStyle, settings: &Settings, dark: bool) -> View {
    let bar_brush = brush(&style.color, settings, dark, ThemeBrush::Accent);
    let segments = |length: f64, gap: f64| -> View {
        let count = (ROW_HEIGHT / (length + gap)).floor() as usize;
        Stack::vertical(gap)
            .children((0..count).map(|at| {
                (
                    at,
                    Border::new()
                        .width(3.0)
                        .height(length)
                        .background(bar_brush),
                )
            }))
            .into()
    };
    let bar: Option<View> = match style.bar {
        Bar::None => None,
        Bar::Solid => Some(
            Border::new()
                .width(3.0)
                .height(ROW_HEIGHT)
                .background(bar_brush)
                .into(),
        ),
        Bar::Dashed => Some(segments(5.0, 3.0)),
        Bar::Dotted => Some(segments(2.0, 2.0)),
    };
    let icon_opacity = match style.icon {
        MarkIcon::Normal => 1.0,
        MarkIcon::Faded => 0.5,
        MarkIcon::Own => 0.35,
    };
    let icon = SymbolIcon::new()
        .symbol(Symbol::Document)
        .opacity(icon_opacity)
        .vertical_alignment(VerticalAlignment::Center);
    let mut name = text::body("Report.docx").vertical_alignment(VerticalAlignment::Center);
    if let Some(color) = &style.text {
        name = name.foreground(brush(color, settings, dark, ThemeBrush::AccentText));
    }

    let mut children: Vec<(&str, View)> = Vec::new();
    if let Some(color) = &style.background {
        let fill = Border::new()
            .background(brush(color, settings, dark, ThemeBrush::Accent))
            .opacity(style.opacity as f64 / 100.0)
            .grid_column(0)
            .grid_column_span(5);
        children.push(("fill", fill.into()));
    }
    if let Some(bar) = bar {
        children.push(("bar", cell(bar, 0, 0)));
    }
    children.push(("icon", cell(icon, 0, 2)));
    children.push(("name", cell(name, 0, 4)));
    let row: View = Grid::new()
        .columns([
            GridLength::Pixel(3.0),
            GridLength::Pixel(space::S),
            GridLength::Auto,
            GridLength::Pixel(space::S),
            GridLength::STAR,
        ])
        .height(ROW_HEIGHT)
        .keyed_children(ypo_ui::layout::keyed_views(children))
        .into();
    Stack::vertical(space::XS)
        .child("row", row)
        .child(
            "about",
            text::caption(
                "A preview, close to what y-plore draws: the real one is in the file list.",
            ),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_a_ready_made_style_until_a_part_changes() {
        let settings = Settings::parse(y_plore::settings::DEFAULT_XML).settings;
        assert_eq!(preset_of(&settings.marks.cut, MarkKind::Cut), Some(0));
        assert_eq!(preset_of(&settings.marks.copied, MarkKind::Copy), Some(0));
        let mut changed = settings.marks.cut.clone();
        changed.bar = Bar::Dotted;
        assert_eq!(preset_of(&changed, MarkKind::Cut), None);
        // Explorer's copy shows nothing, which is also "none": the first counts.
        let explorer = MarkStyle::preset("explorer", false).unwrap();
        assert_eq!(preset_of(&explorer, MarkKind::Copy), Some(3));
        assert_eq!(STYLES.len(), STYLE_LABELS.len());
    }
}
