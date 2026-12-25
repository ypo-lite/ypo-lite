//! Input controls, pre-configured the one way this app uses each.
//!
//! Every constructor here:
//! - calls [`Fill::fill`], so the control fills its cell and centres
//!   vertically whatever its native default alignment is;
//! - takes a [`Callback`] (build one with `context.callback(...)`) rather
//!   than a `ViewContext`, so `ui` never depends on the app's `Msg`;
//! - returns the concrete builder when the result is still one bare native
//!   control (`ComboBox`, `NumberBox`, `TextBox`) so the caller can chain
//!   `.is_enabled(..)` and friends — and a `View` once it has content or a
//!   tooltip, because `.content(..)` is what turns a builder into a `View`.
//!   Those take what a caller would have chained (`enabled`, `accent`) as
//!   parameters instead.

use crate::layout::{Fill, Stack, cell, keyed_views};
use crate::text;
use crate::tokens::{emphasis, font, radius, size, space};
use windows_reactor::*;

/// A dropdown over plain strings, reporting the chosen index.
pub fn combo<S: Into<String>>(
    items: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    on_change: Callback<Option<usize>>,
) -> ComboBox {
    ComboBox::new()
        .items_source(items.into_iter().map(|item| -> String { item.into() }))
        .selected_index(selected)
        .on_selection_changed(on_change)
        .fill()
}

/// Where `value` is in a table of values and their names.
pub fn position<T: PartialEq>(options: &[(T, &'static str)], value: T) -> Option<usize> {
    options.iter().position(|(option, _)| *option == value)
}

/// The names of such a table, in order.
pub fn labels<T>(options: &[(T, &'static str)]) -> Vec<&'static str> {
    options.iter().map(|(_, label)| *label).collect()
}

/// A [`combo`] over values with names, reporting the value chosen.
pub fn combo_of<T: Clone + PartialEq + 'static>(
    options: &'static [(T, &'static str)],
    current: T,
    on_pick: Callback<T>,
) -> View {
    let chosen = Callback::new(move |index: Option<usize>| {
        if let Some((value, _)) = index.and_then(|index| options.get(index)) {
            on_pick.call(value.clone());
        }
    });
    combo(labels(options), position(options, current), chosen).into()
}

/// The same as a [`segmented`] row, for a few short names.
pub fn segmented_of<T: Clone + PartialEq + 'static>(
    options: &'static [(T, &'static str)],
    current: T,
    on_pick: Callback<T>,
) -> View {
    let choices: Vec<Choice<'_>> = options
        .iter()
        .map(|(_, label)| Choice::new(label))
        .collect();
    let chosen = Callback::new(move |index: usize| {
        if let Some((value, _)) = options.get(index) {
            on_pick.call(value.clone());
        }
    });
    segmented(&choices, position(options, current), chosen)
}

/// A numeric field. `value: None` shows an empty box — what a group's
/// "inherit the default" override looks like.
pub fn number_box(
    value: Option<f64>,
    minimum: f64,
    maximum: f64,
    on_change: Callback<Option<f64>>,
) -> NumberBox {
    NumberBox::new()
        .minimum(minimum)
        .maximum(maximum)
        .value(value)
        .on_value_changed(on_change)
        .fill()
}

/// A slider for feel plus a number box for an exact value, side by side —
/// a slider alone can't easily land on 700 rather than 694.
///
/// Both report through their own callback (the slider's never-empty `f64`,
/// the box's `Option<f64>`); map both to the same message. **WinUI fires
/// `ValueChanged` when a value is first set**, not only on user input, so
/// the message handler must ignore a value equal to the current one or
/// merely opening the screen marks it dirty.
pub fn range_input(
    value: f64,
    minimum: f64,
    maximum: f64,
    step: f64,
    on_slide: Callback<f64>,
    on_type: Callback<Option<f64>>,
) -> View {
    let slider = Slider::new()
        .minimum(minimum)
        .maximum(maximum)
        .step_frequency(step)
        .value(value)
        .on_value_changed(on_slide)
        .fill();
    Grid::new()
        .columns([GridLength::STAR, GridLength::Pixel(RANGE_NUMBER_WIDTH)])
        .column_spacing(space::M)
        .keyed_children(keyed_views([
            ("slider", cell(slider, 0, 0)),
            (
                "number",
                cell(number_box(Some(value), minimum, maximum, on_type), 0, 1),
            ),
        ]))
        .into()
}

