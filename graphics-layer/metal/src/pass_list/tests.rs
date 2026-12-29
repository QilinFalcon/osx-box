use super::*;
use crate::arguments::ArgumentTableIndex;
use crate::list::{PipelineHandle, RenderStage};
use crate::render_pass::MOST_SIDE_WITHOUT_TARGETS;
use crate::render_pass::{
    AtEnd, AtStart, ColourTarget, CullMode, DepthBounds, DepthClip, DepthStencilStateHandle, DepthTarget, FillMode, FixedState,
    IndexBuffer, IndexType, NoPassBarrier, PassBarrier, PrimitiveType, STEP_RESULTS_ALIGNMENT_BYTE_COUNT, ScissorRectangle, StepKernel,
    TextureHandle, TexturePart, Viewport, Winding,
};
use crate::stages::{Stages, Visibility};
use crate::words::{AddressWord, HEADER_WORD_COUNT, OPERAND_COUNT_SHIFT, address_word_at};
use crate::{Address, GpuAddress};

const KIND_MASK: u64 = (1 << OPERAND_COUNT_SHIFT) - 1;
/// Where the operands of the targets start: after the header and the head of the first command.
const FIRST_TARGETS_OPERAND_INDEX: usize = HEADER_WORD_COUNT + 1;
const COLOUR_SLOT_WORD_COUNT: usize = 10;

fn part(texture: u64) -> TexturePart {
    TexturePart {
        texture: TextureHandle(texture),
        mip_level: 0,
        layer: 0,
    }
}

