//! The list format is written down twice: in `src/list.rs` for the Windows side and in
//! `native/metal4_encoder.h` for the native side. They must hold the same numbers.
mod header_values;

use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::{
    Barrier, BarrierScope, BoxBytes, BufferBytes, BufferHandle, Command, FORMAT_MARK, ListRecorder, PipelineHandle, PlacesOfABoundedRecord,
    RenderStage, TextureLevel, UploadOffset,
};
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::stages::{Stages, Visibility};

const HEADER_TEXT: &str = include_str!("../native/metal4_encoder.h");
const FIRST_COMMAND_WORD_INDEX: usize = 2;
const KIND_MASK: u64 = u32::MAX as u64;

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

fn first_words_of(command: Command) -> Vec<u64> {
    let mut recorder = ListRecorder::new();
    recorder.record(command);
    recorder.finish().words()[FIRST_COMMAND_WORD_INDEX..].to_vec()
}

fn kind_of(command: Command) -> u64 {
    first_words_of(command)[0] & KIND_MASK
}

fn level_of(texture: u64) -> TextureLevel {
    TextureLevel {
        texture: TextureHandle(texture),
        slice: 0,
        mip_level: 0,
    }
}

fn barrier_with(scope: BarrierScope) -> Command {
    Command::Barrier(Barrier {
        scope,
        after_stages: Stages::DISPATCH,
        before_stages: Stages::DISPATCH,
        visibility: Visibility::Device,
    })
}

#[test]
fn the_places_of_a_dispatch_by_a_bounded_record_are_as_long_and_as_far_apart() {
    use graphics_layer_metal::list::{
        BOUND_PARAMETERS_BYTE_COUNT, BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT, BOUNDED_RECORD_BYTE_COUNT, THREADS_OF_THE_LIST_BYTE_COUNT,
    };
    let both = [
        ("GRAPHICS_LAYER_BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT", BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT),
        ("GRAPHICS_LAYER_BOUND_PARAMETERS_BYTE_COUNT", BOUND_PARAMETERS_BYTE_COUNT),
        ("GRAPHICS_LAYER_BOUNDED_RECORD_BYTE_COUNT", BOUNDED_RECORD_BYTE_COUNT),
        ("GRAPHICS_LAYER_THREADS_OF_THE_LIST_BYTE_COUNT", THREADS_OF_THE_LIST_BYTE_COUNT),
    ];
    for (name, ours) in both {
        assert_eq!(header_value(name), ours as u64, "{name}");
    }
}

#[test]
fn the_format_mark_is_the_same() {
    assert_eq!(header_value("GRAPHICS_LAYER_LIST_FORMAT_MARK"), FORMAT_MARK);
}

