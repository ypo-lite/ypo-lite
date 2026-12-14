//! What the window shows of a document: the editor, the preview, or both side
//! by side with a divider the user drags. Only geometry and state, no window.

use y_textedit::Area;

/// The divider's width, and how far from it a click still takes it, in
/// device-independent pixels.
const DIVIDER_W: f32 = 5.0;
const GRAB: f32 = 3.0;
/// The editor keeps at least this fraction of the width, and so does the
/// preview.
const MIN_SHARE: f32 = 0.15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Edit,
    Split,
    Preview,
}

/// How a document is looked at: each has its own, which counts while it is
/// one that can be previewed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Viewing {
    pub mode: Mode,
    /// What leaving the preview alone goes back to.
    before: Mode,
}

impl Viewing {
    pub(crate) fn show(&mut self, mode: Mode) {
        if mode == Mode::Preview && self.mode != Mode::Preview {
            self.before = self.mode;
        }
        self.mode = mode;
    }

    /// The preview beside the text, or the text alone again.
    pub(crate) fn toggle_split(&mut self) {
        let beside = self.mode == Mode::Split;
        self.show(if beside { Mode::Edit } else { Mode::Split });
    }

    /// The preview alone, or back to what there was.
    pub(crate) fn toggle_preview(&mut self) {
        let alone = self.mode == Mode::Preview;
        self.show(if alone { self.before } else { Mode::Preview });
    }
}

/// The rectangles of a mode, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Places {
    pub editor: Option<Area>,
    pub preview: Option<Area>,
    /// The divider's left and right edge.
    pub divider: Option<(i32, i32)>,
}

pub(crate) struct Split {
    /// The editor's share of the width in a split.
    ratio: f32,
}

impl Split {
    pub(crate) fn new() -> Self {
        Self { ratio: 0.5 }
    }

    pub(crate) fn places(&self, mode: Mode, whole: Area, scale: f32) -> Places {
        match mode {
            Mode::Edit => Places {
                editor: Some(whole),
                preview: None,
                divider: None,
            },
            Mode::Preview => Places {
                editor: None,
                preview: Some(whole),
                divider: None,
            },
            Mode::Split => {
                let width = whole.right - whole.left;
                let bar = (DIVIDER_W * scale).round() as i32;
                let at = whole.left + ((width - bar) as f32 * self.ratio) as i32;
                Places {
                    editor: Some(Area { right: at, ..whole }),
                    preview: Some(Area {
                        left: at + bar,
                        ..whole
                    }),
                    divider: Some((at, at + bar)),
                }
            }
        }
    }

    /// Whether (`x`, `y`) is on the divider, with a little room around it.
    pub(crate) fn on_divider(&self, mode: Mode, whole: Area, scale: f32, x: i32, y: i32) -> bool {
        let Some((from, to)) = self.places(mode, whole, scale).divider else {
            return false;
        };
        let room = (GRAB * scale).round() as i32;
        y >= whole.top && y < whole.bottom && x >= from - room && x < to + room
    }

    /// The divider follows the pointer, its middle under it.
    pub(crate) fn drag_to(&mut self, whole: Area, scale: f32, x: i32) {
        let width = whole.right - whole.left;
        let bar = (DIVIDER_W * scale).round() as i32;
        let travel = (width - bar).max(1) as f32;
        let at = (x - whole.left) as f32 - bar as f32 / 2.0;
        self.ratio = (at / travel).clamp(MIN_SHARE, 1.0 - MIN_SHARE);
    }
}

#[cfg(test)]
mod tests;
