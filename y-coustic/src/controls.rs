//! `<controls>`: groups of keys, each aimed by a target or by layers of its own.
//!
//! A modifier chooses what a set of keys controls. One `<keys>` group
//! (`up`, `down`, `mute`) is aimed one of two ways: a `target` (the keys control
//! that, with no modifier held) or its own `<layer>`s (a modifier and a target
//! each, so the modifier held says what the keys control). It expands at load
//! into plain bindings. Nothing is shared between groups: a set of keys that
//! only handles the microphone is a group with `target="mic"`. Pure: no Win32
//! beyond the modifier constants, so the expansion runs in tests and the
//! settings app can share it.
//!
//! The groups stay in [`Settings`](crate::config::Settings) as written, and the
//! expansion is computed from them. Saving the settings writes the groups back,
//! not the bindings they expand to: a layer edited in a settings app must stay
//! one layer.
//!
//! Media keys (`VolumeUp`, `VolumeDown`, `VolumeMute`) are the one special
//! case: the keyboard hook is the only route that treats them the same on every
//! machine (see `Fallback::HookOnly`), and the bare key is Windows' own, so a
//! group's `plain` attribute says whether y-coustic takes it:
//!
//! | `plain=` | Bare volume keys | Modifier + volume key |
//! | --- | --- | --- |
//! | `windows` (default) | Windows, with its flyout | y-coustic layers |
//! | `replace` | y-coustic, with its HUD | y-coustic layers |

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
    VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use y_core::hotkey::Hotkey;

use crate::config::Binding;
use crate::model::{Action, Target};

/// Whether a media group lets the bare keys through to Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Plain {
    /// The bare key is Windows': its volume, its flyout.
    #[default]
    Windows,
    /// The bare key is y-coustic's.
    Replace,
}

impl Plain {
    /// The name used in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Replace => "replace",
        }
    }

    /// The one the file calls `name`; `None` for a name nobody knows.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "windows" => Some(Self::Windows),
            "replace" => Some(Self::Replace),
            _ => None,
        }
    }
}

/// What a group's keys control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// One thing, with no modifier held: `target="mic"`.
    Target(Target),
    /// What the modifier held says: the group's own `<layer>`s. With none, the
    /// group controls nothing (and is warned about).
    Layers(Vec<Layer>),
}

impl Default for Scope {
    fn default() -> Self {
        Self::Layers(Vec::new())
    }
}

impl Scope {
    /// The layers the scope stands for: a target is the one layer with no
    /// modifier.
    pub fn layers(&self) -> Vec<Layer> {
        match self {
            Self::Target(target) => vec![Layer {
                modifiers: 0,
                target: *target,
            }],
            Self::Layers(layers) => layers.clone(),
        }
    }
}

/// One `<keys>` element: up to three keys, each optional, and what they
/// control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysGroup {
    /// The key that raises the volume.
    pub up: Option<Hotkey>,
    /// The key that lowers the volume.
    pub down: Option<Hotkey>,
    /// The key that mutes.
    pub mute: Option<Hotkey>,
    /// Only meaningful for media keys.
    pub plain: Plain,
    /// What the keys act on: one target, or the group's own layers.
    pub scope: Scope,
}

impl KeysGroup {
    /// How a message names the group: its keys, as written.
    pub fn label(&self) -> String {
        let keys: Vec<String> = [self.up, self.down, self.mute]
            .into_iter()
            .flatten()
            .map(|key| {
                // Auto-repeat is not part of what a person wrote.
                let own = HOT_KEY_MODIFIERS(key.modifiers.0 & !MOD_NOREPEAT.0);
                Hotkey::new(own, key.key).to_string()
            })
            .collect();
        format!("the keys {}", keys.join(" / "))
    }

    /// The keys the group has, with the action each stands for.
    fn entries(&self) -> impl Iterator<Item = (Action, Hotkey)> {
        [
            (Action::VolumeUp, self.up),
            (Action::VolumeDown, self.down),
            (Action::Mute, self.mute),
        ]
        .into_iter()
        .filter_map(|(action, key)| key.map(|key| (action, key)))
    }

    /// Whether any key of the group is a media key, which is when `plain`
    /// has something to say.
    pub fn has_media_keys(&self) -> bool {
        self.entries().any(|(_, key)| is_media_key(key.key))
    }
}

/// One `<layer>`: held modifiers, and what the group's keys then control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer {
    /// `MOD_*` flags, without `MOD_NOREPEAT`; `0` for the bare keys.
    pub modifiers: u32,
    /// What the keys control while the layer's modifiers are held.
    pub target: Target,
}

/// The `<controls>` section as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Controls {
    /// The groups, in file order.
    pub keys: Vec<KeysGroup>,
}

