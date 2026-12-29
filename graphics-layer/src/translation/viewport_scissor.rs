//! The viewport and the scissor of a draw, from what the context holds to what Metal is told.
//!
//! Read in the game's flush of a draw: the viewport goes to the list as the context holds it.
//! The scissor does not. The context holds left, top, width and height; the list is told the
//! four edges (the right and bottom ones the sums, in whole numbers that wrap), and each edge
//! is first kept inside the viewport: the viewport's origin and its far corner (origin plus
//! size, added as floats) are cut to whole numbers towards zero, an edge below the origin
//! becomes the origin, and any other edge is at most the far corner. The scissor is sent again
//! whenever the viewport changes, so it always goes by the viewport of the same draw.
//!
//! The game's list draws the pixels from the left edge up to, not including, the right one,
//! and nothing outside its targets. Metal wants a scissor that lies inside the targets and has
//! no way to say "nothing": that case is told apart here and the recorder leaves the draws out.
use crate::pass::bound::{BoundScissor, BoundViewport};
use graphics_layer_metal::render_pass::{ScissorRectangle, Viewport};

/// How many pixels the targets of a pass have each way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetExtent {
    pub width: u32,
    pub height: u32,
}

impl TargetExtent {
    /// The extent of a level of a texture whose first level has this one: halved for every
    /// level and never below one pixel, as the game itself reckons the size of its targets.
    /// A texture of no size has no levels of any size.
    pub fn of_level(self, mip_level: u32) -> TargetExtent {
        let halved = |pixels: u32| match pixels {
            0 => 0,
            _ => pixels.checked_shr(mip_level).unwrap_or(0).max(1),
        };
        TargetExtent {
            width: halved(self.width),
            height: halved(self.height),
        }
    }
}

/// A viewport Metal is not told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewportRefused {
    /// A number of it is infinite or no number.
    NotFinite,
    /// A width or height below zero. The game's list has no meaning for it that was
    /// established, so none is made up.
    NegativeSize,
    /// A depth outside zero to one, which neither the game's list nor Metal takes.
    DepthOutsideZeroToOne,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewportTranslated {
    Viewport(Viewport),
    /// No width or no height: no pixel is inside it.
    DrawsNothing,
}

/// The viewport for Metal. Both sides count from the top left, downwards, in pixels that may
/// be fractions and may lie outside the targets, with the nearest depth first: the numbers go
/// over as they are. The nearest depth may be the larger one (depth reversed).
pub fn viewport(bound: BoundViewport) -> Result<ViewportTranslated, ViewportRefused> {
    let [left, top, width, height, nearest_depth, farthest_depth] = bound.0;
    if bound.0.iter().any(|number| !number.is_finite()) {
        return Err(ViewportRefused::NotFinite);
    }
    if width < 0.0 || height < 0.0 {
        return Err(ViewportRefused::NegativeSize);
    }
    if [nearest_depth, farthest_depth].iter().any(|depth| !(0.0..=1.0).contains(depth)) {
        return Err(ViewportRefused::DepthOutsideZeroToOne);
    }
    if width == 0.0 || height == 0.0 {
        return Ok(ViewportTranslated::DrawsNothing);
    }
    Ok(ViewportTranslated::Viewport(Viewport {
        origin: [f64::from(left), f64::from(top)],
        size: [f64::from(width), f64::from(height)],
        nearest_depth: f64::from(nearest_depth),
        farthest_depth: f64::from(farthest_depth),
    }))
}

const AXIS_COUNT: usize = 2;

/// The edges of a scissor as the game's list is told them: left, top, right, bottom. Pixels
/// from left up to right and from top up to bottom, the last ones not included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScissorEdges(pub [i32; 4]);

