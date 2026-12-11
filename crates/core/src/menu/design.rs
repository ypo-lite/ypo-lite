//! What an owner-drawn menu looks like: the colours, border, fill and
//! spacing a [`PopupMenu`](super::PopupMenu) made with
//! [`PopupMenu::themed`](super::PopupMenu::themed) paints itself with. Plain
//! data, read from a settings file by `y-pop` and edited by `y-pop-config`.

use crate::color::Color;

/// The design an owner-drawn [`PopupMenu`](super::PopupMenu) paints itself with — replaces the
/// original flat `MenuDesign` (a base and hover colour pair, a dimmed
/// disabled text, a fixed 1px hover outline) with PortAL's own
/// `PortalMenuDesign` (`menu.h`) grouping: a border with its own size/round/
/// colour, a fill that's either solid or a gradient, and a per-row
/// [`margin`](Self::margin) PortAL never had at all. See
/// `apps/y-pop/docs/design/menu.md`'s "Themes and skins" section for the full
/// design rationale and the exact [`handle_draw_item`](super::handle_draw_item) algorithm this
/// implements. Reuses [`crate::color::Color`] rather than a new colour
/// type — the same reasoning `y-snap`'s own `Palette` already follows for
/// its overlay.
#[derive(Clone, Copy)]
pub struct MenuDesign {
    /// An idle row's own colours.
    pub base: ColorPair,
    /// A hovered/selected row's colours — also what [`Fill::Solid`] paints
    /// and what a [`Fill::Gradient`]'s `start`/`end` sit on top of, both
    /// only ever applied to the selected row (see the module's "Theme
    /// system v2" doc: PortAL's own `OnDrawItem` gates border/round/
    /// gradient on `ODS_SELECTED` the same way, confirmed by reading it).
    pub selected: ColorPair,
    pub disabled_text: Color,
    pub border: Border,
    pub fill: Fill,
    /// Gap **between** rows — CSS would call this `margin` (space outside
    /// an element, between it and its neighbours); named `padding` here on
    /// the user's explicit correction, so the two names in this struct
    /// match the vocabulary this codebase actually uses, not CSS's. Inset,
    /// in pixels, applied to every row's own cell on all four sides before
    /// anything else is drawn — not a PortAL feature (its own `border_size`
    /// doubles as the only inset it has); combined with [`Border::round`]
    /// this is what makes a hovered row read as a floating rounded pill
    /// (Windows-11-flyout style) rather than a rounded rect butted flush
    /// against its neighbours. Applies uniformly to idle and selected rows
    /// alike, so the row grid stays evenly spaced; only the selected row's
    /// cell additionally gets `border`/`fill` treatment.
    pub padding: u32,
    /// Gap **within** a row, between its border (or its cell edge, if
    /// `border.size == 0`) and its own icon/text/arrow content — CSS would
    /// call this `padding`; named `margin` here for the same reason
    /// [`padding`](Self::padding) isn't called `margin`. Reserved for every
    /// row alike (selected or not — see `paint::draw_normal_item`'s own
    /// doc comment for why content must not shift position when a row's
    /// hover state toggles), on top of `paint`'s fixed `TEXT_PAD`
    /// baseline inset, not in place of it — `0` (this field's meaning when
    /// unset) keeps that baseline exactly as it was before this field
    /// existed.
    pub margin: u32,
    /// A vertical rule between the icon column and the text — PortAL's own
    /// `edge` (`menu.cpp`'s `PORTAL_ST_SEL`/`_UNSEL`/`_ALL`/`_NONE`, its
    /// `default` skin uses `_SEL`, `dark` uses `_ALL`, `flat` uses `_NONE`).
    /// `None` draws nothing — every existing skin's behaviour before this
    /// field existed. See [`EdgeRule`]'s own doc comment for why this drops
    /// PortAL's `_SEL`/`_UNSEL` naming rather than reusing it.
    pub edge: Option<EdgeRule>,
    /// Where an untitled separator's line starts. A titled one always spans
    /// the row.
    pub separator: SeparatorSpan,
    /// Extra background painted behind the icon column *only*, idle rows
    /// only — PortAL's own `icon_gradiant` (`menu.cpp`'s `OnDrawItem`,
    /// gated on `!ODS_SELECTED`: a hovered/selected row's own [`Fill`]
    /// already covers the whole cell, so this would be invisible there
    /// anyway). `None` (every skin but `dark`) paints nothing extra — the
    /// icon column just shows through `base.back` like the rest of the row.
    /// A flat single colour is `start == end`, the same convention
    /// [`Fill::Gradient`] already uses; no separate "flat" variant needed.
    pub icon_backdrop: Option<Gradient>,
}

