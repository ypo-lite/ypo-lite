//! Reading `y-snap.xml`: the `Reader` that walks the document and collects
//! warnings, section by section. [`super::write`] is its inverse.

use std::fmt;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};
use y_core::hotkey::{Hotkey, key_from_name};
use y_core::overlay::Color;
use y_core::xml::Element;

use super::*;
use crate::action::{Action, Target};

/// Walks the document, collecting warnings as it goes.
#[derive(Default)]
pub(super) struct Reader {
    pub(super) warnings: Vec<String>,
    /// The finder's style names, in order, once `<finder>` has been read:
    /// what a binding's `style` attribute is looked up in.
    pub(super) styles: Vec<String>,
}

impl Reader {
    /// The `style` attribute of a `find-mouse` binding, as an index into the
    /// finder's styles. `None` (the default style) when absent or unknown.
    fn style_ref(&mut self, element: Element<'_>, action: Action) -> Option<u16> {
        let name = element.attr("style")?.trim();
        if action != Action::FindMouse {
            self.warn(element, "style only applies to the find-mouse action");
            return None;
        }
        let found = self.styles.iter().position(|style| style == name);
        if found.is_none() {
            self.warn(element, format!("there is no finder style named {name:?}"));
        }
        found.and_then(|index| u16::try_from(index).ok())
    }

    pub(super) fn warn(&mut self, element: Element<'_>, message: impl fmt::Display) {
        self.warnings
            .push(format!("line {}: {message}", element.line()));
    }

    /// A second `<hotkeys>`, `<mouse>`, `<overlay>` or `<minbutton>` is a
    /// mistake worth its own warning: [`Element::child`] silently reads only
    /// the first one, so whatever was written in a later one is not a
    /// second, merged set of settings — it is entirely ignored, with nothing
    /// else here in a position to notice.
    pub(super) fn warn_duplicate_sections(&mut self, root: Element<'_>) {
        const SECTIONS: &[&str] = &["hotkeys", "mouse", "overlay", "minbutton", "finder"];
        for name in SECTIONS {
            for extra in root.children_named(name).skip(1) {
                self.warn(
                    extra,
                    format!("a second <{name}> is ignored — only the first one is read"),
                );
            }
        }
    }

    /// Reports attributes nobody reads — almost always a typo, and silently
    /// ignoring one means a setting that visibly does nothing.
    pub(super) fn check(&mut self, element: Element<'_>, known: &[&str]) {
        let unknown: Vec<_> = element
            .attributes()
            .map(|(name, _)| name)
            .filter(|name| !known.contains(name))
            .collect();

        for name in unknown {
            let element_name = element.name();
            self.warn(element, format!("<{element_name}> has no {name} attribute"));
        }
    }

    /// The `action` attribute, shared by `<hotkey>` and `<action>`.
    fn action(&mut self, element: Element<'_>) -> Option<Action> {
        let name = element.attr("action")?;
        match Action::from_name(name) {
            Some(action) => Some(action),
            None => {
                self.warn(element, format!("unknown action {name:?}"));
                None
            }
        }
    }

    pub(super) fn hotkeys(&mut self, root: Element<'_>) -> Vec<Binding> {
        let Some(section) = root.child("hotkeys") else {
            return Vec::new();
        };

        let mut bindings = Vec::new();

        for element in section.children() {
            if element.name() != "hotkey" {
                let name = element.name();
                self.warn(element, format!("<{name}> is not a <hotkey>"));
                continue;
            }
            self.check(
                element,
                &[
                    "key",
                    "action",
                    "target",
                    "desktop",
                    "style",
                    "steal-from-shell",
                ],
            );

            let Some(action) = self.action(element) else {
                if element.attr("action").is_none() {
                    self.warn(element, "a <hotkey> needs an action attribute");
                }
                continue;
            };

            // Only on a tile, where it becomes several tiles; a key can only
            // ever fire one thing.
            if action.is_desktop_list() {
                self.warn(
                    element,
                    "desktop-list and desktop-send-list only work on an overlay tile",
                );
                continue;
            }

            let Some(text) = element.attr("key") else {
                self.warn(element, "a <hotkey> needs a key attribute");
                continue;
            };
            let Some(hotkey) = Hotkey::parse(text) else {
                self.warn(element, format!("{text:?} is not a key combination"));
                continue;
            };

            bindings.push(Binding {
                hotkey,
                action,
                target: self.target(element),
                desktop: self.desktop(element),
                style: self.style_ref(element, action),
                steal: element.attr_bool("steal-from-shell").unwrap_or(false),
            });
        }

        bindings
    }