fn one_colour_target() -> PassTargets {
    PassTargets {
        colours: vec![Some(ColourTarget {
            part: part(7),
            at_start: AtStart::Kept,
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    }
}

/// Two colour slots with the first empty, and depth with stencil.
fn targets_of_every_sort() -> PassTargets {
    PassTargets {
        colours: vec![
            None,
            Some(ColourTarget {
                part: TexturePart {
                    texture: TextureHandle(u64::MAX),
                    mip_level: 3,
                    layer: 5,
                },
                at_start: AtStart::Cleared([0.25, -1.0, f64::INFINITY, 1.0]),
                at_end: AtEnd::Discarded,
            }),
        ],
        depth: Some(DepthTarget {
            part: part(9),
            depth_at_start: AtStart::Cleared(1.0),
            depth_at_end: AtEnd::Stored,
            stencil: Some((AtStart::Cleared(0x80), AtEnd::Discarded)),
        }),
        array_length: 0,
    }
}

const SIXTEEN_BIT_INDICES: IndexBuffer = IndexBuffer {
    address: Address::known(GpuAddress(0x4002)),
    byte_count: 12,
    index_type: IndexType::Sixteen,
};

const FIXED_STATE: FixedState = FixedState {
    depth_stencil: Some(DepthStencilStateHandle(std::num::NonZeroU64::new(0xD5).unwrap())),
    cull_mode: CullMode::Back,
    front_facing: Winding::CounterClockwise,
    fill_mode: FillMode::Lines,
    depth_clip: DepthClip::Clamp,
    depth_bias: [-2.5, 0.5, 0.0],
};

const VIEWPORT: Viewport = Viewport {
    origin: [-4.0, 0.5],
    size: [1920.0, 1080.0],
    nearest_depth: 1.0,
    farthest_depth: 0.0,
};

const PLAIN_DRAW: PassCommand = PassCommand::Draw {
    primitive: PrimitiveType::TriangleStrip,
    first_vertex: 1,
    vertex_count: 4,
    instance_count: 2,
    first_instance: u32::MAX,
};

fn every_kind_of_pass_command() -> Vec<PassCommand> {
    vec![
        PassCommand::SetPipeline(PipelineHandle(0xABCD_0000_1234)),
        PassCommand::SetFixedState(FIXED_STATE),
        PassCommand::SetFixedState(FixedState {
            depth_stencil: None,
            cull_mode: CullMode::None,
            front_facing: Winding::Clockwise,
            fill_mode: FillMode::Fill,
            depth_clip: DepthClip::Clip,
            depth_bias: [0.0; 3],
        }),
        PassCommand::SetViewport(VIEWPORT),
        PassCommand::SetScissor(ScissorRectangle {
            origin: [1, 2],
            size: [0, u32::MAX],
        }),
        PassCommand::SetStencilReference(0xFF),
        PassCommand::SetBlendColour([0.0, 0.5, 1.0, -1.0]),
        PassCommand::SetVertexBuffer {
            binding: 30,
            address: Address::known(GpuAddress(0x1_0000_0003)),
            stride: 24,
        },
        PLAIN_DRAW,
        PassCommand::DrawIndexed {
            primitive: PrimitiveType::Triangle,
            index_buffer: SIXTEEN_BIT_INDICES,
            index_count: 6,
            instance_count: 1,
            base_vertex: -3,
            first_instance: 0,
        },
        PassCommand::Barrier(PassBarrier::new(Stages::VERTEX | Stages::MESH, PassBarrier::CAN_WAIT, Visibility::Device).unwrap()),
        PassCommand::SetDepthBounds(DepthBounds::new(0.25, 0.75).unwrap()),
        PassCommand::SetStageTexture {
            stage: RenderStage::Fragment,
            binding: 3,
            texture: TextureHandle(0x70),
        },
        PassCommand::CountSamples { place: 8191 },
    ]
}

const MESH_THREADGROUPS: Command = Command::DrawMeshThreadgroups {
    threadgroup_counts: [3, 1, 1],
    threads_per_object_threadgroup: [1, 1, 1],
    threads_per_mesh_threadgroup: [64, 1, 1],
};

fn pass_with(targets: &PassTargets, commands: &[InPass]) -> RecordedList {
    let mut recorder = PassListRecorder::new(targets);
    for command in commands {
        match command {
            InPass::Pass(of_a_pass) => {
                recorder.record(*of_a_pass);
            }
            InPass::Render(of_a_list) => recorder.record_render(*of_a_list),
        }
    }
    recorder.finish()
}

fn read_without_upload(words: &[u64]) -> Result<PassList, PassListError> {
    read_pass_list(words, 0)
}

/// What reading says of a pass on one colour target with these commands.
fn read_pass_of(commands: &[InPass]) -> Result<PassList, PassListError> {
    read_without_upload(pass_with(&one_colour_target(), commands).words())
}

fn bad_operand_at(word_index: usize) -> PassListError {
    PassListError::List(ListError::BadOperand { word_index })
}

/// Where the command after the targets of `one_colour_target` starts.
fn word_index_after_one_colour_target() -> usize {
    pass_with(&one_colour_target(), &[]).words().len()
}

/// A pass on one colour target with one command, whose operand `operand_index` is replaced.
fn read_with_operand(command: PassCommand, operand_index: usize, word: u64) -> Result<PassList, PassListError> {
    let mut words = pass_with(&one_colour_target(), &[InPass::Pass(command)]).words().to_vec();
    words[word_index_after_one_colour_target() + 1 + operand_index] = word;
    read_without_upload(&words)
}

fn is_a_bad_operand_of_the_command(result: Result<PassList, PassListError>) -> bool {
    result == Err(bad_operand_at(word_index_after_one_colour_target()))
}

/// The targets of every sort with one of their operands replaced.
fn read_targets_with_operand(operand_index: usize, word: u64) -> Result<PassList, PassListError> {
    let mut words = pass_with(&targets_of_every_sort(), &[]).words().to_vec();
    words[FIRST_TARGETS_OPERAND_INDEX + operand_index] = word;
    read_without_upload(&words)
}

fn refused_targets() -> Result<PassList, PassListError> {
    Err(bad_operand_at(HEADER_WORD_COUNT))
}

#[test]
fn a_pass_reads_back_as_it_was_recorded() {
    let targets = targets_of_every_sort();
    let mut recorder = PassListRecorder::new(&targets);
    let (_, offset) = recorder.upload(40).unwrap();
    let argument = Command::SetStageArgumentToUpload {
        stage: RenderStage::Fragment,
        index: ArgumentTableIndex::ArgumentBuffer,
        offset,
    };
    let mut commands: Vec<InPass> = every_kind_of_pass_command().into_iter().map(InPass::Pass).collect();
    commands.insert(1, InPass::Render(argument));
    commands.push(InPass::Render(MESH_THREADGROUPS));
    for command in &commands {
        match command {
            InPass::Pass(of_a_pass) => {
                recorder.record(*of_a_pass);
            }
            InPass::Render(of_a_list) => recorder.record_render(*of_a_list),
        }
    }
    let list = recorder.finish();
    assert_eq!(
        read_pass_list(list.words(), list.upload_bytes().len()),
        Ok(PassList {
            targets,
            area_without_targets: None,
            commands
        })
    );
    assert_eq!(
        read_pass_list(list.words(), 0).map(|_| ()),
        Err(PassListError::List(ListError::BadOperand {
            word_index: pass_with(&targets_of_every_sort(), &[InPass::Pass(every_kind_of_pass_command()[0])])
                .words()
                .len()
        })),
        "the argument names upload bytes that did not come with the list"
    );
}

#[test]
fn a_pass_of_targets_alone_is_a_pass() {
    for targets in [one_colour_target(), targets_of_every_sort()] {
        let list = pass_with(&targets, &[]);
        assert_eq!(
            read_without_upload(list.words()),
            Ok(PassList {
                targets,
                area_without_targets: None,
                commands: Vec::new()
            })
        );
    }
}

#[test]
fn a_pass_without_targets_reads_back_with_its_area_and_what_is_inside_it() {
    let area = AreaWithoutTargets {
        width: 1920,
        height: 1080,
        sample_count: 4,
    };
    let mut recorder = PassListRecorder::without_targets(area);
    recorder.record(PassCommand::SetPipeline(PipelineHandle(7)));
    let read = read_without_upload(recorder.finish().words()).unwrap();
    assert_eq!(read.area_without_targets, Some(area));
    assert_eq!((read.targets.colours.len(), read.targets.depth), (0, None));
    assert_eq!(read.commands, [InPass::Pass(PassCommand::SetPipeline(PipelineHandle(7)))]);
}

#[test]
fn an_area_without_a_pixel_or_too_large_or_with_samples_metal_has_not_is_refused() {
    let read = |width, height, sample_count| {
        let area = AreaWithoutTargets {
            width,
            height,
            sample_count,
        };
        read_without_upload(PassListRecorder::without_targets(area).finish().words())
    };
    assert!(read(MOST_SIDE_WITHOUT_TARGETS, 1, 8).is_ok());
    for (width, height, sample_count) in [
        (0, 8, 1),
        (8, 0, 1),
        (MOST_SIDE_WITHOUT_TARGETS + 1, 8, 1),
        (8, 8, 0),
        (8, 8, 3),
        (8, 8, 16),
    ] {
        assert!(
            read(width, height, sample_count).is_err(),
            "{width} by {height}, {sample_count} samples"
        );
    }
}

#[test]
fn layered_targets_read_back() {
    let mut targets = one_colour_target();
    targets.array_length = 6;
    assert_eq!(
        read_without_upload(pass_with(&targets, &[]).words()).map(|pass| pass.targets),
        Ok(targets)
    );
}

#[test]
fn a_list_that_does_not_start_with_targets_is_refused() {
    let no_command = crate::list::ListRecorder::new().finish();
    assert_eq!(read_without_upload(no_command.words()), Err(PassListError::NoTargetsFirst));
    let mut render_list = crate::list::ListRecorder::new();
    render_list.record(MESH_THREADGROUPS);
    assert_eq!(
        read_without_upload(render_list.finish().words()),
        Err(PassListError::NoTargetsFirst)
    );
    assert_eq!(read_without_upload(&[]), Err(PassListError::List(ListError::NotAList)));
}

#[test]
fn targets_given_again_are_refused() {
    let mut writer = ListWriter::new();
    write_targets(&mut writer, &one_colour_target());
    write_targets(&mut writer, &one_colour_target());
    assert_eq!(
        read_without_upload(writer.finish().words()),
        Err(PassListError::TargetsAgain {
            word_index: word_index_after_one_colour_target()
        })
    );
}

#[test]
fn a_command_of_a_compute_list_is_refused() {
    let compute = Command::SetComputePipeline(PipelineHandle(1));
    assert_eq!(
        read_pass_of(&[InPass::Render(compute)]),
        Err(PassListError::CommandOfAnotherEncoder {
            word_index: word_index_after_one_colour_target()
        })
    );
}

#[test]
fn every_draw_needs_a_pipeline_set_before_it() {
    let set_pipeline = InPass::Pass(PassCommand::SetPipeline(PipelineHandle(1)));
    let draws: Vec<InPass> = every_kind_of_pass_command()
        .into_iter()
        .map(InPass::Pass)
        .chain([InPass::Render(MESH_THREADGROUPS)])
        .filter(InPass::is_draw)
        .collect();
    assert_eq!(draws.len(), 3);
    for draw in draws {
        assert_eq!(
            read_pass_of(&[draw, set_pipeline]),
            Err(PassListError::DrawWithoutPipeline {
                word_index: word_index_after_one_colour_target()
            }),
            "{draw:?}"
        );
        assert!(read_pass_of(&[set_pipeline, draw]).is_ok(), "{draw:?}");
    }
}

#[test]
fn a_pass_needs_a_target_and_has_at_most_eight_colour_slots() {
    let no_target = PassTargets {
        colours: vec![None, None],
        depth: None,
        array_length: 0,
    };
    assert_eq!(read_without_upload(pass_with(&no_target, &[]).words()), refused_targets());
    let mut nine_slots = one_colour_target();
    nine_slots.colours.resize(9, None);
    assert_eq!(read_without_upload(pass_with(&nine_slots, &[]).words()), refused_targets());
    let mut eight_slots = one_colour_target();
    eight_slots.colours.resize(8, None);
    assert!(read_without_upload(pass_with(&eight_slots, &[]).words()).is_ok());
}

#[test]
fn layered_targets_that_name_a_layer_are_refused() {
    let mut targets = one_colour_target();
    targets.array_length = 2;
    targets.colours[0].as_mut().unwrap().part.layer = 1;
    assert_eq!(read_without_upload(pass_with(&targets, &[]).words()), refused_targets());
}

#[test]
fn malformed_targets_are_refused() {
    // The operands of `targets_of_every_sort`: array length, slot count, the empty slot, the
    // filled slot, the depth target.
    const EMPTY_SLOT: usize = 2;
    const FILLED_SLOT: usize = EMPTY_SLOT + COLOUR_SLOT_WORD_COUNT;
    const DEPTH: usize = FILLED_SLOT + COLOUR_SLOT_WORD_COUNT;
    let too_wide = 1 << 32;
    let refusals = [
        ("array length beyond 32 bits", 0, too_wide),
        ("a presence that is no yes or no", EMPTY_SLOT, 2),
        ("an empty slot that names a texture", EMPTY_SLOT + 1, 7),
        ("a mip level beyond 32 bits", FILLED_SLOT + 2, too_wide),
        ("a layer beyond 32 bits", FILLED_SLOT + 3, too_wide),
        ("no such start", FILLED_SLOT + 4, 3),
        ("no such end", FILLED_SLOT + 5, 2),
        ("a clear colour that is no number", FILLED_SLOT + 6, f64::NAN.to_bits()),
        ("no such start of depth", DEPTH + 4, 9),
        ("no such end of depth", DEPTH + 5, 9),
        ("a clear depth above one", DEPTH + 6, 1.5f64.to_bits()),
        ("a clear depth that is no number", DEPTH + 6, f64::NAN.to_bits()),
        ("a stencil presence that is no yes or no", DEPTH + 7, 3),
        ("no such start of stencil", DEPTH + 8, 3),
        ("no such end of stencil", DEPTH + 9, 2),
        ("a clear stencil beyond 32 bits", DEPTH + 10, too_wide),
    ];
    for (what, operand_index, word) in refusals {
        assert_eq!(read_targets_with_operand(operand_index, word), refused_targets(), "{what}");
    }
    let kept_with_a_clear_colour = (FILLED_SLOT + 4, 1);
    assert_eq!(
        read_targets_with_operand(kept_with_a_clear_colour.0, kept_with_a_clear_colour.1),
        refused_targets(),
        "clear values of a target that is not cleared"
    );
    let no_stencil_with_actions = (DEPTH + 7, 0);
    assert_eq!(
        read_targets_with_operand(no_stencil_with_actions.0, no_stencil_with_actions.1),
        refused_targets(),
        "stencil actions without stencil"
    );
}

#[test]
fn targets_with_a_wrong_count_of_words_are_refused() {
    let wrong_count = Err(PassListError::List(ListError::WrongOperandCount {
        word_index: HEADER_WORD_COUNT,
    }));
    let good = pass_with(&one_colour_target(), &[]);
    let head = good.words()[HEADER_WORD_COUNT];
    let operands = &good.words()[FIRST_TARGETS_OPERAND_INDEX..];
    let mut one_word_less = ListWriter::new();
    one_word_less.push_command(head & KIND_MASK, &operands[..operands.len() - 1]);
    assert_eq!(read_without_upload(one_word_less.finish().words()), wrong_count);
    let mut no_operands = ListWriter::new();
    no_operands.push_command(head & KIND_MASK, &[]);
    assert_eq!(read_without_upload(no_operands.finish().words()), wrong_count);
    // One slot more is claimed than there are words for.
    assert_eq!(read_targets_with_operand(1, 3), wrong_count);
}

#[test]
fn a_fixed_state_outside_metals_values_is_refused() {
    let state = PassCommand::SetFixedState(FIXED_STATE);
    let refusals = [
        ("no such cull mode", 0, 3),
        ("no such winding", 1, 2),
        ("no such fill mode", 2, 2),
        ("no such depth clip", 3, 2),
        ("a bias that is no number", 4, u64::from(f32::NAN.to_bits())),
        ("a slope scale beyond 32 bits", 5, 1 << 32),
        ("an infinite clamp", 6, u64::from(f32::INFINITY.to_bits())),
    ];
    for (what, operand_index, word) in refusals {
        assert!(
            is_a_bad_operand_of_the_command(read_with_operand(state, operand_index, word)),
            "{what}"
        );
    }
}

#[test]
fn depth_bounds_are_within_zero_to_one_and_in_order() {
    assert_eq!(DepthBounds::new(0.0, 1.0), Some(DepthBounds::OFF));
    let equal = DepthBounds::new(0.5, 0.5).expect("equal bounds are bounds");
    assert_eq!((equal.least(), equal.most()), (0.5, 0.5));
    for (what, least, most) in [
        ("a least below zero", -0.25, 0.5),
        ("a most above one", 0.5, 1.25),
        ("a least above the most", 0.75, 0.5),
        ("a least that is no number", f32::NAN, 0.5),
        ("a most that is no number", 0.5, f32::NAN),
    ] {
        assert_eq!(DepthBounds::new(least, most), None, "{what}");
    }

    let bounds = PassCommand::SetDepthBounds(DepthBounds::new(0.25, 0.75).unwrap());
    for (what, operand_index, value) in [
        ("a least above the most", 0, 0.875_f32),
        ("a most above one", 1, 1.5),
        ("a least below zero", 0, -0.5),
        ("a most that is no number", 1, f32::NAN),
    ] {
        let word = u64::from(value.to_bits());
        assert!(
            is_a_bad_operand_of_the_command(read_with_operand(bounds, operand_index, word)),
            "{what}"
        );
    }
}

#[test]
fn a_viewport_or_scissor_that_is_none_is_refused() {
    let viewport = PassCommand::SetViewport(VIEWPORT);
    for (what, operand_index, value) in [
        ("an origin that is no number", 0, f64::NAN),
        ("a negative width", 2, -1.0),
        ("an infinite height", 3, f64::INFINITY),
        ("a depth that is no number", 5, f64::NAN),
    ] {
        assert!(
            is_a_bad_operand_of_the_command(read_with_operand(viewport, operand_index, value.to_bits())),
            "{what}"
        );
    }
    let scissor = PassCommand::SetScissor(ScissorRectangle {
        origin: [0, 0],
        size: [8, 8],
    });
    for operand_index in 0..4 {
        assert!(is_a_bad_operand_of_the_command(read_with_operand(scissor, operand_index, 1 << 32)));
    }
}

#[test]
fn samples_are_counted_at_a_place_the_counts_have() {
    let counting = PassCommand::CountSamples { place: 0 };
    assert!(read_with_operand(counting, 0, 8191).is_ok());
    // The place past the last says "count nothing from here".
    assert!(read_with_operand(counting, 0, 8192).is_ok());
    for place in [8193, 1 << 32] {
        assert!(is_a_bad_operand_of_the_command(read_with_operand(counting, 0, place)), "{place}");
    }
}

#[test]
fn a_texture_of_a_stage_names_a_stage_and_a_binding_a_table_can_have() {
    let texture = PassCommand::SetStageTexture {
        stage: RenderStage::Fragment,
        binding: 0,
        texture: TextureHandle(0x70),
    };
    assert!(is_a_bad_operand_of_the_command(read_with_operand(texture, 0, 4)));
    assert!(read_with_operand(texture, 1, 127).is_ok());
    for binding in [128, 1 << 32] {
        assert!(is_a_bad_operand_of_the_command(read_with_operand(texture, 1, binding)), "{binding}");
    }
}

#[test]
fn a_vertex_buffer_takes_no_place_of_the_arguments_and_none_beyond_the_table() {
    let vertex_buffer = PassCommand::SetVertexBuffer {
        binding: 6,
        address: Address::known(GpuAddress(64)),
        stride: 12,
    };
    for binding in [0, 1, 2, 31, 1 << 32] {
        assert!(
            is_a_bad_operand_of_the_command(read_with_operand(vertex_buffer, 0, binding)),
            "{binding}"
        );
    }
    assert!(read_with_operand(vertex_buffer, 0, 3).is_ok());
    assert!(is_a_bad_operand_of_the_command(read_with_operand(vertex_buffer, 2, 1 << 32)));
}

#[test]
fn draws_outside_metals_values_are_refused() {
    let set_pipeline = PassCommand::SetPipeline(PipelineHandle(1));
    // The draw stands after the pipeline, so its words start four words after the targets'.
    let read_draw_with = |draw: PassCommand, operand_index: usize, word: u64| {
        let mut words = pass_with(&one_colour_target(), &[InPass::Pass(set_pipeline), InPass::Pass(draw)])
            .words()
            .to_vec();
        let draw_word_index = word_index_after_one_colour_target() + 2;
        words[draw_word_index + 1 + operand_index] = word;
        (read_without_upload(&words), bad_operand_at(draw_word_index))
    };
    let is_refused = |draw: PassCommand, operand_index: usize, word: u64| {
        let (result, refusal) = read_draw_with(draw, operand_index, word);
        result == Err(refusal)
    };
    let kinds = every_kind_of_pass_command();
    let [plain, indexed] = [8, 9].map(|index| kinds[index]);

    assert!(is_refused(plain, 0, 5), "no such primitive");
    assert!(is_refused(plain, 2, 1 << 32), "a vertex count beyond 32 bits");
    assert!(is_refused(indexed, 1, 2), "no such index type");
    assert!(is_refused(indexed, 2, 0x4001), "sixteen-bit indices at an odd address");
    assert!(is_refused(indexed, 3, 0), "an index buffer of no bytes");
    assert!(is_refused(indexed, 3, 7), "a length that is no multiple of an index");
    assert!(is_refused(indexed, 6, 1 << 32), "a base vertex beyond 32 bits");
}

/// Every command that names memory, with the address left open, and which of its words waits.
fn commands_with_open_addresses() -> Vec<(PassCommand, LateWords)> {
    let word = |operand_index: usize| Some(operand_word_of_the_command_after_the_pipeline(operand_index));
    let indices = IndexBuffer {
        address: Address::Late,
        byte_count: 12,
        index_type: IndexType::ThirtyTwo,
    };
    let none = LateWords::default();
    vec![
        (
            PassCommand::SetVertexBuffer {
                binding: 6,
                address: Address::Late,
                stride: 12,
            },
            LateWords {
                vertex_buffer: word(1),
                ..none
            },
        ),
        (
            PassCommand::DrawIndexed {
                primitive: PrimitiveType::Triangle,
                index_buffer: indices,
                index_count: 3,
                instance_count: 1,
                base_vertex: 0,
                first_instance: 0,
            },
            LateWords {
                index_buffer: word(2),
                ..none
            },
        ),
    ]
}

/// In a pass of one colour target and a pipeline: the word of an operand of the next command.
fn operand_word_of_the_command_after_the_pipeline(operand_index: usize) -> AddressWord {
    let set_pipeline_word_count = 2;
    let command_word_index = word_index_after_one_colour_target() + set_pipeline_word_count;
    address_word_at(command_word_index + 1 + operand_index)
}

#[test]
fn an_address_left_open_is_an_empty_word_whose_place_the_recorder_says() {
    for (command, expected_words) in commands_with_open_addresses() {
        let mut recorder = PassListRecorder::new(&one_colour_target());
        let of_the_pipeline = recorder.record(PassCommand::SetPipeline(PipelineHandle(7)));
        assert_eq!(
            of_the_pipeline,
            LateWords::default(),
            "a command that names no memory leaves nothing open"
        );
        let late_words = recorder.record(command);
        assert_eq!(late_words, expected_words, "{command:?}");
        let list = recorder.finish();
        let open: Vec<AddressWord> = [late_words.index_buffer, late_words.vertex_buffer].into_iter().flatten().collect();
        for word in &open {
            assert_eq!(list.words()[word.index_in_words()], 0, "{command:?}");
        }
        let read = read_pass_list(list.words(), 0).expect("a list with open addresses reads back");
        assert_eq!(read.commands[1], InPass::Pass(command));
    }
}

#[test]
fn a_filled_word_reads_back_as_the_address_of_its_operand() {
    let (command, _) = commands_with_open_addresses()[1];
    let mut recorder = PassListRecorder::new(&one_colour_target());
    recorder.record(PassCommand::SetPipeline(PipelineHandle(7)));
    let late_words = recorder.record(command);
    let mut list = recorder.finish();
    list.fill(late_words.index_buffer.expect("the index buffer was left open"), GpuAddress(0x4004));
    let read = read_pass_list(list.words(), 0).expect("reads back");
    let InPass::Pass(PassCommand::DrawIndexed { index_buffer: indices, .. }) = read.commands[1] else {
        panic!("not the draw: {:?}", read.commands[1]);
    };
    assert_eq!(indices.address, Address::known(GpuAddress(0x4004)));
}

#[test]
fn a_known_address_leaves_nothing_open() {
    let mut recorder = PassListRecorder::new(&one_colour_target());
    let late_words = recorder.record(PassCommand::SetVertexBuffer {
        binding: 6,
        address: Address::known(GpuAddress(64)),
        stride: 12,
    });
    assert_eq!(late_words, LateWords::default());
}

#[test]
fn a_command_with_a_wrong_count_of_words_or_of_no_known_kind_is_refused() {
    let word_index = word_index_after_one_colour_target();
    let with_command = |kind: u64, operands: &[u64]| {
        let mut writer = ListWriter::new();
        write_targets(&mut writer, &one_colour_target());
        writer.push_command(kind, operands);
        read_without_upload(writer.finish().words())
    };
    for command in every_kind_of_pass_command() {
        let recorded = pass_with(&one_colour_target(), &[InPass::Pass(command)]);
        let kind = recorded.words()[word_index] & KIND_MASK;
        assert_eq!(
            with_command(kind, &[]),
            Err(PassListError::List(ListError::WrongOperandCount { word_index })),
            "{command:?}"
        );
    }
    assert_eq!(
        with_command(99, &[]),
        Err(PassListError::List(ListError::UnknownCommand { word_index, kind: 99 }))
    );
}

#[test]
fn inside_a_pass_only_geometry_work_can_be_waited_for() {
    let barrier = |after, before| PassBarrier::new(after, before, Visibility::DeviceAndResourceAlias);
    for after in [Stages::VERTEX, Stages::OBJECT, Stages::MESH, Stages::GEOMETRY] {
        for before in [
            Stages::VERTEX,
            Stages::FRAGMENT,
            Stages::OBJECT,
            Stages::MESH,
            PassBarrier::CAN_WAIT,
        ] {
            let made = barrier(after, before).unwrap();
            assert_eq!((made.after_stages(), made.before_stages()), (after, before));
        }
    }
    let end_the_pass = Err(NoPassBarrier::EndThePassToWaitForFragmentWork);
    assert_eq!(barrier(Stages::FRAGMENT, Stages::FRAGMENT), end_the_pass);
    assert_eq!(barrier(Stages::FRAGMENT, Stages::VERTEX), end_the_pass);
    assert_eq!(barrier(Stages::VERTEX | Stages::FRAGMENT, Stages::FRAGMENT), end_the_pass);
    let not_of_a_pass = Err(NoPassBarrier::NotStagesOfAPass);
    assert_eq!(barrier(Stages::NONE, Stages::FRAGMENT), not_of_a_pass);
    assert_eq!(barrier(Stages::VERTEX, Stages::NONE), not_of_a_pass);
    assert_eq!(barrier(Stages::DISPATCH, Stages::VERTEX), not_of_a_pass);
    assert_eq!(barrier(Stages::VERTEX, Stages::FRAGMENT | Stages::BLIT), not_of_a_pass);
}

#[test]
fn the_words_of_a_barrier_metal_refuses_inside_a_pass_are_refused() {
    let barrier = PassCommand::Barrier(PassBarrier::new(Stages::VERTEX, Stages::FRAGMENT, Visibility::Device).unwrap());
    let is_refused = |operand_index, word: u64| is_a_bad_operand_of_the_command(read_with_operand(barrier, operand_index, word));
    assert!(is_refused(0, Stages::FRAGMENT.bits()), "waiting for fragment work");
    assert!(is_refused(0, 0), "waiting for nothing");
    assert!(is_refused(0, Stages::DISPATCH.bits()), "waiting for a stage of another encoder");
    assert!(is_refused(1, 0), "nothing waits");
    assert!(is_refused(1, 1 << 2), "a stage this crate does not know");
    assert!(is_refused(2, 0), "no visibility");
    assert!(is_refused(2, 2), "an alias without the device");
}

const RECTANGLES: StepKernel = StepKernel::ThreadgroupsOfRectanglesInOrder;

/// A pass with one step and the draw by its results; the two commands, and where the step's
/// command starts.
fn pass_with_a_step(reads: GpuAddress) -> (PassListRecorder, [PassCommand; 2], usize) {
    let mut recorder = PassListRecorder::new(&one_colour_target());
    recorder.record(PassCommand::SetPipeline(PipelineHandle(1)));
    let (_, parameters) = recorder.upload(RECTANGLES.parameters_byte_count()).unwrap();
    let results = recorder.upload_for_the_results_of_a_step(RECTANGLES).unwrap();
    let step = PassCommand::StepBeforeThePass {
        kernel: RECTANGLES,
        reads,
        parameters,
        results,
    };
    let draw = PassCommand::DrawMeshThreadgroupsOfAStep {
        results,
        threads_per_object_threadgroup: [3, 1, 1],
        threads_per_mesh_threadgroup: [1, 1, 1],
    };
    let step_word_index = recorder.clone().finish().words().len();
    (recorder, [step, draw], step_word_index)
}

#[test]
fn a_step_and_the_draw_by_its_results_read_back_and_leave_nothing_open() {
    let (mut recorder, [step, draw], _) = pass_with_a_step(GpuAddress(0x8000));
    assert_eq!(recorder.record(step), LateWords::default());
    assert_eq!(recorder.record(draw), LateWords::default());
    let list = recorder.finish();
    let read = read_pass_list(list.words(), list.upload_bytes().len()).unwrap();
    assert_eq!(read.commands[1..], [InPass::Pass(step), InPass::Pass(draw)]);
    let PassCommand::StepBeforeThePass { parameters, results, .. } = step else {
        unreachable!()
    };
    // The results share no stretch of the alignment with the parameters or anything after.
    assert!(results.0 as usize >= parameters.0 as usize + RECTANGLES.parameters_byte_count());
    assert_eq!(results.0 as usize % STEP_RESULTS_ALIGNMENT_BYTE_COUNT, 0);
    assert_eq!(list.upload_bytes().len(), results.0 as usize + STEP_RESULTS_ALIGNMENT_BYTE_COUNT);
    assert!(list.upload_bytes()[results.0 as usize..].iter().all(|byte| *byte == 0));
}

#[test]
fn a_step_takes_a_known_kernel_and_pieces_that_lie_in_the_upload_bytes() {
    let (recorder, [step, draw], step_word_index) = pass_with_a_step(GpuAddress(0x8000));
    let read_with = |operand_index: usize, word: u64| {
        let mut recorder = recorder.clone();
        recorder.record(step);
        recorder.record(draw);
        let list = recorder.finish();
        let mut words = list.words().to_vec();
        words[step_word_index + 1 + operand_index] = word;
        read_pass_list(&words, list.upload_bytes().len())
    };
    let bad_operand = Err(bad_operand_at(step_word_index));
    let PassCommand::StepBeforeThePass { parameters, results, .. } = step else {
        unreachable!()
    };
    let upload_byte_count = u64::from(results.0) + STEP_RESULTS_ALIGNMENT_BYTE_COUNT as u64;
    assert_eq!(read_with(0, 3), bad_operand, "no such kernel");
    assert_eq!(read_with(1, 0x8002), bad_operand, "what it reads is not placed for a record");
    assert_eq!(read_with(2, u64::from(parameters.0) + 4), bad_operand, "parameters not at a piece");
    assert_eq!(read_with(2, upload_byte_count), bad_operand, "parameters outside the upload bytes");
    assert_eq!(read_with(3, u64::from(results.0) + 16), bad_operand, "results not apart");
    assert_eq!(read_with(3, upload_byte_count), bad_operand, "results outside the upload bytes");
    assert!(
        read_with(1, 0).is_ok(),
        "a step may have no address: the native side leaves it out and counts it"
    );
}

#[test]
fn a_draw_by_results_needs_their_step_and_results_have_one_step() {
    let (recorder, [step, draw], step_word_index) = pass_with_a_step(GpuAddress(0x8000));
    let read = |commands: &[PassCommand]| {
        let mut recorder = recorder.clone();
        for command in commands {
            recorder.record(*command);
        }
        let list = recorder.finish();
        read_pass_list(list.words(), list.upload_bytes().len()).map(|_| ())
    };
    assert_eq!(read(&[step, draw]), Ok(()));
    // A draw stands behind its step.
    for without_its_step_before in [&[draw][..], &[draw, step]] {
        assert_eq!(
            read(without_its_step_before),
            Err(PassListError::NoStepForTheResults {
                word_index: step_word_index
            })
        );
    }
    let second_step_word_index = {
        let mut recorder = recorder.clone();
        recorder.record(step);
        recorder.finish().words().len()
    };
    assert_eq!(
        read(&[step, step, draw]),
        Err(PassListError::ResultsOfTwoSteps {
            word_index: second_step_word_index
        })
    );
}

/// Primitives drawn by the results of a step, plain and indexed: the same rules as for mesh
/// threadgroups, and the counts lie inside the upload bytes.
#[test]
fn primitives_by_the_results_of_a_step_read_back_and_need_their_step() {
    const COPY: StepKernel = StepKernel::BoundedCopyOfARecord;
    for index_buffer in [None, Some(SIXTEEN_BIT_INDICES)] {
        let mut recorder = PassListRecorder::new(&one_colour_target());
        recorder.record(PassCommand::SetPipeline(PipelineHandle(1)));
        let (_, parameters) = recorder.upload(COPY.parameters_byte_count()).unwrap();
        let results = recorder.upload_for_the_results_of_a_step(COPY).unwrap();
        let step = PassCommand::StepBeforeThePass {
            kernel: COPY,
            reads: GpuAddress(0x8000),
            parameters,
            results,
        };
        let draw = PassCommand::DrawOfAStep {
            primitive: PrimitiveType::Triangle,
            index_buffer,
            results,
        };
        let first_word_index = recorder.clone().finish().words().len();
        let read = |commands: &[PassCommand], upload_byte_count: Option<usize>| {
            let mut recorder = recorder.clone();
            for command in commands {
                assert_eq!(recorder.record(*command), LateWords::default());
            }
            let list = recorder.finish();
            read_pass_list(list.words(), upload_byte_count.unwrap_or(list.upload_bytes().len())).map(|list| list.commands)
        };
        assert_eq!(read(&[step, draw], None).unwrap()[1..], [InPass::Pass(step), InPass::Pass(draw)]);
        assert_eq!(
            read(&[draw, step], None),
            Err(PassListError::NoStepForTheResults {
                word_index: first_word_index
            })
        );
        // The counts of the draw end past upload bytes cut short of them.
        let counts_byte_count = if index_buffer.is_some() { 20 } else { 16 };
        assert_eq!(
            read(&[draw], Some(results.0 as usize + counts_byte_count - 1)),
            Err(bad_operand_at(first_word_index))
        );
    }
}

#[test]
fn a_draw_by_the_results_of_a_step_needs_a_pipeline() {
    let mut recorder = PassListRecorder::new(&one_colour_target());
    let (_, parameters) = recorder.upload(RECTANGLES.parameters_byte_count()).unwrap();
    let results = recorder.upload_for_the_results_of_a_step(RECTANGLES).unwrap();
    let draw_word_index = recorder.clone().finish().words().len();
    recorder.record(PassCommand::DrawMeshThreadgroupsOfAStep {
        results,
        threads_per_object_threadgroup: [1, 1, 1],
        threads_per_mesh_threadgroup: [1, 1, 1],
    });
    recorder.record(PassCommand::StepBeforeThePass {
        kernel: RECTANGLES,
        reads: GpuAddress::NONE,
        parameters,
        results,
    });
    let list = recorder.finish();
    assert_eq!(
        read_pass_list(list.words(), list.upload_bytes().len()),
        Err(PassListError::DrawWithoutPipeline {
            word_index: draw_word_index
        })
    );
}

/// The check of steps and their draws is one walk: a list of very many reads in a time that
/// grows with its length. Held against every other step for each, 20,000 would be 400 million
/// comparisons here and as many walks of the whole list in the native check.
#[test]
fn a_long_list_of_draws_by_steps_reads_in_one_walk() {
    const DRAWS: usize = 20_000;
    let (mut recorder, _, _) = pass_with_a_step(GpuAddress::NONE);
    for _ in 0..DRAWS {
        let (_, parameters) = recorder.upload(RECTANGLES.parameters_byte_count()).unwrap();
        let results = recorder.upload_for_the_results_of_a_step(RECTANGLES).unwrap();
        recorder.record(PassCommand::StepBeforeThePass {
            kernel: RECTANGLES,
            reads: GpuAddress::NONE,
            parameters,
            results,
        });
        recorder.record(PassCommand::DrawMeshThreadgroupsOfAStep {
            results,
            threads_per_object_threadgroup: [3, 1, 1],
            threads_per_mesh_threadgroup: [1, 1, 1],
        });
    }
    let list = recorder.finish();
    let started = std::time::Instant::now();
    let read = read_pass_list(list.words(), list.upload_bytes().len()).unwrap();
    assert_eq!(read.commands.len(), 1 + 2 * DRAWS);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_pass_begun_starts_as_other_targets_say_and_reads_back_so() {
    let begun = targets_of_every_sort();
    let mut recorder = PassListRecorder::new(&begun);
    let cleared_before = recorder.writer.counted.targets_cleared;
    let mut now = begun.clone();
    let colour = now.colours[1].as_mut().unwrap();
    colour.at_start = AtStart::Cleared([0.5, 0.25, 0.0, 1.0]);
    let was_cleared = matches!(begun.colours[1].unwrap().at_start, AtStart::Cleared(_));
    assert!(recorder.start_as(&begun, &now));
    assert_eq!(recorder.writer.counted.targets_cleared, cleared_before + u64::from(!was_cleared));
    let list = recorder.finish();
    assert_eq!(read_pass_list(list.words(), 0).unwrap().targets, now);

    // Targets of another count of colour slots are not written over the ones begun with.
    let mut recorder = PassListRecorder::new(&begun);
    assert!(!recorder.start_as(&begun, &one_colour_target()));
    assert_eq!(read_pass_list(recorder.finish().words(), 0).unwrap().targets, begun);
    // A pass without targets has none to write over.
    let area = AreaWithoutTargets { width: 4, height: 4, sample_count: 1 };
    assert!(!PassListRecorder::without_targets(area).start_as(&PassTargets { colours: Vec::new(), depth: None, array_length: 0 }, &one_colour_target()));
}