/// Which rows [`MenuDesign::edge`] draws its vertical rule on. PortAL's own
/// `PORTAL_ST_SEL`/`_UNSEL` bits are *not* reused here (`Idle`/`Hover`
/// instead): reading `menu.cpp::OnDrawItem` closely, its `itemSelected`
/// local is assigned `!(itemState & ODS_SELECTED)` — the true value means
/// "row is idle", the opposite of what its name says — so the `_SEL` bit
/// literally gates the rule on *idle* rows (`default`'s own skin) and
/// `_UNSEL` on *selected* ones, backwards from what the constant names
/// read. Porting that naming forward would carry the confusion into every
/// `y-pop.xml` a user writes; these two variants instead name the actual
/// row state, matching the two skins that use it (`default` → `Idle`,
/// `dark` → `Always`) with no ambiguity to untangle at a config-file call
/// site. The literal draw behaviour (which rows get the rule) is
/// unchanged, only the names are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EdgeRule {
    /// Idle rows only — PortAL's `default` skin (`PORTAL_ST_SEL`, per its
    /// actual — inverted-from-its-name — runtime meaning).
    Idle,
    /// Hovered/selected rows only — the other half of PortAL's pair
    /// (`PORTAL_ST_UNSEL`), unused by any of its three built-in skins but
    /// still a real combination its own `<skin edge="unsel">` could reach.
    Hover,
    /// Both — PortAL's `dark` skin (`PORTAL_ST_ALL`).
    Always,
}

/// How much of the row an untitled separator's line takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeparatorSpan {
    /// From just past the icon column, which runs on through the separator —
    /// what PortAL always does (`menu.cpp::OnDrawItem`'s `iconSize.cx + 17`).
    AfterIcons,
    /// Across the row, the icon column stopping at it — not a PortAL option,
    /// the look of a Windows menu.
    Full,
}

/// An idle or selected row's text/background colour pair — was `MenuDesign`'
/// flat `back`/`text` and `hover_back`/`hover_text` fields, grouped.
#[derive(Clone, Copy)]
pub struct ColorPair {
    pub text: Color,
    pub back: Color,
}

/// A selected row's border — `size`/`round` both `0` (this type's
/// [`Default`]) reproduces the old fixed 1px `FrameRect` outline's
/// *absence* of rounding, not its presence: see [`MenuDesign`]'s "Theme
/// system v2" doc reference for why the shipped `y-pop` themes now set
/// `size = 0` (a filled pill, no stroke) rather than keeping that outline.
#[derive(Clone, Copy)]
pub struct Border {
    /// `0` = no border ring at all — the selected row's own [`Fill`] then
    /// paints its full (optionally rounded) paint rect directly.
    pub size: u32,
    /// `0` = square corners. Passed straight through to `RoundRect`'s own
    /// `width`/`height` ellipse parameters (PortAL's own
    /// `menu.cpp::OnDrawItem` call passes `border_round` for both, not a
    /// separately computed radius — carried over as-is).
    pub round: u32,
    pub color: Color,
}

/// What a selected row's inner rect (inside the border, if any) is filled
/// with.
#[derive(Clone, Copy)]
pub enum Fill {
    /// [`MenuDesign::selected`]'s own `back`, flat — every theme's default.
    Solid,
    Gradient(Gradient),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gradient {
    pub direction: GradientDirection,
    pub start: Color,
    pub end: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientDirection {
    Horizontal,
    Vertical,
}