    fn target(&mut self, element: Element<'_>) -> Target {
        let Some(name) = element.attr("target") else {
            return Target::default();
        };

        Target::from_name(name).unwrap_or_else(|| {
            self.warn(element, format!("unknown target {name:?}"));
            Target::default()
        })
    }

    fn desktop(&mut self, element: Element<'_>) -> u32 {
        match element.attr("desktop") {
            None => 0,
            Some(text) => element.attr_u32("desktop").unwrap_or_else(|| {
                self.warn(element, format!("{text:?} is not a desktop number"));
                0
            }),
        }
    }

    pub(super) fn mouse(&mut self, root: Element<'_>) -> Mouse {
        let Some(section) = root.child("mouse") else {
            return Mouse::default();
        };

        let mut mouse = Mouse::default();

        self.check(section, &["allow-maximized"]);
        if let Some(text) = section.attr("allow-maximized") {
            match section.attr_bool("allow-maximized") {
                Some(allow) => mouse.allow_maximized = allow,
                None => self.warn(
                    section,
                    format!("allow-maximized {text:?} is not true or false"),
                ),
            }
        }

        for element in section.children() {
            let slot = match element.name() {
                "drag" => &mut mouse.drag,
                "resize" => &mut mouse.resize,
                // Read afterwards by `mouse_shortcuts`, which needs the
                // gestures to be settled to check for clashes.
                "shortcut" => continue,
                name => {
                    self.warn(element, format!("<{name}> is not a mouse gesture"));
                    continue;
                }
            };
            self.check(element, &["button", "mod"]);

            let Some(name) = element.attr("button") else {
                self.warn(element, "a mouse gesture needs a button attribute");
                continue;
            };
            let Some(button) = Button::from_name(name) else {
                self.warn(element, format!("unknown button {name:?}"));
                continue;
            };

            let text = element.attr("mod").unwrap_or("Alt");
            let Some(modifiers) = parse_modifiers(text) else {
                self.warn(element, format!("{text:?} is not a set of modifiers"));
                continue;
            };

            *slot = Some(Gesture { button, modifiers });
        }

        mouse
    }

    /// The `<shortcut>`s of `<mouse>`. Every problem is a warning that drops
    /// that one shortcut and keeps the rest.
    pub(super) fn mouse_shortcuts(
        &mut self,
        root: Element<'_>,
        mouse: &Mouse,
    ) -> Vec<MouseShortcut> {
        let Some(section) = root.child("mouse") else {
            return Vec::new();
        };

        let mut shortcuts: Vec<MouseShortcut> = Vec::new();

        for element in section.children().filter(|e| e.name() == "shortcut") {
            self.check(
                element,
                &["button", "mod", "action", "target", "desktop", "style"],
            );

            let Some(name) = element.attr("button") else {
                self.warn(element, "a <shortcut> needs a button attribute");
                continue;
            };
            let Some(trigger) = MouseTrigger::from_name(name) else {
                self.warn(element, format!("unknown button {name:?}"));
                continue;
            };

            // Required, unlike `<drag>`: a missing value must not silently
            // mean something when "none" can take over a whole button.
            let Some(text) = element.attr("mod") else {
                self.warn(
                    element,
                    "a <shortcut> needs a mod attribute (or mod=\"none\")",
                );
                continue;
            };
            let Some(modifiers) = parse_modifiers(text) else {
                self.warn(element, format!("{text:?} is not a set of modifiers"));
                continue;
            };

            let Some(action) = self.action(element) else {
                if element.attr("action").is_none() {
                    self.warn(element, "a <shortcut> needs an action attribute");
                }
                continue;
            };
            if action.is_desktop_list() {
                self.warn(
                    element,
                    "desktop-list and desktop-send-list only work on an overlay tile",
                );
                continue;
            }

            let target = if element.attr("target").is_some() {
                self.target(element)
            } else {
                MouseShortcut::DEFAULT_TARGET
            };

            let shortcut = MouseShortcut {
                trigger,
                modifiers,
                action,
                target,
                desktop: self.desktop(element),
                style: self.style_ref(element, action),
            };
            if let Some(problem) = shortcut_problem(&shortcut, &shortcuts, mouse) {
                self.warn(element, format!("shortcut ignored: {problem}"));
                continue;
            }
            shortcuts.push(shortcut);
        }

        shortcuts
    }

