//! The recorder against a host that is not there: every list is read back with the reader the
//! native side's checks are written from.
use super::*;
use crate::pass::argument_bytes::NotStaged;
use crate::pass::argument_bytes::made_up::{HEAP, HEAP_OF_SAMPLERS};
use crate::pass::bound::{BoundArgument, Parameter};
use crate::pass::bound::{
    BoundBuffer, BoundDepthTarget, BoundIndexBuffer, BoundScissor, BoundTarget, BoundVertexBuffer, BoundViewport, CountsRecord, PartRange,
    PipelineObject, ReadOnlyPlanes, ResourceObject, ViewObject, ViewOfTheHost,
};
use crate::pass::depth_stencil_states::made_up_handle_of;
use crate::pass::games_memory_for_the_gpu::{AddressesByTheLayer, BytesRead};
use crate::pass::host::MemoryUseOfStages;
use crate::pass::host::RenderPipeline;
use crate::target_textures::{AttachedTexture, NoTextureOfATarget, NoView};
use crate::translation::fixed_state::NumberNotKnown;
use crate::translation::primitives::{OwnIndexList, PrimitiveRefused};
use crate::translation::rectangles::CornersOfAnObjectThreadgroup;
use crate::translation::rectangles::FormOfTheAsk;
use crate::translation::stages_that_complete_rectangles::{
    BytesOfAnIndex, IndicesOfTheDraw, SizesOfTheStages, VertexBufferOfTheTable, table_of_vertex_buffers, told_of_the_draw,
};
use crate::translation::viewport_scissor::{TargetExtent, ViewportRefused};
use graphics_layer_metal::arguments::{AddressSource, LaidOutParameter, LaidOutStage, WordSource};
use graphics_layer_metal::list::PipelineHandle;
use graphics_layer_metal::pass_list::{PassList, read_pass_list};
use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat, TargetPixelFormat};
use graphics_layer_metal::render_pass::{
    AtEnd, AtStart, CompareFunction, CullMode, DepthClip, DepthStencilDescription, FillMode, FixedState, IndexBuffer, IndexType,
    PrimitiveType, ScissorRectangle, TextureHandle, TexturePart, Viewport, Winding,
};
use graphics_layer_metal::{Address, GpuAddress};

/// The fake host names the depth-stencil states it makes from this number on.
/// Where the fake host has the game's memory for the GPU: this much above the game's address.
const GPU_ABOVE_THE_GAME: u64 = 0x10_0000_0000;
const VERTEX_BINDING: u32 = 6;

const PRIMITIVES: PipelineObject = PipelineObject(1);
const OTHER_PRIMITIVES: PipelineObject = PipelineObject(2);
pub(super) const MESH: PipelineObject = PipelineObject(3);
const WITHOUT_ARGUMENTS: PipelineObject = PipelineObject(4);
const NOT_THE_HOSTS: PipelineObject = PipelineObject(6);
const FRAGMENT_NOT_EXPRESSIBLE: PipelineObject = PipelineObject(8);
const BINDING_TAKEN: PipelineObject = PipelineObject(9);
const MESH_WITHOUT_THREADS: PipelineObject = PipelineObject(11);
const VERTEX_STAGE_WRITES: PipelineObject = PipelineObject(12);
const COMPLETES_RECTANGLES: PipelineObject = PipelineObject(13);
const READS_NO_VERTEX_BUFFER: PipelineObject = PipelineObject(14);
const COMPLETES_AND_READS_A_VERTEX_BUFFER: PipelineObject = PipelineObject(16);
const FRAGMENT_STAGE_WRITES: PipelineObject = PipelineObject(17);
const MADE_FOR_FOUR_SAMPLES: PipelineObject = PipelineObject(18);

/// The threads the fake host's pipelines that complete rectangles were made with.
const SIZES_OF_THE_STAGES: SizesOfTheStages =
    SizesOfTheStages::of(CornersOfAnObjectThreadgroup::of_whole_rectangles(12).unwrap(), 4, 1).unwrap();

const NOT_VISIBLE: u64 = 0xdead_0000;

/// What a draw of `state` sets: its prepared states test nothing and cull nothing.
fn fixed_state_that_tests_nothing() -> FixedState {
    FixedState {
        depth_stencil: None,
        cull_mode: CullMode::None,
        front_facing: Winding::Clockwise,
        fill_mode: FillMode::Fill,
        depth_clip: DepthClip::Clip,
        depth_bias: [0.0, 0.0, 0.0],
    }
}

#[derive(Debug, Default)]
pub(super) struct FakeHost {
    gpu_tests_depth_bounds: bool,
}

/// The bytes of a stage as this host lays them out, with the heaps made up for tests: the
/// first word of what is bound at parameter 9, a word of nothing, where programs find memory
/// by its address, and the table of the fixed samplers.
fn bytes_of_a_stage(first_word: u32) -> [u8; 24] {
    use crate::pass::argument_bytes::made_up::{HEAP, TABLE_OF_FIXED_SAMPLERS};
    let mut bytes = [0; 24];
    bytes[..4].copy_from_slice(&first_word.to_le_bytes());
    bytes[8..16].copy_from_slice(&HEAP.memory_by_address.0.to_le_bytes());
    bytes[16..].copy_from_slice(&TABLE_OF_FIXED_SAMPLERS.0.to_le_bytes());
    bytes
}

/// What the host keeps with a pipeline object of the game.
impl FakeHost {
    fn render_pipeline(&self, pipeline: PipelineObject) -> Option<RenderPipeline> {
        if pipeline == NOT_THE_HOSTS {
            return None;
        }
        let completes = [COMPLETES_RECTANGLES, COMPLETES_AND_READS_A_VERTEX_BUFFER].contains(&pipeline);
        let is_mesh = completes || [MESH, MESH_WITHOUT_THREADS].contains(&pipeline);
        Some(RenderPipeline {
            handle: PipelineHandle(0x100 + pipeline.0 as u64),
            raster_sample_count: if pipeline == MADE_FOR_FOUR_SAMPLES { 4 } else { 1 },
            stages: match pipeline {
                WITHOUT_ARGUMENTS => Vec::new(),
                _ if completes => vec![RenderStage::Object, RenderStage::Mesh, RenderStage::Fragment],
                _ if is_mesh => vec![RenderStage::Mesh, RenderStage::Fragment],
                _ => vec![RenderStage::Vertex, RenderStage::Fragment],
            },
            mesh_threads: match pipeline {
                MESH => Some([[1, 1, 1], [32, 1, 1]]),
                MESH_WITHOUT_THREADS => Some([[1, 1, 1], [0, 1, 1]]),
                // Twelve corners an object threadgroup, four rectangles a mesh threadgroup.
                COMPLETES_RECTANGLES | COMPLETES_AND_READS_A_VERTEX_BUFFER => Some(SIZES_OF_THE_STAGES.threads()),
                _ => None,
            },
            vertex_buffer_bindings: match pipeline {
                // Its object stage reads slot 1 of the game through its table.
                COMPLETES_AND_READS_A_VERTEX_BUFFER => vec![None, Some(VERTEX_BINDING)],
                _ if is_mesh => Vec::new(),
                READS_NO_VERTEX_BUFFER => vec![None, None],
                BINDING_TAKEN => vec![Some(2)],
                // The pipeline reads slot 1 of the game and not slot 0.
                _ => vec![None, Some(VERTEX_BINDING)],
            },
            memory_use_before_the_fragment_stage: if pipeline == VERTEX_STAGE_WRITES {
                MemoryUseOfStages::NOT_KNOWN
            } else {
                MemoryUseOfStages::default()
            },
            memory_use_of_the_fragment_stage: if pipeline == FRAGMENT_STAGE_WRITES {
                MemoryUseOfStages::NOT_KNOWN
            } else {
                MemoryUseOfStages::default()
            },
            completes_rectangles: completes.then_some(SIZES_OF_THE_STAGES),
        })
    }

    fn layout_of_stage(&self, pipeline: PipelineObject, stage: Option<RenderStage>) -> Option<std::sync::Arc<LaidOutStage>> {
        // A block of two words, an address, the fixed samplers: 24 bytes.
        let reads_a_ray_structure = pipeline == FRAGMENT_NOT_EXPRESSIBLE && stage == Some(RenderStage::Fragment);
        let laid_out = LaidOutStage {
            parameters: vec![
                LaidOutParameter::Words(vec![WordSource::Constant { parameter: 9, word: 0 }, WordSource::Zero]),
                LaidOutParameter::Address(match reads_a_ray_structure {
                    true => AddressSource::Rays(graphics_layer_metal::arguments::RayAddress::PoolOfTriangles),
                    false => AddressSource::PageTable,
                }),
            ],
            takes_views_by_number: false,
            traces: reads_a_ray_structure,
            fixed_samplers: vec![graphics_layer_metal::arguments::FixedSampler {
                words: [0; 4],
                compares: false,
            }],
        };
        Some(std::sync::Arc::new(laid_out))
    }
}

impl PassHost for FakeHost {
    fn the_gpu_tests_depth_bounds(&self) -> bool {
        self.gpu_tests_depth_bounds
    }

    fn make_depth_stencil_state(
        &self,
        description: &graphics_layer_metal::render_pass::DepthStencilDescription,
    ) -> Result<graphics_layer_metal::render_pass::DepthStencilStateHandle, graphics_layer_metal::depth_stencil::DepthStencilStatus> {
        // Stands for a description the device makes no state of.
        if description.depth_compare == CompareFunction::NotEqual {
            return Err(graphics_layer_metal::depth_stencil::DepthStencilStatus::RefusedByTheDevice);
        }
        Ok(made_up_handle_of(description))
    }

    fn pipeline_of_the_layer(&self, pipeline: PipelineObject) -> Option<std::sync::Arc<crate::pipelines::PipelineOfTheLayer>> {
        let layout_of = |stage| self.layout_of_stage(pipeline, Some(stage));
        Some(crate::pipelines::made_up::render_pipeline_of_the_layer(
            self.render_pipeline(pipeline)?,
            layout_of,
        ))
    }
}

/// The three words of a view on `layer_count` layers from `first_layer`, at one level, of a
/// texture of 4 levels and 6 layers, as sga packs them.
fn parts(mip: u16, first_layer: u16, layer_count: u16) -> PartRange {
    PartRange([mip | first_layer << 5, 1 | layer_count << 5, 6 | 4 << 12])
}

/// The layer's texture for the colour target of the tests, and the one for their depth target.
const ATTACHED_COLOUR: TextureHandle = TextureHandle(0x500);
const ATTACHED_DEPTH: TextureHandle = TextureHandle(0x600);

const TEXTURE: TextureOfATarget = TextureOfATarget {
    extent: TargetExtent { width: 1920, height: 1080 },
    mip_count: 4,
    layer_count: 6,
    attached: Ok(AttachedTexture {
        handle: ATTACHED_COLOUR,
        pixel_format: TargetPixelFormat::Colour(ColourPixelFormat::Rgba8Unorm),
    }),
};