/// Width of [`range_input`]'s number box — four digits plus WinUI's own
/// text-box padding.
const RANGE_NUMBER_WIDTH: f64 = 96.0;

/// A single-line text field.
pub fn text_box(text: impl AsRef<str>, placeholder: &str, on_change: Callback<String>) -> TextBox {
    TextBox::new()
        .text(text)
        .placeholder_text(placeholder)
        .on_text_changed(move |text: std::rc::Rc<str>| {
            on_change.call(text.to_string());
        })
        .fill()
}

/// An on/off switch without WinUI's built-in "On"/"Off" caption, and
/// without its 154px style `MinWidth` — which is what made the old Hotkeys
/// "Steal" column spill into its neighbour. Just the 40px track.
///
/// The on/off slots get a zero-size `Border`, not `View::empty()`: an empty
/// fragment has no native element, so the crate sets the slot to `null` —
/// and a `null` `OnContent` is precisely what makes WinUI fall back to its
/// localized default text ("Activé"/"Désactivé"), which then got cropped.
pub fn switch(is_on: bool, on_toggle: Callback<bool>) -> View {
    switch_enabled(is_on, true, on_toggle)
}

/// A [`switch`] that can be greyed out; say why next to it.
pub fn switch_enabled(is_on: bool, enabled: bool, on_toggle: Callback<bool>) -> View {
    let nothing = || -> View { Border::new().width(0.0).height(0.0).into() };
    ToggleSwitch::new()
        .is_on(is_on)
        .is_enabled(enabled)
        .on_toggled(on_toggle)
        .min_width(0.0)
        .fill()
        .on_content(nothing())
        .off_content(nothing())
        .into()
}

/// A switch with its description beside it — clicking the text toggles it
/// too, which a separate `TextBlock` next to a [`switch`] wouldn't do.
pub fn labeled_switch(label: &str, is_on: bool, on_toggle: Callback<bool>) -> View {
    let label = || -> View { text::body(label).into() };
    ToggleSwitch::new()
        .is_on(is_on)
        .on_toggled(on_toggle)
        .min_width(0.0)
        .fill()
        .on_content(label())
        .off_content(label())
        .into()
}

/// A two-state chip (a modifier: Win/Ctrl/Alt/Shift; a key on the key
/// picker). Fills its cell, so chips in an [`crate::layout::AutoGrid`]
/// are all one width.
pub fn chip(label: &str, checked: bool, enabled: bool, on_toggle: Callback<bool>) -> View {
    ToggleButton::new()
        .is_checked(checked)
        .is_enabled(enabled)
        .on_is_checked_changed(move |checked: Option<bool>| {
            on_toggle.call(checked.unwrap_or(false));
        })
        .min_width(0.0)
        .fill()
        .content(label)
        .into()
}

/// Icon-only button with a tooltip naming what it does — the edit/delete
/// buttons in table rows.
///
/// Deliberately *not* given a fixed width/height: `SymbolIcon` always
/// draws its glyph at 20px, and `Button` keeps its native ~11px side
/// padding — this crate version exposes neither a `Button` padding nor an
/// icon size builder — so a 32×32 box left ~10px for a 20px glyph and
/// cropped it. Sized by its content instead, it comes out about
/// [`size::ICON_BUTTON`] wide; columns holding one reserve that much.
pub fn icon_button(symbol: Symbol, tooltip: &str, on_click: Callback<()>) -> View {
    subtle_icon_button(
        SymbolIcon::new().symbol(symbol).into(),
        tooltip,
        true,
        on_click,
    )
}

