//! Cases of `gpu_pass` about rectangles of a vertex program that reads vertex buffers: the
//! object stage of the pipeline is told, in the list's own upload bytes, where the vertex
//! buffers lie and where the index list starts, and fetches the three corners itself; the mesh
//! stage completes the rectangle. The stages are this test's, in the layouts the translation's
//! stages read.
use crate::pass_host::{assert_picture, records_over_the_bound_count, run};
use crate::pass_scene::{
    BASE_VERTEX_OF_THE_RECTANGLE, FIRST_CORNER_OF_THE_RECTANGLE, FIRST_INDEX_OF_THE_RECTANGLE, NARROW_STRIDE, Paint,
    RECTANGLE_BY_INDICES_RECORD_WORD, Scene, WIDE_STRIDE, fixed_state, record_paint, record_words_at,
};
use crate::picture::{BLACK, GREEN, LEFT_HALF, Picture, RED, RIGHT_HALF, WHOLE};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{Command, RenderStage, UploadOffset};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{PassCommand, StepKernel};

const ONE_RECTANGLE_A_THREADGROUP: u32 = 3;
const THREADS: [u32; 3] = [1, 1, 1];
/// The slot the test's object stage reads.
const SLOT_READ: usize = 1;
const SLOT_COUNT: usize = 31;
const WORDS_OF_A_SLOT: usize = 4;

fn low_and_high(address: GpuAddress) -> [u32; 2] {
    [address.0 as u32, (address.0 >> 32) as u32]
}

/// The object stage is told of one vertex buffer, at the slot it reads.
fn tell_of_the_vertex_buffer(recorder: &mut PassListRecorder, address: GpuAddress, byte_count: usize, stride: u32) {
    let mut table = [0u32; SLOT_COUNT * WORDS_OF_A_SLOT];
    let [low, high] = low_and_high(address);
    table[SLOT_READ * WORDS_OF_A_SLOT..][..WORDS_OF_A_SLOT].copy_from_slice(&[low, high, byte_count as u32, stride]);
    record_words_at(recorder, RenderStage::Object, ArgumentTableIndex::GeometryVertexBuffers, &table);
}

/// Both stages are told the sizes of the threadgroups and where the indices start, if any.
fn tell_of_the_draw(recorder: &mut PassListRecorder, indices_of_16_bits: Option<GpuAddress>) {
    const TRIANGLES: u32 = 3;
    let index_type = u32::from(indices_of_16_bits.is_some());
    let [low, high] = low_and_high(indices_of_16_bits.unwrap_or(GpuAddress::NONE));
    let told = [
        index_type | TRIANGLES << 16,
        1 | ONE_RECTANGLE_A_THREADGROUP << 16,
        1 | 1 << 16,
        0,
        low,
        high,
    ];
    record_words_at(recorder, RenderStage::Object, ArgumentTableIndex::GeometryDrawInfo, &told);
    record_words_at(recorder, RenderStage::Mesh, ArgumentTableIndex::GeometryDrawInfo, &told);
}

fn pass_of_rectangles(scene: &Scene) -> PassListRecorder {
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.rectangles_pipeline));
    recorder.record(fixed_state(None));
    recorder.record(PassCommand::SetViewport(WHOLE.viewport()));
    recorder.record(PassCommand::SetScissor(WHOLE.scissor()));
    recorder
}

/// Two rectangles, three corners given for each. The first by corners in order from a buffer
/// of sixteen bytes a vertex, from its second vertex; the second by indices, from the second
/// index, with a base vertex, from a buffer of eight bytes a vertex.
pub fn an_object_stage_fetches_the_corners_of_rectangles_from_the_buffers_it_is_told_of(scene: &Scene) {
    let one_rectangle = Command::DrawMeshThreadgroups {
        threadgroup_counts: [1, 1, 1],
        threads_per_object_threadgroup: THREADS,
        threads_per_mesh_threadgroup: THREADS,
    };
    let mut recorder = pass_of_rectangles(scene);

    let corners = &scene.rectangle_corners;
    tell_of_the_vertex_buffer(&mut recorder, corners.gpu_address, corners.byte_count, WIDE_STRIDE);
    tell_of_the_draw(&mut recorder, None);
    let in_order = [3, 1, FIRST_CORNER_OF_THE_RECTANGLE, 0, 0];
    record_words_at(&mut recorder, RenderStage::Object, ArgumentTableIndex::GeometryDraw, &in_order);
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(GREEN));
    recorder.record_render(one_rectangle);

    let vertices = &scene.narrow_vertices;
    tell_of_the_vertex_buffer(&mut recorder, vertices.gpu_address, vertices.byte_count, NARROW_STRIDE);
    tell_of_the_draw(&mut recorder, Some(scene.rectangle_indices.gpu_address));
    let by_indices = [3, 1, FIRST_INDEX_OF_THE_RECTANGLE, BASE_VERTEX_OF_THE_RECTANGLE.cast_unsigned(), 0];
    record_words_at(&mut recorder, RenderStage::Object, ArgumentTableIndex::GeometryDraw, &by_indices);
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(RED));
    recorder.record_render(one_rectangle);

    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    let expected = Picture::of_one_colour(BLACK).with(RIGHT_HALF, GREEN).with(LEFT_HALF, RED);
    assert_picture(&scene.host, scene.colour, 0, &expected, "rectangles fetched by the object stage");
}

/// A step for the record of an indexed draw at `reads`, held against an index list of
/// `indices_in_the_list`; where its results are.
fn record_step(recorder: &mut PassListRecorder, reads: GpuAddress, indices_in_the_list: u32) -> UploadOffset {
    const KERNEL: StepKernel = StepKernel::ThreadgroupsOfRectanglesByIndices;
    const MANY: u32 = 1 << 16;
    let parameters = [ONE_RECTANGLE_A_THREADGROUP, MANY, MANY, indices_in_the_list];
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

/// The record asks for three indices from the second of a list of four: one rectangle. Held
/// against a list of three indices the same record draws nothing and is counted.
pub fn a_record_of_indices_of_corners_is_held_against_the_index_list_by_its_step(scene: &Scene) {
    let over_the_bound_before = records_over_the_bound_count(&scene.host);
    let record = scene.record_at(RECTANGLE_BY_INDICES_RECORD_WORD);
    let vertices = &scene.narrow_vertices;
    let mut recorder = pass_of_rectangles(scene);
    tell_of_the_vertex_buffer(&mut recorder, vertices.gpu_address, vertices.byte_count, NARROW_STRIDE);
    tell_of_the_draw(&mut recorder, Some(scene.rectangle_indices.gpu_address));
    for (indices_in_the_list, colour) in [(4, RED), (3, GREEN)] {
        let results = record_step(&mut recorder, record, indices_in_the_list);
        recorder.record_render(Command::SetStageArgumentToUpload {
            stage: RenderStage::Object,
            index: ArgumentTableIndex::GeometryDraw,
            offset: UploadOffset(results.0 + StepKernel::NUMBERS_OF_THE_DRAW_IN_RESULTS),
        });
        record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(colour));
        recorder.record(PassCommand::DrawMeshThreadgroupsOfAStep {
            results,
            threads_per_object_threadgroup: THREADS,
            threads_per_mesh_threadgroup: THREADS,
        });
    }
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    let expected = Picture::of_one_colour(BLACK).with(LEFT_HALF, RED);
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &expected,
        "a rectangle by indices counted in a record",
    );
    assert_eq!(records_over_the_bound_count(&scene.host), over_the_bound_before + 1);
}
