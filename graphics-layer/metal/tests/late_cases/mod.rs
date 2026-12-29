//! Cases of `gpu_pass` about addresses a list leaves open for whoever submits it: a draw that
//! would read one nobody filled in is left out and counted, and everything else is drawn.
use crate::pass_host::{VERTEX_BUFFER_BINDING, assert_picture, run};
use crate::pass_scene::{
    FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, NARROW_STRIDE, Paint, STRIP_AS_TRIANGLES, STRIP_RECORD_WORD,
    STRIP_VERTEX_COUNT, Scene, record_paint, strip,
};
use crate::picture::{Area, BLACK, BLUE, GREEN, Picture, RED, SIDE, offset_by_pixels};
use crate::step_cases::record_bounded_copy_of_a_draw;
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{IndexBuffer, PassCommand, PrimitiveType};
use graphics_layer_metal::{Address, GpuAddress};

/// How far the last strip of each case is moved to the right.
const MOVED_RIGHT: u32 = 4;

/// The left half in red.
fn record_first_strip(recorder: &mut PassListRecorder) {
    record_paint(recorder, RenderStage::Vertex, &Paint::plain(RED));
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
}

/// The left half in blue, moved to the right.
fn record_last_strip(recorder: &mut PassListRecorder) {
    let moved = Paint {
        offset: offset_by_pixels(MOVED_RIGHT as i32, 0),
        ..Paint::plain(BLUE)
    };
    record_paint(recorder, RenderStage::Vertex, &moved);
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
}

/// Where the last strip is.
const LAST_STRIP: Area = Area {
    x: MOVED_RIGHT,
    y: 0,
    width: SIDE / 2,
    height: SIDE,
};

/// What the first and the last strip leave on a target cleared to black, if nothing was drawn
/// between them: red where only the first is, blue where the last is, black to the right of both.
fn first_and_last_strip_alone() -> Picture {
    let only_the_first = Area {
        x: 0,
        y: 0,
        width: MOVED_RIGHT,
        height: SIDE,
    };
    Picture::of_one_colour(BLACK).with(only_the_first, RED).with(LAST_STRIP, BLUE)
}

/// Three draws, the middle one with an index buffer nobody gave an address: the clear and the
/// other two are on the target and one draw is counted as left out. With the address filled in
/// afterwards, the same list draws all three: the middle one paints the whole target green.
pub fn a_draw_whose_index_buffer_has_no_address_is_left_out(scene: &Scene) {
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    record_first_strip(&mut recorder);
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    let filled = scene.index_buffer();
    let late = recorder.record(PassCommand::DrawIndexed {
        primitive: PrimitiveType::Triangle,
        index_buffer: IndexBuffer {
            address: Address::Late,
            ..filled
        },
        index_count: STRIP_AS_TRIANGLES.len() as u32,
        instance_count: 1,
        base_vertex: FIRST_VERTEX_OF_THE_WHOLE as i32,
        first_instance: 0,
    });
    record_last_strip(&mut recorder);
    let mut list = recorder.finish();

    run(&scene.host, &list).assert_ran_to_the_end_leaving_out(1);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &first_and_last_strip_alone(),
        "the middle draw left out",
    );

    let Some(address_of_the_indices) = filled.address.filled() else {
        panic!("the scene knows where its indices are");
    };
    list.fill(late.index_buffer.expect("an open index buffer"), address_of_the_indices);
    run(&scene.host, &list).assert_ran_to_the_end();
    let all_three = Picture::of_one_colour(GREEN).with(LAST_STRIP, BLUE);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &all_three,
        "the middle draw with its address filled in",
    );
}

/// While a vertex buffer binding has no address, every draw with a vertex stage is left out,
/// whatever it reads itself; set to an address again, draws are drawn again. A draw whose
/// record has no address draws nothing: the step that would copy the record is left out. Each
/// of the three would paint the target green.
pub fn draws_wait_for_a_vertex_buffer_and_a_record_with_an_address(scene: &Scene) {
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    record_first_strip(&mut recorder);

    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    recorder.record(PassCommand::SetVertexBuffer {
        binding: VERTEX_BUFFER_BINDING,
        address: Address::Late,
        stride: NARROW_STRIDE,
    });
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    let by_the_results_of = |results| PassCommand::DrawOfAStep {
        primitive: PrimitiveType::TriangleStrip,
        index_buffer: None,
        results,
    };
    let record = scene.record_at(STRIP_RECORD_WORD);
    let results = record_bounded_copy_of_a_draw(&mut recorder, record, STRIP_VERTEX_COUNT, None);
    recorder.record(by_the_results_of(results));

    // The step is left out, and the draw reads the zeros its results still are.
    recorder.record(scene.narrow_vertex_buffer());
    let results = record_bounded_copy_of_a_draw(&mut recorder, GpuAddress::NONE, STRIP_VERTEX_COUNT, None);
    recorder.record(by_the_results_of(results));
    record_last_strip(&mut recorder);

    run(&scene.host, &recorder.finish()).assert_ran_to_the_end_leaving_out(3);
    assert_picture(&scene.host, scene.colour, 0, &first_and_last_strip_alone(), "three draws left out");
}