/// [`icon_button`]'s body, for any icon view and with an enabled state.
fn subtle_icon_button(icon: View, tooltip: &str, enabled: bool, on_click: Callback<()>) -> View {
    Button::new()
        .style(ButtonStyle::Subtle)
        .is_enabled(enabled)
        .min_width(0.0)
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .on_click(on_click)
        .content(icon)
        .tooltip(tooltip)
}

/// Segoe Fluent Icons / MDL2 arrow glyphs. `Symbol` has `Up` but no
/// matching `Down`, so both come from the font for a matched pair.
const GLYPH_UP: &str = "\u{E74A}";
const GLYPH_DOWN: &str = "\u{E74B}";

/// The ↑/↓ pair that replaces a row's actions while its list is being
/// reordered — the same width as two [`icon_button`]s, so the actions
/// column doesn't change size between modes. The first row can't go up
/// and the last can't go down; those buttons are disabled, not hidden, so
/// the pair stays aligned down the column.
pub fn move_buttons(
    index: usize,
    count: usize,
    on_up: Callback<()>,
    on_down: Callback<()>,
) -> View {
    Stack::horizontal(space::XS)
        .child(
            "up",
            subtle_icon_button(
                FontIcon::new().glyph(GLYPH_UP).into(),
                "Move up",
                index > 0,
                on_up,
            ),
        )
        .child(
            "down",
            subtle_icon_button(
                FontIcon::new().glyph(GLYPH_DOWN).into(),
                "Move down",
                index + 1 < count,
                on_down,
            ),
        )
        .into()
}

/// [`icon_button`] that can be switched off — for a row of actions where some
/// don't apply right now. The tooltip is also the place to say why not.
pub fn icon_button_enabled(
    symbol: Symbol,
    tooltip: &str,
    enabled: bool,
    on_click: Callback<()>,
) -> View {
    subtle_icon_button(
        SymbolIcon::new().symbol(symbol).into(),
        tooltip,
        enabled,
        on_click,
    )
}

/// One ↑ or ↓ button, for a move bar whose directions are enabled
/// independently (an item can often go up but not down).
pub fn arrow_button(up: bool, tooltip: &str, enabled: bool, on_click: Callback<()>) -> View {
    let glyph = if up { GLYPH_UP } else { GLYPH_DOWN };
    subtle_icon_button(
        FontIcon::new().glyph(glyph).into(),
        tooltip,
        enabled,
        on_click,
    )
}

/// Width an actions column reserves for [`move_buttons`] (or any two
/// [`icon_button`]s side by side).
pub const TWO_ICON_BUTTONS: f64 = 2.0 * size::ICON_BUTTON + space::XS;

/// Width an actions column reserves for [`move_buttons`] plus one more
/// [`icon_button`] (↑ ↓ and delete, always visible).
pub const THREE_ICON_BUTTONS: f64 = 3.0 * size::ICON_BUTTON + 2.0 * space::XS;

/// Four [`icon_button`]s side by side, for an actions column.
pub const FOUR_ICON_BUTTONS: f64 = 4.0 * size::ICON_BUTTON + 3.0 * space::XS;

/// The "Reorder" toggle beside a list's add button. While on, rows show
/// [`move_buttons`] instead of their usual actions; Accent marks the mode,
/// and the label says how to leave it.
pub fn reorder_toggle(on: bool, on_toggle: Callback<()>) -> View {
    Button::new()
        .style(if on {
            ButtonStyle::Accent
        } else {
            ButtonStyle::Default
        })
        .horizontal_alignment(HorizontalAlignment::Left)
        .on_click(on_toggle)
        .content(
            Stack::horizontal(space::S)
                .child("icon", SymbolIcon::new().symbol(Symbol::Sort))
                .child(
                    "label",
                    text::body(if on { "Done reordering" } else { "Reorder" }),
                ),
        )
        .into()
}