/// A float as a whole number, the way the instruction in the game's code gives it: cut
/// towards zero, and the smallest number for whatever does not fit (or is no number).
fn cut_to_whole(value: f32) -> i32 {
    const FIRST_TOO_LARGE: f32 = 2_147_483_648.0;
    if (-FIRST_TOO_LARGE..FIRST_TOO_LARGE).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

/// The scissor the game's flush tells its list for what the context holds.
pub fn scissor_edges_the_game_tells(scissor: BoundScissor, viewport: BoundViewport) -> ScissorEdges {
    let [left, top, width, height] = scissor.0;
    let [viewport_left, viewport_top, viewport_width, viewport_height, ..] = viewport.0;
    let edges = [left, top, left.wrapping_add(width), top.wrapping_add(height)];
    let origin: [i32; AXIS_COUNT] = [cut_to_whole(viewport_left), cut_to_whole(viewport_top)];
    let far_corner: [i32; AXIS_COUNT] = [
        cut_to_whole(viewport_left + viewport_width),
        cut_to_whole(viewport_top + viewport_height),
    ];
    ScissorEdges(std::array::from_fn(|edge| {
        let axis = edge % AXIS_COUNT;
        if origin[axis] > edges[edge] {
            origin[axis]
        } else {
            edges[edge].min(far_corner[axis])
        }
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScissorTranslated {
    /// Inside the targets, with at least one pixel.
    Rectangle(ScissorRectangle),
    /// No pixel of the targets is inside the scissor. Metal is told no such rectangle; the
    /// draws it would hold draw nothing and are left out.
    DrawsNothing,
}

/// The pixels of the targets inside `edges`, for Metal.
pub fn scissor_inside_targets(edges: ScissorEdges, targets: TargetExtent) -> ScissorTranslated {
    let [left, top, right, bottom] = edges.0;
    let inside = |from: i32, to: i32, pixel_count: u32| -> Option<(u32, u32)> {
        // Whole numbers of 64 bits hold every edge and every extent.
        let from = i64::from(from).max(0);
        let to = i64::from(to).min(i64::from(pixel_count));
        (from < to).then(|| (from as u32, (to - from) as u32))
    };
    match (inside(left, right, targets.width), inside(top, bottom, targets.height)) {
        (Some((x, width)), Some((y, height))) => ScissorTranslated::Rectangle(ScissorRectangle {
            origin: [x, y],
            size: [width, height],
        }),
        _ => ScissorTranslated::DrawsNothing,
    }
}

/// The scissor for Metal of a draw: what the game tells its list, kept inside the targets.
pub fn scissor(scissor: BoundScissor, viewport: BoundViewport, targets: TargetExtent) -> ScissorTranslated {
    scissor_inside_targets(scissor_edges_the_game_tells(scissor, viewport), targets)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGETS: TargetExtent = TargetExtent { width: 1920, height: 1080 };

    fn whole_viewport() -> BoundViewport {
        BoundViewport([0.0, 0.0, 1920.0, 1080.0, 0.0, 1.0])
    }

    fn rectangle(x: u32, y: u32, width: u32, height: u32) -> ScissorTranslated {
        ScissorTranslated::Rectangle(ScissorRectangle {
            origin: [x, y],
            size: [width, height],
        })
    }

    #[test]
    fn a_viewport_goes_over_as_it_is() {
        assert_eq!(
            viewport(BoundViewport([8.0, 16.0, 640.0, 360.0, 0.0, 1.0])),
            Ok(ViewportTranslated::Viewport(Viewport {
                origin: [8.0, 16.0],
                size: [640.0, 360.0],
                nearest_depth: 0.0,
                farthest_depth: 1.0,
            }))
        );
    }

    #[test]
    fn a_viewport_may_start_outside_the_targets_and_between_pixels() {
        assert_eq!(
            viewport(BoundViewport([-100.5, -0.25, 300.75, 200.5, 0.25, 0.75])),
            Ok(ViewportTranslated::Viewport(Viewport {
                origin: [-100.5, -0.25],
                size: [300.75, 200.5],
                nearest_depth: 0.25,
                farthest_depth: 0.75,
            }))
        );
    }

    #[test]
    fn depth_may_be_reversed() {
        let Ok(ViewportTranslated::Viewport(reversed)) = viewport(BoundViewport([0.0, 0.0, 4.0, 4.0, 1.0, 0.0])) else {
            panic!("a reversed depth is a viewport")
        };
        assert_eq!((reversed.nearest_depth, reversed.farthest_depth), (1.0, 0.0));
    }

    #[test]
    fn a_viewport_without_a_size_draws_nothing() {
        assert_eq!(
            viewport(BoundViewport([0.0, 0.0, 0.0, 8.0, 0.0, 1.0])),
            Ok(ViewportTranslated::DrawsNothing)
        );
        assert_eq!(
            viewport(BoundViewport([0.0, 0.0, 8.0, 0.0, 0.0, 1.0])),
            Ok(ViewportTranslated::DrawsNothing)
        );
        assert_eq!(viewport(BoundViewport([0.0; 6])), Ok(ViewportTranslated::DrawsNothing));
    }

    #[test]
    fn a_viewport_metal_cannot_take_is_refused() {
        let with = |index: usize, value: f32| {
            let mut numbers = whole_viewport().0;
            numbers[index] = value;
            viewport(BoundViewport(numbers))
        };
        for index in 0..6 {
            assert_eq!(with(index, f32::NAN), Err(ViewportRefused::NotFinite));
            assert_eq!(with(index, f32::INFINITY), Err(ViewportRefused::NotFinite));
        }
        assert_eq!(with(2, -1.0), Err(ViewportRefused::NegativeSize));
        assert_eq!(with(3, -1080.0), Err(ViewportRefused::NegativeSize));
        assert_eq!(with(4, -0.5), Err(ViewportRefused::DepthOutsideZeroToOne));
        assert_eq!(with(5, 1.5), Err(ViewportRefused::DepthOutsideZeroToOne));
    }

    #[test]
    fn floats_are_cut_towards_zero_and_what_does_not_fit_is_the_smallest_number() {
        assert_eq!(cut_to_whole(10.9), 10);
        assert_eq!(cut_to_whole(-10.9), -10);
        assert_eq!(cut_to_whole(-0.5), 0);
        assert_eq!(cut_to_whole(2_147_483_648.0), i32::MIN);
        assert_eq!(cut_to_whole(-2_147_483_648.0), i32::MIN);
        assert_eq!(cut_to_whole(-3e9), i32::MIN);
        assert_eq!(cut_to_whole(f32::NAN), i32::MIN);
        assert_eq!(cut_to_whole(f32::INFINITY), i32::MIN);
    }

    #[test]
    fn the_game_tells_edges_and_keeps_each_inside_the_viewport() {
        let viewport = BoundViewport([10.0, 20.0, 100.0, 50.0, 0.0, 1.0]);
        // Wider than the viewport on the left and the right, inside it from top to bottom.
        assert_eq!(
            scissor_edges_the_game_tells(BoundScissor([0, 30, 500, 10]), viewport),
            ScissorEdges([10, 30, 110, 40])
        );
        // Wholly inside: the edges are the sums.
        assert_eq!(
            scissor_edges_the_game_tells(BoundScissor([20, 25, 30, 5]), viewport),
            ScissorEdges([20, 25, 50, 30])
        );
        // Wholly to the left of it: both edges are the viewport's origin, and nothing is inside.
        assert_eq!(
            scissor_edges_the_game_tells(BoundScissor([0, 20, 5, 50]), viewport),
            ScissorEdges([10, 20, 10, 70])
        );
    }

    #[test]
    fn a_fractional_viewport_is_cut_before_the_scissor_is_kept_inside_it() {
        // Origin 10.9 is cut to 10; the far corner 10.9 + 100.2 = 111.1 to 111.
        let viewport = BoundViewport([10.9, 0.5, 100.2, 50.6, 0.0, 1.0]);
        assert_eq!(
            scissor_edges_the_game_tells(BoundScissor([0, 0, 4000, 4000]), viewport),
            ScissorEdges([10, 0, 111, 51])
        );
    }

    #[test]
    fn a_negative_viewport_origin_is_cut_towards_zero_and_the_targets_end_the_scissor() {
        let viewport = BoundViewport([-100.5, -50.5, 300.0, 200.0, 0.0, 1.0]);
        let scissor_held = BoundScissor([-500, -500, 2000, 2000]);
        assert_eq!(
            scissor_edges_the_game_tells(scissor_held, viewport),
            ScissorEdges([-100, -50, 199, 149])
        );
        assert_eq!(scissor(scissor_held, viewport, TARGETS), rectangle(0, 0, 199, 149));
    }

    #[test]
    fn the_sums_of_a_scissor_wrap_as_the_games_do() {
        let edges = scissor_edges_the_game_tells(BoundScissor([10, 10, i32::MAX, i32::MAX]), whole_viewport());
        // The right and bottom edges wrapped below zero, so the viewport's origin takes their place.
        assert_eq!(edges, ScissorEdges([10, 10, 0, 0]));
        assert_eq!(scissor_inside_targets(edges, TARGETS), ScissorTranslated::DrawsNothing);
    }

    #[test]
    fn a_viewport_that_is_no_number_leaves_no_pixel_and_fails_nothing() {
        let viewport = BoundViewport([f32::NAN, 0.0, 100.0, 100.0, 0.0, 1.0]);
        assert_eq!(
            scissor(BoundScissor([0, 0, 100, 100]), viewport, TARGETS),
            ScissorTranslated::DrawsNothing
        );
    }

    #[test]
    fn a_scissor_inside_the_targets_is_told_by_origin_and_size() {
        assert_eq!(
            scissor(BoundScissor([100, 200, 300, 400]), whole_viewport(), TARGETS),
            rectangle(100, 200, 300, 400)
        );
        assert_eq!(
            scissor(BoundScissor([0, 0, 1920, 1080]), whole_viewport(), TARGETS),
            rectangle(0, 0, 1920, 1080)
        );
    }

    #[test]
    fn a_scissor_that_reaches_past_the_targets_ends_at_them() {
        let large_viewport = BoundViewport([-4000.0, -4000.0, 8000.0, 8000.0, 0.0, 1.0]);
        assert_eq!(
            scissor(BoundScissor([-50, 1000, 100, 500]), large_viewport, TARGETS),
            rectangle(0, 1000, 50, 80)
        );
        assert_eq!(
            scissor(BoundScissor([1900, -10, 4000, 30]), large_viewport, TARGETS),
            rectangle(1900, 0, 20, 20)
        );
    }

    #[test]
    fn a_scissor_wholly_outside_the_targets_draws_nothing() {
        let large_viewport = BoundViewport([-4000.0, -4000.0, 8000.0, 8000.0, 0.0, 1.0]);
        for outside in [
            [1920, 0, 10, 10],
            [0, 1080, 10, 10],
            [-20, 0, 20, 10],
            [0, -20, 10, 20],
            [3000, 3000, 5, 5],
        ] {
            assert_eq!(
                scissor(BoundScissor(outside), large_viewport, TARGETS),
                ScissorTranslated::DrawsNothing,
                "{outside:?}"
            );
        }
    }

    #[test]
    fn an_empty_or_turned_round_scissor_draws_nothing() {
        for empty in [[10, 10, 0, 5], [10, 10, 5, 0], [10, 10, 0, 0], [10, 10, -5, 5], [10, 10, 5, -5]] {
            assert_eq!(
                scissor(BoundScissor(empty), whole_viewport(), TARGETS),
                ScissorTranslated::DrawsNothing,
                "{empty:?}"
            );
        }
        assert_eq!(
            scissor_inside_targets(ScissorEdges([5, 5, 5, 9]), TARGETS),
            ScissorTranslated::DrawsNothing
        );
        assert_eq!(
            scissor_inside_targets(ScissorEdges([9, 5, 5, 9]), TARGETS),
            ScissorTranslated::DrawsNothing
        );
    }

    #[test]
    fn the_far_edges_may_be_the_largest_numbers() {
        let edges = ScissorEdges([i32::MIN, i32::MIN, i32::MAX, i32::MAX]);
        assert_eq!(scissor_inside_targets(edges, TARGETS), rectangle(0, 0, 1920, 1080));
        let largest = TargetExtent {
            width: u32::MAX,
            height: u32::MAX,
        };
        assert_eq!(
            scissor_inside_targets(edges, largest),
            rectangle(0, 0, i32::MAX as u32, i32::MAX as u32)
        );
    }

    #[test]
    fn targets_of_no_size_have_no_pixel_for_any_scissor() {
        for none in [TargetExtent { width: 0, height: 1080 }, TargetExtent { width: 1920, height: 0 }] {
            assert_eq!(
                scissor(BoundScissor([0, 0, 100, 100]), whole_viewport(), none),
                ScissorTranslated::DrawsNothing
            );
        }
    }

    #[test]
    fn a_level_of_a_texture_is_halved_each_time_and_never_below_a_pixel() {
        let base = TargetExtent { width: 1920, height: 1080 };
        assert_eq!(base.of_level(0), base);
        assert_eq!(base.of_level(1), TargetExtent { width: 960, height: 540 });
        assert_eq!(base.of_level(3), TargetExtent { width: 240, height: 135 });
        assert_eq!(base.of_level(4), TargetExtent { width: 120, height: 67 });
        assert_eq!(base.of_level(11), TargetExtent { width: 1, height: 1 });
        assert_eq!(base.of_level(31), TargetExtent { width: 1, height: 1 });
        assert_eq!(base.of_level(32), TargetExtent { width: 1, height: 1 });
        assert_eq!(base.of_level(u32::MAX), TargetExtent { width: 1, height: 1 });
        assert_eq!(
            TargetExtent { width: 0, height: 8 }.of_level(2),
            TargetExtent { width: 0, height: 2 }
        );
    }

    #[test]
    fn a_scissor_of_the_first_level_ends_at_the_level_drawn_into() {
        let level = TARGETS.of_level(2);
        let viewport = BoundViewport([0.0, 0.0, 1920.0, 1080.0, 0.0, 1.0]);
        assert_eq!(
            scissor(BoundScissor([0, 0, 1920, 1080]), viewport, level),
            rectangle(0, 0, 480, 270)
        );
    }
}