#[test]
fn every_command_has_the_number_the_header_gives_it() {
    let bytes_of = |buffer| BufferBytes {
        buffer: BufferHandle(buffer),
        first_byte: 0,
    };
    let a_row_of_bytes = BoxBytes {
        bytes: bytes_of(1),
        row_byte_count: 4,
        image_byte_count: 4,
    };
    let commands = [
        ("GRAPHICS_LAYER_COMMAND_SET_COMPUTE_PIPELINE", Command::SetComputePipeline(PipelineHandle(1))),
        (
            "GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_ADDRESS",
            Command::SetArgumentAddress {
                index: ArgumentTableIndex::ArgumentBuffer,
                address: GpuAddress(8),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_SET_ARGUMENT_TO_UPLOAD",
            Command::SetArgumentToUpload {
                index: ArgumentTableIndex::ArgumentBuffer,
                offset: UploadOffset(16),
            },
        ),
        ("GRAPHICS_LAYER_COMMAND_BARRIER", barrier_with(BarrierScope::EncoderToEncoder)),
        (
            "GRAPHICS_LAYER_COMMAND_DISPATCH",
            Command::Dispatch {
                threadgroup_counts: [1, 1, 1],
                threads_per_threadgroup: [1, 1, 1],
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DISPATCH_BY_A_BOUNDED_RECORD",
            Command::DispatchByABoundedRecord {
                threads_per_threadgroup: [1, 1, 1],
                results: UploadOffset(64),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_BOUND_A_RECORD",
            Command::BoundARecord {
                record: GpuAddress::NONE,
                places: PlacesOfABoundedRecord {
                    parameters: UploadOffset(0),
                    results: UploadOffset(64),
                    threads_of_the_list: UploadOffset(128),
                },
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_ADDRESS",
            Command::SetStageArgumentAddress {
                stage: RenderStage::Vertex,
                index: ArgumentTableIndex::ArgumentBuffer,
                address: GpuAddress(8),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_SET_STAGE_ARGUMENT_TO_UPLOAD",
            Command::SetStageArgumentToUpload {
                stage: RenderStage::Vertex,
                index: ArgumentTableIndex::ArgumentBuffer,
                offset: UploadOffset(16),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS",
            Command::DrawMeshThreadgroups {
                threadgroup_counts: [1, 1, 1],
                threads_per_object_threadgroup: [1, 1, 1],
                threads_per_mesh_threadgroup: [1, 1, 1],
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_TEXTURE",
            Command::CopyTexture {
                source: TextureHandle(1),
                target: TextureHandle(2),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_LEVEL",
            Command::CopyTextureLevel {
                source: level_of(1),
                target: level_of(2),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX",
            Command::CopyTextureBox {
                source: level_of(1),
                source_origin: [0, 0, 0],
                size: [1, 1, 1],
                target: level_of(2),
                target_origin: [0, 0, 0],
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_BOX_AS_BYTES",
            Command::CopyTextureBoxAsBytes {
                source: level_of(1),
                source_origin: [0, 0, 0],
                size: [1, 1, 1],
                target: level_of(2),
                target_origin: [0, 0, 0],
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_BUFFER",
            Command::CopyBuffer {
                source: bytes_of(1),
                target: bytes_of(2),
                byte_count: 4,
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_BUFFER_TO_TEXTURE",
            Command::CopyBufferToTexture {
                source: a_row_of_bytes,
                size: [1, 1, 1],
                target: level_of(2),
                target_origin: [0, 0, 0],
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_COPY_TEXTURE_TO_BUFFER",
            Command::CopyTextureToBuffer {
                source: level_of(1),
                source_origin: [0, 0, 0],
                size: [1, 1, 1],
                target: a_row_of_bytes,
            },
        ),
    ];
    for (name, command) in commands {
        assert_eq!(kind_of(command), header_value(name), "{name}");
    }
}

#[test]
fn every_barrier_scope_has_the_number_the_header_gives_it() {
    let scopes = [
        ("GRAPHICS_LAYER_BARRIER_QUEUE_TO_ENCODER", BarrierScope::QueueToEncoder),
        ("GRAPHICS_LAYER_BARRIER_ENCODER_TO_ENCODER", BarrierScope::EncoderToEncoder),
        ("GRAPHICS_LAYER_BARRIER_ENCODER_TO_QUEUE", BarrierScope::EncoderToQueue),
    ];
    for (name, scope) in scopes {
        let scope_operand = first_words_of(barrier_with(scope))[1];
        assert_eq!(scope_operand, header_value(name), "{name}");
    }
}

#[test]
fn every_render_stage_has_the_number_the_header_gives_it() {
    let stages = [
        ("GRAPHICS_LAYER_RENDER_STAGE_VERTEX", RenderStage::Vertex),
        ("GRAPHICS_LAYER_RENDER_STAGE_FRAGMENT", RenderStage::Fragment),
        ("GRAPHICS_LAYER_RENDER_STAGE_MESH", RenderStage::Mesh),
        ("GRAPHICS_LAYER_RENDER_STAGE_OBJECT", RenderStage::Object),
    ];
    for (name, stage) in stages {
        assert_eq!(header_value(name), stage as u64, "{name}");
    }
    assert_eq!(header_value("GRAPHICS_LAYER_RENDER_STAGE_COUNT"), RenderStage::ALL.len() as u64);
}

#[test]
fn upload_pieces_are_aligned_alike_on_both_sides() {
    let alignment = graphics_layer_metal::list::UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT as u64;
    assert_eq!(header_value("GRAPHICS_LAYER_UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT"), alignment);
}

#[test]
fn the_argument_table_has_as_many_places_on_both_sides() {
    assert_eq!(header_value("GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT"), ArgumentTableIndex::COUNT);
    assert_eq!(
        header_value("GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_COUNT_WITH_GEOMETRY"),
        ArgumentTableIndex::COUNT_WITH_GEOMETRY
    );
    let geometry_places = [
        ("GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_DRAW", ArgumentTableIndex::GeometryDraw),
        (
            "GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_DRAW_INFO",
            ArgumentTableIndex::GeometryDrawInfo,
        ),
        (
            "GRAPHICS_LAYER_ARGUMENT_TABLE_INDEX_GEOMETRY_VERTEX_BUFFERS",
            ArgumentTableIndex::GeometryVertexBuffers,
        ),
    ];
    for (name, place) in geometry_places {
        assert_eq!(header_value(name), place as u64, "{name}");
    }
}

#[test]
fn the_words_and_the_handles_of_a_present_have_the_numbers_of_the_native_header() {
    use graphics_layer_metal::present::{
        DRAWABLE, NATIVE_NAME_OF_THE_FIRST_WORD_OF_THE_FRAMES_BETWEEN, NATIVE_NAMES_OF_THE_WORDS,
        NATIVE_NAMES_OF_THE_WORDS_OF_THE_FRAMES_BETWEEN, PICTURE, PIPELINE, PRESENT_RESULT_WORD_COUNT,
    };
    let header = include_str!("../native/metal4_present.h");
    for (index, name) in NATIVE_NAMES_OF_THE_WORDS.into_iter().enumerate() {
        assert_eq!(header_values::header_value(header, name), index as u64, "{name}");
    }
    let first_of_the_frames_between = header_values::header_value(header, NATIVE_NAME_OF_THE_FIRST_WORD_OF_THE_FRAMES_BETWEEN);
    assert_eq!(first_of_the_frames_between, NATIVE_NAMES_OF_THE_WORDS.len() as u64);
    let header_of_the_frames_between = include_str!("../native/metal4_frames_between.h");
    for (index, name) in NATIVE_NAMES_OF_THE_WORDS_OF_THE_FRAMES_BETWEEN.into_iter().enumerate() {
        assert_eq!(
            header_values::header_value(header_of_the_frames_between, name),
            index as u64,
            "{name}"
        );
    }
    assert_eq!(
        header_values::header_value(header_of_the_frames_between, "GRAPHICS_LAYER_BETWEEN_RESULT_WORD_COUNT"),
        NATIVE_NAMES_OF_THE_WORDS_OF_THE_FRAMES_BETWEEN.len() as u64
    );
    assert_eq!(
        header_values::header_value(header, "GRAPHICS_LAYER_PRESENT_WORD_COUNT"),
        PRESENT_RESULT_WORD_COUNT as u64
    );
    assert_eq!(
        PRESENT_RESULT_WORD_COUNT,
        NATIVE_NAMES_OF_THE_WORDS.len() + NATIVE_NAMES_OF_THE_WORDS_OF_THE_FRAMES_BETWEEN.len()
    );
    assert_eq!(header_values::header_value(header, "GRAPHICS_LAYER_PRESENT_PICTURE"), PICTURE.0);
    assert_eq!(header_values::header_value(header, "GRAPHICS_LAYER_PRESENT_DRAWABLE"), DRAWABLE.0);
    assert_eq!(header_values::header_value(header, "GRAPHICS_LAYER_PRESENT_PIPELINE"), PIPELINE.0);
}
