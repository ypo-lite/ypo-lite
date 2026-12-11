use super::canvas::over;
use super::{Canvas, Color, Font, TextAlign, alpha_of_percent};
use windows::Win32::Foundation::RECT;

#[test]
fn over_keeps_what_the_source_leaves() {
    let opaque = 0xFF10_2030;
    let half_white = Color::WHITE.with_alpha(128).premultiplied(); // 0x80808080
    assert_eq!(over(opaque, 0xFFAA_BBCC), opaque, "opaque replaces");
    assert_eq!(over(0, 0xFFAA_BBCC), 0xFFAA_BBCC, "transparent leaves");
    assert_eq!(over(0, 0), 0);

    // Half-transparent white on opaque black: mid grey, still opaque.
    let on_black = over(half_white, 0xFF00_0000);
    assert_eq!(on_black >> 24, 255);
    assert!(((on_black >> 8) & 0xFF).abs_diff(128) <= 1, "{on_black:#x}");

    // On a transparent surface: the source as it was.
    assert_eq!(over(half_white, 0), half_white);

    // Never more than full.
    assert!(over(0xFFFF_FFFF, 0xFFFF_FFFF) == 0xFFFF_FFFF);
    assert_eq!(over(0x80FF_FFFF, 0xFFFF_FFFF), 0xFFFF_FFFF);
}

#[test]
fn blit_blends_inside_and_clips_outside_the_surface() {
    let mut canvas = Canvas::new((6, 4)).unwrap();
    canvas.clear(Color::rgb(0, 0, 0));

    // A 3x2 block: one opaque red pixel, the rest transparent.
    let red = Color::rgb(255, 0, 0).premultiplied();
    let block = [red, 0, 0, 0, 0, 0];
    canvas.blit(1, 1, 3, 2, &block);
    canvas.blit(5, 3, 3, 2, &[red; 6]); // hangs off the corner
    canvas.blit(-2, -1, 3, 2, &[red; 6]); // hangs off the other

    let pixels = canvas.pixels_mut().to_vec();
    let at = |x: usize, y: usize| pixels[y * 6 + x];
    assert_eq!(at(1, 1), red);
    assert_eq!(
        at(2, 1),
        Color::rgb(0, 0, 0).premultiplied(),
        "transparent leaves it"
    );
    assert_eq!(at(5, 3), red, "clipped, not dropped");
    assert_eq!(at(0, 0), red, "clipped on the other side");
    assert_eq!(at(1, 0), Color::rgb(0, 0, 0).premultiplied());

    // Nonsense sizes draw nothing and do not panic.
    canvas.blit(0, 0, 0, 5, &[]);
    canvas.blit(0, 0, 4, 4, &[red; 3]);
}

#[test]
fn a_caret_is_a_bar() {
    let mut canvas = Canvas::new((10, 10)).unwrap();
    canvas.clear(Color::TRANSPARENT);
    canvas.draw_caret(4, 2, 5, 2, Color::WHITE);
    let pixels = canvas.pixels_mut().to_vec();
    let lit: Vec<(usize, usize)> = (0..100)
        .filter(|&i| pixels[i] != 0)
        .map(|i| (i % 10, i / 10))
        .collect();
    assert_eq!(lit.len(), 10);
    assert!(
        lit.iter()
            .all(|&(x, y)| (4..6).contains(&x) && (2..7).contains(&y))
    );
}

#[test]
fn caret_offsets_has_one_more_entry_than_units_and_grows() {
    let font = Font::new("Segoe UI", 16, false).unwrap();
    assert_eq!(font.caret_offsets(""), [0]);

    let text = "Open 😀 é";
    let units = text.encode_utf16().count();
    let offsets = font.caret_offsets(text);
    assert_eq!(offsets.len(), units + 1);
    assert_eq!(offsets[0], 0);
    assert!(
        offsets.windows(2).all(|pair| pair[0] <= pair[1]),
        "{offsets:?}"
    );
    assert!(offsets[units] > offsets[1], "wider as it goes");

    let measured = font.measure(text).0;
    assert!(
        (offsets[units] - measured).abs() <= 2,
        "{} vs {measured}",
        offsets[units]
    );
}

