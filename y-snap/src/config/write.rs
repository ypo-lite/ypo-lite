//! Writing `y-snap.xml`: the inverse of [`super::read`].
//!
//! Only what differs from the defaults is written for the optional
//! attributes, so a saved file stays as short as the one it was loaded from.
//! [`Settings::to_xml`](super::Settings::to_xml) calls these in file order.

use std::fmt::Write as _;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};
use y_core::hotkey::key_name;
use y_core::overlay::Color;

use crate::action::Target;

use super::{Binding, MinButton, Mouse, MouseShortcut, Overlay, finder};

/// ` style="name"` for a binding that picks a finder style.
pub(super) fn write_style_ref(out: &mut String, style: Option<u16>, styles: &[finder::Style]) {
    if let Some(style) = style.and_then(|index| styles.get(index as usize)) {
        let _ = write!(out, " style=\"{}\"", escape_attr(&style.name));
    }
}

pub(super) fn write_mouse(
    out: &mut String,
    mouse: &Mouse,
    shortcuts: &[MouseShortcut],
    styles: &[finder::Style],
) {
    // Written only when true: false is what a missing attribute means.
    if mouse.allow_maximized {
        out.push_str("\t<mouse allow-maximized=\"true\">\n");
    } else {
        out.push_str("\t<mouse>\n");
    }
    for (name, gesture) in [("drag", mouse.drag), ("resize", mouse.resize)] {
        let Some(gesture) = gesture else { continue };
        let _ = write!(out, "\t\t<{name} button=\"{}\"", gesture.button.name());
        // "Alt" is what a missing `mod` attribute reads as (see `Reader::mouse`).
        if gesture.modifiers != MOD_ALT {
            let _ = write!(out, " mod=\"{}\"", format_modifiers(gesture.modifiers));
        }
        out.push_str("/>\n");
    }
    for shortcut in shortcuts {
        // `mod` is always written: a missing one is an error on reading,
        // since "none" can take over a whole button.
        let _ = write!(
            out,
            "\t\t<shortcut button=\"{}\" mod=\"{}\" action=\"{}\"",
            shortcut.trigger.name(),
            format_modifiers(shortcut.modifiers),
            shortcut.action
        );
        if shortcut.target != MouseShortcut::DEFAULT_TARGET {
            let _ = write!(out, " target=\"{}\"", shortcut.target);
        }
        if shortcut.desktop != 0 {
            let _ = write!(out, " desktop=\"{}\"", shortcut.desktop);
        }
        write_style_ref(out, shortcut.style, styles);
        out.push_str("/>\n");
    }
    out.push_str("\t</mouse>\n");
}

pub(super) fn write_hotkeys(out: &mut String, hotkeys: &[Binding], styles: &[finder::Style]) {
    out.push_str("\t<hotkeys>\n");
    for binding in hotkeys {
        let _ = write!(
            out,
            "\t\t<hotkey key=\"{}\" action=\"{}\"",
            binding.hotkey, binding.action
        );
        if binding.target != Target::default() {
            let _ = write!(out, " target=\"{}\"", binding.target);
        }
        if binding.desktop != 0 {
            let _ = write!(out, " desktop=\"{}\"", binding.desktop);
        }
        write_style_ref(out, binding.style, styles);
        if binding.steal {
            out.push_str(" steal-from-shell=\"true\"");
        }
        out.push_str("/>\n");
    }
    out.push_str("\t</hotkeys>\n");
}

/// `<overlay>`: the attributes that differ from the defaults, the groups, then
/// the actions.
pub(super) fn write_overlay(out: &mut String, overlay: &Overlay) {
    write_overlay_attributes(out, overlay);
    out.push_str(">\n");
    write_overlay_groups(out, overlay);
    write_overlay_items(out, overlay);
    out.push_str("\t</overlay>\n");
}

/// The attributes of `<overlay`, leaving the tag open.
fn write_overlay_attributes(out: &mut String, overlay: &Overlay) {
    let defaults = Overlay::default();

    out.push_str("\t<overlay");
    if overlay.focus_border {
        out.push_str(" focus-border=\"true\"");
    }
    if !overlay.emoji_helper {
        out.push_str(" emoji-helper=\"false\"");
    }
    write_u32_if_changed(
        out,
        "border-width",
        overlay.border_width,
        defaults.border_width,
    );
    write_u32_if_changed(
        out,
        "corner-radius",
        overlay.corner_radius,
        defaults.corner_radius,
    );
    write_u32_if_changed(out, "alpha", overlay.alpha as u32, defaults.alpha as u32);
    write_u32_if_changed(out, "columns", overlay.columns, defaults.columns);
    write_u32_if_changed(out, "tile-width", overlay.tile.0, defaults.tile.0);
    write_u32_if_changed(out, "tile-height", overlay.tile.1, defaults.tile.1);
    write_u32_if_changed(
        out,
        "key-font-size",
        overlay.key_font_size,
        defaults.key_font_size,
    );
    write_u32_if_changed(
        out,
        "label-font-size",
        overlay.label_font_size,
        defaults.label_font_size,
    );
    if overlay.icon_font != defaults.icon_font {
        let _ = write!(out, " icon-font=\"{}\"", escape_attr(&overlay.icon_font));
    }
    write_u32_if_changed(
        out,
        "icon-font-size",
        overlay.icon_font_size,
        defaults.icon_font_size,
    );

    if overlay.theme != defaults.theme {
        let _ = write!(out, " theme=\"{}\"", overlay.theme.name());
    }
    write_overlay_colors(out, overlay);
}

