//! The glyph picker: the glyphs of the icon font WinUI draws a `FontIcon`
//! with, as a grid of buttons a page at a time.
//!
//! The list is the font's own ([`icon_font_glyphs`]): GDI says which
//! private-use characters Segoe Fluent Icons (or, on Windows 10, Segoe MDL2
//! Assets) draws, so nothing is written by hand and nothing shows as an empty
//! box. The font has no names for its glyphs: each button's tooltip is its
//! code, which is what a settings file writes (`E734`).
//!
//! Pages keep the window light: 1500-odd buttons at once would make every
//! render slow. The caller holds the page (it changes with
//! [`GlyphGridEvents::on_page`]); [`glyph_page_of`] gives the page of the
//! glyph chosen, to open on it.

use std::sync::OnceLock;

use crate::controls::{arrow_button, button};
use crate::layout::{AutoGrid, Stack};
use crate::text;
use crate::tokens::{size, space};
use crate::viewport::Viewport;
use windows_reactor::*;

/// The icon fonts WinUI's `FontIcon` draws with, first found first.
pub const ICON_FONTS: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];

/// Glyphs per page.
pub const GLYPH_PAGE: usize = 120;

/// The private-use characters of the first of [`ICON_FONTS`] installed, in
/// order. Asked of the font once; empty if none is installed.
pub fn icon_font_glyphs() -> &'static [char] {
    static GLYPHS: OnceLock<Vec<char>> = OnceLock::new();
    GLYPHS.get_or_init(|| {
        let codes: Vec<char> = (0xE000u32..=0xF8FF).filter_map(char::from_u32).collect();
        ICON_FONTS
            .iter()
            .find_map(|face| y_core::font::has_glyphs(face, &codes))
            .map(|has| {
                codes
                    .iter()
                    .zip(has)
                    .filter(|(_, has)| *has)
                    .map(|(code, _)| *code)
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// How many pages `count` glyphs take; at least one.
pub fn glyph_pages(count: usize) -> usize {
    count.div_ceil(GLYPH_PAGE).max(1)
}

/// The page `glyph` is on (the first page if it is not there).
pub fn glyph_page_of(glyphs: &[char], glyph: Option<char>) -> usize {
    glyph
        .and_then(|glyph| glyphs.iter().position(|g| *g == glyph))
        .map_or(0, |at| at / GLYPH_PAGE)
}

/// A glyph's code as a settings file writes it: `E734`.
pub fn glyph_code(glyph: char) -> String {
    format!("{:04X}", glyph as u32)
}

/// What the grid reports.
pub struct GlyphGridEvents {
    /// A glyph was clicked.
    pub on_pick: Callback<char>,
    /// Another page was asked for.
    pub on_page: Callback<usize>,
}

/// Page `page` of `glyphs`, `selected` in the Accent style, with the pages'
/// arrows under it. The glyphs are in the text's colour: a `FontIcon` takes no
/// foreground in this `windows-reactor`.
pub fn glyph_grid(
    glyphs: &[char],
    selected: Option<char>,
    page: usize,
    viewport: Viewport,
    events: GlyphGridEvents,
) -> View {
    if glyphs.is_empty() {
        return text::caption(
            "No icon font found (Segoe Fluent Icons or Segoe MDL2 Assets): type the glyph's code instead.",
        )
        .into();
    }
    let pages = glyph_pages(glyphs.len());
    let page = page.min(pages - 1);
    let shown = &glyphs[page * GLYPH_PAGE..((page + 1) * GLYPH_PAGE).min(glyphs.len())];
    let on_pick = events.on_pick;
    let grid = AutoGrid::new(size::ICON_CHOICE)
        .max_columns(20)
        .gap(space::XS, space::XS)
        .keep_columns()
        .items(shown.iter().map(|&glyph| {
            let icon = FontIcon::new().glyph(glyph.to_string());
            let pick = on_pick.clone();
            let choice: View = Button::new()
                .style(if selected == Some(glyph) {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Default
                })
                .min_width(0.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .on_click(Callback::new(move |()| {
                    let _ = pick.call(glyph);
                }))
                .content(icon)
                .tooltip(glyph_code(glyph));
            (glyph as u32, choice)
        }))
        .build(viewport);

    let on_page = events.on_page;
    let (back, next) = (on_page.clone(), on_page.clone());
    let pager = Stack::horizontal(space::S)
        .child(
            "back",
            arrow_button(
                true,
                "Previous page",
                page > 0,
                Callback::new(move |()| {
                    let _ = back.call(page.saturating_sub(1));
                }),
            ),
        )
        .child(
            "where",
            text::caption(format!(
                "Page {} of {pages} · {} glyphs",
                page + 1,
                glyphs.len()
            ))
            .vertical_alignment(VerticalAlignment::Center),
        )
        .child(
            "next",
            arrow_button(
                false,
                "Next page",
                page + 1 < pages,
                Callback::new(move |()| {
                    let _ = next.call(page + 1);
                }),
            ),
        )
        .maybe(
            "chosen",
            selected
                .filter(|glyph| glyph_page_of(glyphs, Some(*glyph)) != page)
                .map(|glyph| {
                    let to = glyph_page_of(glyphs, Some(glyph));
                    button(
                        "Go to the chosen one",
                        false,
                        true,
                        Callback::new(move |()| {
                            let _ = on_page.call(to);
                        }),
                    )
                }),
        );
    Stack::vertical(space::S)
        .child("grid", grid)
        .child("pager", pager)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_and_the_page_of_a_glyph() {
        let glyphs: Vec<char> = (0xE700u32..0xE700 + 250)
            .filter_map(char::from_u32)
            .collect();
        assert_eq!(glyph_pages(0), 1);
        assert_eq!(glyph_pages(glyphs.len()), 3);
        assert_eq!(glyph_page_of(&glyphs, Some('\u{E700}')), 0);
        assert_eq!(glyph_page_of(&glyphs, Some(glyphs[GLYPH_PAGE])), 1);
        assert_eq!(glyph_page_of(&glyphs, Some('a')), 0, "not there: the first");
        assert_eq!(glyph_page_of(&glyphs, None), 0);
        assert_eq!(glyph_code('\u{E734}'), "E734");
    }
}
