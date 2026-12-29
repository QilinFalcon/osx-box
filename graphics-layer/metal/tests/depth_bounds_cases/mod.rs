//! Cases of `gpu_pass` about the depth bounds test: which pixels a draw keeps by the depth the
//! target holds, and a list that is refused where the GPU has no such test.
use crate::header_values::header_value;
use crate::pass_host::{assert_picture, gpu_has_depth_bounds_test, run, say_the_gpu_has_no_depth_bounds_test};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, Paint, Scene, fixed_state, record_paint, strip};
use crate::picture::{Area, BLUE, CYAN, GREEN, Picture, RED, SIDE, TOP_HALF, WHITE, YELLOW, offset_by_pixels};
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{DepthBounds, PassCommand};

const HEADER_TEXT: &str = include_str!("../../native/metal4_encoder.h");
const BOTTOM_HALF: Area = Area {
    x: 0,
    y: SIDE / 2,
    width: SIDE,
    height: SIDE / 2,
};
const NEAR_DEPTH: f32 = 0.25;
const FAR_DEPTH: f32 = 0.75;

fn quarter(column: u32, row: u32) -> Area {
    Area {
        x: column * SIDE / 2,
        y: row * SIDE / 2,
        width: SIDE / 2,
        height: SIDE / 2,
    }
}

fn record_half(recorder: &mut PassListRecorder, half: u32, colour: [u8; 4], depth: f32) {
    let paint = Paint {
        offset: offset_by_pixels((half * SIDE / 2) as i32, 0),
        depth,
        ..Paint::plain(colour)
    };
    record_paint(recorder, RenderStage::Vertex, &paint);
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
}

/// The left half of the target holds a near depth and the right half a far one. With bounds
/// around the far depth, a draw where the near depth is held leaves no pixel, a draw over both
/// halves paints the far half only, and a draw where the far depth is held paints all its pixels.
/// Set back to 0 and 1, a draw paints where the near depth is held as well.
pub fn depth_bounds_keep_the_pixels_whose_held_depth_is_inside(scene: &Scene) {
    if !gpu_has_depth_bounds_test(&scene.host) {
        a_list_with_depth_bounds_is_refused(scene);
        return;
    }
    let (left, right) = (0, 1);
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, Some(scene.depth_less_and_written));
    record_half(&mut recorder, left, RED, NEAR_DEPTH);
    record_half(&mut recorder, right, WHITE, FAR_DEPTH);

    // No depth test from here on: only the bounds decide, and the held depths stay.
    recorder.record(fixed_state(None));
    recorder.record(PassCommand::SetDepthBounds(DepthBounds::new(0.5, 1.0).unwrap()));
    record_half(&mut recorder, left, GREEN, NEAR_DEPTH);
    recorder.record(PassCommand::SetScissor(BOTTOM_HALF.scissor()));
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(BLUE));
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    recorder.record(PassCommand::SetScissor(TOP_HALF.scissor()));
    record_half(&mut recorder, right, YELLOW, NEAR_DEPTH);

    recorder.record(PassCommand::SetDepthBounds(DepthBounds::OFF));
    recorder.record(PassCommand::SetScissor(BOTTOM_HALF.scissor()));
    record_half(&mut recorder, left, CYAN, NEAR_DEPTH);
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let expected = Picture::of_one_colour(RED)
        .with(quarter(1, 0), YELLOW)
        .with(quarter(1, 1), BLUE)
        .with(quarter(0, 1), CYAN);
    assert_picture(&scene.host, scene.colour, 0, &expected, "draws cut by depth bounds");
}

/// Where the host says its GPU has no depth bounds test, a list that sets bounds is refused
/// whole and nothing of it reaches the GPU.
pub fn a_list_with_depth_bounds_is_refused_where_the_gpu_has_no_test(scene: &Scene) {
    say_the_gpu_has_no_depth_bounds_test(&scene.host, true);
    a_list_with_depth_bounds_is_refused(scene);
    say_the_gpu_has_no_depth_bounds_test(&scene.host, false);
}

fn a_list_with_depth_bounds_is_refused(scene: &Scene) {
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    recorder.record(PassCommand::SetDepthBounds(DepthBounds::OFF));
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    let run = run(&scene.host, &recorder.finish());
    let refused = header_value(HEADER_TEXT, "GRAPHICS_LAYER_LIST_NO_DEPTH_BOUNDS_TEST") as u32;
    assert_eq!((run.list_status, run.sent_to_the_gpu), (refused, false));
}
