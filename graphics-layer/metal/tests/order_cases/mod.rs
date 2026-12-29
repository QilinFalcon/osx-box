//! Cases of `gpu_pass` about order: a barrier inside a pass, the host called for the order of
//! a pass, and the places of the argument table a geometry pipeline reads.
use crate::gpu_host::{WRITTEN_RECORD_WORD_COUNT, record_the_writing_of_a_record};
use crate::pass_host::{PassOrder, assert_picture, pass_order, run, run_after_a_compute_list};
use crate::pass_scene::{
    FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, Paint, RECORD_WRITTEN_ON_THE_GPU_WORD, STRIP_VERTEX_COUNT, Scene,
    fixed_state, record_paint, record_paint_and_note, record_words_at, strip,
};
use crate::picture::{Area, BLACK, GREEN, LEFT_HALF, Picture, RED, RIGHT_HALF, SIDE, WHOLE, offset_by_pixels};
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Command, ListRecorder, PipelineHandle, RenderStage};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{PassBarrier, PassCommand, PrimitiveType, ScissorRectangle};
use graphics_layer_metal::stages::{Stages, Visibility};

/// The vertex stage of the first draw notes an offset in memory; after a barrier the vertex
/// stage of the second draw reads it and moves its strip by it.
pub fn a_barrier_lets_a_vertex_stage_read_what_an_earlier_one_wrote(scene: &mut Scene) {
    let noted_offset = offset_by_pixels(SIDE as i32 / 2, 0);
    let note = scene.note.gpu_address;
    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.noting_pipeline, None);
    let noting = Paint {
        offset: noted_offset,
        ..Paint::plain(RED)
    };
    record_paint_and_note(&mut recorder, &noting, note);
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));

    let vertex_work_waits_for_vertex_work = PassBarrier::new(Stages::VERTEX, Stages::VERTEX, Visibility::Device).unwrap();
    recorder.record(PassCommand::Barrier(vertex_work_waits_for_vertex_work));
    recorder.record(PassCommand::SetPipeline(scene.pipeline_by_the_note));
    record_paint_and_note(&mut recorder, &Paint::plain(GREEN), note);
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    assert_eq!(scene.note.numbers::<f32>()[..2], noted_offset, "the note of the first draw");
    let expected = Picture::of_one_colour(BLACK).with(LEFT_HALF, RED).with(RIGHT_HALF, GREEN);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &expected,
        "a strip moved by what the draw before noted",
    );
}

/// Under a scissor without width, and under one without height, a draw draws no pixel and its
/// vertex stage still runs: it notes its offset in memory.
pub fn a_draw_under_a_scissor_without_area_runs_its_vertex_stage_and_draws_no_pixel(scene: &mut Scene) {
    let note = scene.note.gpu_address;
    let scissors_and_noted_offsets = [([0, SIDE], offset_by_pixels(1, 0)), ([SIDE, 0], offset_by_pixels(2, 0))];
    for (size, noted_offset) in scissors_and_noted_offsets {
        scene.note.numbers::<f32>().fill(0.0);
        let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.noting_pipeline, None);
        recorder.record(PassCommand::SetScissor(ScissorRectangle { origin: [0, 0], size }));
        let noting = Paint {
            offset: noted_offset,
            ..Paint::plain(RED)
        };
        record_paint_and_note(&mut recorder, &noting, note);
        recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
        run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

        assert_eq!(
            scene.note.numbers::<f32>()[..2],
            noted_offset,
            "the note of a draw under a scissor of {size:?}"
        );
        let expected = Picture::of_one_colour(BLACK);
        assert_picture(&scene.host, scene.colour, 0, &expected, "no pixel under a scissor without area");
    }
}

