//! The words of a pass list are written down twice: in `src/target_words.rs` and
//! `src/pass_words.rs` for the Windows side
//! and in `native/metal4_pass_encoder.h` for the native side. They must hold the same numbers.
mod header_values;

use graphics_layer_metal::{Address, GpuAddress};
use graphics_layer_metal::list::{PipelineHandle, RenderStage, UploadOffset};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{
    AtEnd, AtStart, ColourTarget, CullMode, DepthBounds, DepthClip, DepthTarget, FillMode, FixedState, IndexBuffer, IndexType,
    MOST_ARGUMENT_TABLE_BUFFER_BINDINGS, MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS, MOST_COLOUR_TARGETS, PassBarrier, PassCommand, PassTargets,
    PrimitiveType, SAMPLE_COUNT_PLACES, STEP_RESULTS_ALIGNMENT_BYTE_COUNT, ScissorRectangle, StepKernel, TextureHandle, TexturePart,
    Viewport, Winding,
};
use graphics_layer_metal::stages::{Stages, Visibility};

const HEADER_TEXT: &str = include_str!("../native/metal4_pass_encoder.h");
const FIRST_COMMAND_WORD_INDEX: usize = 2;
const KIND_MASK: u64 = u32::MAX as u64;
const OPERAND_COUNT_SHIFT: u32 = 32;
/// Where the start and the end stand among the words of a colour slot and of the depth target.
const AT_START_WORD_OF_A_TARGET: usize = 4;
const AT_END_WORD_OF_A_TARGET: usize = 5;

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

const PART: TexturePart = TexturePart {
    texture: TextureHandle(1),
    mip_level: 0,
    layer: 0,
};

fn colour_target(at_start: AtStart<[f64; 4]>, at_end: AtEnd) -> ColourTarget {
    ColourTarget {
        part: PART,
        at_start,
        at_end,
    }
}

fn targets_with_colour_slots(slot_count: usize) -> PassTargets {
    PassTargets {
        colours: vec![Some(colour_target(AtStart::Kept, AtEnd::Stored)); slot_count],
        depth: Some(DepthTarget {
            part: PART,
            depth_at_start: AtStart::Kept,
            depth_at_end: AtEnd::Stored,
            stencil: None,
        }),
        array_length: 0,
    }
}

/// The words of a pass after the header of the list: the targets, then the commands.
fn words_of_a_pass(targets: &PassTargets, commands: &[PassCommand]) -> Vec<u64> {
    let mut recorder = PassListRecorder::new(targets);
    commands.iter().for_each(|command| {
        recorder.record(*command);
    });
    recorder.finish().words()[FIRST_COMMAND_WORD_INDEX..].to_vec()
}

/// The operands of the targets of a pass on one colour target.
fn targets_operands(colour: ColourTarget) -> Vec<u64> {
    let targets = PassTargets {
        colours: vec![Some(colour)],
        depth: None,
        array_length: 0,
    };
    words_of_a_pass(&targets, &[])[1..].to_vec()
}

#[test]
fn the_targets_begin_a_pass_with_the_number_and_the_count_of_words_the_header_gives() {
    let leading = header_value("GRAPHICS_LAYER_TARGETS_LEADING_WORD_COUNT");
    let per_slot = header_value("GRAPHICS_LAYER_COLOUR_SLOT_WORD_COUNT");
    let for_depth = header_value("GRAPHICS_LAYER_DEPTH_WORD_COUNT");
    for slot_count in [0, 1, MOST_COLOUR_TARGETS] {
        let head = words_of_a_pass(&targets_with_colour_slots(slot_count), &[])[0];
        assert_eq!(head & KIND_MASK, header_value("GRAPHICS_LAYER_COMMAND_BEGIN_PASS"));
        assert_eq!(head >> OPERAND_COUNT_SHIFT, leading + slot_count as u64 * per_slot + for_depth);
    }
    assert_eq!(header_value("GRAPHICS_LAYER_MOST_COLOUR_TARGETS"), MOST_COLOUR_TARGETS as u64);
}