fn target(resource: usize, parts: PartRange) -> BoundTarget {
    BoundTarget {
        view: ViewObject(resource + 0x40),
        of_the_host: ViewOfTheHost(resource as u64 + 0x80),
        resource: ResourceObject(resource),
        parts,
    }
}

fn kept_colour() -> ColourFacts {
    ColourFacts {
        texture: TEXTURE,
        at_start: AtStart::Kept,
        at_end: AtEnd::Stored,
    }
}

fn depth_facts() -> DepthFacts {
    DepthFacts {
        texture: TextureOfATarget {
            attached: Ok(AttachedTexture {
                handle: ATTACHED_DEPTH,
                pixel_format: TargetPixelFormat::Depth(DepthPixelFormat::Depth32Float),
            }),
            ..TEXTURE
        },
        depth_at_start: AtStart::Cleared(1.0),
        depth_at_end: AtEnd::Stored,
        stencil: Some((AtStart::Kept, AtEnd::Stored)),
    }
}

fn depth_target(resource: usize, parts: PartRange) -> BoundDepthTarget {
    BoundDepthTarget {
        target: target(resource, parts),
        read_only: ReadOnlyPlanes {
            depth: false,
            stencil: false,
        },
        read_by_shaders: false,
    }
}

/// One colour target and a depth target, each the first level of the first layer.
pub(super) fn colour_and_depth() -> TargetsAsked {
    TargetsAsked {
        bound: BoundTargets {
            colours: vec![Some(target(0x500, parts(0, 0, 1)))],
            depth: Some(depth_target(0x600, parts(0, 0, 1))),
        },
        colours: vec![Some(kept_colour())],
        depth: Some(depth_facts()),
        sample_count: Some(1),
    }
}

fn one_colour(parts: PartRange) -> TargetsAsked {
    TargetsAsked {
        bound: BoundTargets {
            colours: vec![Some(target(0x500, parts))],
            depth: None,
        },
        colours: vec![Some(kept_colour())],
        depth: None,
        sample_count: Some(1),
    }
}

pub(super) fn state(pipeline: PipelineObject) -> BoundDrawState {
    BoundDrawState {
        pipeline,
        primitive: 4,
        index_buffer: Some(BoundIndexBuffer {
            buffer: BoundBuffer {
                address: 0x2000,
                byte_count: 600,
            },
            index_byte_count: 2,
        }),
        vertex_buffers: vec![
            None,
            Some(BoundVertexBuffer {
                buffer: BoundBuffer {
                    address: 0x3000,
                    byte_count: 4096,
                },
                stride: 20,
            }),
        ],
        viewport: BoundViewport([0.0, 0.0, 1920.0, 1080.0, 0.0, 1.0]),
        scissor: BoundScissor([0, 0, 1920, 1080]),
        stencil_reference: 3,
        blend_factor: [0.0, 0.25, 0.5, 1.0],
        quad_mask: u64::MAX,
        depth_bounds: None,
        shading_rate: 0,
        prepared_states: crate::translation::fixed_state::prepared_states_that_test_nothing(),
        arguments: Vec::new(),
    }
}

const INDEXED: AskedDraw = AskedDraw::Indexed {
    index_count: 36,
    instance_count: 2,
    first_index: 12,
    base_vertex: -4,
};

/// Where the layer of these tests has bytes of the game for the GPU: all but those from
/// `NOT_VISIBLE` on, which lie in no commit and no mapping.
const ABOVE_THE_GAME: AddressesByTheLayer = AddressesByTheLayer::given_by(|BytesRead { bytes, .. }| {
    (bytes.address < NOT_VISIBLE).then_some(GpuAddress(GPU_ABOVE_THE_GAME + bytes.address))
});

pub(super) const NO_LISTS: ReadBesideTheState = ReadBesideTheState {
    addresses_by_the_layer: ABOVE_THE_GAME,
    heaps_of_the_layer: crate::pass::argument_bytes::made_up::HEAPS,
    draws_one_pixel: false,
    games_index_lists: GamesIndexLists {
        quads: None,
        polygon: None,
    },
    writers_of_the_record: WritersOfTheRecord::NotKnown,
    record_as_the_game_wrote_it: None,
};

/// How long the buffer is that a record of these tests lies in.
const BUFFER_OF_RECORDS_BYTE_COUNT: u32 = 256;

/// What the caller read beside the state for `asked`: a record lies in a buffer at the
/// address its object is named with, at the offset the call named.
fn beside(asked: AskedDraw) -> ReadBesideTheState {
    let record_as_the_game_wrote_it = match asked {
        AskedDraw::VerticesInRecord(record) | AskedDraw::IndexedInRecord(record) | AskedDraw::MeshThreadgroupsInRecord(record) => {
            Some(RecordAsTheGameWroteIt {
                buffer: BoundBuffer {
                    address: record.buffer_object as u64,
                    byte_count: BUFFER_OF_RECORDS_BYTE_COUNT,
                },
                byte_offset: record.byte_offset,
            })
        }
        _ => None,
    };
    ReadBesideTheState {
        record_as_the_game_wrote_it,
        ..NO_LISTS
    }
}

/// The address of the record every step of `pass` reads.
fn records_read_by_steps(pass: &PassList) -> Vec<GpuAddress> {
    pass_commands(pass)
        .into_iter()
        .filter_map(|command| match command {
            PassCommand::StepBeforeThePass { reads, .. } => Some(reads),
            _ => None,
        })
        .collect()
}

/// Where the layer of these tests has the record at `byte_offset` of the buffer at 0x9000.
fn record_for_the_gpu(byte_offset: u64) -> GpuAddress {
    GpuAddress(GPU_ABOVE_THE_GAME + 0x9000 + byte_offset)
}

fn begin(asked: &TargetsAsked) -> RenderRun {
    RenderRun::begin(asked).expect("targets of a pass")
}

/// The pass as the native side gets it.
fn read_back(pass: &FinishedPass) -> PassList {
    read_pass_list(pass.list.words(), pass.list.upload_bytes().len()).expect("a list the native side takes")
}

/// An address as the layer of these tests gives it for memory of the game.
fn filled_with(address: u64) -> Address {
    Address::in_a_commit_buffer(GpuAddress(address)).expect("an address that is not the empty word")
}

fn pass_commands(pass: &PassList) -> Vec<PassCommand> {
    pass.commands
        .iter()
        .filter_map(|command| match command {
            InPass::Pass(command) => Some(*command),
            InPass::Render(_) => None,
        })
        .collect()
}

fn count_of(pass: &PassList, wanted: impl Fn(&InPass) -> bool) -> usize {
    pass.commands.iter().filter(|command| wanted(command)).count()
}

fn is_a_setting(command: &InPass) -> bool {
    matches!(
        command,
        InPass::Pass(
            PassCommand::SetPipeline(_)
                | PassCommand::SetFixedState(_)
                | PassCommand::SetViewport(_)
                | PassCommand::SetScissor(_)
                | PassCommand::SetStencilReference(_)
                | PassCommand::SetBlendColour(_)
                | PassCommand::SetVertexBuffer { .. }
        ) | InPass::Render(Command::SetStageArgumentAddress { .. })
    )
}

#[test]
fn a_pass_with_one_indexed_draw_reads_back_as_what_was_asked() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    assert_eq!(run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    let finished = run.finish();
    let pass = read_back(&finished);

    assert_eq!(
        pass.targets,
        graphics_layer_metal::render_pass::PassTargets {
            colours: vec![Some(graphics_layer_metal::render_pass::ColourTarget {
                part: TexturePart {
                    texture: TextureHandle(0x500),
                    mip_level: 0,
                    layer: 0,
                },
                at_start: AtStart::Kept,
                at_end: AtEnd::Stored,
            })],
            depth: Some(graphics_layer_metal::render_pass::DepthTarget {
                part: TexturePart {
                    texture: TextureHandle(0x600),
                    mip_level: 0,
                    layer: 0,
                },
                depth_at_start: AtStart::Cleared(1.0),
                depth_at_end: AtEnd::Stored,
                stencil: Some((AtStart::Kept, AtEnd::Stored)),
            }),
            array_length: 0,
        }
    );
    let argument = |stage, offset| {
        InPass::Render(Command::SetStageArgumentToUpload {
            stage,
            index: ArgumentTableIndex::ArgumentBuffer,
            offset: UploadOffset(offset),
        })
    };
    let heap = |stage, index, address| {
        InPass::Render(Command::SetStageArgumentAddress {
            stage,
            index,
            address: GpuAddress(address),
        })
    };
    let expected = vec![
        InPass::Pass(PassCommand::SetPipeline(PipelineHandle(0x101))),
        InPass::Pass(PassCommand::SetFixedState(fixed_state_that_tests_nothing())),
        InPass::Pass(PassCommand::SetViewport(Viewport {
            origin: [0.0, 0.0],
            size: [1920.0, 1080.0],
            nearest_depth: 0.0,
            farthest_depth: 1.0,
        })),
        InPass::Pass(PassCommand::SetScissor(ScissorRectangle {
            origin: [0, 0],
            size: [1920, 1080],
        })),
        InPass::Pass(PassCommand::SetStencilReference(3)),
        InPass::Pass(PassCommand::SetBlendColour([0.0, 0.25, 0.5, 1.0])),
        InPass::Pass(PassCommand::SetVertexBuffer {
            binding: VERTEX_BINDING,
            address: filled_with(GPU_ABOVE_THE_GAME + 0x3000),
            stride: 20,
        }),
        heap(RenderStage::Vertex, ArgumentTableIndex::ResourceHeap, HEAP.entries.0),
        heap(RenderStage::Vertex, ArgumentTableIndex::SamplerHeap, HEAP_OF_SAMPLERS.0),
        argument(RenderStage::Vertex, 0),
        heap(RenderStage::Fragment, ArgumentTableIndex::ResourceHeap, HEAP.entries.0),
        heap(RenderStage::Fragment, ArgumentTableIndex::SamplerHeap, HEAP_OF_SAMPLERS.0),
        argument(RenderStage::Fragment, 32),
        InPass::Pass(PassCommand::DrawIndexed {
            primitive: PrimitiveType::Triangle,
            // Twelve indices of two bytes are skipped: the buffer starts 24 bytes later and is
            // as much shorter.
            index_buffer: IndexBuffer {
                address: filled_with(GPU_ABOVE_THE_GAME + 0x2000 + 24),
                byte_count: 600 - 24,
                index_type: IndexType::Sixteen,
            },
            index_count: 36,
            instance_count: 2,
            base_vertex: -4,
            first_instance: 0,
        }),
    ];
    assert_eq!(pass.commands, expected);

    let upload = finished.list.upload_bytes();
    assert_eq!(&upload[0..24], bytes_of_a_stage(0).as_slice());
    assert_eq!(&upload[32..56], bytes_of_a_stage(0).as_slice());
    assert_eq!(
        finished.counts,
        Counts {
            draws_recorded: 1,
            ..Counts::default()
        }
    );
}

