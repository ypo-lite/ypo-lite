//! Colour emoji drawn by a second copy of y-snap.
//!
//! Direct2D and DirectWrite, which draw colour emoji, leave megabytes in the
//! process that used them (see `y_core::overlay`'s colour text). So at start-up
//! and on every reload the application runs itself with [`ARGUMENT`], and that
//! copy reads `y-snap.xml`, renders every emoji the overlays can show, writes
//! them to its standard output and exits. The application keeps the pixels and
//! never loads DirectX. The argument is only a mode: the helper is told nothing
//! else, it works out what to draw from the same file the application just read.
//!
//! Something the helper did not foresee is drawn by the application when it is
//! first needed, as it was before there was a helper — and so is everything if
//! the helper cannot run, or `emoji-helper="false"` asks for it.

use crate::config::Settings;
use crate::{min_overlay, overlay};
use y_core::overlay::color_helper;

/// The command-line argument that makes y-snap a helper.
pub const ARGUMENT: &str = "--render-glyphs";

/// Asks a helper for the glyphs of `settings`, unless they ask for none. Says
/// why on failure; nothing is lost then, only drawn later by this process.
pub fn fetch(settings: &Settings) -> Result<usize, String> {
    if !settings.overlay.emoji_helper {
        return Ok(0);
    }
    color_helper::request(ARGUMENT)
}

/// What `y-snap --render-glyphs` does: renders, hands the result over and
/// exits. Never returns.
pub fn serve() -> ! {
    color_helper::serve(|| {
        let Ok(settings) = Settings::load() else {
            // Nothing to draw without a configuration; the parent has its own.
            return Ok(());
        };
        overlay::prerender_icons(&settings.overlay)?;
        min_overlay::prerender_glyphs(&settings.min_button.items, &settings.overlay)
    })
}
