//! The window frame around every screen: navigation pane, scrolling page
//! area, and the Save/Reload bar — and the one place that knows how wide
//! each of those is, so it can tell the screens how much width is left
//! for them ([`ShellLayout::content`]).
//!
//! The pane adapts to the window: a full 220px pane with labels on a wide
//! window, WinUI's 48px icon rail (`LeftCompact`, items show their name as
//! a tooltip) below [`EXPANDED_PANE_MIN_WINDOW`] — on a 700px window, the
//! labelled pane alone was eating almost a third of the width.

use crate::layout::keyed_views;
use crate::prelude::*;
use std::path::Path;
use std::rc::Rc;
use windows_reactor::*;

/// Window width from which the nav pane shows labels.
pub const EXPANDED_PANE_MIN_WINDOW: f64 = 1000.0;
const PANE_EXPANDED: f64 = 220.0;
/// WinUI's own `CompactPaneLength`.
const PANE_COMPACT: f64 = 48.0;
/// Room for the vertical scrollbar and `NavigationView`'s content border —
/// slack on the safe side, see [`Viewport`]'s note on approximate widths.
const CHROME_ALLOWANCE: f64 = 20.0;

/// WinUI's `Standard` title bar. It sits inside the client area, so the
/// window sizes below include it.
const TITLE_BAR_HEIGHT: f64 = 32.0;

/// Smallest window the content is designed for — below this the window
/// simply can't be resized. Everything must still work at this size.
pub const MIN_WINDOW: (f64, f64) = (560.0, 440.0 + TITLE_BAR_HEIGHT);
pub const INITIAL_WINDOW: (f64, f64) = (1180.0, 780.0 + TITLE_BAR_HEIGHT);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ShellLayout {
    pub pane_expanded: bool,
    /// Padding around the page content, each side.
    pub page_padding: f64,
    /// What a screen gets to lay itself out in.
    pub content: Viewport,
}

pub fn layout(window_width: f64) -> ShellLayout {
    let pane_expanded = window_width >= EXPANDED_PANE_MIN_WINDOW;
    let pane = if pane_expanded {
        PANE_EXPANDED
    } else {
        PANE_COMPACT
    };
    let rest = Viewport::new(window_width - pane - CHROME_ALLOWANCE);
    let page_padding = if rest.size_class() == SizeClass::Compact {
        space::L
    } else {
        space::XL
    };
    ShellLayout {
        pane_expanded,
        page_padding,
        content: rest.inset(page_padding),
    }
}

/// The root of a config app's window: WinUI's `TitleBar` over `body`.
///
/// A `Window` keeps the system-drawn caption unless the tree holds a
/// `TitleBar`, whose presence is what extends the content (and Mica) under
/// it. Every root the app can return goes through here: a tree without the
/// bar would put the system caption back.
///
/// No app icon, deliberately: `TitleBar` doesn't expose one here, and the
/// window icon would need an `.ico` file shipped next to the exe.
///
/// `title` should be the window's own title, so that the two can't disagree
/// (`single_instance::bring_to_front` finds the window by it).
pub fn window_frame(title: &str, body: impl Into<View>) -> View {
    let title_bar: View = TitleBar::new().title(title).grid_row(0).into();
    Grid::new()
        .rows([GridLength::Auto, GridLength::STAR])
        .keyed_children(keyed_views([
            ("title-bar", title_bar),
            ("body", cell(body, 1, 0)),
        ]))
        .into()
}

/// The pane's display-mode settings for `layout`.
pub fn pane_mode(nav: NavigationView, layout: ShellLayout) -> NavigationView {
    if layout.pane_expanded {
        nav.pane_display_mode(NavigationViewPaneDisplayMode::Left)
            .open_pane_length(PANE_EXPANDED)
            .is_pane_open(true)
    } else {
        nav.pane_display_mode(NavigationViewPaneDisplayMode::LeftCompact)
            .is_pane_open(false)
    }
    // Pinned in both modes: four peer sections don't need the hamburger to
    // open an overlay pane, nor a back button with nothing to go back to.
    .is_pane_toggle_button_visible(false)
    .is_back_button_visible(NavigationViewBackButtonVisible::Collapsed)
    .is_settings_visible(false)
}