#[test]
fn a_draw_with_the_state_of_the_one_before_sets_nothing_again() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    for _ in 0..3 {
        run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    }
    let pass = read_back(&run.finish());
    // Seven settings and two heaps for each of two stages, once.
    assert_eq!(count_of(&pass, is_a_setting), 7 + 4);
    // Nor are the same argument bytes brought again, for either stage.
    assert_eq!(count_of(&pass, brings_arguments), 2);
    assert_eq!(
        count_of(&pass, |command| matches!(command, InPass::Pass(PassCommand::DrawIndexed { .. }))),
        3
    );
    assert!(matches!(
        pass.commands[pass.commands.len() - 3..],
        [
            InPass::Pass(PassCommand::DrawIndexed { .. }),
            InPass::Pass(PassCommand::DrawIndexed { .. }),
            InPass::Pass(PassCommand::DrawIndexed { .. })
        ]
    ));
}

fn brings_arguments(command: &InPass) -> bool {
    matches!(command, InPass::Render(Command::SetStageArgumentToUpload { .. }))
}

/// `state` with `word` as the constant every stage reads.
fn with_the_constant(state: BoundDrawState, word: u32) -> BoundDrawState {
    BoundDrawState {
        arguments: vec![(Parameter(9), BoundArgument::Constants(vec![word]))],
        ..state
    }
}

#[test]
fn a_draw_reads_its_own_arguments_whatever_the_draws_before_it_brought() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let words = [5, 5, 6, 5];
    for (draw, word) in words.into_iter().enumerate() {
        // Another pipeline in between changes nothing about which bytes are set.
        let pipeline = [PRIMITIVES, OTHER_PRIMITIVES][draw % 2];
        run.draw(&host, &with_the_constant(state(pipeline), word), INDEXED, &NO_LISTS).unwrap();
    }
    let finished = run.finish();
    let pass = read_back(&finished);
    assert_eq!(count_of(&pass, brings_arguments), 3 * 2);
    let mut set = [None; RenderStage::ALL.len()];
    let mut read = Vec::new();
    for command in &pass.commands {
        match command {
            InPass::Render(Command::SetStageArgumentToUpload { stage, offset, .. }) => set[*stage as usize] = Some(offset.0 as usize),
            InPass::Pass(PassCommand::DrawIndexed { .. }) => {
                read.push([RenderStage::Vertex, RenderStage::Fragment].map(|stage| {
                    let start = set[stage as usize].expect("the arguments of the stage are set");
                    finished.list.upload_bytes()[start..start + 24].to_vec()
                }));
            }
            _ => {}
        }
    }
    assert_eq!(read, words.map(|word| [(); 2].map(|()| bytes_of_a_stage(word).to_vec())));
}

const INDICES: BoundBuffer = BoundBuffer {
    address: 0x2000,
    byte_count: 600,
};
const VERTICES: BoundBuffer = BoundBuffer {
    address: 0x3000,
    byte_count: 4096,
};

#[test]
fn the_layer_writes_the_address_of_every_buffer_and_of_the_record_a_step_reads() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    run.draw(
        &host,
        &state(PRIMITIVES),
        AskedDraw::IndexedInRecord(record),
        &beside(AskedDraw::IndexedInRecord(record)),
    )
    .unwrap();
    let finished = run.finish();

    let pass = read_back(&finished);
    let mut buffers = Vec::new();
    for command in pass_commands(&pass) {
        match command {
            PassCommand::SetVertexBuffer { address, .. } => buffers.push(address),
            PassCommand::DrawIndexed { index_buffer, .. } => buffers.push(index_buffer.address),
            PassCommand::DrawOfAStep { index_buffer, .. } => buffers.extend(index_buffer.map(|indices| indices.address)),
            _ => {}
        }
    }
    // The step reads the game's record where the layer has it; the draw reads the step's copy.
    assert_eq!(records_read_by_steps(&pass), [record_for_the_gpu(16)]);
    assert_eq!(
        buffers,
        [
            // The vertex buffer once: the second draw has the same memory bound.
            filled_with(GPU_ABOVE_THE_GAME + VERTICES.address),
            // Twelve indices of two bytes are skipped.
            filled_with(GPU_ABOVE_THE_GAME + INDICES.address + 24),
            // The first index of the second draw is in its record.
            filled_with(GPU_ABOVE_THE_GAME + INDICES.address),
        ]
    );
}

#[test]
fn the_bytes_of_a_stage_hold_what_is_bound_and_where_the_layers_heaps_are() {
    let host = FakeHost::default();
    let mut bound = state(PRIMITIVES);
    bound.arguments = vec![(Parameter(9), BoundArgument::Constants(vec![0x55]))];
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &bound, INDEXED, &NO_LISTS).unwrap();
    let uploaded = run.finish().list.upload_bytes().to_vec();
    assert_eq!(&uploaded[0..24], bytes_of_a_stage(0x55).as_slice());
    assert_eq!(&uploaded[32..56], bytes_of_a_stage(0x55).as_slice());
}

#[test]
fn the_same_memory_is_the_same_vertex_buffer_wherever_it_is_for_the_gpu() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let mut other = state(PRIMITIVES);
    other.vertex_buffers[1].as_mut().unwrap().buffer.byte_count = 8192;
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    // The same address with another length is other memory of the game.
    run.draw(&host, &other, INDEXED, &NO_LISTS).unwrap();
    let finished = run.finish();
    let set = count_of(&read_back(&finished), |command| {
        matches!(command, InPass::Pass(PassCommand::SetVertexBuffer { .. }))
    });
    assert_eq!(set, 2);
}

#[test]
fn a_record_is_not_read_after_stages_of_the_pass_that_may_have_written_it() {
    let host = FakeHost::default();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let from_the_record = AskedDraw::VerticesInRecord(record);
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &state(PRIMITIVES), from_the_record, &beside(from_the_record))
        .unwrap();
    // The draw whose stages write may itself read a record: its step runs before the pass.
    run.draw(&host, &state(VERTEX_STAGE_WRITES), from_the_record, &beside(from_the_record))
        .unwrap();
    let as_it_was = run.recorder.clone().finish();
    assert_eq!(
        run.draw(&host, &state(PRIMITIVES), from_the_record, &beside(from_the_record)),
        Err(DrawRefused::RecordAfterStagesThatWrite)
    );
    assert_eq!(run.recorder.clone().finish(), as_it_was);
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    assert_eq!(run.finish().counts.draws_recorded, 3);
    // A fragment stage that writes may have written the record as well.
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &state(FRAGMENT_STAGE_WRITES), INDEXED, &NO_LISTS).unwrap();
    assert_eq!(
        run.draw(&host, &state(PRIMITIVES), from_the_record, &beside(from_the_record)),
        Err(DrawRefused::RecordAfterStagesThatWrite)
    );
    // What the caller knows of the record's writers decides: the game's tracking may have
    // the buffer in another state, or exclude every writer in a list.
    let with = |writers_of_the_record| ReadBesideTheState {
        writers_of_the_record,
        ..beside(from_the_record)
    };
    assert_eq!(
        run.draw(
            &host,
            &state(PRIMITIVES),
            from_the_record,
            &with(WritersOfTheRecord::TheBufferStandsInAnotherState)
        ),
        Err(DrawRefused::RecordAfterStagesThatWriteInAnotherState)
    );
    assert_eq!(
        run.draw(
            &host,
            &state(PRIMITIVES),
            from_the_record,
            &with(WritersOfTheRecord::NoStageOfTheList)
        ),
        Ok(Drawn::Recorded)
    );
}

#[test]
fn only_what_differs_from_the_draw_before_is_set() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    let mut other = state(PRIMITIVES);
    other.stencil_reference = 9;
    other.vertex_buffers[1].as_mut().unwrap().stride = 24;
    run.draw(&host, &other, INDEXED, &NO_LISTS).unwrap();
    let pass = read_back(&run.finish());
    let after_the_first_draw = pass
        .commands
        .iter()
        .position(|command| matches!(command, InPass::Pass(PassCommand::DrawIndexed { .. })))
        .unwrap()
        + 1;
    let settings: Vec<InPass> = pass.commands[after_the_first_draw..].iter().copied().filter(is_a_setting).collect();
    assert_eq!(
        settings,
        [
            InPass::Pass(PassCommand::SetStencilReference(9)),
            InPass::Pass(PassCommand::SetVertexBuffer {
                binding: VERTEX_BINDING,
                address: filled_with(GPU_ABOVE_THE_GAME + 0x3000),
                stride: 24,
            }),
        ]
    );
}

#[test]
fn state_changed_and_changed_back_is_set_each_time() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let mut small = state(OTHER_PRIMITIVES);
    small.viewport = BoundViewport([100.0, 100.0, 200.0, 200.0, 0.0, 1.0]);
    small.blend_factor = [1.0; 4];
    small.prepared_states.raster.front_is_counter_clockwise = 1;
    for state in [state(PRIMITIVES), small, state(PRIMITIVES)] {
        run.draw(&host, &state, INDEXED, &NO_LISTS).unwrap();
    }
    let commands = pass_commands(&read_back(&run.finish()));
    let pipelines: Vec<u64> = commands
        .iter()
        .filter_map(|command| match command {
            PassCommand::SetPipeline(handle) => Some(handle.0),
            _ => None,
        })
        .collect();
    assert_eq!(pipelines, [0x101, 0x102, 0x101]);
    let widths: Vec<f64> = commands
        .iter()
        .filter_map(|command| match command {
            PassCommand::SetViewport(viewport) => Some(viewport.size[0]),
            _ => None,
        })
        .collect();
    assert_eq!(widths, [1920.0, 200.0, 1920.0]);
    let count = |wanted: fn(&PassCommand) -> bool| commands.iter().filter(|command| wanted(command)).count();
    assert_eq!(count(|command| matches!(command, PassCommand::SetFixedState(_))), 3);
    assert_eq!(count(|command| matches!(command, PassCommand::SetBlendColour(_))), 3);
    // The scissor the game tells is kept inside the viewport, so it changed with it.
    assert_eq!(count(|command| matches!(command, PassCommand::SetScissor(_))), 3);
    // Neither the stencil reference nor the vertex buffer changed.
    assert_eq!(count(|command| matches!(command, PassCommand::SetStencilReference(_))), 1);
    assert_eq!(count(|command| matches!(command, PassCommand::SetVertexBuffer { .. })), 1);
}