#[test]
fn a_pass_without_targets_begins_with_the_number_and_the_bound_the_header_gives() {
    use graphics_layer_metal::render_pass::{AreaWithoutTargets, MOST_SIDE_WITHOUT_TARGETS};
    let area = AreaWithoutTargets {
        width: 8,
        height: 8,
        sample_count: 1,
    };
    let list = PassListRecorder::without_targets(area).finish();
    let head = list.words()[FIRST_COMMAND_WORD_INDEX];
    assert_eq!(head & KIND_MASK, header_value("GRAPHICS_LAYER_COMMAND_BEGIN_PASS_WITHOUT_TARGETS"));
    assert_eq!(head >> OPERAND_COUNT_SHIFT, 3);
    assert_eq!(
        header_value("GRAPHICS_LAYER_MOST_SIDE_WITHOUT_TARGETS"),
        u64::from(MOST_SIDE_WITHOUT_TARGETS)
    );
}

#[test]
fn every_start_and_end_of_a_target_has_the_number_the_header_gives_it() {
    let leading = header_value("GRAPHICS_LAYER_TARGETS_LEADING_WORD_COUNT") as usize;
    let starts = [
        ("GRAPHICS_LAYER_AT_START_UNDEFINED", AtStart::Undefined),
        ("GRAPHICS_LAYER_AT_START_KEPT", AtStart::Kept),
        ("GRAPHICS_LAYER_AT_START_CLEARED", AtStart::Cleared([0.0; 4])),
    ];
    for (name, at_start) in starts {
        let operands = targets_operands(colour_target(at_start, AtEnd::Stored));
        assert_eq!(operands[leading + AT_START_WORD_OF_A_TARGET], header_value(name), "{name}");
    }
    for (name, at_end) in [("GRAPHICS_LAYER_AT_END_DISCARDED", AtEnd::Discarded), ("GRAPHICS_LAYER_AT_END_STORED", AtEnd::Stored)] {
        let operands = targets_operands(colour_target(AtStart::Kept, at_end));
        assert_eq!(operands[leading + AT_END_WORD_OF_A_TARGET], header_value(name), "{name}");
    }
}

