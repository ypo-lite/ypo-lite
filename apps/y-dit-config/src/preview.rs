//! The preview: a sample drawn by y-textedit's painter (`y_editor::sample`), so
//! that what is shown is what y-dit draws, with the settings as they are on the
//! screen, saved or not.

use std::cell::RefCell;

use windows_reactor::*;
use y_core::monitor::Monitor;
use y_editor::config::theme::{NAMES, ThemeFile};
use y_editor::config::{Config, Settings};
use y_editor::sample::{Marks, Sample, render_png};
use y_textedit::Language;
use ypo_ui::prelude::*;

use crate::colours_view::Shown;
use crate::{ConfigApp, Msg};

/// The height of the picture, in device-independent pixels.
const HEIGHT: f64 = 360.0;
/// The narrowest it is drawn: below, it is shrunk.
const LEAST_WIDTH: f64 = 200.0;
/// How many pictures are kept: a few go back and forth (a side, a sample).
const KEPT: usize = 4;

/// The languages a sample can be seen in.
const SAMPLES: [&str; 2] = ["Code", "Markdown"];

#[derive(Clone)]
struct Picture {
    image: EncodedImage,
    /// In device-independent pixels.
    width: f64,
    height: f64,
}

/// The light side's theme, the dark one's.
type Pair = [Option<ThemeFile>; 2];

type Key = (Settings, Pair, Sample);

/// What a screen asks of the preview.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    /// The side shown; `None`: the preview's own switch.
    pub dark: Option<bool>,
    /// The language shown; `None`: the preview's own choice.
    pub language: Option<Language>,
    pub marks: Marks,
    /// The entry of [`NAMES`] being chosen: what shows it is turned on.
    pub choosing: Option<usize>,
}

impl Look {
    /// What Colours asks: its scope, and something to see each colour on.
    pub fn of_colours(shown: &Shown<'_>) -> Self {
        let selected = shown.editing.is_some_and(|at| NAMES[at] == "selection");
        Self {
            dark: shown.scope.dark,
            language: shown.scope.language,
            marks: if selected {
                Marks::Selected
            } else {
                Marks::Found
            },
            choosing: shown.editing,
        }
    }

    /// What Themes asks: the theme's own side, and the language it changes.
    pub fn of_theme(
        dark: bool,
        language: Option<Language>,
        selected: bool,
        choosing: Option<usize>,
    ) -> Self {
        Self {
            dark: Some(dark),
            language,
            marks: if selected {
                Marks::Selected
            } else {
                Marks::Found
            },
            choosing,
        }
    }

    /// `settings`, with what hides the entry being chosen turned on.
    fn settings(self, settings: &Settings) -> Settings {
        let mut settings = settings.clone();
        let options = &mut settings.editor;
        match self.choosing.and_then(|at| NAMES.get(at)).copied() {
            Some("whitespace") => (options.show_whitespace, options.show_eol) = (true, true),
            Some("line-numbers") => options.line_numbers = true,
            Some("current-line") => options.current_line = true,
            _ => {}
        }
        settings
    }
}

/// What the preview remembers: how the sample is looked at, and the pictures
/// already drawn.
pub struct Preview {
    pub dark: bool,
    pub markdown: bool,
    pictures: RefCell<Vec<(Key, Option<Picture>)>>,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            dark: y_core::theme::is_dark(),
            markdown: false,
            pictures: RefCell::new(Vec::new()),
        }
    }
}

impl Preview {
    /// Forgets the pictures.
    pub fn clear(&mut self) {
        self.pictures.get_mut().clear();
    }

    /// The language of its own choice.
    pub fn language(&self) -> Language {
        match self.markdown {
            true => Language::MARKDOWN,
            false => Language::named("Rust"),
        }
    }

    /// The sample `width` wide, drawn once for as long as nothing that decides
    /// it changes.
    fn picture(
        &self,
        settings: &Settings,
        themes: Pair,
        look: Look,
        (width, dpi): (f64, u32),
    ) -> Option<Picture> {
        let pixels = |length: f64| (length * f64::from(dpi) / 96.0).round() as i32;
        let settings = &look.settings(settings);
        let sample = Sample {
            language: look.language.unwrap_or_else(|| self.language()),
            dark: look.dark.unwrap_or(self.dark),
            marks: look.marks,
            width: pixels(width.max(LEAST_WIDTH)),
            height: pixels(HEIGHT),
            dpi,
        };
        let key = (settings.clone(), themes, sample);
        if let Some((_, picture)) = self.pictures.borrow().iter().find(|(k, _)| *k == key) {
            return picture.clone();
        }
        let mut config = Config::from(settings.clone());
        config.themes.clone_from(&key.1);
        let shown = |length: i32| f64::from(length) * 96.0 / f64::from(dpi);
        let picture = render_png(&config, sample).map(|bytes| Picture {
            image: EncodedImage::new(bytes),
            width: shown(sample.width),
            height: shown(sample.height),
        });
        let mut pictures = self.pictures.borrow_mut();
        if pictures.len() >= KEPT {
            pictures.remove(0);
        }
        pictures.push((key, picture.clone()));
        picture
    }

    /// The panel: the sample, and what it is looked at with.
    pub fn pane(
        &self,
        settings: &Settings,
        themes: Pair,
        look: Look,
        viewport: Viewport,
        context: &ViewContext<ConfigApp>,
    ) -> View {
        let width = viewport.inset(CARD_INSET).width;
        let dpi = Monitor::from_foreground()
            .unwrap_or_else(Monitor::primary)
            .dpi;
        let choices: Vec<Choice<'_>> = SAMPLES.iter().map(|label| Choice::new(label)).collect();
        let sample = segmented(
            &choices,
            Some(usize::from(self.markdown)),
            context.callback(|at: usize| Msg::PreviewMarkdown(at == 1)),
        );
        let drawn: View = match self.picture(settings, themes, look, (width, dpi)) {
            Some(picture) => {
                let scale = (width / picture.width).clamp(0.0, 1.0);
                Image::new()
                    .source_data(picture.image)
                    .stretch(Stretch::Uniform)
                    .width(picture.width * scale)
                    .height(picture.height * scale)
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .into()
            }
            None => text::caption("The preview could not be drawn.").into(),
        };
        // A choice the screen has made is not offered.
        let dark = look
            .dark
            .is_none()
            .then(|| labeled_switch("Dark", self.dark, context.callback(Msg::PreviewDark)));
        let mut body = Stack::vertical(space::M);
        if look.language.is_none() {
            body = body.child("sample", sample);
        }
        panel("Preview", dark, body.child("picture", drawn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_drawn_again_only_when_it_would_look_different() {
        crate::tests::ours();
        let mut preview = Preview {
            dark: true,
            ..Preview::default()
        };
        let mut settings = Settings::default();
        let draw = |preview: &Preview, settings: &Settings| {
            let look = Look::default();
            assert!(
                preview
                    .picture(settings, Default::default(), look, (400.0, 96))
                    .is_some()
            );
            preview.pictures.borrow().len()
        };
        assert_eq!(draw(&preview, &settings), 1);
        assert_eq!(draw(&preview, &settings), 1);
        settings.editor.line_numbers = false;
        assert_eq!(draw(&preview, &settings), 2);
        preview.markdown = true;
        for dark in [false, true, false] {
            preview.dark = dark;
            draw(&preview, &settings);
        }
        assert_eq!(preview.pictures.borrow().len(), KEPT);
        preview.clear();
        assert!(preview.pictures.borrow().is_empty());
    }
}
