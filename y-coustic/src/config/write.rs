//! Writing `y-coustic.xml`: [`Settings::to_xml`] and the safe save.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use y_core::overlay::Color;
use y_core::xml::Writer;

use super::*;

/// Whether this process has already kept the original file as a backup.
static BACKED_UP: AtomicBool = AtomicBool::new(false);

impl Settings {
    /// Renders this configuration as `y-coustic.xml`, in the shape
    /// [`Settings::parse`] reads back, with the comments, unknown attributes
    /// and unusable elements the file had ([`crate::kept`]). Sections come in a
    /// fixed order, each with its attributes in a fixed order; the empty lines
    /// of the original are kept where they were, the others are the writer's.
    /// Writing what was read gives the same bytes again.
    pub fn to_xml(&self) -> String {
        let mut writer = Writer::new();
        writer.declaration();
        kept::write_notes(&mut writer, &self.kept.prolog);
        writer.open("y-coustic");
        for name in kept::SECTIONS {
            self.write_section(&mut writer, name);
        }
        kept::write_notes(&mut writer, &self.kept.root_tail);
        writer.close();
        // Comments after the root element go on lines of their own.
        kept::write_notes(&mut writer, &self.kept.epilog);
        writer.finish()
    }

    /// One section, preceded by its comments and an empty line. A section
    /// that is empty by default is left out unless the file had it.
    fn write_section(&self, w: &mut Writer, name: &str) {
        let kept_section = self.kept.section(name);
        let present = kept_section.is_some();
        let wanted = match name {
            "controls" => !self.controls.is_empty(),
            "mouse" => !self.mouse.is_empty(),
            "colors" => self.hud.colors != Colors::default(),
            _ => true,
        };
        if !wanted && !present {
            return;
        }

        let part = kept_section.map(|section| &section.part);
        w.blank_line();
        if let Some(part) = part {
            kept::write_notes(w, &part.lead);
            if part.blank_before {
                w.blank_line();
            }
        }
        w.open(name);
        match name {
            "volume" => w.attr("step", &self.step.to_string()),
            "watch" => {
                w.attr("master", self.watch.master.name());
                w.attr("microphone", self.watch.microphone.name());
            }
            "tray" => self.write_tray_attributes(w),
            "mixer" => {
                w.attr("anchor", self.mixer.anchor.name());
                w.attr("max-rows", &self.mixer.max_rows.to_string());
                w.attr("system-sounds", &self.mixer.system_sounds.to_string());
            }
            "hud" => self.write_hud_attributes(w),
            "colors" => write_tint(w, &self.hud.colors.all),
            _ => {}
        }
        kept::write_extra(w, part);

        match name {
            "controls" => self.write_controls(w),
            "hotkeys" => self.write_hotkeys(w),
            "mouse" => self.write_mouse(w),
            "colors" => write_kind_colors(w, &self.hud.colors),
            _ => {}
        }
        if let Some(section) = kept_section {
            kept::write_notes(w, &section.tail);
        }
        w.close();
    }

    fn write_tray_attributes(&self, w: &mut Writer) {
        w.attr("hover-delay", &self.tray.hover_delay.to_string());
        w.attr("click", self.tray.click.name());
        w.attr("double-click", self.tray.double_click.name());
        w.attr("middle-click", self.tray.middle_click.name());
        w.attr("wheel", &self.tray.wheel.to_string());
        w.attr("icon", self.tray.icon.name());
    }

    fn write_hud_attributes(&self, w: &mut Writer) {
        let hud = &self.hud;
        w.attr("style", hud.style.name());
        w.attr("position", hud.position.name());
        w.attr("timeout", &hud.timeout.to_string());
        w.attr("interactive", &hud.interactive.to_string());
        w.attr("scale", &hud.scale.to_string());
        w.attr("radius", &hud.radius.to_string());
        w.attr("border", &hud.border.to_string());
        w.attr("opacity", &hud.opacity.to_string());
        w.attr("font", &hud.font);
        w.attr("fade", &hud.fade.to_string());
    }

    fn write_controls(&self, w: &mut Writer) {
        for (index, group) in self.controls.keys.iter().enumerate() {
            let kept = self.kept.keys.get(index);
            let part = kept.map(|group| &group.part);
            // A group with children of its own is a block: set it apart.
            if index > 0 && matches!(&group.scope, Scope::Layers(layers) if !layers.is_empty()) {
                w.blank_line();
            }
            kept::open_entry(w, "keys", part);
            for (name, key) in [("up", group.up), ("down", group.down), ("mute", group.mute)] {
                if let Some(key) = key {
                    w.attr(name, &key.to_string());
                }
            }
            if group.has_media_keys() {
                w.attr("plain", group.plain.name());
            }
            if let Scope::Target(target) = &group.scope {
                w.attr("target", target.name());
            }
            kept::write_extra(w, part);
            if let Scope::Layers(layers) = &group.scope {
                for (at, layer) in layers.iter().enumerate() {
                    let layer_part = kept.and_then(|group| group.layers.get(at));
                    kept::open_entry(w, "layer", layer_part);
                    w.attr("mod", &controls::format_modifiers(layer.modifiers));
                    w.attr("target", layer.target.name());
                    kept::write_extra(w, layer_part);
                    w.close();
                }
            }
            if let Some(kept) = kept {
                kept::write_notes(w, &kept.tail);
            }
            w.close();
        }
    }

