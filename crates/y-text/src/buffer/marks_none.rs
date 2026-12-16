//! In place of `marks.rs` without the `marks` feature: nothing is kept and
//! nothing is done, so that the two can be compared (size, memory).

use super::{Buffer, Piece};

#[derive(Default)]
pub(super) struct Marks {}

#[derive(Default)]
pub(super) struct Places {}

impl Buffer {
    pub(super) fn places(&self) -> Places {
        let _ = &self.marks;
        Places {}
    }

    pub(super) fn restore_marks(&mut self, _: &Places) {}

    pub(super) fn move_marks(&mut self, _: u64, _: &[Piece], _: &[Piece]) {}

    pub(super) fn move_marks_by(&mut self, _: &[(u64, u64, Vec<u8>)]) {}

    pub(super) fn shift_marks(&mut self, _: u64, _: u64) {}
}
