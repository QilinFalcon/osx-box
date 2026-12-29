//! Cases of `gpu_pass` about steps before a pass: a kernel of the layer's own turns the record
//! of a draw of rectangles into the threadgroup counts of a mesh draw and the numbers its
//! object stage reads, in the list's own upload bytes, and the pass reads them there.
use crate::header_values::header_value;
use crate::pass_host::{
    assert_picture, cut_draw_count, describe, give_no_steps, records_over_the_bound_count, rows_above_the_watched_count, run,
};
use crate::pass_scene::{
    NO_RECTANGLE_RECORD_WORD, NO_THREADGROUPS_RECORD_WORD, Paint, RECTANGLE_TWICE_RECORD, RECTANGLE_TWICE_RECORD_WORD,
    RECTANGLES_RECORD_WORD, ROW_OF_THREADGROUPS_RECORD, ROW_OF_THREADGROUPS_RECORD_WORD, STRIP_AS_TRIANGLES, STRIP_RECORD,
    STRIP_RECORD_WORD, Scene, THREADGROUPS_RECORD, THREADGROUPS_RECORD_WORD, TRIANGLES_RECORD, TRIANGLES_RECORD_WORD, fixed_state,
    record_paint, record_words_at,
};
use crate::picture::{Area, BLACK, BLUE, GREEN, Picture, RED, SIDE, WHOLE};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Command, RenderStage, UploadOffset};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{PassCommand, PrimitiveType, RecordForm, StepKernel};

const KERNEL: StepKernel = StepKernel::ThreadgroupsOfRectanglesInOrder;
const THREADS: [u32; 3] = [1, 1, 1];
/// One rectangle an object threadgroup.
const CORNERS_PER_OBJECT_THREADGROUP: u32 = 3;
/// More than any draw of these cases asks for.
pub const MANY: u32 = 1 << 16;

/// A step for the record at `reads`, with these parameters; where its results are.
fn record_step(recorder: &mut PassListRecorder, reads: GpuAddress, most_in_a_direction: u32, most_in_all: u32) -> UploadOffset {
    let parameters = [CORNERS_PER_OBJECT_THREADGROUP, most_in_a_direction, most_in_all];
    let (piece, parameters_at) = recorder
        .upload(KERNEL.parameters_byte_count())
        .expect("room in the list's upload bytes");
    for (bytes, number) in piece.as_chunks_mut::<{ size_of::<u32>() }>().0.iter_mut().zip(parameters) {
        *bytes = number.to_ne_bytes();
    }
    let results = recorder
        .upload_for_the_results_of_a_step(KERNEL)
        .expect("room in the list's upload bytes");
    recorder.record(PassCommand::StepBeforeThePass {
        kernel: KERNEL,
        reads,
        parameters: parameters_at,
        results,
    });
    results
}

pub fn draw_of(results: UploadOffset) -> PassCommand {
    PassCommand::DrawMeshThreadgroupsOfAStep {
        results,
        threads_per_object_threadgroup: THREADS,
        threads_per_mesh_threadgroup: THREADS,
    }
}

fn blocks_from_the_left(count: u32, colour: [u8; 4]) -> Picture {
    let block_side = SIDE / 4;
    Picture::of_one_colour(BLACK).with(
        Area {
            x: 0,
            y: 0,
            width: count * block_side,
            height: block_side,
        },
        colour,
    )
}

/// Eleven corners are three whole rectangles: three threadgroups, a block each. A record
/// without a corner draws nothing, and a step whose record has no address is left out and its
/// draw draws nothing; each of those two would paint over the blocks.
pub fn a_step_before_the_pass_turns_a_draw_record_into_threadgroups(scene: &Scene) {
    let cut_before = cut_draw_count(&scene.host);
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    let records = [
        (scene.record_at(RECTANGLES_RECORD_WORD), RED),
        (scene.record_at(NO_RECTANGLE_RECORD_WORD), GREEN),
        (GpuAddress::NONE, BLUE),
    ];
    for (reads, colour) in records {
        record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(colour));
        let results = record_step(&mut recorder, reads, MANY, MANY);
        recorder.record(draw_of(results));
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end_leaving_out(1);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &blocks_from_the_left(3, RED),
        "rectangles counted in a record",
    );
    assert_eq!(cut_draw_count(&scene.host), cut_before, "no draw was cut");
}