    fn write_hotkeys(&self, w: &mut Writer) {
        for (index, binding) in self.hotkeys.iter().enumerate() {
            kept::open_entry(w, "hotkey", self.kept.hotkeys.get(index));
            w.attr("key", &binding.hotkey.to_string());
            w.attr("action", binding.action.name());
            if binding.target != Target::Master {
                w.attr("target", binding.target.name());
            }
            if let Action::SetVolume(percent) = binding.action {
                w.attr("value", &percent.to_string());
            }
            kept::write_extra(w, self.kept.hotkeys.get(index));
            w.close();
        }
    }

    fn write_mouse(&self, w: &mut Writer) {
        for (index, binding) in self.mouse.iter().enumerate() {
            let part = self.kept.mouse.get(index);
            let modifiers = controls::format_modifiers(binding.modifiers);
            match (binding.input, binding.action) {
                (Input::Wheel | Input::WheelTilt, _) => {
                    kept::open_entry(w, "wheel", part);
                    w.attr("mod", &modifiers);
                    if binding.input == Input::WheelTilt {
                        w.attr("axis", "horizontal");
                    }
                    if binding.target != Target::Master {
                        w.attr("target", binding.target.name());
                    }
                    if binding.invert {
                        w.attr("invert", "true");
                    }
                }
                (input, action) => {
                    kept::open_entry(w, "button", part);
                    w.attr("button", input.button_name().unwrap_or("left"));
                    w.attr("mod", &modifiers);
                    let action = action.unwrap_or(Action::Mute);
                    w.attr("action", action.name());
                    if let Action::SetVolume(percent) = action {
                        w.attr("value", &percent.to_string());
                    }
                    if binding.target != Target::Master && action != Action::Mixer {
                        w.attr("target", binding.target.name());
                    }
                }
            }
            kept::write_extra(w, part);
            w.close();
        }
    }

    /// Writes [`Settings::to_xml`] to [`Settings::path`].
    ///
    /// # Errors
    ///
    /// As [`Settings::save_to`].
    pub fn save(&self) -> io::Result<()> {
        self.save_to(&self.path)
    }

    /// Writes [`Settings::to_xml`] to `path`, creating the folder: on a new
    /// machine `%APPDATA%\Ypo-Lite` does not exist yet.
    ///
    /// The text goes to a temporary file beside `path` and is renamed over it, so
    /// a crash or a full disk never leaves half a file where the user's was. The
    /// first save of a process also keeps what was there as `y-coustic.xml.bak`.
    ///
    /// # Errors
    ///
    /// When the folder, the backup, the temporary file or the rename fails; the
    /// file that was there is then left as it was.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let backup = path.is_file() && !BACKED_UP.swap(true, Ordering::Relaxed);
        self.write_safely(path, backup)
    }

    /// [`Settings::save_to`] with the backup decided by the caller.
    pub(super) fn write_safely(&self, path: &Path, backup: bool) -> io::Result<()> {
        if backup {
            let mut backup = path.as_os_str().to_owned();
            backup.push(".bak");
            std::fs::copy(path, backup)?;
        }

        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        std::fs::write(&temporary, self.to_xml())?;
        std::fs::rename(&temporary, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&temporary);
        })
    }
}

/// `#RRGGBB`, or `#RRGGBBAA` when not fully opaque: what [`Color::parse`]
/// reads back.
fn color_hex(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    }
}

/// The colours a tint sets, as attributes.
fn write_tint(w: &mut Writer, tint: &Tint) {
    for (name, color) in [
        ("panel", tint.panel),
        ("text", tint.text),
        ("track", tint.track),
        ("accent", tint.accent),
        ("muted", tint.muted),
    ] {
        if let Some(color) = color {
            w.attr(name, &color_hex(color));
        }
    }
}

/// The `<master>`, `<microphone>` and `<application>` children that set
/// anything.
fn write_kind_colors(w: &mut Writer, colors: &Colors) {
    for (name, tint) in [
        ("master", &colors.master),
        ("microphone", &colors.microphone),
        ("application", &colors.application),
    ] {
        if *tint != Tint::default() {
            w.open(name);
            write_tint(w, tint);
            w.close();
        }
    }
}
