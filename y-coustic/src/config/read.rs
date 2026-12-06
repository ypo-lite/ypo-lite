//! Reading `y-coustic.xml`: the attribute tables and the [`Reader`] that walks
//! the document, collecting warnings as it goes (the severity split of 6.6: only
//! a malformed document aborts).

use y_core::hotkey::Hotkey;
use y_core::overlay::Color;
use y_core::xml::{self, Document, Element, Warn};

use super::*;
use crate::kept::{self, Kept, Note, Part};

impl Settings {
    /// Reads `text` as the contents of `path`.
    ///
    /// # Errors
    ///
    /// [`LoadError::Malformed`], with the line, when `text` is not well-formed
    /// XML. Anything else wrong in it is a warning in [`Settings::warnings`].
    pub fn parse(path: PathBuf, text: &str) -> Result<Self, LoadError> {
        let document =
            Document::parse(text).map_err(|error| LoadError::Malformed(path.clone(), error))?;

        let mut reader = Reader::default();
        let root = document.root();
        reader.sections(root);
        reader.keep(&document);

        let step = reader.step(root);
        let hotkeys = reader.hotkeys(root);
        let controls = reader.controls(root);
        let mouse = reader.mouse(root);
        let watch = reader.watch(root);
        let mixer = reader.mixer(root);
        let tray = reader.tray(root);
        let mut hud = reader.hud(root);
        hud.colors = reader.colors(root);

        // What the groups and layers cross into can collide with each other or
        // with a single hotkey: say so now, once, not at every registration.
        let (_, crossing) = controls::expand(&hotkeys, &controls);
        reader.warnings.extend(crossing);

        Ok(Self {
            path,
            step,
            hotkeys,
            controls,
            mouse,
            watch,
            mixer,
            tray,
            hud,
            kept: reader.kept,
            warnings: reader.warnings,
        })
    }
}

/// The attributes each element reads: what `check` accepts, and what a save
/// does not need to keep as an extra.
const VOLUME_ATTRS: &[&str] = &["step"];
const WATCH_ATTRS: &[&str] = &["master", "microphone"];
const HOTKEY_ATTRS: &[&str] = &["key", "action", "target", "value"];
const KEYS_ATTRS: &[&str] = &["up", "down", "mute", "plain", "target"];
const LAYER_ATTRS: &[&str] = &["mod", "target"];
const WHEEL_ATTRS: &[&str] = &["mod", "target", "invert", "axis"];
const BUTTON_ATTRS: &[&str] = &["button", "mod", "action", "target", "value"];
const TRAY_ATTRS: &[&str] = &[
    "hover-delay",
    "click",
    "double-click",
    "middle-click",
    "wheel",
    "icon",
];
const MIXER_ATTRS: &[&str] = &["anchor", "max-rows", "system-sounds"];
const HUD_ATTRS: &[&str] = &[
    "style",
    "position",
    "timeout",
    "interactive",
    "scale",
    "radius",
    "border",
    "opacity",
    "font",
    "fade",
];
const COLOR_ATTRS: &[&str] = &["panel", "text", "track", "accent", "muted"];

/// The attributes the section element `name` reads. The three lists read none
/// of their own.
fn section_attrs(name: &str) -> &'static [&'static str] {
    match name {
        "volume" => VOLUME_ATTRS,
        "watch" => WATCH_ATTRS,
        "tray" => TRAY_ATTRS,
        "mixer" => MIXER_ATTRS,
        "hud" => HUD_ATTRS,
        "colors" => COLOR_ATTRS,
        _ => &[],
    }
}

/// Walks the document, collecting warnings as it goes.
#[derive(Default)]
struct Reader {
    warnings: Vec<String>,
    kept: Kept,
}

impl Warn for Reader {
    fn warnings_mut(&mut self) -> &mut Vec<String> {
        &mut self.warnings
    }
}