/// A draw reads its counts from a record that says "no vertices" until a compute list before
/// the pass has run: its dispatch writes the counts of the strip over the whole target.
pub fn a_draw_reads_the_record_a_compute_list_before_the_pass_wrote(scene: &mut Scene) {
    let record = scene.record_at(RECORD_WRITTEN_ON_THE_GPU_WORD);
    let strip_over_the_whole = [STRIP_VERTEX_COUNT, 1, FIRST_VERTEX_OF_THE_WHOLE, 0];
    scene.records.numbers::<u32>()[RECORD_WRITTEN_ON_THE_GPU_WORD..][..WRITTEN_RECORD_WORD_COUNT].fill(0);
    let mut compute_recorder = ListRecorder::new();
    record_the_writing_of_a_record(&mut compute_recorder, scene.record_writer, strip_over_the_whole, record);

    let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    let results = crate::step_cases::record_bounded_copy_of_a_draw(&mut recorder, record, STRIP_VERTEX_COUNT, None);
    recorder.record(PassCommand::DrawOfAStep {
        primitive: PrimitiveType::TriangleStrip,
        index_buffer: None,
        results,
    });
    run_after_a_compute_list(&scene.host, &compute_recorder.finish(), &recorder.finish()).assert_ran_to_the_end();

    assert_eq!(
        scene.records.numbers::<u32>()[RECORD_WRITTEN_ON_THE_GPU_WORD..][..WRITTEN_RECORD_WORD_COUNT],
        strip_over_the_whole,
        "the record the dispatch wrote"
    );
    let expected = Picture::of_one_colour(GREEN);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &expected,
        "a strip drawn by the counts a dispatch wrote",
    );
}

/// Two draws through a pipeline with an object stage. Each has numbers of its own at the two
/// places a geometry pipeline reads: which blocks (object stage) and how large (both stages).
pub fn the_object_and_the_mesh_stage_read_the_places_of_a_geometry_pipeline(scene: &Scene) {
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.geometry_pipeline));
    recorder.record(fixed_state(None));
    recorder.record(PassCommand::SetViewport(WHOLE.viewport()));
    recorder.record(PassCommand::SetScissor(WHOLE.scissor()));
    let one_object = Command::DrawMeshThreadgroups {
        threadgroup_counts: [1, 1, 1],
        threads_per_object_threadgroup: [1, 1, 1],
        threads_per_mesh_threadgroup: [1, 1, 1],
    };
    let draws: [(u32, u32, f32, [u8; 4]); 2] = [(1, 2, 0.5, GREEN), (0, 1, 0.25, RED)];
    for (first_block, block_count, side, colour) in draws {
        let sizes = [side.to_bits()];
        record_words_at(
            &mut recorder,
            RenderStage::Object,
            ArgumentTableIndex::GeometryDraw,
            &[first_block, block_count],
        );
        record_words_at(&mut recorder, RenderStage::Object, ArgumentTableIndex::GeometryDrawInfo, &sizes);
        record_words_at(&mut recorder, RenderStage::Mesh, ArgumentTableIndex::GeometryDrawInfo, &sizes);
        record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(colour));
        recorder.record_render(one_object);
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let quarter_side = SIDE / 4;
    let two_blocks_from_the_second = Area {
        x: quarter_side,
        y: 0,
        width: 2 * quarter_side,
        height: quarter_side,
    };
    let one_small_block = Area {
        x: 0,
        y: 0,
        width: quarter_side / 2,
        height: quarter_side / 2,
    };
    let expected = Picture::of_one_colour(BLACK)
        .with(two_blocks_from_the_second, GREEN)
        .with(one_small_block, RED);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &expected,
        "blocks by the numbers at the geometry places",
    );
}

/// The encoder calls the host once at the start and once at the end of a pass it encodes, and
/// never for a list it refuses.
pub fn the_host_is_called_for_the_order_of_a_pass_that_is_encoded(scene: &Scene) {
    let before = pass_order(&scene.host);
    let mut refused = PassListRecorder::new(&scene.cleared_targets());
    refused.record(PassCommand::SetPipeline(PipelineHandle(1000)));
    assert!(!run(&scene.host, &refused.finish()).sent_to_the_gpu);
    assert_eq!(pass_order(&scene.host), before, "a refused list");

    run(&scene.host, &PassListRecorder::new(&scene.cleared_targets()).finish()).assert_ran_to_the_end();
    let after_one_pass = PassOrder {
        opened_count: before.opened_count + 1,
        ended_count: before.ended_count + 1,
        out_of_turn: false,
    };
    assert_eq!(pass_order(&scene.host), after_one_pass, "one encoded pass");
}
