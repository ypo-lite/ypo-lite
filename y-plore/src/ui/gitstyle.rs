//! The look of git the settings give now (`y_plore::vcs::style`), **one for
//! the process**, like the catalog (`looks`): every window's list, its images
//! and its panel read it.

use std::cell::RefCell;
use std::rc::Rc;

use y_plore::vcs::style::GitStyle;

#[derive(Default)]
struct Kept {
    style: Rc<GitStyle>,
    /// Goes up when the style changes: what was drawn from the old one must
    /// be drawn again.
    generation: u64,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

pub fn current() -> Rc<GitStyle> {
    KEPT.with_borrow(|kept| kept.style.clone())
}

pub fn generation() -> u64 {
    KEPT.with_borrow(|kept| kept.generation)
}

/// The settings were read: `new` is their look. Whether it changed, so the
/// windows must draw again.
pub fn set(new: &GitStyle) -> bool {
    KEPT.with_borrow_mut(|kept| {
        let changed = *kept.style != *new;
        if changed {
            kept.style = Rc::new(new.clone());
            kept.generation += 1;
        }
        changed
    })
}