/// "+ Add hotkey" — the add-a-row action under a list.
pub fn add_button(label: &str, on_click: Callback<()>) -> View {
    Button::new()
        .on_click(on_click)
        .horizontal_alignment(HorizontalAlignment::Left)
        .content(
            Stack::horizontal(space::S)
                .child("icon", SymbolIcon::new().symbol(Symbol::Add))
                .child("label", text::body(label)),
        )
        .into()
}

/// A plain push button. `accent` marks the one primary action of its area
/// (Save, Done) — at most one per area.
pub fn button(label: &str, accent: bool, enabled: bool, on_click: Callback<()>) -> View {
    Button::new()
        .style(if accent {
            ButtonStyle::Accent
        } else {
            ButtonStyle::Default
        })
        .is_enabled(enabled)
        .vertical_alignment(VerticalAlignment::Center)
        .on_click(on_click)
        .content(label)
        .into()
}

/// A label above a control — every form field.
pub fn field(label: &str, control: impl Into<View>) -> View {
    Stack::vertical(space::XS)
        .child("label", text::caption(label))
        .child("control", control)
        .into()
}

/// A key combination as keycaps: `[Ctrl] + [Alt] + [F5]`, the `+` saying they
/// are one combination. `large` is the picker's readout; the default size fits
/// inside a table row's button.
///
/// Caps are centred, not left to stretch: a horizontal stack gives its children
/// the height of the tallest, so beside a button a cap would grow with its text
/// left at the top.
pub fn keycaps(keys: &[String], large: bool) -> View {
    let (font_size, padding) = if large {
        (font::BODY_LARGE, Thickness::xy(space::M, space::XS))
    } else {
        (font::CAPTION, Thickness::xy(space::S, 1.0))
    };

    let mut caps = Stack::horizontal(space::XS);
    for (index, key) in keys.iter().enumerate() {
        if index > 0 {
            caps = caps.child(
                format!("plus{index}"),
                TextBlock::new()
                    .text("+")
                    .font_size(font_size)
                    .opacity(emphasis::MUTED)
                    .vertical_alignment(VerticalAlignment::Center),
            );
        }
        // A thicker bottom edge is what makes a box read as a key.
        let cap = Border::new()
            .padding(padding)
            .corner_radius(CornerRadius::uniform(radius::CONTROL))
            .border_thickness(Thickness::new(
                size::STROKE,
                size::STROKE,
                size::STROKE,
                2.0 * size::STROKE,
            ))
            .border_brush(ThemeBrush::CardStroke)
            .background(ThemeBrush::CardBackground)
            .vertical_alignment(VerticalAlignment::Center)
            .content(
                TextBlock::new()
                    .text(key.clone())
                    .font_size(font_size)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .vertical_alignment(VerticalAlignment::Center),
            );
        caps = caps.child(format!("cap{index}"), cap);
    }
    caps.into()
}

/// What can be chosen as a key, where one is shown: `shown` (usually
/// [`keycaps`]) on a button that opens the picker, filling the width so the
/// optional ✕ `clear` — tooltip, enabled, what it does — ends up at the same
/// place down a list, whatever the combination's length. Greyed rather than
/// hidden when there is nothing to clear, for the same reason.
pub fn key_field(
    shown: View,
    tooltip: &str,
    on_open: Callback<()>,
    clear: Option<(&str, bool, Callback<()>)>,
) -> View {
    let open: View = Button::new()
        .fill()
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .on_click(on_open)
        .content(shown)
        .tooltip(tooltip);
    let Some((clear_tooltip, enabled, on_clear)) = clear else {
        return open;
    };
    Grid::new()
        .columns([GridLength::STAR, GridLength::Auto])
        .column_spacing(space::XS)
        .keyed_children(keyed_views([
            ("open", cell(open, 0, 0)),
            (
                "clear",
                cell(
                    icon_button_enabled(Symbol::Cancel, clear_tooltip, enabled, on_clear),
                    0,
                    1,
                ),
            ),
        ]))
        .into()
}

