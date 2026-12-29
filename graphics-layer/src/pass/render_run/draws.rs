//! One draw of the game resolved into what its list will say, before any of it is recorded:
//! every refusal a draw can meet short of its argument bytes is met here.
//!
//! The checks marked "the reader" are the rules `graphics_layer_metal::pass_words` reads a list by: a
//! command that broke one would make the whole list unreadable for the native side.
//!
//! Buffers of the game (indices, vertices, the record a step of ours reads) get the layer's
//! own address here (`crate::pass::games_memory_for_the_gpu`), or the draw is refused. No
//! draw reads a record of the game itself: a step of the list reads it and the draw reads
//! what the step wrote.
use super::memory_of_a_draw::{Keeper, bound_indices};
use super::primitives_and_meshes::{mesh_draw, primitives_draw};
use super::rectangles_drawn::rectangles_draw;
use super::targets::{TargetsOfThePass, reaches_beyond};
use crate::pass::argument_bytes::{HeapsOfTheLayer, NotStaged};
use crate::pass::bound::{AskedDraw, BoundBuffer, BoundDrawState, BoundIndexBuffer};
use crate::pass::depth_stencil_states::depth_stencil_state;
use crate::pass::games_memory_for_the_gpu::AddressesByTheLayer;
use crate::pass::host::BytesOfTheGame;
use crate::pass::host::{PassHost, RenderPipeline};
use crate::translation::fixed_state::{NumberNotKnown, PlanesOfTheDepthTarget, fixed_state_told};
use crate::translation::primitives::{DrawTranslated, IndexByteCountRefused, Indices, OwnIndexList, PrimitiveRefused, draw_translated};
use crate::translation::rectangles::FormOfTheAsk;
use crate::translation::viewport_scissor::{ScissorTranslated, ViewportRefused, ViewportTranslated, scissor, viewport};
use graphics_layer_metal::arguments::ArgumentTableIndex;
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pass_list::InPass;
use graphics_layer_metal::render_pass::{
    DepthStencilDescription, FixedState, IndexBuffer, MOST_ARGUMENT_TABLE_BUFFER_BINDINGS, PrimitiveType, ScissorRectangle, StepKernel,
    Viewport,
};
use graphics_layer_metal::{Address, GpuAddress};

/// The index lists the game keeps for drawing quads and polygons as triangles. The game's draw
/// function binds one in place of the context's index buffer for the one draw; whoever calls
/// the recorder reads them where that function does and gives them here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GamesIndexLists {
    pub quads: Option<BoundIndexBuffer>,
    pub polygon: Option<BoundIndexBuffer>,
}

/// What is known of who writes the buffer the record of a draw stands in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WritersOfTheRecord {
    #[default]
    NotKnown,
    /// No draw of a list of the layer writes it: the game orders every write to it against
    /// the reading of the record by a barrier, and a barrier ends a list.
    NoStageOfTheList,
    /// The game's own tracking has the buffer in a state that is not the one for records.
    TheBufferStandsInAnotherState,
}

/// What the caller of the recorder read for one draw beside the state bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadBesideTheState {
    pub games_index_lists: GamesIndexLists,
    pub writers_of_the_record: WritersOfTheRecord,
    /// Where the record of the draw lies, for the step of the list that reads it. Nothing
    /// for a draw without a record; a draw with one is refused without it.
    pub record_as_the_game_wrote_it: Option<RecordAsTheGameWroteIt>,
    /// Where the layer has memory of the game for the GPU itself.
    pub addresses_by_the_layer: AddressesByTheLayer,
    /// The heaps of the layer its lists read.
    pub heaps_of_the_layer: HeapsOfTheLayer,
    /// The first pixel of its scissor alone is drawn, to learn what its geometry costs
    /// (`crate::frame_book::trial`).
    pub draws_one_pixel: bool,
}

/// A record of counts in the game's memory: `byte_offset` into `buffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordAsTheGameWroteIt {
    pub buffer: BoundBuffer,
    pub byte_offset: u64,
}

/// Why no pixel of a draw can be drawn, whatever its stages do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoPixel {
    EmptyViewport,
    /// No pixel of the targets is inside the scissor.
    EmptyScissor,
}

/// Why a draw does nothing and is left out of the list.
///
/// A draw without a pixel still runs its vertex, object and mesh stages in the game, and
/// those may write to buffers and textures. It is left out only when the host's pipeline is
/// known to write nothing before its fragment stage. Otherwise it is refused
/// (`DrawRefused::StagesWriteAndNoPixelIsDrawn`): it would have to be recorded with a scissor
/// that covers no pixel, and nothing in Metal's headers says that a scissor without a width
/// or a height is accepted (they say only that it lies inside the targets), nor that an
/// empty viewport is. Until that is tried on the GPU no such command is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawsNothing {
    NoPixel(NoPixel),
    /// No vertex, index, instance or threadgroup is asked for: no stage runs at all.
    NothingAsked,
}