/// An entry of the navigation pane: its icon and name.
pub fn nav_item(tag: &str, selected: bool, symbol: Symbol, name: impl Into<String>) -> View {
    NavigationViewItem::new()
        .tag(tag)
        .is_selected(selected)
        .icon(symbol)
        .content(text::body(name.into()))
        .into()
}

/// The navigation pane beside `content`. `items` are keyed by their tags, and
/// `on_selected` is given the tag chosen. `loaded` says which files were read,
/// each under its caption, at the foot of the pane; they only fit a labelled
/// one, so on the icon rail leave them to the status line's tooltip.
pub fn navigation<K: Into<Key>>(
    layout: ShellLayout,
    items: impl IntoIterator<Item = (K, View)>,
    content: View,
    loaded: &[(&str, &Path)],
    on_selected: Callback<Option<Rc<str>>>,
) -> View {
    let nav = pane_mode(NavigationView::new(), layout)
        .on_selected_tag_changed(on_selected)
        .keyed_menu_items(keyed_views(items))
        .content(content);
    if !layout.pane_expanded {
        return nav.into();
    }
    let files = loaded.iter().enumerate().fold(
        Stack::vertical(space::XXS),
        |files, (at, (caption, path))| {
            let path = text::caption(path.display().to_string()).opacity(emphasis::SUBTLE);
            files
                .child(format!("caption-{at}"), text::caption(*caption))
                .child(format!("path-{at}"), path)
        },
    );
    nav.pane_footer(
        Border::new()
            .padding(Thickness::uniform(space::M))
            .content(files),
    )
    .into()
}

/// The window's body: `content` taking the height that the [`action_bar`] does
/// not.
pub fn over_bar(content: View, bar: View) -> View {
    Grid::new()
        .rows([GridLength::STAR, GridLength::Auto])
        .keyed_children(keyed_views([("content", content), ("bar", bar)]))
        .into()
}

/// A screen's view, padded and vertically scrolling. The horizontal axis
/// never scrolls — screens reflow to the width they're given instead.
pub fn page_frame(screen: View, layout: ShellLayout) -> View {
    scroll_y(
        Border::new()
            .padding(Thickness::xy(layout.page_padding, space::XL))
            .content(screen),
    )
}

/// Like [`page_frame`], but without the scroll: for a screen that scrolls
/// its own panes so the others stay in view. The screen gets the window's
/// height and must give it to something (a `Star` row), or nothing scrolls.
pub fn page_frame_pinned(screen: View, layout: ShellLayout) -> View {
    Border::new()
        .padding(Thickness::xy(layout.page_padding, space::XL))
        .content(screen)
        .into()
}

/// What [`action_bar`] shows besides the buttons every app has.
pub struct BarStatus<'a> {
    pub text: &'a str,
    /// Tooltip of the status line (the full text, the file path).
    pub detail: &'a str,
    /// `false` paints the status dot as an error.
    pub healthy: bool,
    /// Enables Save.
    pub dirty: bool,
    /// Tooltip of the Save button: what saving does to the file.
    pub save_tooltip: &'a str,
    /// Shown between the status and the buttons: an Undo link, an inline
    /// confirmation.
    pub extra: Option<View>,
    /// Small controls for the screen showing (a "show comments" toggle),
    /// right after the status.
    pub tools: Option<View>,
}

/// The "Start with Windows" switch for [`BarStatus::tools`]: the same control
/// and wording in every config app. It acts on the registry at once rather
/// than with Save, because it is not part of the app's file.
pub fn startup_toggle(on: bool, on_toggle: Callback<bool>) -> View {
    labeled_switch("Start with Windows", on, on_toggle)
}

/// A question asked in the bar, for [`BarStatus::extra`]: `yes` and `no` are
/// the two buttons' words and what each does, `yes` being the one stressed.
pub fn bar_question(
    question: &str,
    (yes, on_yes): (&str, Callback<()>),
    (no, on_no): (&str, Callback<()>),
) -> View {
    Stack::horizontal(space::S)
        .child("ask", text::body(question))
        .child("yes", button(yes, true, true, on_yes))
        .child("no", button(no, false, true, on_no))
        .into()
}