#[test]
fn every_refusal_leaves_the_list_as_it_was_and_readable() {
    let with = |change: fn(&mut BoundDrawState)| {
        let mut changed = state(PRIMITIVES);
        change(&mut changed);
        changed
    };
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let rectangles = |pipeline| {
        let mut rectangles = state(pipeline);
        rectangles.primitive = 0x11;
        rectangles
    };
    let unplaced_record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 2,
    };
    let vertices = AskedDraw::Vertices {
        vertex_count: 8,
        instance_count: 1,
        first_vertex: 0,
    };
    let indexed = |index_count, first_index| AskedDraw::Indexed {
        index_count,
        instance_count: 1,
        first_index,
        base_vertex: 0,
    };
    let refused: Vec<(BoundDrawState, AskedDraw, DrawRefused)> = vec![
        (
            with(|state| state.primitive = 12),
            INDEXED,
            DrawRefused::Primitive(PrimitiveRefused::WithAdjacency { number: 12 }),
        ),
        (
            with(|state| state.primitive = 0x23),
            vertices,
            DrawRefused::Primitive(PrimitiveRefused::Patches { control_point_count: 3 }),
        ),
        (
            rectangles(PRIMITIVES),
            vertices,
            DrawRefused::Rectangles(RectanglesRefused::PipelineDoesNotCompleteThem, FormOfTheAsk::Vertices),
        ),
        (
            rectangles(READS_NO_VERTEX_BUFFER),
            AskedDraw::IndexedInRecord(record),
            DrawRefused::Rectangles(RectanglesRefused::PipelineDoesNotCompleteThem, FormOfTheAsk::IndexedInRecord),
        ),
        // 300 indices of two bytes in the list the object stage reads.
        (
            rectangles(COMPLETES_RECTANGLES),
            indexed(3, 298),
            DrawRefused::IndicesOutsideTheBuffer,
        ),
        (
            {
                let mut without_an_index_list = rectangles(COMPLETES_RECTANGLES);
                without_an_index_list.index_buffer = None;
                without_an_index_list
            },
            INDEXED,
            DrawRefused::NoIndexBuffer,
        ),
        (
            {
                let mut without_the_vertex_buffer = rectangles(COMPLETES_AND_READS_A_VERTEX_BUFFER);
                without_the_vertex_buffer.vertex_buffers.clear();
                without_the_vertex_buffer
            },
            vertices,
            DrawRefused::NoVertexBuffer { slot: 1 },
        ),
        (
            with(|state| state.viewport.0[2] = -8.0),
            INDEXED,
            DrawRefused::Viewport(ViewportRefused::NegativeSize),
        ),
        (
            with(|state| state.viewport.0[5] = f32::NAN),
            INDEXED,
            DrawRefused::Viewport(ViewportRefused::NotFinite),
        ),
        (
            state(MESH),
            AskedDraw::MeshThreadgroupsInRecord(unplaced_record),
            DrawRefused::RecordNotPlaced,
        ),
        (
            state(MESH_WITHOUT_THREADS),
            AskedDraw::MeshThreadgroupsInRecord(record),
            DrawRefused::MeshThreadsWithoutThreads,
        ),
        (
            state(PRIMITIVES),
            AskedDraw::MeshThreadgroupsInRecord(record),
            DrawRefused::NoMeshPipeline,
        ),
        (
            with(|state| state.blend_factor[1] = f32::INFINITY),
            INDEXED,
            DrawRefused::BlendFactorNotFinite,
        ),
        (state(NOT_THE_HOSTS), INDEXED, DrawRefused::NoPipeline),
        (
            with(|state| state.prepared_states.raster.depth_bias_slope_scale = f32::NAN),
            INDEXED,
            DrawRefused::FixedStateNotFinite,
        ),
        (
            state(PRIMITIVES),
            AskedDraw::MeshThreadgroups([4, 1, 1]),
            DrawRefused::NoMeshPipeline,
        ),
        (state(MESH), INDEXED, DrawRefused::MeshPipelineForPrimitives),
        (
            state(MESH_WITHOUT_THREADS),
            AskedDraw::MeshThreadgroups([4, 1, 1]),
            DrawRefused::MeshThreadsWithoutThreads,
        ),
        (with(|state| state.index_buffer = None), INDEXED, DrawRefused::NoIndexBuffer),
        (
            with(|state| state.index_buffer = None),
            AskedDraw::IndexedInRecord(record),
            DrawRefused::NoIndexBuffer,
        ),
        (
            with(|state| state.primitive = 0x13),
            vertices,
            DrawRefused::GamesIndexListNotGiven(OwnIndexList::Quads),
        ),
        (
            with(|state| state.primitive = 6),
            vertices,
            DrawRefused::GamesIndexListNotGiven(OwnIndexList::Polygon),
        ),
        (
            with(|state| state.index_buffer.as_mut().unwrap().index_byte_count = 1),
            INDEXED,
            DrawRefused::IndexByteCount(crate::translation::primitives::IndexByteCountRefused(1)),
        ),
        // 300 indices of two bytes: the last one read would be number 300.
        (state(PRIMITIVES), indexed(1, 300), DrawRefused::IndicesOutsideTheBuffer),
        (state(PRIMITIVES), indexed(301, 0), DrawRefused::IndicesOutsideTheBuffer),
        (state(PRIMITIVES), indexed(u32::MAX, u32::MAX), DrawRefused::IndicesOutsideTheBuffer),
        (
            with(|state| state.index_buffer.as_mut().unwrap().buffer.address = 0x2001),
            INDEXED,
            DrawRefused::IndexBufferNotOfWholeIndices,
        ),
        (
            with(|state| state.index_buffer.as_mut().unwrap().buffer.byte_count = 599),
            INDEXED,
            DrawRefused::IndexBufferNotOfWholeIndices,
        ),
        (
            with(|state| state.index_buffer.as_mut().unwrap().buffer.byte_count = 0),
            AskedDraw::IndexedInRecord(record),
            DrawRefused::IndexBufferNotOfWholeIndices,
        ),
        (
            with(|state| state.index_buffer.as_mut().unwrap().buffer.address = NOT_VISIBLE),
            INDEXED,
            DrawRefused::InNoMemoryTheLayerHasAnAddressFor(MemoryAskedFor::IndexBuffer),
        ),
        (
            with(|state| state.vertex_buffers[1] = None),
            INDEXED,
            DrawRefused::NoVertexBuffer { slot: 1 },
        ),
        (
            with(|state| state.vertex_buffers.clear()),
            vertices,
            DrawRefused::NoVertexBuffer { slot: 1 },
        ),
        (
            with(|state| state.vertex_buffers[1].as_mut().unwrap().buffer.address = NOT_VISIBLE),
            INDEXED,
            DrawRefused::InNoMemoryTheLayerHasAnAddressFor(MemoryAskedFor::VertexBuffer { slot: 1 }),
        ),
        (state(BINDING_TAKEN), INDEXED, DrawRefused::VertexBufferBinding { binding: 2 }),
        (
            state(PRIMITIVES),
            AskedDraw::VerticesInRecord(unplaced_record),
            DrawRefused::RecordNotPlaced,
        ),
        (
            state(PRIMITIVES),
            AskedDraw::IndexedInRecord(unplaced_record),
            DrawRefused::RecordNotPlaced,
        ),
        (
            state(FRAGMENT_NOT_EXPRESSIBLE),
            INDEXED,
            DrawRefused::NotStaged(RenderStage::Fragment, NotStaged::OfRayTracing),
        ),
    ];

    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    let as_it_was = run.recorder.clone().finish();
    for (state, asked, reason) in &refused {
        assert_eq!(run.draw(&host, state, *asked, &beside(*asked)), Err(*reason));
        let now = run.recorder.clone().finish();
        assert_eq!(now, as_it_was, "after {reason:?}");
        read_pass_list(now.words(), now.upload_bytes().len()).unwrap_or_else(|error| panic!("after {reason:?}: {error:?}"));
    }
    // A record the caller does not say the place of: no step can read it, whatever it counts.
    let mut mesh = state(MESH);
    mesh.index_buffer = None;
    mesh.vertex_buffers.clear();
    for (state, asked) in [
        (state(PRIMITIVES), AskedDraw::VerticesInRecord(record)),
        (state(PRIMITIVES), AskedDraw::IndexedInRecord(record)),
        (mesh, AskedDraw::MeshThreadgroupsInRecord(record)),
        (rectangles(COMPLETES_RECTANGLES), AskedDraw::VerticesInRecord(record)),
        (rectangles(COMPLETES_RECTANGLES), AskedDraw::IndexedInRecord(record)),
    ] {
        assert_eq!(
            run.draw(&host, &state, asked, &NO_LISTS),
            Err(DrawRefused::PlaceOfTheRecordNotKnown)
        );
        assert_eq!(
            run.recorder.clone().finish(),
            as_it_was,
            "after {asked:?} without the place of its record"
        );
    }
    // What the list had set is still what the run thinks it has set: the next draw sets nothing.
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    let finished = run.finish();
    let pass = read_back(&finished);
    assert_eq!(count_of(&pass, is_a_setting), 7 + 4);
    assert_eq!(finished.counts.draws_recorded, 2);
}

#[test]
fn a_full_list_refuses_the_draw_and_stays_a_list() {
    let host = FakeHost::default();
    // Room for the two stages of two draws (24 bytes at 0, 32, 64 and 96) and no more.
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap().with_room_for_upload_bytes(120);
    let own_arguments = |word| with_the_constant(state(PRIMITIVES), word);
    run.draw(&host, &own_arguments(1), INDEXED, &NO_LISTS).unwrap();
    run.draw(&host, &own_arguments(2), INDEXED, &NO_LISTS).unwrap();
    let as_it_was = run.recorder.clone().finish();
    assert_eq!(run.draw(&host, &own_arguments(3), INDEXED, &NO_LISTS), Err(DrawRefused::ListIsFull));
    assert_eq!(run.recorder.clone().finish(), as_it_was);
    // A draw whose pipeline reads no arguments still fits.
    assert_eq!(run.draw(&host, &state(WITHOUT_ARGUMENTS), INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    let finished = run.finish();
    assert_eq!(finished.list.upload_bytes().len(), 120);
    assert_eq!(finished.counts.draws_recorded, 3);
    read_back(&finished);
}

#[test]
fn the_second_stage_alone_can_fill_the_list() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap().with_room_for_upload_bytes(55);
    let as_it_was = run.recorder.clone().finish();
    assert_eq!(
        run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS),
        Err(DrawRefused::ListIsFull)
    );
    assert_eq!(run.recorder.clone().finish(), as_it_was);
}

