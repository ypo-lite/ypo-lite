//! What a file differs by from the one it is compared with, as bars in the
//! margin. The host says which lines; the editor does not follow them through
//! an edit: they are of the file as it was last compared.

use y_core::paint::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

impl ChangeKind {
    /// Middle tones, seen on a light ground and a dark one.
    pub(super) fn color(self) -> Rgba {
        match self {
            ChangeKind::Added => Rgba(63, 160, 80, 255),
            ChangeKind::Changed => Rgba(60, 130, 220, 255),
            ChangeKind::Removed => Rgba(215, 80, 80, 255),
        }
    }
}

/// A stretch of lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineChange {
    /// The first line, from 1; for [`ChangeKind::Removed`], the line after
    /// which lines are gone (0: before the first).
    pub first: u64,
    /// How many lines; none for what is removed.
    pub lines: u64,
    pub kind: ChangeKind,
}

/// The mark of a row of `line`; `ends_line`: it is the line's last row, under
/// which a removal shows. `changes` are in the order of their lines.
pub(super) fn kind_of(changes: &[LineChange], line: u64, ends_line: bool) -> Option<ChangeKind> {
    let after = changes.partition_point(|change| change.first <= line);
    let change = changes.get(after.checked_sub(1)?)?;
    match change.kind {
        ChangeKind::Removed => (ends_line && change.first.max(1) == line).then_some(change.kind),
        kind => (line < change.first + change.lines).then_some(kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_the_mark_of_the_stretch_it_is_in() {
        let change = |first, lines, kind| LineChange { first, lines, kind };
        let changes = [
            change(2, 2, ChangeKind::Added),
            change(7, 0, ChangeKind::Removed),
        ];
        let of = |line| kind_of(&changes, line, true);
        assert_eq!(of(1), None);
        assert_eq!(of(3), Some(ChangeKind::Added));
        assert_eq!(of(4), None);
        assert_eq!(of(7), Some(ChangeKind::Removed));
        assert_eq!(kind_of(&changes, 7, false), None);
    }
}