/// Asked before a reload throws away what was not saved.
pub fn discard_question(on_discard: Callback<()>, on_keep: Callback<()>) -> View {
    bar_question(
        "Discard unsaved changes?",
        ("Discard", on_discard),
        ("Keep editing", on_keep),
    )
}

/// What was just lost, and the way back, for [`BarStatus::extra`].
pub fn bar_undo(label: &str, on_undo: Callback<()>) -> View {
    Stack::horizontal(space::S)
        .child("what", text::body(label))
        .child("undo", button("Undo", false, true, on_undo))
        .into()
}

/// The status / Reload / Save bar along the bottom of the window — one for
/// the whole app, so an edit on one screen can be saved from another.
pub fn action_bar(bar: BarStatus<'_>, on_reload: Callback<()>, on_save: Callback<()>) -> View {
    let BarStatus {
        text: status,
        detail: status_detail,
        healthy,
        dirty,
        save_tooltip,
        extra,
        tools,
    } = bar;
    let status: View = Stack::horizontal(space::S)
        .child(
            "dot",
            dot(if healthy {
                ThemeBrush::Accent
            } else {
                ThemeBrush::SystemCritical
            }),
        )
        .child(
            "text",
            text::single_line(status).vertical_alignment(VerticalAlignment::Center),
        )
        .into();
    let status = status.tooltip(status_detail);

    // A Grid, not a horizontal StackPanel: the status takes what's left
    // after the buttons and trims, instead of pushing them off the window.
    let status_cell = Border::new()
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0)
        .content(status);
    let mut cells: Vec<(&str, View)> = vec![("status", status_cell.into())];
    if let Some(tools) = tools {
        cells.push(("tools", cell(tools, 0, 1)));
    }
    if let Some(extra) = extra {
        cells.push(("extra", cell(extra, 0, 2)));
    }
    cells.push((
        "reload",
        cell(button("Reload from disk", false, true, on_reload), 0, 3),
    ));
    cells.push((
        "save",
        cell(
            button("Save", true, dirty, on_save).tooltip(save_tooltip),
            0,
            4,
        ),
    ));

    let row: View = Grid::new()
        .columns([
            GridLength::STAR,
            GridLength::Auto,
            GridLength::Auto,
            GridLength::Auto,
            GridLength::Auto,
        ])
        .column_spacing(space::S)
        .keyed_children(keyed_views(cells))
        .into();

    Border::new()
        .padding(Thickness::xy(space::L, space::S + 2.0))
        .border_thickness(Thickness::new(0.0, size::STROKE, 0.0, 0.0))
        .border_brush(ThemeBrush::CardStroke)
        .grid_row(1)
        .content(row)
        .into()
}

/// The problems a load recorded instead of stopping, above whichever screen
/// is showing. `title` says how many and of what; `advice` is what the
/// user should know before saving (whether a save keeps or drops what the
/// problems describe) — saying so before the first save is the point.
pub fn warnings_banner(
    title: String,
    advice: &str,
    warnings: &[String],
    on_close: Callback<()>,
) -> View {
    const SHOWN: usize = 6;
    let mut lines: Vec<&str> = warnings.iter().take(SHOWN).map(String::as_str).collect();
    let more = warnings.len().saturating_sub(SHOWN);
    let more_line = format!("…and {more} more.");
    if more > 0 {
        lines.push(&more_line);
    }

    InfoBar::new()
        .severity(InfoBarSeverity::Warning)
        .is_open(true)
        .is_closable(true)
        .on_closed(on_close)
        .title(title)
        .message(format!("{advice}\n{}", lines.join("\n")))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pane_collapses_to_a_rail_on_narrow_windows() {
        assert!(layout(1200.0).pane_expanded);
        assert!(!layout(900.0).pane_expanded);
    }

    #[test]
    fn content_is_what_remains_after_pane_padding_and_chrome() {
        let wide = layout(1200.0);
        assert_eq!(
            wide.content.width,
            1200.0 - PANE_EXPANDED - CHROME_ALLOWANCE - 2.0 * space::XL
        );
        let narrow = layout(MIN_WINDOW.0);
        assert_eq!(
            narrow.content.width,
            MIN_WINDOW.0 - PANE_COMPACT - CHROME_ALLOWANCE - 2.0 * space::L
        );
    }
}