#[test]
fn draws_that_draw_nothing_are_left_out_and_counted() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let as_it_was = run.recorder.clone().finish();
    let mut no_viewport = state(PRIMITIVES);
    no_viewport.viewport.0[3] = 0.0;
    let mut no_scissor = state(PRIMITIVES);
    no_scissor.scissor = BoundScissor([2000, 0, 100, 100]);
    let mut no_width = state(PRIMITIVES);
    no_width.scissor = BoundScissor([10, 10, 0, 50]);
    let mut no_size = state(OTHER_PRIMITIVES);
    no_size.scissor = BoundScissor([0, 0, 0, 0]);
    let no_instances = AskedDraw::Indexed {
        index_count: 36,
        instance_count: 0,
        first_index: 0,
        base_vertex: 0,
    };
    let no_vertices = AskedDraw::Vertices {
        vertex_count: 0,
        instance_count: 1,
        first_vertex: 0,
    };
    let left_out = |no_pixel| Ok(Drawn::LeftOut(DrawsNothing::NoPixel(no_pixel)));
    assert_eq!(run.draw(&host, &no_viewport, INDEXED, &NO_LISTS), left_out(NoPixel::EmptyViewport));
    for state in [no_scissor, no_width, no_size] {
        assert_eq!(run.draw(&host, &state, INDEXED, &NO_LISTS), left_out(NoPixel::EmptyScissor));
    }
    // A draw that asks for nothing runs no stage: it needs not even a pipeline of the host.
    assert_eq!(
        run.draw(&host, &state(NOT_THE_HOSTS), no_instances, &NO_LISTS),
        Ok(Drawn::LeftOut(DrawsNothing::NothingAsked))
    );
    for asked in [no_instances, no_vertices] {
        assert_eq!(
            run.draw(&host, &state(PRIMITIVES), asked, &NO_LISTS),
            Ok(Drawn::LeftOut(DrawsNothing::NothingAsked))
        );
    }
    assert_eq!(
        run.draw(&host, &state(MESH), AskedDraw::MeshThreadgroups([4, 0, 1]), &NO_LISTS),
        Ok(Drawn::LeftOut(DrawsNothing::NothingAsked))
    );
    assert_eq!(run.recorder.clone().finish(), as_it_was);
    assert_eq!(
        run.counts(),
        Counts {
            left_out_for_an_empty_viewport: 1,
            left_out_for_an_empty_scissor: 3,
            left_out_with_nothing_asked: 4,
            ..Counts::default()
        }
    );
    // A pass without draws is still a pass: its depth is cleared.
    let pass = read_back(&run.finish());
    assert!(pass.commands.is_empty());
    assert_eq!(pass.targets.depth.unwrap().depth_at_start, AtStart::Cleared(1.0));
}

#[test]
fn a_draw_without_a_pixel_whose_stages_may_write_is_refused_and_not_left_out() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &state(VERTEX_STAGE_WRITES), INDEXED, &NO_LISTS).unwrap();
    let as_it_was = run.recorder.clone().finish();
    let mut no_viewport = state(VERTEX_STAGE_WRITES);
    no_viewport.viewport.0[2] = 0.0;
    let mut no_scissor = state(VERTEX_STAGE_WRITES);
    no_scissor.scissor = BoundScissor([0, 0, 0, 0]);
    // Whether its stages write is the pipeline's to say: without a pipeline nothing is left out.
    let mut without_pipeline = state(NOT_THE_HOSTS);
    without_pipeline.scissor = BoundScissor([0, 0, 0, 0]);
    assert_eq!(
        run.draw(&host, &no_viewport, INDEXED, &NO_LISTS),
        Err(DrawRefused::StagesWriteAndNoPixelIsDrawn(NoPixel::EmptyViewport))
    );
    assert_eq!(
        run.draw(&host, &no_scissor, INDEXED, &NO_LISTS),
        Err(DrawRefused::StagesWriteAndNoPixelIsDrawn(NoPixel::EmptyScissor))
    );
    assert_eq!(run.draw(&host, &without_pipeline, INDEXED, &NO_LISTS), Err(DrawRefused::NoPipeline));
    assert_eq!(run.recorder.clone().finish(), as_it_was);
    // With nothing asked no stage runs, whatever the pipeline writes.
    let no_instances = AskedDraw::Indexed {
        index_count: 36,
        instance_count: 0,
        first_index: 0,
        base_vertex: 0,
    };
    assert_eq!(
        run.draw(&host, &no_scissor, no_instances, &NO_LISTS),
        Ok(Drawn::LeftOut(DrawsNothing::NothingAsked))
    );
    assert_eq!(
        run.counts(),
        Counts {
            draws_recorded: 1,
            left_out_with_nothing_asked: 1,
            ..Counts::default()
        }
    );
    read_back(&run.finish());
}

#[test]
fn state_metal_is_not_told_is_counted_by_kind_for_recorded_draws_only() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let mut rate_and_mask = state(PRIMITIVES);
    rate_and_mask.shading_rate = 5;
    rate_and_mask.quad_mask = 0;
    let mut refused = rate_and_mask.clone();
    refused.index_buffer = None;
    let mut left_out = rate_and_mask.clone();
    left_out.viewport.0[2] = 0.0;
    run.draw(&host, &rate_and_mask, INDEXED, &NO_LISTS).unwrap();
    run.draw(&host, &rate_and_mask, INDEXED, &NO_LISTS).unwrap();
    run.draw(&host, &refused, INDEXED, &NO_LISTS).unwrap_err();
    run.draw(&host, &left_out, INDEXED, &NO_LISTS).unwrap();
    assert_eq!(
        run.counts(),
        Counts {
            draws_recorded: 2,
            left_out_for_an_empty_viewport: 1,
            shading_rate_not_expressed: 2,
            quad_mask_not_expressed: 2,
            ..Counts::default()
        }
    );
}

fn depth_bounds_set(finished: &FinishedPass) -> Vec<(f32, f32)> {
    read_back(finished)
        .commands
        .iter()
        .filter_map(|command| match command {
            InPass::Pass(PassCommand::SetDepthBounds(bounds)) => Some((bounds.least(), bounds.most())),
            _ => None,
        })
        .collect()
}

#[test]
fn depth_bounds_that_cut_are_tested_by_the_list_where_the_gpu_has_the_test() {
    let host = FakeHost {
        gpu_tests_depth_bounds: true,
        ..FakeHost::default()
    };
    let with = |bounds| {
        let mut state = state(PRIMITIVES);
        state.depth_bounds = bounds;
        state
    };
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    // Bounds that cut nothing and no bounds are the test off, which a pass starts with.
    for bounds in [None, Some([-1.0, 2.0])] {
        run.draw(&host, &with(bounds), INDEXED, &NO_LISTS).unwrap();
    }
    // Told once while they stay, clamped to what Metal takes, and turned off again.
    for bounds in [Some([0.25, 0.75]), Some([0.25, 0.75]), Some([-1.0, 0.5]), None] {
        run.draw(&host, &with(bounds), INDEXED, &NO_LISTS).unwrap();
    }
    assert_eq!(
        run.counts(),
        Counts {
            draws_recorded: 6,
            depth_bounds_tested: 3,
            ..Counts::default()
        }
    );
    assert_eq!(depth_bounds_set(&run.finish()), [(0.25, 0.75), (0.0, 0.5), (0.0, 1.0)]);
}

