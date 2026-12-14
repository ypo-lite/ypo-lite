//! Problem markers: what is wrong with the settings **as they are being
//! edited**, said on the line concerned and as a ⚠ on the screen's entry in the
//! navigation pane. What the screens write is valid by construction, so this is
//! what a file can say that nothing answers to: a font or a theme that is not
//! there, a key written twice. The banner above every screen keeps saying what
//! is wrong with the files **on disk**.

use y_editor::commands;
use y_editor::config::Settings;

use crate::screens::Screen;
use crate::themes::{Origin, Themes};

/// What is wrong with the face `name`. `faces`: the installed monospaced ones;
/// none listed, nothing is said.
pub fn face(faces: &[String], name: &str) -> Option<String> {
    let known = faces.is_empty() || faces.iter().any(|face| face.eq_ignore_ascii_case(name));
    (!known && !name.is_empty()).then(|| {
        format!("⚠ \"{name}\" is not among the installed monospaced fonts: y-dit may draw another.")
    })
}

/// What is wrong with the theme of a side: `0` the light one, `1` the dark one.
pub fn theme(settings: &Settings, themes: &Themes, side: usize) -> Option<String> {
    let name = settings.theme_names.get(side)?.as_deref()?;
    themes.text(name).is_none().then(|| {
        format!("⚠ There is no theme \"{name}\" that can be read: the window's colours are used.")
    })
}

/// Whether `screen` has something marked.
pub fn on(screen: Screen, settings: &Settings, themes: &Themes, faces: &[String]) -> bool {
    match screen {
        Screen::Editor => face(faces, &settings.editor.face.font).is_some(),
        Screen::Languages => settings
            .editor
            .fonts
            .iter()
            .filter_map(|own| own.font.as_deref())
            .any(|name| face(faces, name).is_some()),
        Screen::Colours => (0..2).any(|side| theme(settings, themes, side).is_some()),
        Screen::Themes => themes
            .names()
            .iter()
            .any(|name| themes.origin(name) == Some(Origin::Broken)),
        Screen::Keys => !commands::table(&settings.key_entries).1.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
