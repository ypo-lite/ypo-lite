use super::*;

const WHOLE: Area = Area {
    left: 0,
    top: 30,
    right: 1000,
    bottom: 700,
};

#[test]
fn edit_and_preview_take_the_whole_area() {
    let split = Split::new();
    let edit = split.places(Mode::Edit, WHOLE, 1.0);
    assert_eq!((edit.editor, edit.preview), (Some(WHOLE), None));
    let preview = split.places(Mode::Preview, WHOLE, 1.0);
    assert_eq!((preview.editor, preview.preview), (None, Some(WHOLE)));
}

#[test]
fn a_split_shares_the_width_around_the_divider() {
    let split = Split::new();
    let places = split.places(Mode::Split, WHOLE, 1.0);
    let (editor, preview) = (places.editor.unwrap(), places.preview.unwrap());
    let (from, to) = places.divider.unwrap();
    assert_eq!((editor.left, preview.right), (0, 1000));
    assert_eq!((editor.right, preview.left), (from, to));
    assert_eq!(to - from, 5);
}

#[test]
fn the_divider_follows_the_pointer_within_limits() {
    let mut split = Split::new();
    split.drag_to(WHOLE, 1.0, 300);
    let (from, to) = split.places(Mode::Split, WHOLE, 1.0).divider.unwrap();
    assert!(from <= 300 && 300 <= to, "{from} {to}");
    split.drag_to(WHOLE, 1.0, -50);
    assert!(split.places(Mode::Split, WHOLE, 1.0).editor.unwrap().right >= 140);
    split.drag_to(WHOLE, 1.0, 5000);
    assert!(split.places(Mode::Split, WHOLE, 1.0).preview.unwrap().left <= 860);
}

#[test]
fn the_divider_is_found_only_in_a_split() {
    let split = Split::new();
    assert!(!split.on_divider(Mode::Edit, WHOLE, 1.0, 500, 100));
    let (from, _) = split.places(Mode::Split, WHOLE, 1.0).divider.unwrap();
    assert!(split.on_divider(Mode::Split, WHOLE, 1.0, from, 100));
    assert!(split.on_divider(Mode::Split, WHOLE, 1.0, from - 3, 100));
    assert!(!split.on_divider(Mode::Split, WHOLE, 1.0, from - 10, 100));
    assert!(
        !split.on_divider(Mode::Split, WHOLE, 1.0, from, 10),
        "above the area"
    );
}

#[test]
fn one_toggle_is_the_split_and_the_other_the_preview_alone_and_back() {
    let mut viewing = Viewing::default();
    viewing.toggle_split();
    assert_eq!(viewing.mode, Mode::Split);
    viewing.toggle_preview();
    assert_eq!(viewing.mode, Mode::Preview);
    viewing.toggle_preview();
    assert_eq!(viewing.mode, Mode::Split, "back to what there was");
    viewing.toggle_split();
    assert_eq!(viewing.mode, Mode::Edit);
    viewing.toggle_preview();
    viewing.toggle_preview();
    assert_eq!(viewing.mode, Mode::Edit);
    viewing.toggle_preview();
    viewing.toggle_split();
    assert_eq!(viewing.mode, Mode::Split, "from the preview alone");
}