/// The object stage of a pipeline as the host makes of a geometry program reads the numbers of
/// the draw where the step wrote them: this test's object stage takes the first two (the vertex
/// count and the instance count of the record) for the first block and the count of blocks.
pub fn the_object_stage_reads_the_numbers_of_the_draw_a_step_wrote(scene: &Scene) {
    let block_side_of_the_target = 0.25f32;
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.geometry_pipeline));
    recorder.record(fixed_state(None));
    recorder.record(PassCommand::SetViewport(WHOLE.viewport()));
    recorder.record(PassCommand::SetScissor(WHOLE.scissor()));
    let results = record_step(&mut recorder, scene.record_at(RECTANGLE_TWICE_RECORD_WORD), MANY, MANY);
    recorder.record_render(Command::SetStageArgumentToUpload {
        stage: RenderStage::Object,
        index: ArgumentTableIndex::GeometryDraw,
        offset: UploadOffset(results.0 + StepKernel::NUMBERS_OF_THE_DRAW_IN_RESULTS),
    });
    let sizes = [block_side_of_the_target.to_bits()];
    record_words_at(&mut recorder, RenderStage::Object, ArgumentTableIndex::GeometryDrawInfo, &sizes);
    record_words_at(&mut recorder, RenderStage::Mesh, ArgumentTableIndex::GeometryDrawInfo, &sizes);
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(GREEN));
    recorder.record(draw_of(results));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    // A block is an eighth of the target wide: a quarter of the two units across.
    let [first_block, block_count, ..] = RECTANGLE_TWICE_RECORD;
    let block_side = SIDE / 8;
    let expected = Picture::of_one_colour(BLACK).with(
        Area {
            x: first_block * block_side,
            y: 0,
            width: block_count * block_side,
            height: block_side,
        },
        GREEN,
    );
    assert_picture(&scene.host, scene.colour, 0, &expected, "blocks by the numbers a step wrote");
}

/// Three threadgroups where two are allowed in a direction, and where two are allowed in all:
/// neither draw draws anything, and each is counted.
pub fn a_draw_with_more_threadgroups_than_allowed_draws_nothing_and_is_counted(scene: &Scene) {
    let cut_before = cut_draw_count(&scene.host);
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(RED));
    let record = scene.record_at(RECTANGLES_RECORD_WORD);
    for (most_in_a_direction, most_in_all) in [(2, MANY), (MANY, 2)] {
        let results = record_step(&mut recorder, record, most_in_a_direction, most_in_all);
        recorder.record(draw_of(results));
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert_picture(&scene.host, scene.colour, 0, &Picture::of_one_colour(BLACK), "draws that were cut");
    assert_eq!(cut_draw_count(&scene.host), cut_before + 2);
}

/// A host that gives the encoder no steps gets a list with a step refused whole.
pub fn a_list_with_a_step_is_refused_by_a_host_without_steps(scene: &Scene) {
    const HEADER_TEXT: &str = include_str!("../../native/metal4_encoder.h");
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    let results = record_step(&mut recorder, scene.record_at(RECTANGLES_RECORD_WORD), MANY, MANY);
    recorder.record(draw_of(results));
    give_no_steps(&scene.host, true);
    let refused = run(&scene.host, &recorder.finish());
    give_no_steps(&scene.host, false);
    assert!(!refused.sent_to_the_gpu);
    assert_eq!(refused.list_status, header_value(HEADER_TEXT, "GRAPHICS_LAYER_LIST_NO_STEPS") as u32);
}

/// The native check of steps and their draws is one walk: a list of 20,000 draws by steps is
/// checked in a time that grows with its length, where a walk of the whole list for each
/// step and each draw took minutes. Only checked and described: nothing of it is encoded,
/// and nothing goes to the GPU.
pub fn a_long_list_of_draws_by_steps_is_checked_in_one_walk(scene: &Scene) {
    const DRAWS: usize = 20_000;
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    for _ in 0..DRAWS {
        let results = record_step(&mut recorder, GpuAddress::NONE, MANY, MANY);
        recorder.record(draw_of(results));
    }
    let list = recorder.finish();
    let started = std::time::Instant::now();
    let described = describe(&scene.host, &list, scene.colour);
    let took = started.elapsed();
    assert_eq!(described.list_status, 0, "the list is sound");
    assert!(
        took < std::time::Duration::from_secs(2),
        "the check of {DRAWS} draws by steps took {took:?}"
    );
}