impl Controls {
    /// Whether there is no group.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// `VolumeUp`, `VolumeDown` or `VolumeMute`.
pub fn is_media_key(key: VIRTUAL_KEY) -> bool {
    key == VK_VOLUME_UP || key == VK_VOLUME_DOWN || key == VK_VOLUME_MUTE
}

/// The modifiers of a `mod` attribute: `none`, or `Win`, `Ctrl`, `Alt`, `Shift`
/// joined by `+`, in any order and case.
pub fn parse_modifiers(text: &str) -> Option<u32> {
    let mut modifiers = 0;
    for part in text.split('+') {
        modifiers |= match part.trim().to_ascii_lowercase().as_str() {
            "none" if text.trim().eq_ignore_ascii_case("none") => 0,
            "win" | "windows" => MOD_WIN.0,
            "ctrl" | "control" => MOD_CONTROL.0,
            "alt" => MOD_ALT.0,
            "shift" => MOD_SHIFT.0,
            _ => return None,
        };
    }
    Some(modifiers)
}

/// The spelling [`parse_modifiers`] reads back: `none`, or `Win+Ctrl+Alt+Shift`
/// in that order, the same as a hotkey's own.
pub fn format_modifiers(modifiers: u32) -> String {
    let mut text = String::new();
    for (flag, name) in [
        (MOD_WIN, "Win"),
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
    ] {
        if modifiers & flag.0 != 0 {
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

/// What a binding is keyed on: the key and its modifiers, not auto-repeat.
fn identity(hotkey: Hotkey) -> (u16, u32) {
    (hotkey.key.0, hotkey.modifiers.0 & !MOD_NOREPEAT.0)
}

/// Where a binding came from: a single `<hotkey>`, or a layer of a group (a
/// group aimed by a target has its one layer, `0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The n-th single `<hotkey>`.
    Hotkey(usize),
    /// A layer of a group.
    Layer {
        /// The group, in file order.
        group: usize,
        /// The layer within the group.
        layer: usize,
    },
}

/// What a problem is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The n-th single hotkey.
    Hotkey(usize),
    /// The n-th group as a whole: it controls nothing.
    Group(usize),
    /// A layer of a group: it uses `Alt`, or one of its keys is used twice.
    Layer {
        /// The group, in file order.
        group: usize,
        /// The layer within the group.
        layer: usize,
    },
}

/// A warning, and the row of an editor it belongs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// What the problem is about.
    pub place: Place,
    /// What is wrong, as the warning says it.
    pub message: String,
}

/// Everything [`expand`] works out: the bindings with where each came from, and
/// the problems with where each belongs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expansion {
    /// The bindings to register, each with where it came from.
    pub bindings: Vec<(Binding, Origin)>,
    /// What is wrong in the configuration, each with where it belongs.
    pub problems: Vec<Problem>,
}

/// The bindings to register: the single `<hotkey>`s, then every group crossed
/// with its own layers, and the warnings the crossing produced.
///
/// * A media key's binding goes through the hook only (`hook_only`).
/// * With `plain="windows"`, the bare media keys are left out: they stay
///   Windows'.
/// * A layer holding `Alt` is kept but warned about: swallowing `Alt+key` leaves
///   the system seeing a lone `Alt` tap, which moves focus to a menu bar.
/// * A combination used twice keeps the first use and warns about the second.
pub fn expand(hotkeys: &[Binding], controls: &Controls) -> (Vec<Binding>, Vec<String>) {
    let expansion = expand_origins(hotkeys, controls);
    (
        expansion
            .bindings
            .into_iter()
            .map(|(binding, _)| binding)
            .collect(),
        expansion
            .problems
            .into_iter()
            .map(|problem| problem.message)
            .collect(),
    )
}

/// [`expand`], with where each binding and each warning comes from: what a
/// settings app needs to put a marker on the right row.
pub fn expand_origins(hotkeys: &[Binding], controls: &Controls) -> Expansion {
    let mut bindings: Vec<(Binding, Origin)> = Vec::new();
    let mut problems = Vec::new();

    let mut push = |binding: Binding, origin: Origin, label: &str, problems: &mut Vec<Problem>| {
        if bindings
            .iter()
            .any(|(known, _)| identity(known.hotkey) == identity(binding.hotkey))
        {
            let (place, from) = match origin {
                Origin::Hotkey(index) => (Place::Hotkey(index), "<hotkeys>"),
                Origin::Layer { group, layer } => (Place::Layer { group, layer }, label),
            };
            problems.push(Problem {
                place,
                message: format!(
                    "{} is used twice: the use in {from} is ignored",
                    binding.hotkey
                ),
            });
        } else {
            bindings.push((binding, origin));
        }
    };

    for (index, binding) in hotkeys.iter().enumerate() {
        push(*binding, Origin::Hotkey(index), "<hotkeys>", &mut problems);
    }

    for (group_index, group) in controls.keys.iter().enumerate() {
        let label = group.label();
        let layers = group.scope.layers();
        if layers.is_empty() {
            problems.push(Problem {
                place: Place::Group(group_index),
                message: format!("{label} controls nothing: give it a target or a <layer>"),
            });
        }
        for (layer_index, layer) in layers.iter().enumerate() {
            if layer.modifiers & MOD_ALT.0 != 0 {
                problems.push(Problem {
                    place: Place::Layer {
                        group: group_index,
                        layer: layer_index,
                    },
                    message: format!(
                        "{label}: the layer {} uses Alt: releasing Alt alone afterwards \
                         focuses the menu bar of the window in front",
                        format_modifiers(layer.modifiers)
                    ),
                });
            }
        }
        for (layer_index, layer) in layers.iter().enumerate() {
            for (action, key) in group.entries() {
                let media = is_media_key(key.key);
                let own = key.modifiers.0 & !MOD_NOREPEAT.0;
                let bare = own == 0 && layer.modifiers == 0;
                if media && bare && group.plain == Plain::Windows {
                    continue; // the bare key stays Windows'
                }

                let combined = Hotkey::new(
                    HOT_KEY_MODIFIERS(key.modifiers.0 | layer.modifiers),
                    key.key,
                );
                push(
                    Binding {
                        hotkey: combined,
                        action,
                        target: layer.target,
                        hook_only: media,
                    },
                    Origin::Layer {
                        group: group_index,
                        layer: layer_index,
                    },
                    &label,
                    &mut problems,
                );
            }
        }
    }

    Expansion { bindings, problems }
}

#[cfg(test)]
mod tests;