    pub(super) fn min_button(&mut self, root: Element<'_>) -> MinButton {
        let Some(section) = root.child("minbutton") else {
            return MinButton::default();
        };
        self.check(section, &["hover-delay", "right-click-action", "columns"]);

        // Right-click has a default action ("send to tray"); the section
        // being present at all is what turns the feature on, same as it
        // already is for the popup's own tiles below.
        let mut min_button = MinButton {
            right_click_action: Some(Action::Traynize),
            ..MinButton::default()
        };
        self.number(section, "hover-delay", &mut min_button.hover_delay_ms);
        self.number(section, "columns", &mut min_button.columns);

        if let Some(text) = section.attr("right-click-action") {
            if text.trim().eq_ignore_ascii_case("none") {
                min_button.right_click_action = None;
            } else {
                match Action::from_name(text) {
                    Some(action) if is_minbutton_action(action) => {
                        min_button.right_click_action = Some(action);
                    }
                    Some(action) => self.warn(
                        section,
                        format!("{action} cannot be used as right-click-action"),
                    ),
                    None => self.warn(section, format!("unknown action {text:?}")),
                }
            }
        }

        for element in section.children() {
            if element.name() != "action" {
                let name = element.name();
                self.warn(element, format!("<{name}> does not belong in <minbutton>"));
                continue;
            }
            self.check(element, &["action", "label", "icon"]);

            let Some(action) = self.action(element) else {
                continue;
            };

            // Only actions that act directly on the hovered window make
            // sense here: there is no key to drive desktop-list's per-desktop
            // expansion, and overlay would show the big overlay from inside
            // this small one.
            if !is_minbutton_action(action) {
                self.warn(element, format!("{action} cannot be used in <minbutton>"));
                continue;
            }

            min_button.items.push(QuickAction {
                action,
                label: element.attr("label").map(str::to_owned),
                icon: element.attr("icon").map(str::to_owned),
            });
        }

        min_button
    }

    pub(super) fn overlay(&mut self, root: Element<'_>) -> Overlay {
        let Some(section) = root.child("overlay") else {
            return Overlay::default();
        };

        let mut overlay = Overlay::default();
        self.check(
            section,
            &[
                "theme",
                "focus-border",
                "border-width",
                "corner-radius",
                "alpha",
                "columns",
                "tile-width",
                "tile-height",
                "key-font-size",
                "label-font-size",
                "icon-font",
                "icon-font-size",
                "back-color",
                "text-color",
                "hover-back-color",
                "hover-text-color",
                "active-back-color",
                "active-text-color",
                "disabled-back-color",
                "disabled-text-color",
                "border-color",
                "panel-border-color",
            ],
        );

        // The theme is only a set of defaults: it is applied first so that an
        // explicit colour attribute still wins, and a file can pick a theme
        // and change one colour instead of listing all nine.
        let theme = section.attr("theme").unwrap_or("auto");
        overlay.theme = Theme::from_name(theme).unwrap_or_else(|| {
            self.warn(section, format!("unknown theme {theme:?}"));
            Theme::Light
        });
        overlay.theme_palette = overlay.theme.palette();
        overlay.palette = overlay.theme_palette;

        let palette = &mut overlay.palette;
        for (name, slot) in [
            ("back-color", &mut palette.back),
            ("text-color", &mut palette.text),
            ("hover-back-color", &mut palette.hover_back),
            ("hover-text-color", &mut palette.hover_text),
            ("active-back-color", &mut palette.active_back),
            ("active-text-color", &mut palette.active_text),
            ("disabled-back-color", &mut palette.disabled_back),
            ("disabled-text-color", &mut palette.disabled_text),
            ("border-color", &mut palette.border),
            ("panel-border-color", &mut palette.panel_border),
        ] {
            let Some(text) = section.attr(name) else {
                continue;
            };
            match Color::parse(text) {
                Some(color) => *slot = color,
                // Borrowing `palette` mutably here, so the warning cannot go
                // through `self` until the loop is over.
                None => self
                    .warnings
                    .push(format!("line {}: {text:?} is not a colour", section.line())),
            }
        }

        overlay.focus_border = section.attr_bool("focus-border").unwrap_or(false);
        self.number(section, "border-width", &mut overlay.border_width);
        self.number(section, "corner-radius", &mut overlay.corner_radius);
        self.number(section, "columns", &mut overlay.columns);
        self.number(section, "tile-width", &mut overlay.tile.0);
        self.number(section, "tile-height", &mut overlay.tile.1);
        self.number(section, "key-font-size", &mut overlay.key_font_size);
        self.number(section, "label-font-size", &mut overlay.label_font_size);
        self.number(section, "icon-font-size", &mut overlay.icon_font_size);

        let mut alpha = overlay.alpha as u32;
        self.number(section, "alpha", &mut alpha);
        overlay.alpha = alpha.min(255) as u8;

        if let Some(font) = section.attr("icon-font") {
            overlay.icon_font = font.to_owned();
        }

        for element in section.children() {
            match element.name() {
                "group" => {
                    self.check(element, &["id", "columns", "tile-width", "tile-height"]);
                    let Some(id) = element.attr("id") else {
                        self.warn(element, "a <group> needs an id attribute");
                        continue;
                    };
                    overlay.groups.push(Group {
                        id: id.to_owned(),
                        columns: element.attr_u32("columns"),
                        tile_width: element.attr_u32("tile-width"),
                        tile_height: element.attr_u32("tile-height"),
                    });
                }

                "action" => {
                    if let Some(item) = self.item(element) {
                        overlay.items.push(item);
                    }
                }

                name => self.warn(element, format!("<{name}> does not belong in <overlay>")),
            }
        }

        overlay
    }

