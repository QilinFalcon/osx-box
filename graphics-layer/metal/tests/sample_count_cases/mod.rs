//! Cases of `gpu_pass` about the counts of samples (`PassCommand::CountSamples`): what a pass
//! counts at a place, by pixels of the small target, and what it leaves alone.
use crate::header_values::header_value;
use crate::pass_host::{assert_picture, run, run_two, sample_count};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, Paint, Scene, record_paint, strip};
use crate::picture::{BLUE, GREEN, PIXEL_COUNT, Picture, Pixel, RED, WHITE, YELLOW};
use graphics_layer_metal::list::{PipelineHandle, RenderStage};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{PassCommand, SAMPLE_COUNT_PLACES};

const HEADER_TEXT: &str = include_str!("../../native/metal4_encoder.h");
const ALL: u64 = PIXEL_COUNT as u64;
const HALF: u64 = ALL / 2;
const NEAR_DEPTH: f32 = 0.25;
const MIDDLE_DEPTH: f32 = 0.5;
const FAR_DEPTH: f32 = 0.75;

// Every case counts at places of its own: the host's counts last as long as the scene.
const PLACE_BEHIND_THE_NEAR_HALF: u32 = 0;
const PLACE_OVER_BOTH_HALVES: u32 = 1;
const PLACE_WITHOUT_A_DRAW: u32 = 2;
const PLACE_IN_FRONT_OF_ALL: u32 = 3;
const PLACE_OF_THE_EVEN_COLUMNS: u32 = 4;
const PLACE_COUNTED_AT_TWICE: u32 = 5;
const PLACE_NEVER_NAMED: u32 = 6;
const PLACE_NAMED_TWICE: u32 = 7;
const LAST_PLACE: u32 = SAMPLE_COUNT_PLACES - 1;

fn record_strip(recorder: &mut PassListRecorder, first_vertex: u32, colour: Pixel, depth: f32) {
    let paint = Paint {
        depth,
        ..Paint::plain(colour)
    };
    record_paint(recorder, RenderStage::Vertex, &paint);
    recorder.record(strip(first_vertex));
}

/// A pass on cleared targets whose draws are kept where they are nearer than what is held.
fn pass_with_the_depth_test(scene: &Scene, pipeline: PipelineHandle) -> PassListRecorder {
    scene.pass_of_strips(&scene.cleared_targets(), pipeline, Some(scene.depth_less_and_written))
}

/// The left half of the target holds a near depth, drawn before anything is counted. A draw
/// behind it counts nothing, a draw over the whole target between the two depths counts the
/// pixels of the right half, a place without a draw counts nothing, and a draw in front of
/// everything counts every pixel: each place holds what was drawn between its command and the
/// next.
pub fn a_pass_counts_the_samples_that_pass_between_two_of_its_commands(scene: &Scene) {
    let mut recorder = pass_with_the_depth_test(scene, scene.plain_pipeline);
    record_strip(&mut recorder, FIRST_VERTEX_OF_THE_LEFT_HALF, RED, NEAR_DEPTH);
    recorder.record(PassCommand::CountSamples {
        place: PLACE_BEHIND_THE_NEAR_HALF,
    });
    record_strip(&mut recorder, FIRST_VERTEX_OF_THE_LEFT_HALF, GREEN, FAR_DEPTH);
    recorder.record(PassCommand::CountSamples {
        place: PLACE_OVER_BOTH_HALVES,
    });
    record_strip(&mut recorder, FIRST_VERTEX_OF_THE_WHOLE, YELLOW, MIDDLE_DEPTH);
    recorder.record(PassCommand::CountSamples {
        place: PLACE_WITHOUT_A_DRAW,
    });
    recorder.record(PassCommand::CountSamples {
        place: PLACE_IN_FRONT_OF_ALL,
    });
    record_strip(&mut recorder, FIRST_VERTEX_OF_THE_WHOLE, BLUE, 0.0);
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let counted = [
        PLACE_BEHIND_THE_NEAR_HALF,
        PLACE_OVER_BOTH_HALVES,
        PLACE_WITHOUT_A_DRAW,
        PLACE_IN_FRONT_OF_ALL,
    ]
    .map(|place| sample_count(&scene.host, place));
    assert_eq!(counted, [0, HALF, 0, ALL]);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &Picture::of_one_colour(BLUE),
        "draws that were counted",
    );
}