#[test]
fn long_text_is_cut_with_an_ellipsis_and_stays_inside_its_rectangle() {
    let font = Font::new("Segoe UI", 16, false).unwrap();
    let (width, height) = (60, 24);
    let mut canvas = Canvas::new((200, height)).unwrap();
    canvas.clear(Color::rgb(0, 0, 0));
    let rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    canvas
        .draw_text_ellipsis(
            "A very long name that cannot possibly fit",
            rect,
            &font,
            Color::WHITE,
            TextAlign::Left,
        )
        .unwrap();

    let pixels = canvas.pixels_mut().to_vec();
    let lit_right_of_rect = (0..height as usize)
        .flat_map(|y| (width as usize..200).map(move |x| (x, y)))
        .any(|(x, y)| pixels[y * 200 + x] != Color::rgb(0, 0, 0).premultiplied());
    assert!(!lit_right_of_rect, "nothing is drawn past the rectangle");
    let lit_inside = (0..width as usize).any(|x| {
        pixels[12 * 200 + x] != Color::rgb(0, 0, 0).premultiplied()
            || pixels[8 * 200 + x] != Color::rgb(0, 0, 0).premultiplied()
    });
    assert!(lit_inside, "and something is drawn inside it");
}

#[test]
fn empty_text_draws_nothing_in_any_format() {
    let mut canvas = Canvas::new((80, 24)).unwrap();
    let font = Font::new("Segoe UI", 12, false).unwrap();
    let rect = RECT {
        left: 0,
        top: 0,
        right: 80,
        bottom: 24,
    };
    canvas
        .draw_text("", rect, &font, Color::WHITE, TextAlign::Left)
        .unwrap();
    canvas
        .draw_text_ellipsis("", rect, &font, Color::WHITE, TextAlign::Left)
        .unwrap();
}

#[test]
fn premultiplies() {
    assert_eq!(Color::WHITE.premultiplied(), 0xFFFF_FFFF);
    assert_eq!(Color::TRANSPARENT.premultiplied(), 0);
    // Half-transparent white: every channel halved with it.
    assert_eq!(Color::WHITE.with_alpha(128).premultiplied(), 0x8080_8080);
}

#[test]
fn a_rounded_border_can_be_traced_on_part_of_the_surface() {
    let interior = Color::rgb(0, 0, 255);
    let border = Color::rgb(255, 0, 0);
    let mut canvas = Canvas::new((40, 40)).unwrap();
    canvas.clear(interior);
    // The top left 30x20 of the surface is the visible window.
    let visible = RECT {
        left: 0,
        top: 0,
        right: 30,
        bottom: 20,
    };
    canvas.round_rect_corners_with_border(visible, 8, 2, border);

    let pixel = |canvas: &mut Canvas, x: i32, y: i32| canvas.pixels_mut()[(y * 40 + x) as usize];
    // The visible window's own corners are cut, all four…
    for (x, y) in [(0, 0), (29, 0), (0, 19), (29, 19)] {
        assert_eq!(pixel(&mut canvas, x, y), 0, "{x},{y}");
    }
    // …and its border band is traced along them…
    assert_eq!(pixel(&mut canvas, 5, 1), border.premultiplied());
    assert_eq!(pixel(&mut canvas, 24, 18), border.premultiplied());
    // …while the surface beyond it is not touched.
    assert_eq!(pixel(&mut canvas, 35, 35), interior.premultiplied());
    assert_eq!(pixel(&mut canvas, 39, 0), interior.premultiplied());
    assert_eq!(pixel(&mut canvas, 15, 39), interior.premultiplied());
}

#[test]
fn an_opacity_in_percent_maps_onto_the_whole_alpha_range() {
    assert_eq!(alpha_of_percent(0), 0);
    assert_eq!(alpha_of_percent(100), 255);
    assert_eq!(alpha_of_percent(250), 255);
    assert_eq!(alpha_of_percent(50), 128);
}

#[test]
fn a_rounded_border_traces_the_whole_curve_not_just_its_outer_edge() {
    let interior = Color::rgb(0, 0, 255);
    let border = Color::rgb(255, 0, 0);
    let mut canvas = Canvas::new((40, 40)).unwrap();
    canvas.clear(interior);
    canvas.round_corners_with_border(8, 2, border);

    let mut pixel = |x: i32, y: i32| canvas.pixels_mut()[(y * 40 + x) as usize];

    // Deep interior, nowhere near a corner box: left exactly as
    // `clear` painted it.
    assert_eq!(pixel(20, 20), interior.premultiplied());

    // The true corner pixel: outside the rounded shape entirely, so
    // erased to transparent — same as plain `round_corners`.
    assert_eq!(pixel(0, 0), 0);

    // (5, 1): inside the border band (radius 8, border_width 2, so
    // between 6px and 8px from the corner's own centre of curvature)
    // but past `coverage_at`'s antialiasing fringe, i.e. `outer`
    // saturates to 1.0 there — exactly the pixel a border-band test
    // that (a) exits early whenever `outer >= 1.0`, or (b) measures the
    // inner boundary from a *different*, radius-shifted centre instead
    // of the same one the outer boundary uses, both get wrong. Solid
    // border colour, not the interior blue underneath it.
    assert_eq!(pixel(5, 1), border.premultiplied());
}