#[test]
fn a_draw_under_depth_bounds_is_refused_where_the_gpu_has_no_test_or_the_bounds_are_none() {
    let host = FakeHost::default();
    let with = |bounds| {
        let mut state = state(PRIMITIVES);
        state.depth_bounds = Some(bounds);
        state
    };
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    // Bounds that cut nothing need no test.
    assert_eq!(run.draw(&host, &with([0.0, 1.0]), INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    assert_eq!(
        run.draw(&host, &with([0.25, 0.75]), INDEXED, &NO_LISTS),
        Err(DrawRefused::GpuTestsNoDepthBounds)
    );
    for none in [[f32::NAN, 1.0], [0.0, f32::NAN], [0.75, 0.25]] {
        assert_eq!(
            run.draw(&host, &with(none), INDEXED, &NO_LISTS),
            Err(DrawRefused::DepthBoundsThatAreNone)
        );
    }
    let finished = run.finish();
    assert_eq!(finished.counts.draws_recorded, 1);
    assert!(depth_bounds_set(&finished).is_empty());
}

#[test]
fn quads_and_polygons_are_drawn_through_the_games_lists() {
    let host = FakeHost::default();
    let lists = ReadBesideTheState {
        writers_of_the_record: WritersOfTheRecord::NotKnown,
        addresses_by_the_layer: ABOVE_THE_GAME,
        heaps_of_the_layer: crate::pass::argument_bytes::made_up::HEAPS,
        draws_one_pixel: false,
        record_as_the_game_wrote_it: None,
        games_index_lists: GamesIndexLists {
            quads: Some(BoundIndexBuffer {
                buffer: BoundBuffer {
                    address: 0x8000,
                    byte_count: 6000,
                },
                index_byte_count: 2,
            }),
            polygon: Some(BoundIndexBuffer {
                buffer: BoundBuffer {
                    address: 0xc000,
                    byte_count: 1200,
                },
                index_byte_count: 4,
            }),
        },
    };
    let vertices = |vertex_count| AskedDraw::Vertices {
        vertex_count,
        instance_count: 1,
        first_vertex: 100,
    };
    let mut quads = state(PRIMITIVES);
    quads.primitive = 0x13;
    // The game's list is not the context's index buffer, which may be missing.
    quads.index_buffer = None;
    let mut polygon = state(PRIMITIVES);
    polygon.primitive = 6;
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &quads, vertices(8), &lists).unwrap();
    run.draw(&host, &polygon, vertices(7), &lists).unwrap();
    // More vertices than the game's list has indices for.
    assert_eq!(
        run.draw(&host, &polygon, vertices(200), &lists),
        Err(DrawRefused::IndicesOutsideTheBuffer)
    );
    let draws: Vec<PassCommand> = pass_commands(&read_back(&run.finish()))
        .into_iter()
        .filter(|command| matches!(command, PassCommand::DrawIndexed { .. }))
        .collect();
    let draw = |address, byte_count, index_type, index_count| PassCommand::DrawIndexed {
        primitive: PrimitiveType::Triangle,
        index_buffer: IndexBuffer {
            address: filled_with(GPU_ABOVE_THE_GAME + address),
            byte_count,
            index_type,
        },
        index_count,
        instance_count: 1,
        base_vertex: 100,
        first_instance: 0,
    };
    assert_eq!(
        draws,
        [
            draw(0x8000, 6000, IndexType::Sixteen, 12),
            draw(0xc000, 1200, IndexType::ThirtyTwo, 15)
        ]
    );
}

#[test]
fn vertices_bounded_copies_of_records_and_mesh_threadgroups_are_drawn_as_asked() {
    let host = FakeHost::default();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let mut strip = state(PRIMITIVES);
    strip.primitive = 5;
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let vertices = AskedDraw::Vertices {
        vertex_count: 4,
        instance_count: 3,
        first_vertex: 8,
    };
    run.draw(&host, &strip, vertices, &NO_LISTS).unwrap();
    run.draw(
        &host,
        &state(PRIMITIVES),
        AskedDraw::VerticesInRecord(record),
        &beside(AskedDraw::VerticesInRecord(record)),
    )
    .unwrap();
    run.draw(
        &host,
        &state(PRIMITIVES),
        AskedDraw::IndexedInRecord(record),
        &beside(AskedDraw::IndexedInRecord(record)),
    )
    .unwrap();
    // A mesh draw reads no vertex or index buffer.
    let mut mesh = state(MESH);
    mesh.index_buffer = None;
    mesh.vertex_buffers.clear();
    run.draw(&host, &mesh, AskedDraw::MeshThreadgroups([4, 2, 1]), &NO_LISTS).unwrap();
    let finished = run.finish();
    let pass = read_back(&finished);
    let steps: Vec<(GpuAddress, Vec<u32>, UploadOffset)> = pass_commands(&pass)
        .into_iter()
        .filter_map(|command| match command {
            PassCommand::StepBeforeThePass {
                kernel: StepKernel::BoundedCopyOfARecord,
                reads,
                parameters,
                results,
            } => {
                let parameters = finished.list.upload_bytes()[parameters.0 as usize..][..12]
                    .chunks_exact(4)
                    .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
                    .collect();
                Some((reads, parameters, results))
            }
            _ => None,
        })
        .collect();
    // One step for each record: the record of a draw held against our guard, the record of
    // an indexed draw also against the 300 indices of two bytes its buffer of 600 bytes holds.
    let [
        (plain_reads, plain_bounds, plain_results),
        (indexed_reads, indexed_bounds, indexed_results),
    ] = &steps[..]
    else {
        panic!("{steps:?}")
    };
    assert_eq!([*plain_reads, *indexed_reads], [record_for_the_gpu(16); 2]);
    assert_eq!(plain_bounds, &crate::translation::record_bounds::parameters_for_a_draw());
    assert_eq!(
        indexed_bounds,
        &crate::translation::record_bounds::parameters_for_an_indexed_draw(300)
    );
    let draws: Vec<InPass> = pass.commands.iter().copied().filter(|command| !is_a_setting(command)).collect();
    let draws: Vec<InPass> = draws
        .into_iter()
        .filter(|command| {
            !matches!(
                command,
                InPass::Render(Command::SetStageArgumentToUpload { .. }) | InPass::Pass(PassCommand::StepBeforeThePass { .. })
            )
        })
        .collect();
    assert_eq!(
        draws,
        [
            InPass::Pass(PassCommand::Draw {
                primitive: PrimitiveType::TriangleStrip,
                first_vertex: 8,
                vertex_count: 4,
                instance_count: 3,
                first_instance: 0,
            }),
            InPass::Pass(PassCommand::DrawOfAStep {
                primitive: PrimitiveType::Triangle,
                index_buffer: None,
                results: *plain_results,
            }),
            InPass::Pass(PassCommand::DrawOfAStep {
                primitive: PrimitiveType::Triangle,
                // The whole buffer: the first index is in the record.
                index_buffer: Some(IndexBuffer {
                    address: filled_with(GPU_ABOVE_THE_GAME + 0x2000),
                    byte_count: 600,
                    index_type: IndexType::Sixteen,
                }),
                results: *indexed_results,
            }),
            InPass::Render(Command::DrawMeshThreadgroups {
                threadgroup_counts: [4, 2, 1],
                threads_per_object_threadgroup: [1, 1, 1],
                threads_per_mesh_threadgroup: [32, 1, 1],
            }),
        ]
    );
    // The mesh stage got its heaps; the fragment stage had them.
    let mesh_heaps = count_of(&pass, |command| {
        matches!(
            command,
            InPass::Render(Command::SetStageArgumentAddress {
                stage: RenderStage::Mesh,
                ..
            })
        )
    });
    assert_eq!(mesh_heaps, 2);
}

#[test]
fn mesh_threadgroups_are_drawn_from_a_copy_of_ours_of_the_record_where_it_lies() {
    let host = FakeHost::default();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let buffer = BoundBuffer {
        address: 0x70_0000,
        byte_count: 64,
    };
    let lies_at = |byte_offset| ReadBesideTheState {
        record_as_the_game_wrote_it: Some(RecordAsTheGameWroteIt { buffer, byte_offset }),
        ..NO_LISTS
    };
    let mut mesh = state(MESH);
    mesh.index_buffer = None;
    mesh.vertex_buffers.clear();
    let asked = AskedDraw::MeshThreadgroupsInRecord(record);
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    // A record that does not lie whole in its buffer, or not at a word, is refused.
    assert_eq!(run.draw(&host, &mesh, asked, &lies_at(56)), Err(DrawRefused::RecordNotPlaced));
    assert_eq!(run.draw(&host, &mesh, asked, &lies_at(18)), Err(DrawRefused::RecordNotPlaced));
    // The last twelve bytes of the buffer are a record.
    assert_eq!(run.draw(&host, &mesh, asked, &lies_at(52)), Ok(Drawn::Recorded));
    let finished = run.finish();

    // The step reads the game's own bytes at the layer's address.
    assert!(finished.list.words().contains(&(GPU_ABOVE_THE_GAME + buffer.address + 52)));
    let upload = finished.list.upload_bytes();
    let pass = read_back(&finished);
    let commands = pass_commands(&pass);
    let step = commands.iter().find_map(|command| match command {
        PassCommand::StepBeforeThePass {
            kernel,
            parameters,
            results,
            ..
        } => Some((*kernel, parameters.0 as usize, *results)),
        _ => None,
    });
    let (kernel, parameters_at, results) = step.expect("a step for the record");
    assert_eq!(kernel, StepKernel::BoundedCopyOfARecord);
    let parameters: Vec<u32> = upload[parameters_at..parameters_at + 12]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    assert_eq!(parameters, crate::translation::record_bounds::parameters_for_mesh_threadgroups());
    // The draw reads the step's results and never the record.
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, PassCommand::DrawMeshThreadgroupsOfAStep { results: read, .. } if *read == results))
    );
}

#[test]
fn mesh_threadgroups_in_a_record_are_not_read_after_stages_that_may_have_written_it() {
    let host = FakeHost::default();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    run.draw(&host, &state(FRAGMENT_STAGE_WRITES), INDEXED, &NO_LISTS).unwrap();
    let mut mesh = state(MESH);
    mesh.index_buffer = None;
    mesh.vertex_buffers.clear();
    assert_eq!(
        run.draw(
            &host,
            &mesh,
            AskedDraw::MeshThreadgroupsInRecord(record),
            &beside(AskedDraw::MeshThreadgroupsInRecord(record))
        ),
        Err(DrawRefused::RecordAfterStagesThatWrite)
    );
    // Counts in the call are no record.
    run.draw(&host, &mesh, AskedDraw::MeshThreadgroups([4, 1, 1]), &NO_LISTS).unwrap();
}

#[test]
fn a_view_of_one_level_and_layer_is_that_part_and_bounds_the_scissor() {
    let host = FakeHost::default();
    // Level 2 of layer 3: 480 by 270 pixels.
    let mut run = RenderRun::begin(&one_colour(parts(2, 3, 1))).unwrap();
    run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS).unwrap();
    let pass = read_back(&run.finish());
    assert_eq!(pass.targets.array_length, 0);
    assert_eq!(
        pass.targets.colours[0].unwrap().part,
        TexturePart {
            texture: TextureHandle(0x500),
            mip_level: 2,
            layer: 3,
        }
    );
    let scissors: Vec<PassCommand> = pass_commands(&pass)
        .into_iter()
        .filter(|command| matches!(command, PassCommand::SetScissor(_)))
        .collect();
    assert_eq!(
        scissors,
        [PassCommand::SetScissor(ScissorRectangle {
            origin: [0, 0],
            size: [480, 270],
        })]
    );
}

#[test]
fn the_smallest_target_bounds_the_scissor() {
    let mut asked = colour_and_depth();
    asked.depth.as_mut().unwrap().texture.extent = TargetExtent { width: 1024, height: 2048 };
    assert_eq!(begin(&asked).targets.extent, TargetExtent { width: 1024, height: 1080 });
}