/// A small filled circle — a status light.
pub fn dot(brush: impl Into<Brush>) -> View {
    Border::new()
        .width(8.0)
        .height(8.0)
        .corner_radius(CornerRadius::uniform(4.0))
        .background(brush)
        .vertical_alignment(VerticalAlignment::Center)
        .into()
}

/// One option of a [`segmented`] choice.
pub struct Choice<'a> {
    pub label: &'a str,
    pub enabled: bool,
    /// What hovering it says — the reason, for a disabled one.
    pub tooltip: Option<&'a str>,
}

impl<'a> Choice<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            enabled: true,
            tooltip: None,
        }
    }

    /// Shown but not choosable, with the reason as its tooltip ("coming
    /// later") — better than hiding what the app will offer.
    pub fn disabled(label: &'a str, why: &'a str) -> Self {
        Self {
            label,
            enabled: false,
            tooltip: Some(why),
        }
    }
}

/// A short row of exclusive options, the chosen one in the Accent style.
///
/// Accent, not a checked `ToggleButton`, for the reason in the toolkit's
/// trap table: a checked toggle unchecks itself natively while the model
/// says nothing changed. Re-selecting the chosen one reports its index
/// again; the handler should treat an unchanged value as nothing.
pub fn segmented(
    choices: &[Choice<'_>],
    selected: Option<usize>,
    on_select: Callback<usize>,
) -> View {
    Stack::horizontal(space::XS)
        .children(choices.iter().enumerate().map(|(index, choice)| {
            let on_select = on_select.clone();
            let button = Button::new()
                .style(if selected == Some(index) {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Default
                })
                .is_enabled(choice.enabled)
                .min_width(0.0)
                .vertical_alignment(VerticalAlignment::Center)
                .on_click(Callback::new(move |()| {
                    on_select.call(index);
                }))
                .content(choice.label);
            let view: View = match choice.tooltip {
                Some(tooltip) => button.tooltip(tooltip),
                None => button.into(),
            };
            (index, view)
        }))
        .into()
}

/// A multi-line text field that wraps — a comment, a note. Tall enough to
/// read a few lines at once, and scrolls inside itself past
/// [`size::TEXT_AREA_MAX_HEIGHT`] rather than growing the page without end.
///
/// **Create it empty and give it its text one render later.** `Text` is set
/// before `AcceptsReturn` when the box is created, and a still-single-line
/// `TextBox` keeps only the first line of what it is given — then reports
/// that line back as if it were an edit. The toolkit guide's trap table has
/// the details; `ConfigApp::notes_ready` in `y-pop-config` is the pattern.
///
/// Lines are `\n` on both sides of this function. WinUI's `TextBox` ends a
/// line with `\r` and shows a lone `\n` as no break at all (a three-line
/// note rendered as its first line), so the text is converted on the way in
/// and the reported text on the way out.
pub fn text_area(text: impl AsRef<str>, placeholder: &str, on_change: Callback<String>) -> TextBox {
    let on_change = Callback::new(move |text: String| {
        on_change.call(text.replace("\r\n", "\n").replace('\r', "\n"));
    });
    let text = text.as_ref().replace("\r\n", "\n").replace('\n', "\r");

    TextBox::new()
        .text(text)
        .placeholder_text(placeholder)
        .accepts_return(true)
        .text_wrapping(TextWrapping::Wrap)
        .min_height(size::TEXT_AREA_MIN_HEIGHT)
        .max_height(size::TEXT_AREA_MAX_HEIGHT)
        .on_text_changed(move |text: std::rc::Rc<str>| {
            on_change.call(text.to_string());
        })
        .fill()
}