impl Reader {
    /// Collects what a save must give back besides the values (see
    /// [`crate::kept`]): the comments at every level, the attributes no one
    /// reads, and the elements no one can use, which become comments. Run
    /// before the sections are read, which add their lists' parts and tails.
    fn keep(&mut self, document: &Document) {
        let root = document.root();
        self.kept.prolog = kept::notes_of(document.prolog_comments());
        self.kept.epilog = kept::notes_of(document.epilog_comments());

        let mut pending: Vec<Note> = Vec::new();
        for node in root.children_with_comments() {
            let element = match node {
                xml::Node::Comment(comment) => {
                    pending.push(Note::of(comment));
                    continue;
                }
                xml::Node::Element(element) => element,
            };
            let name = element.name();
            if !kept::SECTIONS.contains(&name) || self.kept.section(name).is_some() {
                // Unknown, or a second copy: the first is the one read.
                pending.push(Note::of_element(element));
                continue;
            }
            let part = Part::of(element, std::mem::take(&mut pending), section_attrs(name));
            let tail = if kept::LISTS.contains(&name) {
                Vec::new()
            } else {
                // A section with no entries: whatever comments it holds.
                kept::inner_notes(element)
            };
            *self.kept.section_mut(name) = kept::Section { part, tail };
        }
        self.kept.root_tail = pending;
    }