#[test]
fn a_view_of_several_layers_from_the_first_is_a_layered_pass_whatever_the_program_picks() {
    let host = FakeHost::default();
    let mut asked = colour_and_depth();
    asked.bound.colours[0] = Some(target(0x500, parts(1, 0, 4)));
    asked.bound.depth = Some(depth_target(0x600, parts(1, 0, 4)));
    let mut run = RenderRun::begin(&asked).unwrap();
    // A program that names no layer draws into the first, on the console as in Metal.
    assert_eq!(run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    let pass = read_back(&run.finish());
    assert_eq!(pass.targets.array_length, 4);
    assert_eq!(pass.targets.colours[0].unwrap().part.layer, 0);
    assert_eq!(pass.targets.depth.unwrap().part.mip_level, 1);
}

#[test]
fn a_view_of_the_whole_texture_takes_its_levels_and_layers_from_the_texture() {
    let everything = PartRange([0xffff, 0xffff, 0xffff]);
    let mut asked = one_colour(everything);
    assert_eq!(
        RenderRun::begin(&asked).unwrap_err(),
        TargetsRefused::SeveralLevels(TargetSlot::Colour(0))
    );
    asked.colours[0].as_mut().unwrap().texture.mip_count = 1;
    assert_eq!(begin(&asked).targets.for_metal.array_length, 6);
    asked.colours[0].as_mut().unwrap().texture.layer_count = 1;
    assert_eq!(begin(&asked).targets.for_metal.array_length, 0);
}

#[test]
fn targets_metal_cannot_take_as_asked_begin_no_pass() {
    let refused = |asked: &TargetsAsked| RenderRun::begin(asked).unwrap_err();
    let colour = TargetSlot::Colour(0);

    let nothing = TargetsAsked {
        bound: BoundTargets {
            colours: vec![None, None],
            depth: None,
        },
        colours: vec![None, None],
        depth: None,
        sample_count: None,
    };
    assert_eq!(refused(&nothing), TargetsRefused::NoTarget);

    let mut nine = one_colour(parts(0, 0, 1));
    nine.bound.colours.resize(9, None);
    nine.colours.resize(9, None);
    assert_eq!(refused(&nine), TargetsRefused::MoreColoursThanMetalTakes { colour_slot_count: 9 });

    let mut without_facts = colour_and_depth();
    without_facts.depth = None;
    assert_eq!(refused(&without_facts), TargetsRefused::FactsDoNotFitTheTargets);
    let mut facts_too_many = one_colour(parts(0, 0, 1));
    facts_too_many.colours.push(None);
    assert_eq!(refused(&facts_too_many), TargetsRefused::FactsDoNotFitTheTargets);

    let two_levels = PartRange([0, 2 | 1 << 5, 6 | 4 << 12]);
    assert_eq!(refused(&one_colour(two_levels)), TargetsRefused::SeveralLevels(colour));
    assert_eq!(
        refused(&one_colour(parts(0, 2, 3))),
        TargetsRefused::SeveralLayersNotFromTheFirst(colour)
    );
    assert_eq!(refused(&one_colour(parts(4, 0, 1))), TargetsRefused::PartsOutsideTheTexture(colour));
    assert_eq!(refused(&one_colour(parts(0, 5, 2))), TargetsRefused::PartsOutsideTheTexture(colour));
    assert_eq!(refused(&one_colour(parts(0, 0, 0))), TargetsRefused::PartsOutsideTheTexture(colour));

    // Four layers of colour over one layer of depth.
    let mut layers_differ = colour_and_depth();
    layers_differ.bound.colours[0] = Some(target(0x500, parts(0, 0, 4)));
    assert_eq!(refused(&layers_differ), TargetsRefused::LayerCountsDiffer);

    let mut colour_no_number = one_colour(parts(0, 0, 1));
    colour_no_number.colours[0].as_mut().unwrap().at_start = AtStart::Cleared([0.0, f64::NAN, 0.0, 1.0]);
    assert_eq!(refused(&colour_no_number), TargetsRefused::ClearValue(colour));
    let mut depth_outside = colour_and_depth();
    depth_outside.depth.as_mut().unwrap().depth_at_start = AtStart::Cleared(1.5);
    assert_eq!(refused(&depth_outside), TargetsRefused::ClearValue(TargetSlot::Depth));

    let no_texture_of_the_layers = NoTextureOfATarget::NoView(NoView::NoTextureOfTheLayers);
    let mut no_texture = colour_and_depth();
    no_texture.depth.as_mut().unwrap().texture.attached = Err(no_texture_of_the_layers);
    assert_eq!(
        refused(&no_texture),
        TargetsRefused::NoTexture(TargetSlot::Depth, no_texture_of_the_layers)
    );

    let mut depth_as_colour = colour_and_depth();
    depth_as_colour.colours[0].as_mut().unwrap().texture.attached = depth_as_colour.depth.unwrap().texture.attached;
    assert_eq!(refused(&depth_as_colour), TargetsRefused::AColourTargetInADepthFormat(0));
}

#[test]
fn an_empty_colour_slot_stays_empty_before_a_target() {
    let asked = TargetsAsked {
        bound: BoundTargets {
            colours: vec![None, Some(target(0x500, parts(0, 0, 1)))],
            depth: None,
        },
        colours: vec![None, Some(kept_colour())],
        depth: None,
        sample_count: None,
    };
    let pass = read_back(&begin(&asked).finish());
    assert!(pass.targets.colours[0].is_none());
    assert!(pass.targets.colours[1].is_some());
}

#[test]
fn rectangles_are_mesh_threadgroups_of_a_pipeline_that_completes_them_and_its_stages_are_told_the_draw() {
    let host = FakeHost::default();
    let mut rectangles = state(COMPLETES_RECTANGLES);
    rectangles.primitive = 0x11;
    rectangles.index_buffer = None;
    rectangles.vertex_buffers.clear();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    // Five rectangles and a corner left over, in three instances, from the thirtieth vertex.
    let asked = AskedDraw::Vertices {
        vertex_count: 16,
        instance_count: 3,
        first_vertex: 30,
    };
    assert_eq!(run.draw(&host, &rectangles, asked, &NO_LISTS), Ok(Drawn::Recorded));
    let finished = run.finish();
    let pass = read_back(&finished);
    let told = told_beside_the_arguments(&pass);
    let [(RenderStage::Object, ArgumentTableIndex::GeometryDraw, numbers_at), object, mesh] = told[..] else {
        panic!("{told:?}")
    };
    assert_eq!(object.0, RenderStage::Object);
    assert_eq!(mesh.0, RenderStage::Mesh);
    assert_eq!((object.1, object.2), (ArgumentTableIndex::GeometryDrawInfo, mesh.2));
    assert_eq!(mesh.1, ArgumentTableIndex::GeometryDrawInfo);
    let upload = finished.list.upload_bytes();
    let numbers: Vec<u32> = upload[numbers_at..numbers_at + 20]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    // As the game counted, the first instance nothing, and a word of nothing.
    assert_eq!(numbers, [16, 3, 30, 0, 0]);
    assert_eq!(upload[object.2..object.2 + 24], told_of_the_draw(SIZES_OF_THE_STAGES, None));
    // The draw comes last: fifteen corners of whole rectangles need two threadgroups of twelve.
    assert_eq!(
        pass.commands.last(),
        Some(&InPass::Render(Command::DrawMeshThreadgroups {
            threadgroup_counts: [2, 3, 1],
            threads_per_object_threadgroup: [12, 1, 1],
            threads_per_mesh_threadgroup: [4, 1, 1],
        }))
    );
}

/// What the commands of `pass` tell stages at places beside their argument bytes.
fn told_beside_the_arguments(pass: &PassList) -> Vec<(RenderStage, ArgumentTableIndex, usize)> {
    pass.commands
        .iter()
        .filter_map(|command| match command {
            InPass::Render(Command::SetStageArgumentToUpload { stage, index, offset }) if *index != ArgumentTableIndex::ArgumentBuffer => {
                Some((*stage, *index, offset.0 as usize))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn rectangles_by_indices_tell_the_stages_the_numbers_of_the_draw_and_where_the_index_list_starts() {
    let host = FakeHost::default();
    let mut rectangles = state(COMPLETES_RECTANGLES);
    rectangles.primitive = 0x11;
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    assert_eq!(run.draw(&host, &rectangles, INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    let finished = run.finish();
    let pass = read_back(&finished);
    let told = told_beside_the_arguments(&pass);
    let [
        (RenderStage::Object, ArgumentTableIndex::GeometryDraw, numbers_at),
        (RenderStage::Object, ArgumentTableIndex::GeometryDrawInfo, told_at),
        (RenderStage::Mesh, ArgumentTableIndex::GeometryDrawInfo, _),
    ] = told[..]
    else {
        panic!("{told:?}")
    };
    let upload = finished.list.upload_bytes();
    let numbers: Vec<u32> = upload[numbers_at..numbers_at + 20]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    assert_eq!(numbers, [36, 2, 12, (-4i32).cast_unsigned(), 0]);
    // The whole list, from its start: the first index of the draw is among the numbers.
    let indices = IndicesOfTheDraw {
        bytes_of_an_index: BytesOfAnIndex::Two,
        gpu_address: GPU_ABOVE_THE_GAME + 0x2000,
    };
    assert_eq!(upload[told_at..told_at + 24], told_of_the_draw(SIZES_OF_THE_STAGES, Some(indices)));
    assert_eq!(
        pass.commands.last(),
        Some(&InPass::Render(Command::DrawMeshThreadgroups {
            threadgroup_counts: [3, 2, 1],
            threads_per_object_threadgroup: [12, 1, 1],
            threads_per_mesh_threadgroup: [4, 1, 1],
        }))
    );
}

#[test]
fn a_vertex_program_that_reads_vertex_buffers_is_told_in_its_object_stage_where_they_lie() {
    let host = FakeHost::default();
    let mut rectangles = state(COMPLETES_AND_READS_A_VERTEX_BUFFER);
    rectangles.primitive = 0x11;
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let asked = AskedDraw::Vertices {
        vertex_count: 3,
        instance_count: 1,
        first_vertex: 0,
    };
    assert_eq!(run.draw(&host, &rectangles, asked, &NO_LISTS), Ok(Drawn::Recorded));
    let finished = run.finish();
    let pass = read_back(&finished);
    let told = told_beside_the_arguments(&pass);
    let Some(&(RenderStage::Object, ArgumentTableIndex::GeometryVertexBuffers, table_at)) = told.last() else {
        panic!("{told:?}")
    };
    assert_eq!(
        told.iter()
            .filter(|told| told.1 == ArgumentTableIndex::GeometryVertexBuffers)
            .count(),
        1
    );
    let read = VertexBufferOfTheTable {
        gpu_address: GPU_ABOVE_THE_GAME + 0x3000,
        byte_count: 4096,
        stride: 20,
    };
    let table = table_of_vertex_buffers(&[None, Some(read)]).unwrap();
    assert_eq!(finished.list.upload_bytes()[table_at..table_at + table.len()], table);
    // Metal's own fetch of vertices is told nothing: the pipeline has no vertex stage.
    assert_eq!(
        count_of(&pass, |command| matches!(
            command,
            InPass::Pass(PassCommand::SetVertexBuffer { .. })
        )),
        0
    );
}

#[test]
fn rectangles_counted_in_a_record_are_drawn_by_a_step_that_reads_the_bounded_record() {
    let host = FakeHost::default();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let mut rectangles = state(COMPLETES_RECTANGLES);
    rectangles.primitive = 0x11;
    rectangles.index_buffer = None;
    rectangles.vertex_buffers.clear();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    for _ in 0..2 {
        assert_eq!(
            run.draw(
                &host,
                &rectangles,
                AskedDraw::VerticesInRecord(record),
                &beside(AskedDraw::VerticesInRecord(record))
            ),
            Ok(Drawn::Recorded)
        );
    }
    let finished = run.finish();

    let upload = finished.list.upload_bytes();
    let pass = read_back(&finished);
    let steps: Vec<_> = pass_commands(&pass)
        .into_iter()
        .filter_map(|command| match command {
            PassCommand::StepBeforeThePass {
                kernel,
                reads,
                parameters,
                results,
            } => Some((kernel, reads, parameters.0 as usize, results)),
            _ => None,
        })
        .collect();
    assert_eq!(steps.len(), 2);
    assert_ne!(steps[0].3, steps[1].3, "each draw has results of its own");
    for (kernel, reads, parameters_at, results) in steps {
        assert_eq!(kernel, StepKernel::ThreadgroupsOfRectanglesInOrder);
        assert_eq!(reads, record_for_the_gpu(16));
        let parameters: Vec<u32> = upload[parameters_at..parameters_at + 12]
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect();
        // Twelve corners an object threadgroup, and the guard on the threadgroups of the draw.
        assert_eq!(parameters, [12, 1_048_575, 1_048_575]);
        // The object stage reads the numbers of the draw where the step writes them.
        let numbers_at = UploadOffset(results.0 + StepKernel::NUMBERS_OF_THE_DRAW_IN_RESULTS);
        let told_the_numbers = InPass::Render(Command::SetStageArgumentToUpload {
            stage: RenderStage::Object,
            index: ArgumentTableIndex::GeometryDraw,
            offset: numbers_at,
        });
        let draw = InPass::Pass(PassCommand::DrawMeshThreadgroupsOfAStep {
            results,
            threads_per_object_threadgroup: [12, 1, 1],
            threads_per_mesh_threadgroup: [4, 1, 1],
        });
        let place_of = |wanted: &InPass| pass.commands.iter().position(|command| command == wanted);
        assert!(place_of(&told_the_numbers).unwrap() < place_of(&draw).unwrap());
    }
    // What the pipeline tells its stages of a draw is told as for corners counted in the call.
    let told_of_a_draw = count_of(&pass, |command| {
        matches!(
            command,
            InPass::Render(Command::SetStageArgumentToUpload {
                index: ArgumentTableIndex::GeometryDrawInfo,
                ..
            })
        )
    });
    assert_eq!(told_of_a_draw, 4);
}

#[test]
fn indices_of_corners_counted_in_a_record_are_drawn_by_the_step_that_holds_them_against_the_index_list() {
    let host = FakeHost::default();
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let mut rectangles = state(COMPLETES_RECTANGLES);
    rectangles.primitive = 0x11;
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    assert_eq!(
        run.draw(
            &host,
            &rectangles,
            AskedDraw::IndexedInRecord(record),
            &beside(AskedDraw::IndexedInRecord(record))
        ),
        Ok(Drawn::Recorded)
    );
    let finished = run.finish();
    let pass = read_back(&finished);
    assert_eq!(records_read_by_steps(&pass), [record_for_the_gpu(16)]);
    let steps: Vec<_> = pass_commands(&pass)
        .into_iter()
        .filter_map(|command| match command {
            PassCommand::StepBeforeThePass { kernel, parameters, .. } => Some((kernel, parameters.0 as usize)),
            _ => None,
        })
        .collect();
    let [(StepKernel::ThreadgroupsOfRectanglesByIndices, parameters_at)] = steps[..] else {
        panic!("{steps:?}")
    };
    let parameters: Vec<u32> = finished.list.upload_bytes()[parameters_at..parameters_at + 16]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    // Twelve corners an object threadgroup, the guard on the threadgroups, 300 indices held.
    assert_eq!(parameters, [12, 1_048_575, 1_048_575, 300]);
}

#[test]
fn rectangles_in_a_record_follow_the_rules_of_every_record() {
    let host = FakeHost::default();
    let mut rectangles = state(COMPLETES_RECTANGLES);
    rectangles.primitive = 0x11;
    let unplaced_record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 2,
    };
    let record = CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 16,
    };
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    assert_eq!(
        run.draw(
            &host,
            &rectangles,
            AskedDraw::VerticesInRecord(unplaced_record),
            &beside(AskedDraw::VerticesInRecord(unplaced_record))
        ),
        Err(DrawRefused::RecordNotPlaced)
    );
    run.draw(&host, &state(FRAGMENT_STAGE_WRITES), INDEXED, &NO_LISTS).unwrap();
    assert_eq!(
        run.draw(
            &host,
            &rectangles,
            AskedDraw::VerticesInRecord(record),
            &beside(AskedDraw::VerticesInRecord(record))
        ),
        Err(DrawRefused::RecordAfterStagesThatWrite)
    );
}

#[test]
fn rectangles_of_fewer_than_three_corners_are_left_out_whatever_the_pipeline() {
    let host = FakeHost::default();
    let mut rectangles = state(NOT_THE_HOSTS);
    rectangles.primitive = 0x11;
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    let asked = AskedDraw::Vertices {
        vertex_count: 2,
        instance_count: 1,
        first_vertex: 0,
    };
    assert_eq!(
        run.draw(&host, &rectangles, asked, &NO_LISTS),
        Ok(Drawn::LeftOut(DrawsNothing::NothingAsked))
    );
}

/// A draw whose prepared states test the depth with the game's compare `compare` and write it.
fn state_that_tests_depth(compare: u8) -> BoundDrawState {
    let mut state = state(PRIMITIVES);
    state.prepared_states.depth_stencil.depth_test = 1;
    state.prepared_states.depth_stencil.depth_write = 1;
    state.prepared_states.depth_stencil.depth_compare = compare;
    state
}

fn fixed_states_set(finished: &FinishedPass) -> Vec<FixedState> {
    read_back(finished)
        .commands
        .iter()
        .filter_map(|command| match command {
            InPass::Pass(PassCommand::SetFixedState(fixed_state)) => Some(*fixed_state),
            _ => None,
        })
        .collect()
}

#[test]
fn the_layers_fixed_state_is_told_from_the_games_prepared_states_and_carries_its_description() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    // The game's 4 is less or equal, its 2 less.
    for compare in [4, 2] {
        assert_eq!(
            run.draw(&host, &state_that_tests_depth(compare), INDEXED, &NO_LISTS),
            Ok(Drawn::Recorded)
        );
    }
    // A draw that tests nothing sets no state.
    assert_eq!(run.draw(&host, &state(PRIMITIVES), INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    let set = fixed_states_set(&run.finish());
    let described = |depth_compare| DepthStencilDescription {
        depth_compare,
        depth_write: true,
        front: None,
        back: None,
    };
    assert_eq!(
        set.iter().map(|fixed_state| fixed_state.depth_stencil).collect::<Vec<_>>(),
        [
            Some(made_up_handle_of(&described(CompareFunction::LessEqual))),
            Some(made_up_handle_of(&described(CompareFunction::Less))),
            None
        ]
    );
    // Nothing of what the host made its pipeline with is in the list (its fake culls the back).
    assert!(set.iter().all(|fixed_state| fixed_state.cull_mode == CullMode::None));
}

#[test]
fn a_pass_without_a_depth_target_tests_no_depth_whatever_the_prepared_state_says() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&one_colour(parts(0, 0, 1))).unwrap();
    assert_eq!(run.draw(&host, &state_that_tests_depth(4), INDEXED, &NO_LISTS), Ok(Drawn::Recorded));
    assert_eq!(fixed_states_set(&run.finish())[0].depth_stencil, None);
}

#[test]
fn a_description_no_state_is_made_of_refuses_every_draw_that_has_it() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    for _ in 0..2 {
        assert_eq!(
            run.draw(&host, &state_that_tests_depth(6), INDEXED, &NO_LISTS),
            Err(DrawRefused::NoDepthStencilState(
                graphics_layer_metal::depth_stencil::DepthStencilStatus::RefusedByTheDevice
            ))
        );
    }
    assert!(fixed_states_set(&run.finish()).is_empty());
}

#[test]
fn a_fixed_state_the_layer_cannot_tell_refuses_the_draw_and_leaves_the_list_as_it_was() {
    let host = FakeHost::default();
    let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
    assert_eq!(
        run.draw(&host, &state_that_tests_depth(9), INDEXED, &NO_LISTS),
        Err(DrawRefused::PreparedState(NumberNotKnown::Compare(9)))
    );
    let mut biased = state(PRIMITIVES);
    biased.prepared_states.raster.depth_bias = 1;
    assert_eq!(
        run.draw(&host, &biased, INDEXED, &NO_LISTS),
        Err(DrawRefused::ConstantDepthBiasNotProved)
    );
    assert!(read_back(&run.finish()).commands.is_empty());
}

/// A pass of a context with no target bound: its list says the area in place of targets, a
/// scissor is kept inside the area as inside targets, and a later draw is refused only where
/// its viewport ends beyond the area or its pipeline was made for other samples.
#[test]
fn a_pass_without_targets_is_recorded_over_the_area_of_its_first_viewport() {
    let host = FakeHost::default();
    let first = state(FRAGMENT_STAGE_WRITES);
    let area = area_without_targets(first.viewport, 1).unwrap();
    assert_eq!(
        area,
        AreaWithoutTargets {
            width: 1920,
            height: 1080,
            sample_count: 1,
        }
    );
    let mut run = RenderRun::begin_without_targets(area);
    assert_eq!(run.area_without_targets(), Some(area));
    assert!(run.bound_targets().colours.is_empty() && run.bound_targets().depth.is_none());
    assert_eq!(run.draw(&host, &first, INDEXED, &NO_LISTS), Ok(Drawn::Recorded));

    let mut smaller = state(FRAGMENT_STAGE_WRITES);
    smaller.viewport = BoundViewport([8.0, 8.0, 100.0, 50.0, 0.0, 1.0]);
    smaller.scissor = BoundScissor([10, 10, 50, 20]);
    assert_eq!(run.draw(&host, &smaller, INDEXED, &NO_LISTS), Ok(Drawn::Recorded));

    let mut beyond = state(FRAGMENT_STAGE_WRITES);
    beyond.viewport.0[2] = 1920.5;
    assert_eq!(
        run.draw(&host, &beyond, INDEXED, &NO_LISTS),
        Err(DrawRefused::ViewportBeyondTheAreaWithoutTargets)
    );
    assert_eq!(
        run.draw(&host, &state(MADE_FOR_FOUR_SAMPLES), INDEXED, &NO_LISTS),
        Err(DrawRefused::SamplesNotThoseOfThePassWithoutTargets)
    );

    let pass = read_back(&run.finish());
    assert_eq!(pass.area_without_targets, Some(area));
    assert!(pass.targets.colours.is_empty() && pass.targets.depth.is_none());
    assert_eq!(
        count_of(&pass, |command| matches!(command, InPass::Pass(PassCommand::DrawIndexed { .. }))),
        2
    );
}

#[test]
fn a_first_viewport_names_the_area_or_says_why_it_names_none() {
    let area = |viewport: [f32; 6]| area_without_targets(BoundViewport(viewport), 1).map(|area| [area.width, area.height]);
    assert_eq!(area([0.0, 0.0, 1280.0, 720.0, 0.0, 1.0]), Ok([1280, 720]));
    // The far corner counts, rounded up to a whole pixel.
    assert_eq!(area([-4.0, 2.0, 20.5, 6.0, 0.0, 0.0]), Ok([17, 8]));
    assert_eq!(area([0.0, 0.0, 16384.0, 1.0, 0.0, 1.0]), Ok([16384, 1]));
    assert_eq!(
        area([0.0, 0.0, 16384.5, 1.0, 0.0, 1.0]),
        Err(NoAreaWithoutTargets::SideBeyondTheMost)
    );
    assert_eq!(area([0.0, 0.0, 0.0, 8.0, 0.0, 1.0]), Err(NoAreaWithoutTargets::NoPixel));
    assert_eq!(area([-8.0, 0.0, 8.0, 8.0, 0.0, 1.0]), Err(NoAreaWithoutTargets::NoPixel));
    assert_eq!(
        area([0.0, 0.0, f32::NAN, 8.0, 0.0, 1.0]),
        Err(NoAreaWithoutTargets::ViewportNotFinite)
    );
    assert_eq!(
        area([0.0, 0.0, f32::INFINITY, 8.0, 0.0, 1.0]),
        Err(NoAreaWithoutTargets::ViewportNotFinite)
    );
    assert_eq!(
        area_without_targets(BoundViewport([0.0, 0.0, 8.0, 8.0, 0.0, 1.0]), 4),
        Err(NoAreaWithoutTargets::SeveralSamples)
    );
}
