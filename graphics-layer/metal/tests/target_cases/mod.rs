//! Cases of `gpu_pass` about the targets of a pass: several colour targets drawn at once, and
//! multisampled targets.
use crate::gpu_host::LIST_OK;
use crate::pass_host::{DescribedPass, assert_picture, describe, pass_order, picture_in, resolve, run};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, Paint, Scene, first_part_of, record_paint, strip};
use crate::picture::{BLACK, BLUE, CYAN, LEFT_HALF, Picture, RED, SIDE, WHITE, as_doubles};
use graphics_layer_metal::list::{PipelineHandle, RenderStage};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, DepthTarget, PassCommand, PassTargets, TextureHandle};

fn cleared_colour(texture: TextureHandle, colour: [u8; 4]) -> Option<ColourTarget> {
    Some(ColourTarget {
        part: first_part_of(texture),
        at_start: AtStart::Cleared(as_doubles(colour)),
        at_end: AtEnd::Stored,
    })
}

fn cleared_depth(texture: TextureHandle) -> Option<DepthTarget> {
    Some(DepthTarget {
        part: first_part_of(texture),
        depth_at_start: AtStart::Cleared(1.0),
        depth_at_end: AtEnd::Stored,
        stencil: Some((AtStart::Cleared(0), AtEnd::Stored)),
    })
}

/// One draw writes a colour into the first target and its opposite into the second; each
/// target was cleared to a colour of its own.
pub fn one_draw_writes_into_two_colour_targets(scene: &Scene) {
    let targets = PassTargets {
        colours: vec![cleared_colour(scene.colour, BLACK), cleared_colour(scene.second_colour, BLUE)],
        depth: cleared_depth(scene.depth_and_stencil),
        array_length: 0,
    };
    let mut recorder = scene.pass_of_strips(&targets, scene.two_colour_pipeline, None);
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(RED));
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let first = Picture::of_one_colour(BLACK).with(LEFT_HALF, RED);
    let second = Picture::of_one_colour(BLUE).with(LEFT_HALF, CYAN);
    assert_picture(&scene.host, scene.colour, 0, &first, "the first of two colour targets");
    assert_picture(&scene.host, scene.second_colour, 0, &second, "the second of two colour targets");
}

/// A white strip half a pixel to the right of the left half, into targets of four samples a
/// pixel. The host resolves them afterwards: the two columns the strip covers by half are half
/// as bright, which only samples of their own can give.
pub fn a_draw_into_multisampled_targets_covers_samples(scene: &Scene) {
    let half_a_pixel_to_the_right = [1.0 / SIDE as f32, 0.0];
    let targets = PassTargets {
        colours: vec![cleared_colour(scene.multisampled_colour, BLACK)],
        depth: cleared_depth(scene.multisampled_depth_and_stencil),
        array_length: 0,
    };
    let mut recorder = scene.pass_of_strips(&targets, scene.multisampled_pipeline, None);
    let paint = Paint {
        offset: half_a_pixel_to_the_right,
        ..Paint::plain(WHITE)
    };
    record_paint(&mut recorder, RenderStage::Vertex, &paint);
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    resolve(&scene.host, scene.multisampled_colour, scene.colour);

    let found = picture_in(&scene.host, scene.colour, 0);
    let last_column_of_the_strip = SIDE / 2;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let [red, green, blue, alpha] = found.at(x, y);
            let covered_by_half = x == 0 || x == last_column_of_the_strip;
            let as_expected = if covered_by_half {
                (127..=128).contains(&red) && green == red && blue == red && alpha == 255
            } else if x < last_column_of_the_strip {
                found.at(x, y) == WHITE
            } else {
                found.at(x, y) == BLACK
            };
            assert!(as_expected, "the resolved pixel {x}, {y} is {:?}", found.at(x, y));
        }
    }
}

/// The host asks what a list's pass is opened on before it has the list encoded: it is told
/// the targets of a sound list, nothing of a list that would be refused, and neither question
/// opens a pass.
pub fn a_list_tells_its_targets_without_being_encoded(scene: &Scene) {
    let order_before = pass_order(&scene.host);
    let targets = PassTargets {
        colours: vec![cleared_colour(scene.second_colour, BLACK), None, cleared_colour(scene.colour, BLUE)],
        depth: cleared_depth(scene.depth_and_stencil),
        array_length: 0,
    };
    let sound = PassListRecorder::new(&targets).finish();
    let described = DescribedPass {
        list_status: LIST_OK,
        colour_target_count: 2,
        has_depth_target: true,
        first_colour_is_the_texture: true,
    };
    assert_eq!(describe(&scene.host, &sound, scene.second_colour), described);
    assert!(!describe(&scene.host, &sound, scene.colour).first_colour_is_the_texture);

    let mut refused = PassListRecorder::new(&targets);
    refused.record(PassCommand::SetPipeline(PipelineHandle(1000)));
    let of_refused = describe(&scene.host, &refused.finish(), scene.second_colour);
    assert_ne!(of_refused.list_status, LIST_OK);
    assert_eq!(
        (
            of_refused.colour_target_count,
            of_refused.has_depth_target,
            of_refused.first_colour_is_the_texture
        ),
        (0, false, false)
    );
    assert_eq!(pass_order(&scene.host), order_before, "a described list opens no pass");
}