    /// The entries of a list section, each with what goes with it. `read`
    /// gives the value and the attributes it reads, or `None` after a
    /// warning: the element is then kept as a comment, ahead of the next
    /// entry. The second value is the comments after the last entry.
    fn walk<T>(
        &mut self,
        section: Element<'_>,
        mut read: impl FnMut(&mut Self, Element<'_>) -> Option<(T, &'static [&'static str])>,
    ) -> (Vec<(T, Part)>, Vec<Note>) {
        kept::walk(section, |element| read(self, element))
    }

    /// Classifies the root's children: the sections read, and the unknown. A second
    /// copy of a read section is reported: [`Element::child`] reads only the first,
    /// so the rest would be ignored with nothing else to notice.
    fn sections(&mut self, root: Element<'_>) {
        const READ: &[&str] = &[
            "volume", "watch", "controls", "hotkeys", "mouse", "mixer", "tray", "hud", "colors",
        ];

        let mut seen: Vec<&str> = Vec::new();
        for element in root.children() {
            let name = element.name();
            if READ.contains(&name) {
                if seen.contains(&name) {
                    self.warn_second(element, name);
                }
                seen.push(name);
            } else {
                self.warn(element, format!("unknown element <{name}>"));
            }
        }
    }

    fn step(&mut self, root: Element<'_>) -> u32 {
        let Some(element) = root.child("volume") else {
            return DEFAULT_STEP;
        };
        self.check(element, VOLUME_ATTRS);
        self.number(element, "step", &STEP_RANGE, DEFAULT_STEP)
    }

    fn hotkeys(&mut self, root: Element<'_>) -> Vec<Binding> {
        let Some(section) = root.child("hotkeys") else {
            return Vec::new();
        };

        let (items, tail) = self.walk(section, |this, element| {
            if element.name() != "hotkey" {
                let name = element.name();
                this.warn(element, format!("<{name}> is not a <hotkey>"));
                return None;
            }
            this.check(element, HOTKEY_ATTRS);
            this.binding(element).map(|binding| (binding, HOTKEY_ATTRS))
        });
        self.kept.section_mut("hotkeys").tail = tail;
        let (bindings, parts) = items.into_iter().unzip();
        self.kept.hotkeys = parts;
        bindings
    }

    /// The `action` (and, for `set-volume`, `value`) of a `<hotkey>` or a
    /// `<button>`. `None` after a warning.
    fn action(&mut self, element: Element<'_>) -> Option<Action> {
        let element_name = element.name();
        let Some(name) = element.attr("action") else {
            self.warn(
                element,
                format!("a <{element_name}> needs an action attribute"),
            );
            return None;
        };
        let action = match name.trim().to_ascii_lowercase().as_str() {
            "volume-up" => Action::VolumeUp,
            "volume-down" => Action::VolumeDown,
            "mute" => Action::Mute,
            "mixer" => Action::Mixer,
            "set-volume" => {
                let Some(text) = element.attr("value") else {
                    self.warn(element, "set-volume needs a value attribute (0-100)");
                    return None;
                };
                match text.trim().parse::<u8>() {
                    Ok(percent) if percent <= 100 => Action::SetVolume(percent),
                    _ => {
                        self.warn(element, format!("value={text:?} is not 0-100"));
                        return None;
                    }
                }
            }
            "volume" => {
                self.warn(element, "volume only works on a mouse wheel");
                return None;
            }
            _ => {
                self.warn(element, format!("unknown action {name:?}"));
                return None;
            }
        };
        Some(action)
    }

    fn binding(&mut self, element: Element<'_>) -> Option<Binding> {
        let action = self.action(element)?;

        let Some(text) = element.attr("key") else {
            self.warn(element, "a <hotkey> needs a key attribute");
            return None;
        };
        let Some(hotkey) = Hotkey::parse(text) else {
            self.warn(element, format!("{text:?} is not a key combination"));
            return None;
        };

        let target = match element.attr("target") {
            None => Target::Master,
            Some(name) => match Target::from_name(name) {
                Some(target) => target,
                None => {
                    self.warn(element, format!("unknown target {name:?}"));
                    return None;
                }
            },
        };
        if action == Action::Mixer && element.attr("target").is_some() {
            self.warn(element, "mixer takes no target, ignoring it");
        }

        Some(Binding {
            hotkey,
            action,
            target: if action == Action::Mixer {
                Target::Master
            } else {
                target
            },
            // A single hotkey on a media key is the user's explicit choice of
            // key; it needs the hook for the same reason a group's does.
            hook_only: controls::is_media_key(hotkey.key),
        })
    }

    fn controls(&mut self, root: Element<'_>) -> Controls {
        let Some(section) = root.child("controls") else {
            return Controls::default();
        };

        let (items, tail) = self.walk(section, |this, element| match element.name() {
            "keys" => this
                .keys_group(element)
                .map(|group| (group, KEYS_ATTRS)),
            "layer" => {
                this.warn(
                    element,
                    "a <layer> belongs inside a <keys>: it is ignored here, move it into the group it is for",
                );
                None
            }
            name => {
                this.warn(element, format!("<{name}> is not a <keys>"));
                None
            }
        });
        self.kept.section_mut("controls").tail = tail;

        let mut controls = Controls::default();
        self.kept.keys.clear();
        for ((group, layers, group_tail), part) in items {
            controls.keys.push(group);
            self.kept.keys.push(kept::GroupPart {
                part,
                layers,
                tail: group_tail,
            });
        }
        controls
    }

    /// One `<keys>`: its keys, and what they control (a `target`, or `<layer>`
    /// children of its own). The `Part`s of the layers and the comments after
    /// them come with it, for what a save gives back.
    fn keys_group(&mut self, element: Element<'_>) -> Option<(KeysGroup, Vec<Part>, Vec<Note>)> {
        self.check(element, KEYS_ATTRS);

        let key = |this: &mut Self, name: &str| -> Option<Hotkey> {
            let text = element.attr(name)?;
            let parsed = Hotkey::parse(text);
            if parsed.is_none() {
                this.warn(element, format!("{text:?} is not a key combination"));
            }
            parsed
        };
        let up = key(self, "up");
        let down = key(self, "down");
        let mute = key(self, "mute");
        if up.is_none() && down.is_none() && mute.is_none() {
            self.warn(element, "a <keys> needs at least one of up, down or mute");
            return None;
        }

        let plain = match element.attr("plain") {
            None => Plain::Windows,
            Some(text) => Plain::from_name(text).unwrap_or_else(|| {
                self.warn(element, format!("plain={text:?} is not windows or replace"));
                Plain::Windows
            }),
        };

        let (items, tail) = self.walk(element, |this, child| {
            if child.name() != "layer" {
                let name = child.name();
                this.warn(child, format!("<{name}> is not a <layer>"));
                return None;
            }
            this.layer(child).map(|layer| (layer, LAYER_ATTRS))
        });
        let (layers, parts): (Vec<Layer>, Vec<Part>) = items.into_iter().unzip();

        let target = match element.attr("target") {
            None => None,
            Some(name) => Target::from_name(name).or_else(|| {
                self.warn(element, format!("unknown target {name:?}"));
                None
            }),
        };
        let scope = match (layers.is_empty(), target) {
            (false, Some(_)) => {
                self.warn(
                    element,
                    "a <keys> with <layer>s of its own ignores its target: the layers say what it controls",
                );
                Scope::Layers(layers)
            }
            (false, None) => Scope::Layers(layers),
            (true, Some(target)) => Scope::Target(target),
            // Controls nothing: `expand` says so, once, with the group's keys.
            (true, None) => Scope::Layers(Vec::new()),
        };
        Some((
            KeysGroup {
                up,
                down,
                mute,
                plain,
                scope,
            },
            parts,
            tail,
        ))
    }

    fn layer(&mut self, element: Element<'_>) -> Option<Layer> {
        self.check(element, LAYER_ATTRS);

        let modifiers = match element.attr("mod") {
            None => 0,
            Some(text) => match controls::parse_modifiers(text) {
                Some(modifiers) => modifiers,
                None => {
                    self.warn(element, format!("{text:?} is not a modifier list"));
                    return None;
                }
            },
        };
        let target = match element.attr("target") {
            None => Target::Master,
            Some(name) => match Target::from_name(name) {
                Some(target) => target,
                None => {
                    self.warn(element, format!("unknown target {name:?}"));
                    return None;
                }
            },
        };
        Some(Layer { modifiers, target })
    }

    fn mouse(&mut self, root: Element<'_>) -> Vec<MouseBinding> {
        let Some(section) = root.child("mouse") else {
            return Vec::new();
        };

        let mut seen: Vec<(Input, u32)> = Vec::new();
        let (items, tail) = self.walk(section, |this, element| {
            let (binding, known) = match element.name() {
                "wheel" => (this.wheel(element)?, WHEEL_ATTRS),
                "button" => (this.button(element)?, BUTTON_ATTRS),
                name => {
                    this.warn(element, format!("<{name}> is not a <wheel> or a <button>"));
                    return None;
                }
            };

            // The first one wins at run time; say so rather than keep a
            // binding that can never fire.
            if seen.contains(&(binding.input, binding.modifiers)) {
                this.warn(
                    element,
                    "an earlier binding already uses this input with these modifiers, ignoring it",
                );
                return None;
            }
            seen.push((binding.input, binding.modifiers));
            Some((binding, known))
        });
        self.kept.section_mut("mouse").tail = tail;
        let (bindings, parts) = items.into_iter().unzip();
        self.kept.mouse = parts;
        bindings
    }

    /// The `mod` of a mouse binding. A bare wheel or main button would take
    /// over scrolling and clicking everywhere, so it is refused (the side
    /// buttons may be bare). `None` after a warning.
    fn mouse_modifiers(&mut self, element: Element<'_>, input: Input) -> Option<u32> {
        let modifiers = match element.attr("mod") {
            None => 0,
            Some(text) => {
                let Some(modifiers) = controls::parse_modifiers(text) else {
                    self.warn(element, format!("{text:?} is not a modifier list"));
                    return None;
                };
                modifiers
            }
        };
        if modifiers == 0 && !input.may_be_bare() {
            let name = element.name();
            self.warn(
                element,
                format!("a <{name}> needs a mod: a bare one would take over every scroll or click"),
            );
            return None;
        }
        Some(modifiers)
    }

    /// The `target` of a mouse binding, the master when absent. `None` after
    /// a warning.
    fn mouse_target(&mut self, element: Element<'_>) -> Option<Target> {
        match element.attr("target") {
            None => Some(Target::Master),
            Some(name) => {
                let target = Target::from_name(name);
                if target.is_none() {
                    self.warn(element, format!("unknown target {name:?}"));
                }
                target
            }
        }
    }

    fn wheel(&mut self, element: Element<'_>) -> Option<MouseBinding> {
        self.check(element, WHEEL_ATTRS);

        let input = match element.attr("axis").map(|a| a.trim().to_ascii_lowercase()) {
            None => Input::Wheel,
            Some(axis) if axis == "vertical" => Input::Wheel,
            Some(axis) if axis == "horizontal" => Input::WheelTilt,
            Some(axis) => {
                self.warn(
                    element,
                    format!("axis={axis:?} is not vertical or horizontal"),
                );
                return None;
            }
        };
        let modifiers = self.mouse_modifiers(element, input)?;
        let target = self.mouse_target(element)?;
        let invert = match element
            .attr("invert")
            .map(|a| a.trim().to_ascii_lowercase())
        {
            None => false,
            Some(text) if text == "true" => true,
            Some(text) if text == "false" => false,
            Some(text) => {
                self.warn(element, format!("invert={text:?} is not true or false"));
                false
            }
        };

        Some(MouseBinding {
            input,
            modifiers,
            target,
            action: None,
            invert,
        })
    }

    fn button(&mut self, element: Element<'_>) -> Option<MouseBinding> {
        self.check(element, BUTTON_ATTRS);

        let Some(name) = element.attr("button") else {
            self.warn(element, "a <button> needs a button attribute");
            return None;
        };
        let Some(input) = Input::from_button_name(name) else {
            self.warn(
                element,
                format!("{name:?} is not left, right, middle, x1 or x2"),
            );
            return None;
        };
        let modifiers = self.mouse_modifiers(element, input)?;
        let action = self.action(element)?;

        let target = if action == Action::Mixer {
            if element.attr("target").is_some() {
                self.warn(element, "mixer takes no target, ignoring it");
            }
            Target::Master
        } else {
            self.mouse_target(element)?
        };

        Some(MouseBinding {
            input,
            modifiers,
            target,
            action: Some(action),
            invert: false,
        })
    }

    fn watch(&mut self, root: Element<'_>) -> Watch {
        let defaults = Watch::default();
        let Some(element) = root.child("watch") else {
            return defaults;
        };
        self.check(element, WATCH_ATTRS);

        let mode = |this: &mut Self, name: &str, default: WatchMode| match element.attr(name) {
            None => default,
            Some(text) => WatchMode::from_name(text).unwrap_or_else(|| {
                this.warn(element, format!("{name}={text:?} is not off, tray or hud"));
                default
            }),
        };
        Watch {
            master: mode(self, "master", defaults.master),
            microphone: mode(self, "microphone", defaults.microphone),
        }
    }

    fn tray(&mut self, root: Element<'_>) -> TrayConfig {
        let defaults = TrayConfig::default();
        let Some(element) = root.child("tray") else {
            return defaults;
        };
        self.check(element, TRAY_ATTRS);
        let action = |this: &mut Self, name: &str, default: TrayAction| match element.attr(name) {
            None => default,
            Some(text) => TrayAction::from_name(text).unwrap_or_else(|| {
                this.warn(
                    element,
                    format!(
                        "{name}={text:?} is not mixer, hud, mute, mute-mic, volume-up, \
                         volume-down or none"
                    ),
                );
                default
            }),
        };
        TrayConfig {
            hover_delay: self.number(
                element,
                "hover-delay",
                &HOVER_DELAY_RANGE,
                defaults.hover_delay,
            ),
            click: action(self, "click", defaults.click),
            double_click: action(self, "double-click", defaults.double_click),
            middle_click: action(self, "middle-click", defaults.middle_click),
            wheel: self.flag(element, "wheel", defaults.wheel),
            icon: match element.attr("icon") {
                None => defaults.icon,
                Some(text) => appearance::Rule::from_name(text).unwrap_or_else(|| {
                    self.warn(element, format!("icon={text:?} is not fixed or mic-muted"));
                    defaults.icon
                }),
            },
        }
    }

    fn mixer(&mut self, root: Element<'_>) -> MixerConfig {
        let defaults = MixerConfig::default();
        let Some(element) = root.child("mixer") else {
            return defaults;
        };
        self.check(element, MIXER_ATTRS);

        let anchor = match element.attr("anchor") {
            None => defaults.anchor,
            Some(name) => Anchor::from_name(name).unwrap_or_else(|| {
                self.warn(
                    element,
                    format!("anchor={name:?} is not tray, cursor or hud"),
                );
                defaults.anchor
            }),
        };
        let system_sounds = match element
            .attr("system-sounds")
            .map(|text| text.trim().to_ascii_lowercase())
        {
            None => defaults.system_sounds,
            Some(text) if text == "true" => true,
            Some(text) if text == "false" => false,
            Some(text) => {
                self.warn(
                    element,
                    format!("system-sounds={text:?} is not true or false"),
                );
                defaults.system_sounds
            }
        };
        MixerConfig {
            anchor,
            max_rows: self.number(element, "max-rows", &MAX_ROWS_RANGE, defaults.max_rows),
            system_sounds,
        }
    }

    /// `<colors>`: attributes for everything, and `<master>`, `<microphone>`,
    /// `<application>` children for one kind each.
    fn colors(&mut self, root: Element<'_>) -> Colors {
        let Some(element) = root.child("colors") else {
            return Colors::default();
        };
        self.check(element, COLOR_ATTRS);
        let mut colors = Colors {
            all: self.tint(element),
            ..Colors::default()
        };
        for child in element.children() {
            let slot = match child.name() {
                "master" => &mut colors.master,
                "microphone" => &mut colors.microphone,
                "application" => &mut colors.application,
                other => {
                    self.warn(child, format!("<colors> has no <{other}> element"));
                    continue;
                }
            };
            self.check(child, COLOR_ATTRS);
            *slot = self.tint(child);
        }
        colors
    }

    fn tint(&mut self, element: Element<'_>) -> Tint {
        let mut colour = |name: &str| {
            let text = element.attr(name)?;
            let parsed = Color::parse(text);
            if parsed.is_none() {
                self.warn(
                    element,
                    format!("{name}={text:?} is not a colour (#RRGGBB)"),
                );
            }
            parsed
        };
        Tint {
            panel: colour("panel"),
            text: colour("text"),
            track: colour("track"),
            accent: colour("accent"),
            muted: colour("muted"),
        }
    }

    fn hud(&mut self, root: Element<'_>) -> HudConfig {
        let defaults = HudConfig::default();
        let Some(element) = root.child("hud") else {
            return defaults;
        };
        self.check(element, HUD_ATTRS);

        let position = match element.attr("position") {
            None => defaults.position,
            Some(name) => Position::from_name(name).unwrap_or_else(|| {
                self.warn(element, format!("unknown position {name:?}"));
                defaults.position
            }),
        };
        let style = match element.attr("style") {
            None => defaults.style,
            Some(name) => Style::from_name(name).unwrap_or_else(|| {
                self.warn(element, format!("unknown style {name:?}"));
                defaults.style
            }),
        };
        let font = match element.attr("font").map(str::trim) {
            None | Some("") => defaults.font.clone(),
            Some(name) => name.to_owned(),
        };
        HudConfig {
            timeout: self.number(element, "timeout", &TIMEOUT_RANGE, defaults.timeout),
            position,
            interactive: self.flag(element, "interactive", defaults.interactive),
            style,
            scale: self.number(element, "scale", &SCALE_RANGE, defaults.scale),
            radius: self.number(element, "radius", &RADIUS_RANGE, defaults.radius),
            border: self.number(element, "border", &BORDER_RANGE, defaults.border),
            opacity: self.number(element, "opacity", &OPACITY_RANGE, defaults.opacity),
            font,
            colors: Colors::default(),
            fade: self.number(element, "fade", &FADE_RANGE, defaults.fade),
        }
    }
}
