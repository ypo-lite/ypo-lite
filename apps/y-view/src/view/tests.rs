use super::*;

const PHOTO: (u32, u32) = (4000, 3000);
const ROOM: (u32, u32) = (800, 600);

#[test]
fn a_picture_is_shrunk_to_fit_and_never_enlarged() {
    assert_eq!(fitted((4000, 3000), (800, 800)), (800, 600));
    assert_eq!(fitted((100, 50), (800, 600)), (100, 50));
    assert_eq!(fitted((10_000, 2), (100, 100)), (100, 1));
    let small = View::default().layout((100, 100), ROOM);
    assert_eq!(
        small.on_screen(Rect::whole((100, 100))),
        (350, 250, 100, 100)
    );
    assert_eq!(small.part(None), None);
}

#[test]
fn a_fitted_picture_is_drawn_at_the_size_it_was_decoded() {
    for width in 600..700 {
        let room = (width, 413);
        let (w, h) = fitted(PHOTO, room);
        let drawn = View::default().layout(PHOTO, room);
        let (.., across, down) = drawn.on_screen(Rect::whole(PHOTO));
        assert_eq!((across, down), (w as i32, h as i32), "in {room:?}");
    }
}

#[test]
fn zooming_keeps_the_point_under_the_pointer() {
    let mut view = View::default();
    view.zoom_to(Mode::Zoom(1.0), (200, 150), PHOTO, ROOM);
    assert_eq!(view.mode, Mode::Zoom(1.0));
    // (200, 150) showed (1000, 750) of the picture.
    let layout = view.layout(PHOTO, ROOM);
    assert_eq!(
        layout.on_screen(Rect::whole(PHOTO)),
        (-800, -600, 4000, 3000)
    );
}

#[test]
fn a_pan_stops_at_the_edges_and_comes_back_at_once() {
    let mut view = View::with(Mode::Zoom(1.0));
    view.pan((100_000, 0), PHOTO, ROOM);
    assert_eq!(view.layout(PHOTO, ROOM).on_screen(Rect::whole(PHOTO)).0, 0);
    view.pan((-10, 0), PHOTO, ROOM);
    assert_eq!(
        view.layout(PHOTO, ROOM).on_screen(Rect::whole(PHOTO)).0,
        -10
    );
}

#[test]
fn only_a_part_around_what_is_seen_is_asked_for() {
    let mut view = View::with(Mode::Zoom(1.0));
    let part = view.layout(PHOTO, ROOM).part(None).expect("too large");
    assert_eq!(part.out, (part.rect.w, part.rect.h));
    assert!(part.rect.w < 1100 && part.rect.h < 820, "{part:?}");
    view.pan((-50, 20), PHOTO, ROOM);
    assert_eq!(view.layout(PHOTO, ROOM).part(Some(part)), Some(part));
    view.pan((-900, 0), PHOTO, ROOM);
    assert_ne!(view.layout(PHOTO, ROOM).part(Some(part)), Some(part));
}

#[test]
fn a_part_has_no_more_pixels_than_are_shown() {
    let filled = View::with(Mode::Fill).layout((4000, 1000), ROOM);
    let part = filled.part(None).expect("wider than the window");
    assert_eq!(part.out.1, 600);
    let enlarged = View::with(Mode::Zoom(4.0)).layout(PHOTO, ROOM);
    let part = enlarged.part(None).expect("too large");
    assert_eq!(part.out, (part.rect.w, part.rect.h));
    assert!(part.rect.w < 300, "{part:?}");
}
