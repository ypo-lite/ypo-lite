//! The geometry of an antialiased rounded corner: how much of each pixel near
//! a corner lies inside the curve, for [`Canvas`](super::Canvas)'s rounding.

use windows::Win32::Foundation::RECT;

/// Distance from a pixel at `(corner_x, corner_y)` — its offset from the
/// true corner of a `radius`-rounded rectangle — to that corner's own
/// centre of curvature (inset `radius` in from each straight edge),
/// sampled at the pixel's centre. The shared building block: two arcs
/// concentric on the *same* centre (an outer boundary and, inside it, an
/// inner one a border band is measured against) both call this with that
/// one fixed `radius`, then compare the one `distance` it returns to
/// whichever of their own radii they each care about — see
/// [`Canvas::round_corners_with_border`] for why computing it twice, once
/// per radius, is the bug this shape avoids: it silently shifts the centre
/// along with the radius instead of keeping both arcs concentric.
pub(super) fn corner_distance(corner_x: i32, corner_y: i32, radius: i32) -> f32 {
    let dx = (radius - corner_x) as f32 - 0.5;
    let dy = (radius - corner_y) as f32 - 0.5;
    (dx * dx + dy * dy).sqrt()
}

/// `1.0` at/inside `radius` of a corner's centre of curvature, `0.0` a
/// pixel of width past it, blending in between — the antialiasing every
/// corner-rounding method here shares.
pub(super) fn coverage_at(distance: f32, radius: i32) -> f32 {
    (radius as f32 - distance + 0.5).clamp(0.0, 1.0)
}

/// [`coverage_at`] against the corner's own centre of curvature — the
/// common case, used by every caller that only ever tests one radius per
/// corner (unlike [`Canvas::round_corners_with_border`], which tests two
/// concentric ones and so calls [`corner_distance`]/[`coverage_at`]
/// separately instead).
pub(super) fn corner_coverage(corner_x: i32, corner_y: i32, radius: i32) -> f32 {
    coverage_at(corner_distance(corner_x, corner_y, radius), radius)
}

/// Walks the pixels in each of a `width`×`height` surface's four
/// `radius`×`radius` corner boxes, calling `paint(x, y, coverage)` for every
/// one not fully inside the rounded shape (`coverage == 1.0`, needing no
/// change, is skipped) — the shared iteration [`Canvas::round_corners`] and
/// [`Canvas::round_rect_corners`] both drive with a different `paint`.
pub(super) fn for_each_corner_pixel(
    width: i32,
    height: i32,
    radius: i32,
    mut paint: impl FnMut(i32, i32, f32),
) {
    for corner_y in 0..radius {
        for corner_x in 0..radius {
            let coverage = corner_coverage(corner_x, corner_y, radius);
            if coverage >= 1.0 {
                continue;
            }
            for (x, y) in [
                (corner_x, corner_y),
                (width - 1 - corner_x, corner_y),
                (corner_x, height - 1 - corner_y),
                (width - 1 - corner_x, height - 1 - corner_y),
            ] {
                paint(x, y, coverage);
            }
        }
    }
}

/// [`for_each_corner_pixel`], scoped to one `rect` inside a `width`×
/// `height` surface instead of the whole thing, clipped to the surface's
/// own bounds — a tile can sit flush against the popup's own edge.
pub(super) fn for_each_rect_corner_pixel(
    rect: RECT,
    width: i32,
    height: i32,
    radius: i32,
    mut paint: impl FnMut(i32, i32, f32),
) {
    for corner_y in 0..radius {
        for corner_x in 0..radius {
            let coverage = corner_coverage(corner_x, corner_y, radius);
            if coverage >= 1.0 {
                continue;
            }
            for (x, y) in [
                (rect.left + corner_x, rect.top + corner_y),
                (rect.right - 1 - corner_x, rect.top + corner_y),
                (rect.left + corner_x, rect.bottom - 1 - corner_y),
                (rect.right - 1 - corner_x, rect.bottom - 1 - corner_y),
            ] {
                if x >= 0 && x < width && y >= 0 && y < height {
                    paint(x, y, coverage);
                }
            }
        }
    }
}