/// What memory of the game's a draw asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MemoryAskedFor {
    IndexBuffer,
    VertexBuffer { slot: usize },
    Record,
}

/// Why rectangles are not recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RectanglesRefused {
    /// The pipeline makes no fourth corner.
    PipelineDoesNotCompleteThem,
    /// The vertex program reads a vertex buffer slot the table of the object stage has no
    /// place for.
    VertexBufferSlotBeyondTheTable,
}

/// Bytes of the layer's own that stages of a draw read at one place of their argument tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldToStages {
    pub stages: &'static [RenderStage],
    pub index: ArgumentTableIndex,
    pub bytes: Vec<u8>,
}

/// Why a draw is not recorded. The list is as it was before the draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawRefused {
    /// The bytes the draw reads lie whole in no memory the layer has an address for: no
    /// commit with a buffer of the layer's, no mapping it has heard of.
    InNoMemoryTheLayerHasAnAddressFor(MemoryAskedFor),
    Primitive(PrimitiveRefused),
    /// Rectangles, with the form they were asked in.
    Rectangles(RectanglesRefused, FormOfTheAsk),
    Viewport(ViewportRefused),
    IndexByteCount(IndexByteCountRefused),
    /// No pixel of the draw can be drawn, and its stages before the fragment stage write, or
    /// may: the draw can neither be left out nor, as far as is known, be told to Metal.
    StagesWriteAndNoPixelIsDrawn(NoPixel),
    /// In a pass without targets: the pipeline was made with another sample count than the
    /// area of the pass has, which is that of the first draw's pipeline.
    SamplesNotThoseOfThePassWithoutTargets,
    /// In a pass without targets: the viewport ends beyond the area, which ends where the
    /// first draw's viewport does.
    ViewportBeyondTheAreaWithoutTargets,
    /// The reader takes numbers only.
    BlendFactorNotFinite,
    /// The game's pipeline object holds no pipeline of the layer for what the pass attaches
    /// (`crate::pipelines::NoPipeline`): not made yet, or refused.
    NoPipeline,
    /// The reader takes numbers only for the depth bias.
    FixedStateNotFinite,
    /// No depth-stencil state was made of what the game's prepared state says: the device
    /// refused the description, or the library gave no answer.
    NoDepthStencilState(graphics_layer_metal::depth_stencil::DepthStencilStatus),
    /// A number of the game's prepared states has no meaning known to the translation.
    PreparedState(NumberNotKnown),
    /// The game's raster state has a constant depth bias. Its unit is the smallest step the
    /// depth target can tell apart, which is the format's to say, and no draw seen had one
    /// to compare with: not told until one is.
    ConstantDepthBiasNotProved,
    /// The depth bounds the game tests are no numbers, or the least lies above the most.
    DepthBoundsThatAreNone,
    /// The game tests depth bounds that cut, and the GPU has no such test
    /// (`PassHost::the_gpu_tests_depth_bounds`).
    GpuTestsNoDepthBounds,
    /// A mesh draw with a pipeline that has no mesh stage.
    NoMeshPipeline,
    /// Vertices or indices with a mesh pipeline.
    MeshPipelineForPrimitives,
    /// The reader takes no threadgroup without threads.
    MeshThreadsWithoutThreads,
    NoIndexBuffer,
    GamesIndexListNotGiven(OwnIndexList),
    /// The draw asks for indices past the end of the buffer.
    IndicesOutsideTheBuffer,
    /// Metal takes an index buffer only at an address and with a byte count that are multiples
    /// of an index, neither zero. The address is judged by the game's: the host places memory
    /// by pages.
    IndexBufferNotOfWholeIndices,
    NoVertexBuffer {
        slot: usize,
    },
    /// The reader takes a vertex buffer only at a binding the argument table has free.
    VertexBufferBinding {
        binding: u32,
    },
    /// A step reads a record only at an address that is a multiple of four and whole inside
    /// its buffer; this one starts elsewhere or ends past it.
    RecordNotPlaced,
    /// The counts are in a record and the caller did not say where the record lies, so no
    /// step can read it.
    PlaceOfTheRecordNotKnown,
    /// A draw from a record, after a draw of the pass whose stages write or may write. The
    /// steps of a list run in front of its pass, so the list must not read a record it may
    /// have written, and of this record's writers nothing is known.
    RecordAfterStagesThatWrite,
    /// The same, and the game's own tracking has the record's buffer in a state that is not
    /// the one for records.
    RecordAfterStagesThatWriteInAnotherState,
    /// A stage of the draw's pipeline reads something the layer cannot give it.
    NotStaged(RenderStage, NotStaged),
    /// The list's upload bytes cannot take the argument bytes of this draw as well.
    ListIsFull,
}