/// A step that copies the record of three counts at `reads`, allowed `most` multiplied; where
/// its results are.
pub fn record_bounded_copy(recorder: &mut PassListRecorder, reads: GpuAddress, most: u32) -> UploadOffset {
    record_bounded_copy_of(recorder, RecordForm::ThreeCountsMultiplied, reads, most)
}

/// The same for a record of `form`.
fn record_bounded_copy_of(recorder: &mut PassListRecorder, form: RecordForm, reads: GpuAddress, most: u32) -> UploadOffset {
    // For a row, the number to watch: one less than the scene's row, so that row is counted.
    record_bounded_copy_with(recorder, reads, [form as u32, most, ROW_OF_THREADGROUPS_RECORD[0] - 1])
}

/// A step that copies the record of a draw of primitives at `reads`: `most` vertices (or
/// indices) times instances, and for an indexed draw the indices its buffer holds.
pub fn record_bounded_copy_of_a_draw(
    recorder: &mut PassListRecorder,
    reads: GpuAddress,
    most: u32,
    indices_held: Option<u32>,
) -> UploadOffset {
    let parameters = match indices_held {
        None => [RecordForm::Draw as u32, most, 0],
        Some(held) => [RecordForm::IndexedDraw as u32, most, held],
    };
    record_bounded_copy_with(recorder, reads, parameters)
}

fn record_bounded_copy_with(recorder: &mut PassListRecorder, reads: GpuAddress, parameters: [u32; 3]) -> UploadOffset {
    const COPY: StepKernel = StepKernel::BoundedCopyOfARecord;
    let (piece, parameters_at) = recorder
        .upload(COPY.parameters_byte_count())
        .expect("room in the list's upload bytes");
    for (bytes, number) in piece.as_chunks_mut::<{ size_of::<u32>() }>().0.iter_mut().zip(parameters) {
        *bytes = number.to_ne_bytes();
    }
    let results = recorder
        .upload_for_the_results_of_a_step(COPY)
        .expect("room in the list's upload bytes");
    recorder.record(PassCommand::StepBeforeThePass {
        kernel: COPY,
        reads,
        parameters: parameters_at,
        results,
    });
    results
}

/// A mesh draw by the bounded copy of its record draws what the record asks for when the
/// record is within the bound (also when it is exactly at it), nothing and without a count
/// when the record asks for nothing, and nothing with a count when the record is beyond it.
pub fn a_mesh_draw_reads_the_bounded_copy_of_its_record(scene: &Scene) {
    let threadgroups: u32 = THREADGROUPS_RECORD.iter().product();
    let over_before = records_over_the_bound_count(&scene.host);
    let record = scene.record_at(THREADGROUPS_RECORD_WORD);
    let nothing = scene.record_at(NO_THREADGROUPS_RECORD_WORD);

    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    for (reads, most, colour) in [(record, threadgroups, RED), (nothing, 0, GREEN)] {
        record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(colour));
        let results = record_bounded_copy(&mut recorder, reads, most);
        recorder.record(draw_of(results));
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &blocks_from_the_left(threadgroups, RED),
        "a record within the bound",
    );
    assert_eq!(
        records_over_the_bound_count(&scene.host),
        over_before,
        "no record was beyond the bound"
    );

    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(BLUE));
    let results = record_bounded_copy(&mut recorder, record, threadgroups - 1);
    recorder.record(draw_of(results));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &Picture::of_one_colour(BLACK),
        "a record beyond the bound",
    );
    assert_eq!(records_over_the_bound_count(&scene.host), over_before + 1);
    a_row_of_threadgroups_is_drawn_by_its_first_number_alone(scene);
}

