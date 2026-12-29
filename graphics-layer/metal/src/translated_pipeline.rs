//! What the shader translation hands over for one pipeline of the game: its programs as
//! functions in Metal libraries, how each stage reads its arguments, and the state the game
//! described the pipeline with. The translation makes no Metal object.
//!
//! The state is in the console's own numbers, as the game gave them: what they mean for Metal
//! is not the translation's to say.
use crate::arguments::LaidOutStage;
use crate::list::Size;
use crate::memory_use::MemoryUseOfStages;
use crate::pipeline_description::FunctionInALibrary;
use std::ffi::CString;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedFunction {
    pub library: Vec<u8>,
    pub name: CString,
}

impl TranslatedFunction {
    pub fn in_its_library(&self) -> FunctionInALibrary<'_> {
        FunctionInALibrary { library: &self.library, name: &self.name }
    }
}

/// One program of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedProgram {
    /// The translation's name for the program of the game, the same in every run.
    pub name: Arc<str>,
    pub function: TranslatedFunction,
    /// Nothing where the translation cannot say it: no stage of the layer runs the program.
    pub layout: Option<Arc<LaidOutStage>>,
    pub memory_use: MemoryUseOfStages,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TranslatedPipeline {
    Compute { program: TranslatedProgram, threads_per_threadgroup: Size },
    Render(TranslatedRenderPipeline),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranslatedRenderPipeline {
    pub geometry: TranslatedGeometry,
    pub fragment: Option<TranslatedProgram>,
    pub state: DescribedState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TranslatedGeometry {
    Vertex { program: TranslatedProgram, inputs: Vec<VertexInput> },
    Mesh { program: TranslatedProgram, threads_per_threadgroup: Size },
    Rectangles(TranslatedRectangles),
}

/// A vertex program run for rectangles of three corners each: as an object stage, with a mesh
/// stage behind it that adds the fourth corner.
#[derive(Clone, Debug, PartialEq)]
pub struct TranslatedRectangles {
    /// The game's program as the object stage.
    pub program: TranslatedProgram,
    pub mesh: TranslatedFunction,
    /// The function the object stage fetches a vertex by, where the program reads any.
    pub fetch_of_a_vertex: Option<TranslatedFunction>,
    pub vertex_output_byte_count: u32,
    pub payload_byte_count: u32,
    pub triangles_per_mesh_threadgroup: u32,
    pub runs_of_the_mesh_stage: u16,
}

/// An input the translated vertex program reads: its semantic with the number behind it, in
/// small letters, and its number among the program's inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VertexInput {
    pub semantic: String,
    pub index: u32,
}

/// The state of a render pipeline that Metal fixes in the pipeline too, in the console's
/// numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DescribedState {
    /// In slot order.
    pub targets: Vec<DescribedTarget>,
    pub alpha_to_coverage: bool,
    pub sample_count: u32,
    /// The kind of primitive the pipeline is made for.
    pub topology: u32,
    pub vertex_elements: Vec<VertexElement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescribedTarget {
    /// 0: the pipeline draws into no target of this slot.
    pub format: u32,
    pub blending: Option<DescribedBlending>,
    pub write_mask: u8,
}

/// Factor of the source, factor of the target, operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescribedBlending {
    pub colour: [u32; 3],
    pub alpha: [u32; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VertexElement {
    /// As `VertexInput::semantic`.
    pub semantic: String,
    pub format: u32,
    pub slot: u32,
    /// Nothing: behind the element before it in the same slot.
    pub byte_offset: Option<u32>,
    /// How many instances share a value; nothing for a value of each vertex.
    pub instances_a_value: Option<u32>,
}