/// A vertex buffer as its command says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexBufferToSet {
    pub binding: u32,
    pub buffer: BoundBuffer,
    pub address: Address,
    pub stride: u32,
}

/// A draw with everything it needs set, short of its argument bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedDraw {
    pub fixed_state: FixedState,
    pub viewport: Viewport,
    pub scissor: ScissorRectangle,
    pub stencil_reference: u32,
    pub blend_colour: [f32; 4],
    pub vertex_buffers: Vec<VertexBufferToSet>,
    /// Set after the arguments of the stages and before the draw.
    pub told_to_stages: Vec<ToldToStages>,
    pub draw: DrawOfTheList,
}

/// What the list says for the draw itself.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawOfTheList {
    Command(InPass),
    /// A draw by counts that a step before the pass makes of the draw's record.
    ByAStep(StepOfTheDraw),
}

/// A step before the pass and the draw by its results.
#[derive(Clone, Debug, PartialEq)]
pub struct StepOfTheDraw {
    pub kernel: StepKernel,
    /// The layer's own address of the record the step reads.
    pub reads: GpuAddress,
    pub parameters: Vec<u8>,
    /// The stages that read, at `ArgumentTableIndex::GeometryDraw`, the numbers of the draw
    /// the step writes into its results.
    pub numbers_told_to: &'static [RenderStage],
    pub draws: DrawnByTheResults,
}

/// What reads its counts at the start of the results of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawnByTheResults {
    MeshThreadgroups {
        threads_per_object_threadgroup: [u32; 3],
        threads_per_mesh_threadgroup: [u32; 3],
    },
    /// With an index buffer an indexed draw.
    Primitives {
        primitive: PrimitiveType,
        index_buffer: Option<IndexBuffer>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    Draw(Box<ResolvedDraw>),
    Nothing(DrawsNothing),
}

fn nothing_is_asked(asked: AskedDraw) -> bool {
    match asked {
        AskedDraw::Vertices {
            vertex_count,
            instance_count,
            ..
        } => vertex_count == 0 || instance_count == 0,
        AskedDraw::Indexed {
            index_count,
            instance_count,
            ..
        } => index_count == 0 || instance_count == 0,
        AskedDraw::MeshThreadgroups(counts) => counts.contains(&0),
        AskedDraw::VerticesInRecord(_) | AskedDraw::IndexedInRecord(_) | AskedDraw::MeshThreadgroupsInRecord(_) => false,
    }
}
fn vertex_buffers(keeper: &Keeper, pipeline: &RenderPipeline, state: &BoundDrawState) -> Result<Vec<VertexBufferToSet>, DrawRefused> {
    let mut to_set = Vec::new();
    for (slot, binding) in pipeline.vertex_buffer_bindings.iter().enumerate() {
        let Some(binding) = *binding else { continue };
        let free_in_the_table = u64::from(binding) >= ArgumentTableIndex::COUNT && binding < MOST_ARGUMENT_TABLE_BUFFER_BINDINGS;
        if !free_in_the_table {
            return Err(DrawRefused::VertexBufferBinding { binding });
        }
        let bound = state
            .vertex_buffers
            .get(slot)
            .copied()
            .flatten()
            .ok_or(DrawRefused::NoVertexBuffer { slot })?;
        let whole = BytesOfTheGame {
            address: bound.buffer.address,
            byte_count: u64::from(bound.buffer.byte_count),
        };
        to_set.push(VertexBufferToSet {
            binding,
            buffer: bound.buffer,
            address: keeper.address_of(whole, MemoryAskedFor::VertexBuffer { slot })?,
            stride: bound.stride,
        });
    }
    Ok(to_set)
}

/// The state a draw sets on the encoder beside its pipeline: the game's two prepared states,
/// told for the planes the pass's depth target has. The depth-stencil state goes into the
/// list as the handle of the state made for its description; a description that tests
/// nothing sets no state.
fn fixed_state_of_the_draw(host: &dyn PassHost, state: &BoundDrawState, targets: &TargetsOfThePass) -> Result<FixedState, DrawRefused> {
    let depth = targets.for_metal.depth.as_ref();
    let planes = PlanesOfTheDepthTarget {
        depth: depth.is_some(),
        stencil: depth.is_some_and(|depth| depth.stencil.is_some()),
    };
    let prepared = &state.prepared_states;
    if prepared.raster.depth_bias != 0 {
        return Err(DrawRefused::ConstantDepthBiasNotProved);
    }
    let told = fixed_state_told(&prepared.raster, &prepared.depth_stencil, planes).map_err(DrawRefused::PreparedState)?;
    let depth_stencil = match told.depth_stencil {
        DepthStencilDescription::NOTHING_TESTED => None,
        description => Some(depth_stencil_state(host, &description).map_err(DrawRefused::NoDepthStencilState)?),
    };
    Ok(FixedState {
        depth_stencil,
        cull_mode: told.cull_mode,
        front_facing: told.front_facing,
        fill_mode: told.fill_mode,
        depth_clip: told.depth_clip,
        depth_bias: told.depth_bias,
    })
}