/// A record of a row of mesh threadgroups draws as many as its first number says, whatever
/// stands behind it: (3, 0, 0) draws three, where three counts multiplied would draw none.
/// One more than the bound allows draws nothing and is counted.
fn a_row_of_threadgroups_is_drawn_by_its_first_number_alone(scene: &Scene) {
    let [in_the_row, ..] = ROW_OF_THREADGROUPS_RECORD;
    let over_before = records_over_the_bound_count(&scene.host);
    let watched_before = rows_above_the_watched_count(&scene.host);
    let record = scene.record_at(ROW_OF_THREADGROUPS_RECORD_WORD);
    let nothing = scene.record_at(NO_THREADGROUPS_RECORD_WORD);
    for (form, most, picture, what) in [
        (
            RecordForm::ARowOfThreadgroups,
            in_the_row,
            blocks_from_the_left(in_the_row, RED),
            "a row within the bound",
        ),
        (
            RecordForm::ThreeCountsMultiplied,
            in_the_row,
            Picture::of_one_colour(BLACK),
            "the same record as three counts",
        ),
        (
            RecordForm::ARowOfThreadgroups,
            in_the_row - 1,
            Picture::of_one_colour(BLACK),
            "a row beyond the bound",
        ),
    ] {
        let mut recorder = PassListRecorder::new(&scene.cleared_targets());
        recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
        record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(RED));
        let results = record_bounded_copy_of(&mut recorder, form, record, most);
        recorder.record(draw_of(results));
        // A row of none draws nothing over it and is beyond no bound.
        record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(GREEN));
        let results = record_bounded_copy_of(&mut recorder, RecordForm::ARowOfThreadgroups, nothing, 0);
        recorder.record(draw_of(results));
        run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
        assert_picture(&scene.host, scene.colour, 0, &picture, what);
    }
    assert_eq!(
        records_over_the_bound_count(&scene.host),
        over_before + 1,
        "the row beyond the bound, and no other"
    );
    assert_eq!(
        rows_above_the_watched_count(&scene.host),
        watched_before + 1,
        "the row within the bound and above the watched number, once; not the row beyond the bound, not the row of none"
    );
}

/// A draw of primitives by the bounded copy of its record, plain and indexed: a record at its
/// bound draws what it asks for, a record of zeros draws nothing and is counted nowhere, and
/// a record beyond the bound (of vertices times instances, or of the indices its buffer
/// holds) draws nothing and is counted.
pub fn primitives_read_the_bounded_copy_of_their_record(scene: &Scene) {
    let left_half = Area {
        x: 0,
        y: 0,
        width: SIDE / 2,
        height: SIDE,
    };
    let zeros = scene.record_at(NO_THREADGROUPS_RECORD_WORD);
    let indices_in_the_buffer = STRIP_AS_TRIANGLES.len() as u32;
    let vertices = STRIP_RECORD[0] * STRIP_RECORD[1];
    let indices = TRIANGLES_RECORD[0] * TRIANGLES_RECORD[1];
    let plain = (scene.record_at(STRIP_RECORD_WORD), PrimitiveType::TriangleStrip, None);
    let indexed = (
        scene.record_at(TRIANGLES_RECORD_WORD),
        PrimitiveType::Triangle,
        Some(scene.index_buffer()),
    );
    // (the draw, the most allowed, the indices held, whether it is drawn)
    let cases = [
        (plain, vertices, None, true),
        (indexed, indices, Some(indices_in_the_buffer), true),
        (plain, vertices - 1, None, false),
        (indexed, indices - 1, Some(indices_in_the_buffer), false),
        (indexed, indices, Some(indices_in_the_buffer - 1), false),
    ];
    for ((record, primitive, index_buffer), most, indices_held, drawn) in cases {
        let over_before = records_over_the_bound_count(&scene.host);
        let mut recorder = scene.pass_of_strips(&scene.cleared_targets(), scene.plain_pipeline, None);
        record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(RED));
        let results = record_bounded_copy_of_a_draw(&mut recorder, record, most, indices_held);
        recorder.record(PassCommand::DrawOfAStep {
            primitive,
            index_buffer,
            results,
        });
        // The record of zeros would paint over it.
        record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
        let results = record_bounded_copy_of_a_draw(&mut recorder, zeros, 0, indices_held);
        recorder.record(PassCommand::DrawOfAStep {
            primitive,
            index_buffer,
            results,
        });
        run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
        let what = format!("{primitive:?} by a record, {most} allowed, {indices_held:?} indices held");
        let expected = match drawn {
            true => Picture::of_one_colour(BLACK).with(left_half, RED),
            false => Picture::of_one_colour(BLACK),
        };
        assert_picture(&scene.host, scene.colour, 0, &expected, &what);
        assert_eq!(records_over_the_bound_count(&scene.host), over_before + u32::from(!drawn), "{what}");
    }
}
