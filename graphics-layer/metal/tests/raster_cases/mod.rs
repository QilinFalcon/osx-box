//! Cases of `gpu_pass` about how triangles and lines become pixels: culling, depth clip and
//! clamp, depth bias, indices of 32 bits, lines.
use crate::pass_host::{VERTEX_BUFFER_BINDING, assert_picture, run};
use crate::pass_scene::{
    FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_LINE, FIRST_VERTEX_OF_THE_WHOLE, LINE_VERTEX_COUNT, PLAIN_STATE, Paint,
    ROW_OF_THE_LINE, STRIP_AS_TRIANGLES, Scene, WIDE_INDEX_START, WIDE_STRIDE, record_paint, strip,
};
use crate::picture::{Area, BLACK, BLUE, GREEN, LEFT_HALF, Picture, RED, RIGHT_HALF, SIDE, TOP_HALF, WHITE, YELLOW};
use graphics_layer_metal::Address;
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{CullMode, DepthClip, FixedState, PassCommand, PrimitiveType, Winding};

fn quarter(column: u32, row: u32) -> Area {
    Area {
        x: column * SIDE / 2,
        y: row * SIDE / 2,
        width: SIDE / 2,
        height: SIDE / 2,
    }
}

/// The whole strip in one colour, cut to `area` by the scissor.
fn record_the_whole_inside(recorder: &mut PassListRecorder, area: Area, paint: &Paint) {
    recorder.record(PassCommand::SetScissor(area.scissor()));
    record_paint(recorder, RenderStage::Vertex, paint);
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
}

/// The corners of a strip run clockwise on the target. The same strip is drawn into the four
/// quarters with the two cull modes and the two windings: it shows where its face is kept.
pub fn a_face_is_culled_by_the_cull_mode_and_the_winding(scene: &Scene) {
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    let cases = [
        (quarter(0, 0), CullMode::Back, Winding::Clockwise, RED),
        (quarter(1, 0), CullMode::Back, Winding::CounterClockwise, YELLOW),
        (quarter(0, 1), CullMode::Front, Winding::CounterClockwise, GREEN),
        (quarter(1, 1), CullMode::Front, Winding::Clockwise, BLUE),
    ];
    for (area, cull_mode, front_facing, colour) in cases {
        recorder.record(PassCommand::SetFixedState(FixedState {
            cull_mode,
            front_facing,
            ..PLAIN_STATE
        }));
        record_the_whole_inside(&mut recorder, area, &Paint::plain(colour));
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let expected = Picture::of_one_colour(BLACK).with(quarter(0, 0), RED).with(quarter(0, 1), GREEN);
    assert_picture(&scene.host, scene.colour, 0, &expected, "a strip culled by mode and winding");
}

/// A strip beyond the farthest depth: clipped away, or drawn with its depth clamped.
pub fn depth_beyond_the_farthest_is_clipped_or_clamped(scene: &Scene) {
    let beyond_the_farthest = 1.5;
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    for (area, depth_clip, colour) in [(LEFT_HALF, DepthClip::Clip, RED), (RIGHT_HALF, DepthClip::Clamp, GREEN)] {
        recorder.record(PassCommand::SetFixedState(FixedState { depth_clip, ..PLAIN_STATE }));
        let paint = Paint {
            depth: beyond_the_farthest,
            ..Paint::plain(colour)
        };
        record_the_whole_inside(&mut recorder, area, &paint);
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let expected = Picture::of_one_colour(BLACK).with(RIGHT_HALF, GREEN);
    assert_picture(&scene.host, scene.colour, 0, &expected, "depth clipped and clamped");
}

/// Strips at one and the same depth, tested for less: a later one shows only with a bias
/// towards the viewer.
pub fn a_depth_bias_decides_between_equal_depths(scene: &Scene) {
    let towards_the_viewer = -64.0;
    let biased = |bias: f32| {
        PassCommand::SetFixedState(FixedState {
            depth_stencil: Some(scene.depth_less_and_written),
            depth_bias: [bias, 0.0, 0.0],
            ..PLAIN_STATE
        })
    };
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, Some(scene.depth_less_and_written));
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(RED));
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));

    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    recorder.record(biased(-towards_the_viewer));
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(YELLOW));
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));

    recorder.record(biased(towards_the_viewer));
    recorder.record(PassCommand::SetVertexBuffer {
        binding: VERTEX_BUFFER_BINDING,
        address: Address::known(scene.wide_vertices.gpu_address),
        stride: WIDE_STRIDE,
    });
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(BLUE));
    recorder.record(strip(0));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let expected = Picture::of_one_colour(RED).with(TOP_HALF, BLUE);
    assert_picture(&scene.host, scene.colour, 0, &expected, "equal depths with and without a bias");
}

/// Indices of 32 bits, each beyond what 16 bits hold and brought back by the base vertex, and
/// a line along one row of pixels.
pub fn indices_of_32_bits_and_a_line_are_drawn(scene: &Scene) {
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    recorder.record(PassCommand::DrawIndexed {
        primitive: PrimitiveType::Triangle,
        index_buffer: scene.wide_index_buffer(),
        index_count: STRIP_AS_TRIANGLES.len() as u32,
        instance_count: 1,
        base_vertex: FIRST_VERTEX_OF_THE_LEFT_HALF as i32 - WIDE_INDEX_START as i32,
        first_instance: 0,
    });
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(WHITE));
    recorder.record(PassCommand::Draw {
        primitive: PrimitiveType::Line,
        first_vertex: FIRST_VERTEX_OF_THE_LINE,
        vertex_count: LINE_VERTEX_COUNT,
        instance_count: 1,
        first_instance: 0,
    });
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let row_of_the_line = Area {
        x: 0,
        y: ROW_OF_THE_LINE,
        width: SIDE,
        height: 1,
    };
    let expected = Picture::of_one_colour(BLACK).with(LEFT_HALF, GREEN).with(row_of_the_line, WHITE);
    assert_picture(&scene.host, scene.colour, 0, &expected, "indices of 32 bits and a line");
}
