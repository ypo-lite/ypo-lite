//! Where each part of the card is.

/// The card's width at most, in device-independent pixels.
pub(super) const WIDTH: f32 = 600.0;
const PAD: f32 = 8.0;
const ROW: f32 = 30.0;
/// The height of a field or a button.
const ITEM: f32 = 26.0;
const GAP: f32 = 4.0;

/// What the card is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Find,
    /// Go to line.
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// Shows or hides the row of *Replace*.
    Expand,
    /// The words before the field of *Go to line*.
    Label,
    /// The first field: what is looked for, or the line.
    Field,
    Status,
    Case,
    Word,
    /// Regular expression.
    Regex,
    InSelection,
    Previous,
    Next,
    Close,
    /// The second field: what to put.
    With,
    ReplaceOne,
    ReplaceAll,
}

impl Part {
    /// Whether a click on it does something.
    pub(super) fn is_button(self) -> bool {
        !matches!(self, Self::Label | Self::Field | Self::With | Self::Status)
    }
}

/// Left, top, width, height in pixels of the card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Box {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Box {
    pub(super) fn holds(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// The card's height, in pixels.
pub(super) fn height(kind: Kind, replace: bool, scale: f32) -> i32 {
    let rows = if kind == Kind::Find && replace {
        2.0
    } else {
        1.0
    };
    ((rows * ROW + 2.0 * PAD) * scale).round() as i32
}

/// The parts of a card `width` pixels wide.
pub(super) fn parts(kind: Kind, replace: bool, width: i32, scale: f32) -> Vec<(Part, Box)> {
    let px = |v: f32| (v * scale).round() as i32;
    let at = |x: i32, row: i32, w: i32| Box {
        x,
        y: px(PAD + (ROW - ITEM) / 2.0) + row * px(ROW),
        w: w.max(0),
        h: px(ITEM),
    };
    let mut parts = Vec::new();
    let mut right = width - px(PAD);
    let mut from_right = |parts: &mut Vec<(Part, Box)>, part, w: f32, gap: f32| {
        right -= px(w);
        parts.push((part, at(right, 0, px(w))));
        right -= px(gap);
    };
    from_right(&mut parts, Part::Close, 26.0, GAP);
    match kind {
        Kind::Line => {
            from_right(&mut parts, Part::Status, 120.0, GAP);
            let label = px(84.0);
            parts.push((Part::Label, at(px(PAD), 0, label)));
            let x = px(PAD) + label;
            parts.push((Part::Field, at(x, 0, right - x)));
        }
        Kind::Find => {
            from_right(&mut parts, Part::Next, 26.0, GAP);
            from_right(&mut parts, Part::Previous, 26.0, 2.0 * GAP);
            from_right(&mut parts, Part::InSelection, 48.0, GAP);
            if cfg!(feature = "regex") {
                from_right(&mut parts, Part::Regex, 28.0, GAP);
            }
            from_right(&mut parts, Part::Word, 44.0, GAP);
            from_right(&mut parts, Part::Case, 30.0, 2.0 * GAP);
            from_right(&mut parts, Part::Status, 92.0, GAP);
            let expand = px(22.0);
            parts.push((Part::Expand, at(px(PAD), 0, expand)));
            let x = px(PAD) + expand + px(GAP);
            let field = right - x;
            parts.push((Part::Field, at(x, 0, field)));
            if replace {
                parts.push((Part::With, at(x, 1, field)));
                let mut next = x + field + px(GAP);
                for (part, w) in [(Part::ReplaceOne, 76.0), (Part::ReplaceAll, 80.0)] {
                    parts.push((part, at(next, 1, px(w))));
                    next += px(w + GAP);
                }
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_fit_the_card_without_overlapping() {
        for (kind, replace) in [(Kind::Find, false), (Kind::Find, true), (Kind::Line, false)] {
            let (width, high) = (560, height(kind, replace, 1.0));
            let parts = parts(kind, replace, width, 1.0);
            for (i, &(part, b)) in parts.iter().enumerate() {
                assert!(
                    b.x >= 0 && b.x + b.w <= width && b.y + b.h <= high,
                    "{part:?}"
                );
                for &(other, o) in &parts[i + 1..] {
                    let apart = b.x + b.w <= o.x
                        || o.x + o.w <= b.x
                        || b.y + b.h <= o.y
                        || o.y + o.h <= b.y;
                    assert!(apart, "{part:?} over {other:?}");
                }
            }
        }
    }
}