/// What the list will say for one draw with `pipeline`, or why it says nothing. Nothing is
/// recorded here.
pub fn resolve(
    host: &dyn PassHost,
    pipeline: Option<&RenderPipeline>,
    targets: &TargetsOfThePass,
    state: &BoundDrawState,
    asked: AskedDraw,
    beside: &ReadBesideTheState,
) -> Result<Resolved, DrawRefused> {
    let games_index_lists = &beside.games_index_lists;
    let translated = draw_translated(state.primitive, asked).map_err(DrawRefused::Primitive)?;
    let viewport = match viewport(state.viewport).map_err(DrawRefused::Viewport)? {
        ViewportTranslated::Viewport(viewport) => Ok(viewport),
        ViewportTranslated::DrawsNothing => Err(NoPixel::EmptyViewport),
    };
    let scissor = match scissor(state.scissor, state.viewport, targets.extent) {
        ScissorTranslated::Rectangle(rectangle) => Ok(rectangle),
        ScissorTranslated::DrawsNothing => Err(NoPixel::EmptyScissor),
    };
    let (asked_of_metal, indices) = match translated {
        DrawTranslated::Mesh(asked) => (asked, Indices::None),
        DrawTranslated::Primitives { asked, indices, .. } => (asked, indices),
        DrawTranslated::Rectangles(rectangles) if rectangles.asks_for_nothing() => {
            return Ok(Resolved::Nothing(DrawsNothing::NothingAsked));
        }
        DrawTranslated::Rectangles(_) => (asked, Indices::None),
    };
    if nothing_is_asked(asked_of_metal) {
        return Ok(Resolved::Nothing(DrawsNothing::NothingAsked));
    }

    let pipeline = pipeline.ok_or(DrawRefused::NoPipeline)?;
    if let Some(area) = targets.area_without_targets {
        if pipeline.raster_sample_count != area.sample_count {
            return Err(DrawRefused::SamplesNotThoseOfThePassWithoutTargets);
        }
        if viewport.is_ok() && reaches_beyond(area, state.viewport) {
            return Err(DrawRefused::ViewportBeyondTheAreaWithoutTargets);
        }
    }
    let (viewport, scissor) = match (viewport, scissor) {
        (Ok(viewport), Ok(scissor)) if beside.draws_one_pixel => (viewport, ScissorRectangle { size: [1, 1], ..scissor }),
        (Ok(viewport), Ok(scissor)) => (viewport, scissor),
        (Err(no_pixel), _) | (_, Err(no_pixel)) => {
            return match pipeline.writes_before_the_fragment_stage() {
                true => Err(DrawRefused::StagesWriteAndNoPixelIsDrawn(no_pixel)),
                false => Ok(Resolved::Nothing(DrawsNothing::NoPixel(no_pixel))),
            };
        }
    };
    if state.blend_factor.iter().any(|channel| !channel.is_finite()) {
        return Err(DrawRefused::BlendFactorNotFinite);
    }
    let fixed_state = fixed_state_of_the_draw(host, state, targets)?;
    if fixed_state.depth_bias.iter().any(|number| !number.is_finite()) {
        return Err(DrawRefused::FixedStateNotFinite);
    }

    let keeper = Keeper {
        addresses_by_the_layer: beside.addresses_by_the_layer,
    };
    let record_lies = beside.record_as_the_game_wrote_it;
    let mut told_to_stages = Vec::new();
    let (draw, vertex_buffers) = match translated {
        DrawTranslated::Mesh(asked) => (mesh_draw(&keeper, pipeline, asked, record_lies)?, Vec::new()),
        DrawTranslated::Rectangles(rectangles) => {
            let drawn = rectangles_draw(&keeper, pipeline, state, rectangles, record_lies)?;
            told_to_stages = drawn.told_to_stages;
            (drawn.draw, Vec::new())
        }
        DrawTranslated::Primitives {
            primitive,
            asked,
            indices: _,
        } => {
            if pipeline.mesh_threads.is_some() {
                return Err(DrawRefused::MeshPipelineForPrimitives);
            }
            let bound = bound_indices(state, games_index_lists, indices)?;
            (
                primitives_draw(&keeper, primitive, asked, bound, record_lies)?,
                vertex_buffers(&keeper, pipeline, state)?,
            )
        }
    };
    Ok(Resolved::Draw(Box::new(ResolvedDraw {
        fixed_state,
        viewport,
        scissor,
        stencil_reference: state.stencil_reference,
        blend_colour: state.blend_factor,
        vertex_buffers,
        told_to_stages,
        draw,
    })))
}