    fn item(&mut self, element: Element<'_>) -> Option<Item> {
        self.check(
            element,
            &[
                "key", "action", "label", "label-on", "icon", "group", "desktop",
            ],
        );

        let action = self.action(element)?;

        // Every tile needs a key: the overlay is driven by one key press.
        // desktop-list is the exception — it is not a tile, it becomes tiles.
        let key = match element.attr("key") {
            Some(text) => match key_from_name(text) {
                Some(key) => Some(key),
                None => {
                    self.warn(element, format!("{text:?} is not a key"));
                    return None;
                }
            },
            None if action.is_desktop_list() => None,
            None => {
                self.warn(element, "an overlay <action> needs a key attribute");
                return None;
            }
        };

        Some(Item {
            key,
            action,
            label: element.attr("label").map(str::to_owned),
            label_on: element.attr("label-on").map(str::to_owned),
            icon: element.attr("icon").map(str::to_owned),
            group: element.attr("group").map(str::to_owned),
            desktop: self.desktop(element),
        })
    }

    /// An optional number, left alone when absent and reported when wrong.
    fn number(&mut self, element: Element<'_>, name: &str, slot: &mut u32) {
        let Some(text) = element.attr(name) else {
            return;
        };

        match element.attr_u32(name) {
            Some(value) => *slot = value,
            None => self.warn(
                element,
                format!("{name} is {text:?}, which is not a number"),
            ),
        }
    }
}

/// Whether `action` can be used as a `<minbutton>` tile or right-click
/// action: something that acts directly on a single window, with nothing
/// left to configure beyond that. Excludes `desktop-list` (there is no key
/// here to drive its per-desktop expansion) and `overlay` (opening the big
/// overlay from inside this small one is not a feature).
///
/// Public so `y-snap-config` offers exactly what this reader accepts.
pub fn is_minbutton_action(action: Action) -> bool {
    action.needs_window() && !action.is_desktop_list() && action != Action::Overlay
}

/// Reads `"Win+Alt"`, `"Alt"`, or `"none"` — the modifier half of a hotkey,
/// on its own, for the mouse gestures.
pub(super) fn parse_modifiers(text: &str) -> Option<HOT_KEY_MODIFIERS> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return Some(HOT_KEY_MODIFIERS(0));
    }

    let mut modifiers = 0;
    for part in trimmed.split('+') {
        modifiers |= match part.trim().to_ascii_lowercase().as_str() {
            "win" | "windows" | "super" | "meta" => MOD_WIN.0,
            "ctrl" | "control" => MOD_CONTROL.0,
            "alt" => MOD_ALT.0,
            "shift" => MOD_SHIFT.0,
            _ => return None,
        };
    }

    Some(HOT_KEY_MODIFIERS(modifiers))
}
