//! A Markdown preview that never reads its text whole.
//!
//! The text is any [`y_text::TextSource`]: a file read through a cache of
//! pages, or the text being edited. [`doc::Doc`] cuts it into segments of
//! about 16 KB (offsets only), and lays out the few near the view on demand
//! ([`layout`], from `pulldown-cmark`'s events); [`render`] paints them in
//! bands through a [`render::Surface`]: GDI, DirectWrite ([`dw`]), or the
//! automatic one (GDI, and DirectWrite only for the words that hold an emoji).
//! The layout is plain data (runs of text and rectangles), so a renderer is a
//! width function and two drawing calls.
//!
//! The source is passed to each call, not owned: an editor keeps its buffer
//! and lends it to the preview when it paints.
//!
//! Measured (plan `y-dit/docs/design/plan.md` D9, `y-dit/docs/spikes.md` S4): a
//! 10 MB Markdown file costs 2.5 MB of private memory in GDI.

pub mod doc;
pub mod dw;
pub mod layout;
mod picture;
pub mod render;
mod select;
pub mod theme;
pub mod view;

pub use doc::Doc;
pub use picture::local_path;
pub use render::{AutoSurface, GdiSurface, Place, Surface};
pub use theme::Theme;
pub use view::{Ctx, Pointer, View};
