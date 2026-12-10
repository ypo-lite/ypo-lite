//! Choosing an icon or a colour of the catalog by sight (plan, Phase 6.3), and
//! the pictures every screen draws them with.
//!
//! A field shows a button with the chosen entry's picture and name; it opens,
//! under the field, a grid of every entry of the catalog with *None* first.
//! One picker is open at a time ([`Pick`], held in `ConfigApp::picking`);
//! choosing closes it.
//!
//! A glyph is drawn in the text's colour: a `FontIcon` takes no foreground in
//! this `windows-reactor`. Where a colour goes with it, it is a swatch beside
//! it.

use std::path::Path;
use std::sync::Arc;

use windows_reactor::*;
use y_plore::look::{ColorDef, Source};
use y_plore::settings::Settings;
use y_plore::vcs::status::State;

use crate::file_icons::{FileIcon, FileIcons, picture_or, resolve};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// The pickers by name the screens have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    StartIcon,
    StartColor,
    FolderColor,
    TypeIcon(usize),
    TypeColor(usize),
    StateIcon(State),
    StateColor(State),
    /// The folders screens: a row of Favourites or Folder looks.
    FavouriteIcon(usize),
    FavouriteColor(usize),
    LookIcon(usize),
    LookColor(usize),
}

/// What draws pictures: the icons read from files, the folder that relative
/// paths start from, and the theme the colours are shown for.
#[derive(Clone, Copy)]
pub struct Pictures<'a> {
    pub icons: &'a FileIcons,
    pub base: &'a Path,
    pub dark: bool,
}

/// The size of a picture in a field or a table.
pub const PICTURE: f64 = 20.0;
/// The size of a choice in a picker's grid.
const CHOICE_MIN: f64 = 120.0;

/// The icon a catalog entry draws, `size` DIPs square.
pub fn icon_picture(source: &Source, pictures: Pictures<'_>, size: f64) -> View {
    match source {
        Source::Glyph(glyph) => Border::new()
            .width(size)
            .height(size)
            .content(
                FontIcon::new()
                    .glyph(glyph.to_string())
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
            .into(),
        Source::File { path, index } => {
            let icon = FileIcon {
                path: resolve(path, pictures.base),
                index: *index,
            };
            picture_or(pictures.icons.image(&icon, size), Symbol::Pictures, size)
        }
    }
}

/// A colour of the catalog as a swatch, in the theme's value.
pub fn swatch(color: &ColorDef, dark: bool, size: f64) -> View {
    let rgb = color.rgb(dark);
    Border::new()
        .width(size)
        .height(size)
        .corner_radius(CornerRadius::uniform(radius::CONTROL))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(ThemeBrush::CardStroke)
        .background(Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
        .vertical_alignment(VerticalAlignment::Center)
        .into()
}

/// A picture and a name, side by side.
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

/// An empty box the size of a picture: *None*'s.
fn no_picture(size: f64) -> View {
    Border::new().width(size).height(size).into()
}

/// The button of a field that picks an icon by name: the chosen one (or
/// `none`), opening the picker `pick`.
#[allow(clippy::too_many_arguments)]
pub fn icon_field_button(
    settings: &Settings,
    current: Option<&str>,
    none: &str,
    pick: Pick,
    open: bool,
    enabled: bool,
    pictures: Pictures<'_>,
    context: &ViewContext<ConfigApp>,
) -> View {
    let shown = match current {
        None => labelled(no_picture(PICTURE), none),
        Some(name) => match settings.catalog.icon(name) {
            Some(source) => labelled(icon_picture(source, pictures, PICTURE), name),
            None => labelled(no_picture(PICTURE), &format!("⚠ {name} (not in the list)")),
        },
    };
    field_button(shown, pick, open, enabled, context)
}

/// The button of a field that picks a colour by name; see
/// [`icon_field_button`].
#[allow(clippy::too_many_arguments)]
pub fn color_field_button(
    settings: &Settings,
    current: Option<&str>,
    none: &str,
    pick: Pick,
    open: bool,
    enabled: bool,
    pictures: Pictures<'_>,
    context: &ViewContext<ConfigApp>,
) -> View {
    let shown = match current {
        None => labelled(no_picture(PICTURE), none),
        Some(name) => match settings.catalog.color(name) {
            Some(color) => labelled(swatch(color, pictures.dark, PICTURE), name),
            None => labelled(no_picture(PICTURE), &format!("⚠ {name} (not in the list)")),
        },
    };
    field_button(shown, pick, open, enabled, context)
}

fn field_button(
    shown: View,
    pick: Pick,
    open: bool,
    enabled: bool,
    context: &ViewContext<ConfigApp>,
) -> View {
    Button::new()
        .is_enabled(enabled)
        .style(if open {
            ButtonStyle::Accent
        } else {
            ButtonStyle::Default
        })
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .on_click(context.callback(move |()| Msg::Pick((!open).then_some(pick))))
        .content(shown)
        .into()
}

/// The grid of every icon of the catalog, `none` first; a choice is `make`'s
/// message (the edit, which closes the picker).
pub fn icon_choices(
    settings: &Settings,
    current: Option<&str>,
    none: &str,
    pictures: Pictures<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
    make: impl Fn(Option<Arc<str>>) -> Msg + Clone + 'static,
) -> View {
    let entries = settings.catalog.icons.iter().map(|icon| {
        (
            icon.name.clone(),
            icon_picture(&icon.source, pictures, PICTURE),
        )
    });
    choices(none, current, entries, viewport, context, make)
}

/// The grid of every colour of the catalog; see [`icon_choices`].
pub fn color_choices(
    settings: &Settings,
    current: Option<&str>,
    none: &str,
    pictures: Pictures<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
    make: impl Fn(Option<Arc<str>>) -> Msg + Clone + 'static,
) -> View {
    let entries = settings
        .catalog
        .colors
        .iter()
        .map(|color| (color.name.clone(), swatch(color, pictures.dark, PICTURE)));
    choices(none, current, entries, viewport, context, make)
}

fn choices(
    none: &str,
    current: Option<&str>,
    entries: impl Iterator<Item = (Arc<str>, View)>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
    make: impl Fn(Option<Arc<str>>) -> Msg + Clone + 'static,
) -> View {
    let choice = |key: String, name: Option<Arc<str>>, shown: View, chosen: bool| {
        let make = make.clone();
        let view: View = Button::new()
            .style(if chosen {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .min_width(0.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Left)
            .on_click(context.callback(move |()| make(name.clone())))
            .content(shown)
            .into();
        (key, view)
    };
    let mut items = vec![choice(
        "-none".to_owned(),
        None,
        labelled(no_picture(PICTURE), none),
        current.is_none(),
    )];
    items.extend(entries.map(|(name, picture)| {
        let chosen = current.is_some_and(|c| c.eq_ignore_ascii_case(&name));
        choice(
            name.to_string(),
            Some(name.clone()),
            labelled(picture, &name),
            chosen,
        )
    }));
    Border::new()
        .padding(Thickness::uniform(space::S))
        .corner_radius(CornerRadius::uniform(radius::CONTROL))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(ThemeBrush::CardStroke)
        .content(
            AutoGrid::new(CHOICE_MIN)
                .max_columns(8)
                .gap(space::XS, space::XS)
                .items(items)
                .build(viewport.inset(space::S * 2.0)),
        )
        .into()
}
