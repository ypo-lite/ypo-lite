//! A sample document drawn offscreen by the editor's own painter, so that
//! the settings app shows what the editor will draw.

use windows::Win32::Graphics::Gdi::GdiFlush;
use y_core::frame;
use y_core::gdi::{Dib, MemoryDc, Rows};
use y_text::search::Query;
use y_textedit::{Area, Language, TextEdit, TextView, Theme};

use crate::config::Config;
use crate::config::theme::{Window, choose, editor_theme};

/// What the code sample holds: tabs, a comment, strings, numbers, brackets,
/// spaces left at an end, a character that shows only with control characters,
/// and a line long enough to be wrapped.
const CODE: &str = "struct Price {\n\
\tcents: u32,\n\
}\n\
\n\
/// Adds the prices up.\n\
fn total(prices: &[u32]) -> u32 {\n\
\tlet mut sum = 0;   \n\
\tfor price in prices {\n\
\t\tsum += price; // 10 of them: \"ok\u{200B}\"\n\
\t}\n\
\tlog::info!(\"a line that is long enough to go past the edge of a narrow window: {sum}\");\n\
\tsum\n\
}\n";

const PROSE: &str = "# Shopping list\n\n\
Some *emphasised* and **strong** words, a [link](https://example.com) and `code`.   \n\
A paragraph that is long enough to go past the edge of a narrow window, to show how it goes on.\n\n\
- [x] Bread\n\
- [ ] Milk\n\
\t- and a nested item\n";

/// The line the caret is on, at its start, counted from 0: in the code, the
/// brace closing the first block, so that the pair is marked.
const CARET_LINE: usize = 2;

/// What is shown besides the text, its caret and the bracket by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marks {
    /// Nothing more.
    #[default]
    None,
    /// Matches of a search and a bookmark.
    Found,
    /// Those, and a selection, which takes the current line's place.
    Selected,
}

/// What to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Markdown gets the prose, any other language the code.
    pub language: Language,
    /// The window's side; a theme of the other one still wins in the editor.
    pub dark: bool,
    /// In physical pixels.
    pub width: i32,
    /// In physical pixels.
    pub height: i32,
    /// The dots per inch it is drawn for.
    pub dpi: u32,
    /// What is shown besides the text.
    pub marks: Marks,
}

/// The window's colours, as the editor's own window has them.
fn window(dark: bool) -> Window {
    let colors = frame::palette(dark);
    Window {
        dark,
        body: colors.body,
        text: colors.text,
        track: colors.strip,
        thumb: colors.border,
        accent: colors.accent,
    }
}

/// What the editor paints a document of `language` with, in a window of the
/// side `dark`; and the side the colours are of, which a theme may choose.
#[must_use]
pub fn painted_with(config: &Config, language: Language, dark: bool) -> (bool, Theme) {
    let window = window(dark);
    let theme = config.themes[usize::from(dark)].as_ref();
    let (side, chosen) = choose(theme, &config.colors, window, language);
    (side, editor_theme(&chosen, side, window))
}

/// Puts what `marks` asks for on the sample, once its rows are measured.
fn mark(editor: &mut TextEdit, text: &str, marks: Marks, scale: f32) {
    let line = |number: usize| {
        let before = text.match_indices('\n').nth(number - 1);
        before.map_or(0, |(at, _)| at + 1)
    };
    let word = if text == PROSE { "narrow" } else { "price" };
    if marks != Marks::None {
        editor
            .view_mut()
            .set_highlight(Query::new(word, false, false));
        #[cfg(feature = "bookmarks")]
        {
            editor.go_to(line(1) as u64, 1, 0, scale);
            editor.view_mut().toggle_bookmark();
        }
    }
    editor.go_to(line(CARET_LINE) as u64, 1, 0, scale);
    if marks == Marks::Selected {
        let from = line(CARET_LINE + 1);
        let to = line(CARET_LINE + 3).saturating_sub(1).max(from);
        editor.show_match(from as u64, to as u64, 0, scale);
    }
}

/// The sample as `config` has the editor draw it, as a PNG. `None` for a size
/// that is not positive, or if Windows refuses the bitmap.
pub fn render_png(config: &Config, sample: Sample) -> Option<Vec<u8>> {
    let Sample {
        language,
        dark,
        width,
        height,
        dpi,
        marks,
    } = sample;
    let mut dib = Dib::new(width, height, Rows::TopDown)?;
    let memory = MemoryDc::new(None)?;
    let text = if language == Language::MARKDOWN {
        PROSE
    } else {
        CODE
    };
    let mut view = TextView::empty();
    view.buffer_mut().insert(0, text.as_bytes());
    view.set_language(language);
    let mut editor = TextEdit::new(view);
    editor.set_options(&config.editor);

    let (_, theme) = painted_with(config, language, dark);
    let scale = dpi as f32 / 96.0;
    let area = Area {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    {
        let _selected = memory.select(dib.handle());
        // Once to measure the rows, without which the caret's move would
        // scroll to it.
        editor.paint(memory.handle(), area, scale, &theme);
        mark(&mut editor, text, marks, scale);
        editor.paint(memory.handle(), area, scale, &theme);
        // SAFETY: no pointer.
        // It says whether the batch drew; the pixels are read either way.
        let _ = unsafe { GdiFlush() };
    }
    let mut rgba = dib.bytes_mut().to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        // GDI's text leaves no alpha.
        pixel[3] = 255;
    }
    Some(y_core::png::encode_rgba(width as u32, height as u32, &rgba))
}

#[cfg(test)]
mod tests;