/// A fragment its program discards is not counted, though nothing nearer is held there: the
/// count is of what passes after the program ran, as the game expects of its host.
pub fn a_discarded_fragment_is_not_counted(scene: &Scene) {
    let mut recorder = pass_with_the_depth_test(scene, scene.even_columns_pipeline);
    recorder.record(PassCommand::CountSamples {
        place: PLACE_OF_THE_EVEN_COLUMNS,
    });
    record_strip(&mut recorder, FIRST_VERTEX_OF_THE_WHOLE, WHITE, MIDDLE_DEPTH);
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert_eq!(sample_count(&scene.host, PLACE_OF_THE_EVEN_COLUMNS), HALF);
}

/// Two passes of one command buffer count at two places, and both counts stand: the second
/// pass leaves the place of the first alone. A later pass that names a place again adds to it.
/// A place no pass named stays zero. The last place of the counts is one of them.
pub fn a_pass_adds_to_its_places_and_leaves_the_others_alone(scene: &Scene) {
    let pass_counting = |place, first_vertex| {
        let mut recorder = pass_with_the_depth_test(scene, scene.plain_pipeline);
        recorder.record(PassCommand::CountSamples { place });
        record_strip(&mut recorder, first_vertex, WHITE, MIDDLE_DEPTH);
        recorder.finish()
    };
    let whole_at_the_place_counted_twice = pass_counting(PLACE_COUNTED_AT_TWICE, FIRST_VERTEX_OF_THE_WHOLE);
    let half_at_the_last_place = pass_counting(LAST_PLACE, FIRST_VERTEX_OF_THE_LEFT_HALF);
    run_two(&scene.host, &whole_at_the_place_counted_twice, &half_at_the_last_place).assert_ran_to_the_end();
    let counted = [PLACE_COUNTED_AT_TWICE, LAST_PLACE, PLACE_NEVER_NAMED].map(|place| sample_count(&scene.host, place));
    assert_eq!(counted, [ALL, HALF, 0]);

    let half_at_the_place_counted_twice = pass_counting(PLACE_COUNTED_AT_TWICE, FIRST_VERTEX_OF_THE_LEFT_HALF);
    run(&scene.host, &half_at_the_place_counted_twice).assert_ran_to_the_end();
    let counted = [PLACE_COUNTED_AT_TWICE, LAST_PLACE, PLACE_NEVER_NAMED].map(|place| sample_count(&scene.host, place));
    assert_eq!(counted, [ALL + HALF, HALF, 0]);
}

/// One place is named once in a list: a list that names it twice is refused whole and nothing
/// of it reaches the GPU.
pub fn a_list_that_names_a_place_twice_is_refused(scene: &Scene) {
    let mut recorder = pass_with_the_depth_test(scene, scene.plain_pipeline);
    for _ in 0..2 {
        recorder.record(PassCommand::CountSamples { place: PLACE_NAMED_TWICE });
        record_strip(&mut recorder, FIRST_VERTEX_OF_THE_WHOLE, WHITE, MIDDLE_DEPTH);
    }
    let run = run(&scene.host, &recorder.finish());
    let refused = header_value(HEADER_TEXT, "GRAPHICS_LAYER_LIST_NO_PLACE_FOR_THE_SAMPLE_COUNT") as u32;
    assert_eq!((run.list_status, run.sent_to_the_gpu), (refused, false));
    assert_eq!(sample_count(&scene.host, PLACE_NAMED_TWICE), 0);
}