/// The colours of the palette, those that differ from what the theme gives.
fn write_overlay_colors(out: &mut String, overlay: &Overlay) {
    // Only colours that differ from what the theme gives — the rest come
    // back from the theme on the next load, which is what keeps `auto`
    // following the system.
    let (palette, base) = (&overlay.palette, &overlay.theme_palette);
    for (name, color, from_theme) in [
        ("back-color", palette.back, base.back),
        ("text-color", palette.text, base.text),
        ("hover-back-color", palette.hover_back, base.hover_back),
        ("hover-text-color", palette.hover_text, base.hover_text),
        ("active-back-color", palette.active_back, base.active_back),
        ("active-text-color", palette.active_text, base.active_text),
        (
            "disabled-back-color",
            palette.disabled_back,
            base.disabled_back,
        ),
        (
            "disabled-text-color",
            palette.disabled_text,
            base.disabled_text,
        ),
        ("border-color", palette.border, base.border),
        (
            "panel-border-color",
            palette.panel_border,
            base.panel_border,
        ),
    ] {
        if color != from_theme {
            let _ = write!(out, " {name}=\"{}\"", color_hex(color));
        }
    }
}

/// One `<group>` per tile group.
fn write_overlay_groups(out: &mut String, overlay: &Overlay) {
    for group in &overlay.groups {
        let _ = write!(out, "\t\t<group id=\"{}\"", escape_attr(&group.id));
        if let Some(columns) = group.columns {
            let _ = write!(out, " columns=\"{columns}\"");
        }
        if let Some(width) = group.tile_width {
            let _ = write!(out, " tile-width=\"{width}\"");
        }
        if let Some(height) = group.tile_height {
            let _ = write!(out, " tile-height=\"{height}\"");
        }
        out.push_str("/>\n");
    }
}

/// One `<action>` per tile.
fn write_overlay_items(out: &mut String, overlay: &Overlay) {
    for item in &overlay.items {
        out.push_str("\t\t<action");
        if let Some(key) = item.key {
            let _ = write!(out, " key=\"{}\"", key_name(key));
        }
        let _ = write!(out, " action=\"{}\"", item.action);
        write_opt_attr(out, "label", item.label.as_deref());
        write_opt_attr(out, "label-on", item.label_on.as_deref());
        write_opt_attr(out, "icon", item.icon.as_deref());
        write_opt_attr(out, "group", item.group.as_deref());
        if item.desktop != 0 {
            let _ = write!(out, " desktop=\"{}\"", item.desktop);
        }
        out.push_str("/>\n");
    }
}

pub(super) fn write_min_button(out: &mut String, min_button: &MinButton) {
    out.push_str("\t<minbutton");
    if min_button.hover_delay_ms != MinButton::default().hover_delay_ms {
        let _ = write!(out, " hover-delay=\"{}\"", min_button.hover_delay_ms);
    }
    write_u32_if_changed(
        out,
        "columns",
        min_button.columns,
        MinButton::default().columns,
    );
    match min_button.right_click_action {
        Some(action) => {
            let _ = write!(out, " right-click-action=\"{action}\"");
        }
        None => out.push_str(" right-click-action=\"none\""),
    }
    out.push_str(">\n");

    for item in &min_button.items {
        let _ = write!(out, "\t\t<action action=\"{}\"", item.action);
        write_opt_attr(out, "label", item.label.as_deref());
        write_opt_attr(out, "icon", item.icon.as_deref());
        out.push_str("/>\n");
    }

    out.push_str("\t</minbutton>\n");
}

fn write_opt_attr(out: &mut String, name: &str, value: Option<&str>) {
    if let Some(value) = value {
        let _ = write!(out, " {name}=\"{}\"", escape_attr(value));
    }
}

fn write_u32_if_changed(out: &mut String, name: &str, value: u32, default: u32) {
    if value != default {
        let _ = write!(out, " {name}=\"{value}\"");
    }
}

/// Renders modifiers the way [`super::read::parse_modifiers`] reads them back: `"none"`
/// when empty, `"Win+Alt"` otherwise — the same spelling and order as
/// [`y_core::hotkey::Hotkey`]'s own `Display`, so `<mouse>` and `<hotkeys>` speak one dialect.
pub(super) fn format_modifiers(modifiers: HOT_KEY_MODIFIERS) -> String {
    let mut text = String::new();
    for (flag, name) in [
        (MOD_WIN, "Win"),
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
    ] {
        if modifiers.0 & flag.0 != 0 {
            if !text.is_empty() {
                text.push('+');
            }
            text.push_str(name);
        }
    }
    if text.is_empty() {
        "none".to_owned()
    } else {
        text
    }
}

/// `#RRGGBB`, or `#RRGGBBAA` when the colour is not fully opaque — what
/// [`Color::parse`] reads back.
pub(super) fn color_hex(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    }
}

/// Escapes the five characters an XML attribute value cannot contain as-is.
pub(super) fn escape_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}
