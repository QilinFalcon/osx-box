//! What a pipeline is made from, in Metal's terms: functions in the bytes of Metal libraries,
//! as the shader translation gives them, and the state Metal fixes in a pipeline.
use std::path::{Path, PathBuf};
use crate::list::{PipelineHandle, Size};
use std::ffi::CStr;

pub const MOST_COLOURS: usize = 8;

/// A function by its name in the bytes of a Metal library.
#[derive(Clone, Copy, Debug)]
pub struct FunctionInALibrary<'a> {
    pub library: &'a [u8],
    pub name: &'a CStr,
}

/// The object and the mesh stage of the shader converter's emulation of a geometry stage. Both
/// are told how many bytes the vertex program writes for a vertex.
#[derive(Clone, Copy, Debug)]
pub struct EmulatedGeometry<'a> {
    pub object: FunctionInALibrary<'a>,
    /// What the object stage calls by its name to fetch a vertex, where the game's pipeline
    /// has a vertex layout.
    pub fetch_of_a_vertex: Option<FunctionInALibrary<'a>>,
    pub mesh: FunctionInALibrary<'a>,
    pub vertex_output_byte_count: u32,
}

/// One value of a vertex, read from the buffer at a binding whose stride the draw says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct VertexAttribute {
    /// The place in Metal's vertex descriptor.
    pub attribute: u64,
    /// `MTLVertexFormat`.
    pub format: u64,
    pub offset: u64,
    pub buffer_binding: u64,
    /// `MTLVertexStepFunction`.
    pub step_function: u64,
    pub step_rate: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum GeometryStages<'a> {
    Vertex {
        program: FunctionInALibrary<'a>,
        attributes: &'a [VertexAttribute],
        /// `MTLPrimitiveTopologyClass`.
        topology: u64,
    },
    /// Every draw of the pipeline has this mesh threadgroup.
    Mesh { program: FunctionInALibrary<'a>, threads_per_threadgroup: Size },
    Emulated(EmulatedGeometry<'a>),
}

/// How a target is blended: `MTLBlendFactor` of the source and of the target, and
/// `MTLBlendOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Blending {
    pub colour: [u64; 3],
    pub alpha: [u64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipelineColour {
    /// `MTLPixelFormat`.
    pub pixel_format: u64,
    pub blending: Option<Blending>,
    /// `MTLColorWriteMask`.
    pub write_mask: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct RenderPipelineDescription<'a> {
    pub geometry: GeometryStages<'a>,
    /// Behind a mesh stage Metal asks for one wherever there is a colour.
    pub fragment: Option<FunctionInALibrary<'a>>,
    pub colours: [Option<PipelineColour>; MOST_COLOURS],
    pub raster_sample_count: u32,
    pub alpha_to_coverage: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeRenderPipeline {
    pub handle: PipelineHandle,
    /// 0 without an object stage.
    pub most_threads_per_object_threadgroup: u32,
}

/// In Metal's own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipelineNotMade(pub String);

/// Where the finished code of pipelines is kept, for this GPU and this macOS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedCode {
    pub folder: PathBuf,
    /// Nothing that was written there is lost.
    pub is_whole: bool,
}

/// Whoever has the device. Any number of threads may ask at once; each waits for its own
/// pipeline, which is then its own to let go.
pub trait PipelineMaker: Sync + std::fmt::Debug {
    /// Every dispatch of the pipeline has `threads_per_threadgroup`.
    fn make_compute_pipeline(&self, program: FunctionInALibrary, threads_per_threadgroup: Size) -> Result<PipelineHandle, PipelineNotMade>;

    fn make_render_pipeline(&self, asked: &RenderPipelineDescription) -> Result<MadeRenderPipeline, PipelineNotMade>;

    /// From now on what is built is kept in `folder`, and what lies there is found, not built.
    /// Nothing where that cannot be.
    fn keep_finished_code_in(&self, _folder: &Path) -> Option<FinishedCode> {
        None
    }

    /// Comes back when the code of all that was built lies on the disk: how many pipelines were
    /// built since the start. Nothing if some of it could not be written.
    fn write_finished_code(&self) -> Option<u64> {
        None
    }

    /// The pipeline stands until every commit up to the next one has run. No list recorded
    /// later names it.
    fn let_a_pipeline_go(&self, pipeline: PipelineHandle);
}