#[test]
fn every_command_of_a_pass_has_the_number_the_header_gives_it() {
    let index_buffer = IndexBuffer {
        address: Address::Late,
        byte_count: 8,
        index_type: IndexType::ThirtyTwo,
    };
    let commands = [
        ("GRAPHICS_LAYER_COMMAND_SET_RENDER_PIPELINE", PassCommand::SetPipeline(PipelineHandle(1))),
        (
            "GRAPHICS_LAYER_COMMAND_SET_FIXED_STATE",
            PassCommand::SetFixedState(FixedState {
                depth_stencil: None,
                cull_mode: CullMode::None,
                front_facing: Winding::Clockwise,
                fill_mode: FillMode::Fill,
                depth_clip: DepthClip::Clip,
                depth_bias: [0.0; 3],
            }),
        ),
        (
            "GRAPHICS_LAYER_COMMAND_SET_VIEWPORT",
            PassCommand::SetViewport(Viewport {
                origin: [0.0; 2],
                size: [1.0; 2],
                nearest_depth: 0.0,
                farthest_depth: 1.0,
            }),
        ),
        (
            "GRAPHICS_LAYER_COMMAND_SET_SCISSOR",
            PassCommand::SetScissor(ScissorRectangle {
                origin: [0; 2],
                size: [1; 2],
            }),
        ),
        ("GRAPHICS_LAYER_COMMAND_SET_STENCIL_REFERENCE", PassCommand::SetStencilReference(1)),
        ("GRAPHICS_LAYER_COMMAND_SET_BLEND_COLOUR", PassCommand::SetBlendColour([0.0; 4])),
        ("GRAPHICS_LAYER_COMMAND_SET_DEPTH_BOUNDS", PassCommand::SetDepthBounds(DepthBounds::OFF)),
        ("GRAPHICS_LAYER_COMMAND_COUNT_SAMPLES", PassCommand::CountSamples { place: 1 }),
        (
            "GRAPHICS_LAYER_COMMAND_SET_STAGE_TEXTURE",
            PassCommand::SetStageTexture {
                stage: RenderStage::Fragment,
                binding: 0,
                texture: TextureHandle(1),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_SET_VERTEX_BUFFER",
            PassCommand::SetVertexBuffer {
                binding: 6,
                address: Address::Late,
                stride: 8,
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DRAW",
            PassCommand::Draw {
                primitive: PrimitiveType::Triangle,
                first_vertex: 0,
                vertex_count: 3,
                instance_count: 1,
                first_instance: 0,
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DRAW_INDEXED",
            PassCommand::DrawIndexed {
                primitive: PrimitiveType::Triangle,
                index_buffer,
                index_count: 3,
                instance_count: 1,
                base_vertex: 0,
                first_instance: 0,
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DRAW_OF_A_STEP",
            PassCommand::DrawOfAStep {
                primitive: PrimitiveType::Triangle,
                index_buffer: None,
                results: UploadOffset(0),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DRAW_INDEXED_OF_A_STEP",
            PassCommand::DrawOfAStep {
                primitive: PrimitiveType::Triangle,
                index_buffer: Some(index_buffer),
                results: UploadOffset(0),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_PASS_BARRIER",
            PassCommand::Barrier(PassBarrier::new(Stages::VERTEX, Stages::FRAGMENT, Visibility::Device).unwrap()),
        ),
        (
            "GRAPHICS_LAYER_COMMAND_STEP_BEFORE_PASS",
            PassCommand::StepBeforeThePass {
                kernel: StepKernel::ThreadgroupsOfRectanglesInOrder,
                reads: GpuAddress::NONE,
                parameters: UploadOffset(0),
                results: UploadOffset(0),
            },
        ),
        (
            "GRAPHICS_LAYER_COMMAND_DRAW_MESH_THREADGROUPS_OF_A_STEP",
            PassCommand::DrawMeshThreadgroupsOfAStep {
                results: UploadOffset(0),
                threads_per_object_threadgroup: [1, 1, 1],
                threads_per_mesh_threadgroup: [1, 1, 1],
            },
        ),
    ];
    let targets = targets_with_colour_slots(0);
    let command_word_index = words_of_a_pass(&targets, &[]).len();
    for (name, command) in commands {
        let head = words_of_a_pass(&targets, &[command])[command_word_index];
        assert_eq!(head & KIND_MASK, header_value(name), "{name}");
    }
}

#[test]
fn the_steps_have_the_numbers_the_header_gives_them() {
    const STEPS_HEADER_TEXT: &str = include_str!("../native/metal4_pass_steps.h");
    let of_steps = |name| header_values::header_value(STEPS_HEADER_TEXT, name);
    assert_eq!(
        of_steps("GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_IN_ORDER"),
        StepKernel::ThreadgroupsOfRectanglesInOrder as u64
    );
    assert_eq!(
        of_steps("GRAPHICS_LAYER_STEP_THREADGROUPS_OF_RECTANGLES_BY_INDICES"),
        StepKernel::ThreadgroupsOfRectanglesByIndices as u64
    );
    assert_eq!(
        of_steps("GRAPHICS_LAYER_STEP_BOUNDED_COPY_OF_A_RECORD"),
        StepKernel::BoundedCopyOfARecord as u64
    );
    assert_eq!(
        of_steps("GRAPHICS_LAYER_STEP_RESULTS_ALIGNMENT_BYTE_COUNT"),
        STEP_RESULTS_ALIGNMENT_BYTE_COUNT as u64
    );
}

#[test]
fn the_counts_of_samples_have_as_many_places_on_both_sides() {
    let header = header_values::header_value(include_str!("../native/metal4_sample_counts.h"), "GRAPHICS_LAYER_SAMPLE_COUNT_PLACES");
    assert_eq!(header, u64::from(SAMPLE_COUNT_PLACES));
}

#[test]
fn an_argument_table_has_as_many_bindings_at_most_on_both_sides() {
    assert_eq!(
        header_value("GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_BUFFER_BINDINGS"),
        u64::from(MOST_ARGUMENT_TABLE_BUFFER_BINDINGS)
    );
    assert_eq!(
        header_value("GRAPHICS_LAYER_MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS"),
        u64::from(MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS)
    );
}
