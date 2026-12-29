//! What the host supplies for a pass of ours, and all it supplies: the layer's pipeline it
//! keeps with the game's object.
//!
//! The pipelines are made by the layer (`crate::pipelines`) of what the host's shader
//! translation hands over; the host keeps each with the game's pipeline object, since the
//! game's call that makes the object arrives at it. The textures of the targets are the
//! layer's own (`crate::target_textures`), and so is the device (`super::device`).
use super::bound::PipelineObject;
use super::device;
use crate::pipelines::PipelineOfTheLayer;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::depth_stencil::DepthStencilStatus;
use graphics_layer_metal::list::{PipelineHandle, RenderStage, Size};
pub use graphics_layer_metal::memory_use::{MemoryUseOfStages, UseOfMemory};
use graphics_layer_metal::render_pass::{DepthStencilDescription, DepthStencilStateHandle};
use graphics_layer_metal::translated_pipeline::TranslatedRenderPipeline;
use std::sync::Arc;

/// A list of the game a context records into, by its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct ListObject(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComputePipeline {
    pub handle: PipelineHandle,
    pub threads_per_threadgroup: Size,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderPipeline {
    pub handle: PipelineHandle,
    /// How many samples a pixel has for the pipeline. A pass with targets has the number from
    /// their textures; a pass without has it from here.
    pub raster_sample_count: u32,
    /// The stages that read arguments, in the order their bytes are to be made.
    pub stages: Vec<RenderStage>,
    /// For a mesh pipeline: threads per object and per mesh threadgroup.
    pub mesh_threads: Option<[Size; 2]>,
    /// For every vertex buffer slot of the game, in slot order: the buffer binding of the vertex
    /// stage's argument table the pipeline's vertex layout reads that slot from, or nothing for
    /// a slot the pipeline does not read. Empty for a mesh pipeline.
    pub vertex_buffer_bindings: Vec<Option<u32>>,
    /// Of the stages before the fragment stage (vertex, object or mesh). A draw of a pipeline
    /// one of them writes with does work even when no pixel of it can be drawn.
    pub memory_use_before_the_fragment_stage: MemoryUseOfStages,
    /// Of the fragment stage, beside the targets of the pass.
    pub memory_use_of_the_fragment_stage: MemoryUseOfStages,
    /// For a pipeline the game made for rectangles: its stages make the fourth corner of each,
    /// and these are the sizes they were made with, which a draw tells them
    /// (`ArgumentTableIndex::GeometryDrawInfo`). Nothing for every other pipeline.
    pub completes_rectangles: Option<SizesOfTheStages>,
}

impl RenderPipeline {
    /// A stage before the fragment stage writes to a buffer or a texture, or the host does not
    /// know that none does.
    pub fn writes_before_the_fragment_stage(&self) -> bool {
        self.memory_use_before_the_fragment_stage.writes()
    }

    /// The same of the fragment stage, beside the targets of the pass.
    pub fn the_fragment_stage_writes(&self) -> bool {
        self.memory_use_of_the_fragment_stage.writes()
    }
}

/// The sizes of a pipeline that draws the game's rectangles, three corners given for each, as the console
/// does: an object stage that runs the game's vertex program for the corners, one corner a
/// thread and whole rectangles a threadgroup, and a mesh stage that gives four vertices and
/// two triangles for every three corners, the fourth from what the vertex program gave for
/// the other three. A vertex program that reads vertex buffers fetches its vertices itself in
/// the object stage: `RenderPipeline::vertex_buffer_bindings` then says only which slots it
/// reads, and the stage is told where each lies at `ArgumentTableIndex::GeometryVertexBuffers`.
///
/// Such a pipeline is drawn as mesh threadgroups (`SizesOfTheStages::threads`): along the
/// first direction the object threadgroups for the corners, along the second one row for
/// every instance. Its object stage reads the numbers of the draw at
/// `ArgumentTableIndex::GeometryDraw` as a record of that draw holds them (four numbers, or
/// the five of an indexed draw for corners named by indices), then, for a draw without
/// indices, a word of nothing.
pub use crate::translation::stages_that_complete_rectangles::SizesOfTheStages;

/// Where the entries of the tables of a list are for the GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heaps {
    pub views: GpuAddress,
    pub samplers: GpuAddress,
}

/// Bytes of the game's memory: where they start and how many they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BytesOfTheGame {
    pub address: u64,
    pub byte_count: u64,
}

/// What the layer is supplied with for its passes: the pipelines it made, which the host keeps
/// with the game's objects.
///
/// **Order.** None of it is here: a finished list is put at its point of the game's list by
/// the layer itself (`crate::platform::place_in_a_list`).
///
/// **Lifetime.** What a list names must live until the GPU has finished it. What the bytes
/// of a stage name is the layer's own: its heaps, which stand for ever, and through them
/// memory and textures whose owners take them out of every slot before they go
/// (`crate::live::heap_of_views`). A pipeline lives as long as the game's object for it,
/// which the game does not free before the GPU has finished the frame it was used in.
///
/// **Addresses.** The layer writes the address of every buffer of the game a command reads
/// into the list itself, when it records (`super::games_memory_for_the_gpu`). Bytes the book
/// of the game's memory does not hold get no command: the draw is refused.
///
/// **Records.** A record of counts of the game may hold anything, and work without end hangs
/// the GPU, so no command of a list runs by the game's record: a step of the list reads it
/// at the layer's own address and writes a copy within bounds into the list's upload bytes
/// (`crate::translation::record_bounds`), and the command runs by the copy.
pub trait PassHost: Sync + std::fmt::Debug {
    /// What the layer made for the game's `pipeline` (`crate::pipelines`), which the host
    /// keeps with the object. Nothing while it is not made, and for one that was refused.
    fn pipeline_of_the_layer(&self, pipeline: PipelineObject) -> Option<Arc<PipelineOfTheLayer>>;

    /// The shader translation's render pipeline for `pipeline` once more: Metal fixes the
    /// formats of the targets in a pipeline and the game's object does not, so a pass that
    /// attaches others than the game named has one more made. Nothing when the translation has
    /// it no more.
    fn translated_again(&self, _pipeline: PipelineObject) -> Option<TranslatedRenderPipeline> {
        None
    }

    /// Whether the GPU the lists are encoded for has the depth bounds test: a list that sets
    /// bounds is refused whole where it has not. No question to the host: the layer's own
    /// device answers (`super::device`), and only a host of the tests says it itself.
    fn the_gpu_tests_depth_bounds(&self) -> bool {
        device::tests_depth_bounds()
    }

    /// A depth-stencil state for `description`, that stands as long as the device. The layer
    /// asks once for each description (`depth_stencil_states`). As above: the layer's own
    /// device makes it, and only a host of the tests makes one up.
    fn make_depth_stencil_state(&self, description: &DepthStencilDescription) -> Result<DepthStencilStateHandle, DepthStencilStatus> {
        device::depth_stencil_state(description)
    }
}
