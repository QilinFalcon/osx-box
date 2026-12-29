//! What one render pass in a list says, in Metal's terms: its targets with what happens to
//! them at the start and the end, and the state and draws inside it.
//!
//! These are the values only. Their words in a list (`crate::pass_list`) and the native encoder
//! for them are written against this file.
//!
//! What a pass of this file cannot say, on purpose, because nothing asks for it yet:
//! - several viewports or scissors at once (the game's context holds one of each);
//! - a multisample resolve when the pass ends (a resolve is a command of its own for the game,
//!   not the end of a pass); multisampled targets as such are fine;
//! - a depth target whose texture has stencil only;
//! - a pass without any target.
//!
//! What Metal itself refuses inside a pass: a barrier that waits for fragment work
//! (`PassBarrier`). A pass that needs one has to end.
use crate::{Address, GpuAddress};
use crate::list::{PipelineHandle, RenderStage, Size, UploadOffset};
use crate::stages::{Stages, Visibility};

/// A texture, by the name the host has for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureHandle(pub u64);

/// What a target holds when the pass starts (`MTLLoadAction`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AtStart<Cleared> {
    /// Whatever it held does not matter.
    Undefined,
    Kept,
    Cleared(Cleared),
}

/// What becomes of a target when the pass ends (`MTLStoreAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtEnd {
    Stored,
    Discarded,
}

/// One part of a texture: a mip level of one layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexturePart {
    pub texture: TextureHandle,
    pub mip_level: u32,
    /// The slice of an array or a cube; the depth plane of a 3D texture.
    pub layer: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColourTarget {
    pub part: TexturePart,
    pub at_start: AtStart<[f64; 4]>,
    pub at_end: AtEnd,
}

/// The texture has depth; one with stencil only is refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthTarget {
    pub part: TexturePart,
    pub depth_at_start: AtStart<f64>,
    pub depth_at_end: AtEnd,
    /// Nothing for a texture without stencil, and only then.
    pub stencil: Option<(AtStart<u32>, AtEnd)>,
}

/// Metal's limit of colour targets in one pass.
pub const MOST_COLOUR_TARGETS: usize = 8;

/// Metal's limit of buffer bindings in one argument table (`maxBufferBindCount`).
pub const MOST_ARGUMENT_TABLE_BUFFER_BINDINGS: u32 = 31;

/// Metal's limit of texture bindings in one argument table (`maxTextureBindCount`).
pub const MOST_ARGUMENT_TABLE_TEXTURE_BINDINGS: u32 = 128;

/// How many counts of samples the passes of the layer have room for at a time: 64 KiB of 64-bit
/// counts. Metal's headers name no limit for the buffer of a pass's counts and the device has
/// no property for one. Apple's feature tables are remembered to allow at least this on every
/// GPU family (a largest offset of 65,528), which was not checked; `gpu_pass` counts at the
/// last place.
pub const SAMPLE_COUNT_PLACES: u32 = 8192;
/// Named in `PassCommand::CountSamples` in place of a place: from there on the pass counts nothing.
pub const NO_SAMPLE_COUNT_PLACE: u32 = SAMPLE_COUNT_PLACES;

/// The targets of one pass: at least one. A colour slot may be empty.
#[derive(Clone, Debug, PartialEq)]
pub struct PassTargets {
    pub colours: Vec<Option<ColourTarget>>,
    pub depth: Option<DepthTarget>,
    /// `renderTargetArrayLength`. Zero: every target is the one layer its part names. Otherwise
    /// the shader picks the layer of each primitive among this many, every target is an array,
    /// a cube or a 3D texture with at least as many layers, and every part names layer zero.
    pub array_length: u32,
}

/// The area and the samples of a pass without targets: what its programs write to buffers and
/// textures is all it leaves. Metal rasterises such a pass over this many pixels, each with
/// this many samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AreaWithoutTargets {
    pub width: u32,
    pub height: u32,
    pub sample_count: u32,
}

/// The most pixels a side of such an area has: the width and height of the largest texture a
/// pass could draw to on an M4 (`docs/graphics-layer/hardware.md`).
pub const MOST_SIDE_WITHOUT_TARGETS: u32 = 16_384;

/// `MTLViewport`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub origin: [f64; 2],
    pub size: [f64; 2],
    pub nearest_depth: f64,
    pub farthest_depth: f64,
}

/// `MTLScissorRect`: inside the targets, never negative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScissorRectangle {
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

/// The bounds of the depth bounds test (`setDepthTestMinBound:maxBound:`): a fragment is
/// discarded where the depth its target already holds lies outside them. The test looks at the
/// depth that is stored, not at the fragment's own. Metal asks that both lie within 0 to 1 and
/// the least is not above the most; a value of this type is always such a pair. A pass starts
/// with the test off, and `OFF` turns it off again. Not every GPU has the test: a list with
/// this command is refused whole by the native side where the host says the GPU lacks it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthBounds {
    least: f32,
    most: f32,
}

impl DepthBounds {
    /// The bounds no stored depth lies outside of; Metal takes them as "no test".
    pub const OFF: DepthBounds = DepthBounds { least: 0.0, most: 1.0 };

    /// None unless both are within 0 to 1 and `least` is not above `most`.
    pub fn new(least: f32, most: f32) -> Option<DepthBounds> {
        (0.0 <= least && least <= most && most <= 1.0).then_some(DepthBounds { least, most })
    }

    pub fn least(self) -> f32 {
        self.least
    }

    pub fn most(self) -> f32 {
        self.most
    }
}

/// `MTLPrimitiveType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveType {
    Point = 0,
    Line = 1,
    LineStrip = 2,
    Triangle = 3,
    TriangleStrip = 4,
}

/// `MTLIndexType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexType {
    Sixteen = 0,
    ThirtyTwo = 1,
}

impl IndexType {
    /// How many bytes one index takes.
    pub fn index_byte_count(self) -> u64 {
        match self {
            IndexType::Sixteen => 2,
            IndexType::ThirtyTwo => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexBuffer {
    pub address: Address,
    pub byte_count: u64,
    pub index_type: IndexType,
}

/// `MTLCullMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CullMode {
    None = 0,
    Front = 1,
    Back = 2,
}

/// `MTLWinding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Winding {
    Clockwise = 0,
    CounterClockwise = 1,
}

/// `MTLTriangleFillMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillMode {
    Fill = 0,
    Lines = 1,
}

/// `MTLDepthClipMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthClip {
    Clip = 0,
    Clamp = 1,
}

/// `MTLCompareFunction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompareFunction {
    Never = 0,
    Less = 1,
    Equal = 2,
    LessEqual = 3,
    Greater = 4,
    NotEqual = 5,
    GreaterEqual = 6,
    Always = 7,
}

/// `MTLStencilOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StencilOperation {
    Keep = 0,
    Zero = 1,
    Replace = 2,
    IncrementClamp = 3,
    DecrementClamp = 4,
    Invert = 5,
    IncrementWrap = 6,
    DecrementWrap = 7,
}

/// What the stencil test does for one side of a triangle (`MTLStencilDescriptor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StencilFace {
    pub when_the_stencil_test_fails: StencilOperation,
    pub when_the_depth_test_fails: StencilOperation,
    pub when_both_pass: StencilOperation,
    pub compare: CompareFunction,
    pub read_mask: u32,
    pub write_mask: u32,
}

impl StencilFace {
    /// Whether Metal does the same with this face as with `other`. The write mask says which
    /// bits of the stencil an operation may change; a face whose three operations all keep
    /// the stencil changes none, so its write mask has nothing to say and is not held
    /// against the other's. Everything else is.
    pub fn does_the_same_as(&self, other: &Self) -> bool {
        let keeps = |face: &Self| {
            [
                face.when_the_stencil_test_fails,
                face.when_the_depth_test_fails,
                face.when_both_pass,
            ]
            .iter()
            .all(|operation| *operation == StencilOperation::Keep)
        };
        let without_write_mask = |face: &Self| Self { write_mask: 0, ..*face };
        match keeps(self) && keeps(other) {
            true => without_write_mask(self) == without_write_mask(other),
            false => self == other,
        }
    }
}

/// What a depth-stencil state of Metal is made from (`MTLDepthStencilDescriptor`). No depth
/// test is a compare that always passes and no write; no stencil test is no face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DepthStencilDescription {
    pub depth_compare: CompareFunction,
    pub depth_write: bool,
    pub front: Option<StencilFace>,
    pub back: Option<StencilFace>,
}

impl DepthStencilDescription {
    /// What Metal does on an encoder that was set no depth-stencil state.
    pub const NOTHING_TESTED: Self = Self {
        depth_compare: CompareFunction::Always,
        depth_write: false,
        front: None,
        back: None,
    };
}

/// A depth-stencil state the host of the lists knows. Never zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DepthStencilStateHandle(pub std::num::NonZeroU64);

/// The state Metal sets on the encoder and not in the pipeline, as far as it is fixed when a
/// pipeline is made on the game's side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedState {
    /// The depth-stencil state, made for the recorder from a `DepthStencilDescription`; none
    /// sets no state object, and Metal then tests nothing.
    pub depth_stencil: Option<DepthStencilStateHandle>,
    pub cull_mode: CullMode,
    pub front_facing: Winding,
    pub fill_mode: FillMode,
    pub depth_clip: DepthClip,
    /// Depth bias, slope scale, clamp.
    pub depth_bias: [f32; 3],
}

/// A barrier inside a pass: the later work of the stages in `before` waits until the earlier
/// work of the stages in `after` is done, and sees what it wrote.
///
/// Metal on Apple GPUs lets work inside a pass wait for vertex, object and mesh work only. The
/// fragment work of a pass runs when its geometry is done, so nothing in the same pass can wait
/// for it. Metal's validation says so on this Mac (`barrierAfterEncoderStages` of a render
/// encoder: the stages waited for "must be a valid combination of MTLStageVertex |
/// MTLStageObject | MTLStageMesh"; the waiting ones may be fragment as well), and the header
/// does not. A value of this type is always one Metal takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PassBarrier {
    after: Stages,
    before: Stages,
    visibility: Visibility,
}

/// Why there is no barrier inside a pass for some stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPassBarrier {
    /// Later work would wait for fragment work of the same pass. The pass has to end there: the
    /// rest goes into another pass on the same targets, kept at its start.
    EndThePassToWaitForFragmentWork,
    /// A side names no stage, or a stage no render pass has.
    NotStagesOfAPass,
}

impl PassBarrier {
    /// The stages whose work inside a pass can be waited for.
    pub const CAN_BE_WAITED_FOR: Stages = Stages::GEOMETRY;
    /// The stages whose work inside a pass can wait.
    pub const CAN_WAIT: Stages = Stages::GEOMETRY.with(Stages::FRAGMENT);

    pub fn new(after: Stages, before: Stages, visibility: Visibility) -> Result<PassBarrier, NoPassBarrier> {
        let of_a_pass = |stages: Stages| !stages.is_empty() && stages.is_within(Self::CAN_WAIT);
        if !of_a_pass(after) || !of_a_pass(before) {
            return Err(NoPassBarrier::NotStagesOfAPass);
        }
        if !after.is_within(Self::CAN_BE_WAITED_FOR) {
            return Err(NoPassBarrier::EndThePassToWaitForFragmentWork);
        }
        Ok(PassBarrier { after, before, visibility })
    }

    /// The stages whose earlier work must be finished.
    pub fn after_stages(self) -> Stages {
        self.after
    }

    /// The stages whose later work waits.
    pub fn before_stages(self) -> Stages {
        self.before
    }

    pub fn visibility(self) -> Visibility {
        self.visibility
    }
}

/// One thing inside a render pass, beside the render commands of `crate::list::Command` (the
/// arguments of a stage, and mesh threadgroups by given counts).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PassCommand {
    SetPipeline(PipelineHandle),
    SetFixedState(FixedState),
    SetViewport(Viewport),
    SetScissor(ScissorRectangle),
    SetStencilReference(u32),
    SetBlendColour([f32; 4]),
    SetDepthBounds(DepthBounds),
    /// The texture the programs of a stage read at a texture binding of the stage's argument
    /// table. Texture bindings are numbered apart from the places of `ArgumentTableIndex`,
    /// which are buffer bindings.
    SetStageTexture {
        stage: RenderStage,
        binding: u32,
        texture: TextureHandle,
    },
    Barrier(PassBarrier),
    /// From here to the end of the pass, or to the next such command, the samples of the draws
    /// that pass the depth and stencil tests are counted, as one 64-bit number at `place` of
    /// the host's buffer of counts (`SeamsPassHost.sampleCounts`). The count is added to what
    /// the place holds, so a place is zero before its first use; one place is named once in a
    /// pass. A pass without this command counts nothing, and so does a pass from this command with
    /// `NO_SAMPLE_COUNT_PLACE` on.
    CountSamples {
        place: u32,
    },
    /// A buffer the vertex stage reads its attributes from. Metal 4 has no vertex buffer slots:
    /// it is a buffer binding of the vertex stage's argument table with a stride of its own, at
    /// the binding the pipeline's vertex layout names. Never one of the places of
    /// `ArgumentTableIndex`.
    SetVertexBuffer {
        binding: u32,
        address: Address,
        stride: u32,
    },
    DrawIndexed {
        primitive: PrimitiveType,
        index_buffer: IndexBuffer,
        index_count: u32,
        instance_count: u32,
        base_vertex: i32,
        first_instance: u32,
    },
    Draw {
        primitive: PrimitiveType,
        first_vertex: u32,
        vertex_count: u32,
        instance_count: u32,
        first_instance: u32,
    },
    /// One draw whose counts the GPU reads at the start of the results of a step of this
    /// list (`StepBeforeThePass`, of `StepKernel::BoundedCopyOfARecord`): four numbers, or
    /// with an index buffer the five of an indexed draw. It stands behind its step, before
    /// the next one.
    DrawOfAStep {
        primitive: PrimitiveType,
        index_buffer: Option<IndexBuffer>,
        results: UploadOffset,
    },
    /// A small piece of compute work of the layer's own that runs once in front of the pass,
    /// wherever in the list it stands: `kernel` reads what is at `reads`, and its parameters
    /// at `parameters` of the list's upload bytes, and writes its results at `results` of
    /// them. The pass waits for it. What the pass reads of the results it reads there:
    /// `DrawMeshThreadgroupsOfAStep`, or an argument of a stage set to the upload.
    ///
    /// A step with no address at `reads` is left out and counted with the draws left out;
    /// its results stay the zeros they were recorded as, so a draw by them draws nothing.
    /// Nothing but the step may write its results, and a list holds one step for each.
    StepBeforeThePass {
        kernel: StepKernel,
        reads: GpuAddress,
        parameters: UploadOffset,
        results: UploadOffset,
    },
    /// As `crate::list::Command::DrawMeshThreadgroups`, with the three threadgroup counts at the start of
    /// the results of a step of this list.
    DrawMeshThreadgroupsOfAStep {
        results: UploadOffset,
        threads_per_object_threadgroup: Size,
        threads_per_mesh_threadgroup: Size,
    },
}

/// The results of a step start at a multiple of this in the list's upload bytes and no other
/// piece shares such a stretch with them: what the GPU writes lies apart from what was
/// written for it. (Where the upload bytes themselves start for the GPU is the host's.)
pub const STEP_RESULTS_ALIGNMENT_BYTE_COUNT: usize = 64;

/// The kernels a step can run. Each says how many bytes its parameters and its results are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum StepKernel {
    /// For rectangles given as corners in order, counted in a record of a draw (vertex count,
    /// instance count, first vertex, first instance), for a pipeline whose object and mesh
    /// stage complete them. It reads that record, bounded by the host already.
    ///
    /// Parameters, three numbers of 32 bits: the corners an object threadgroup takes, the
    /// most threadgroups a mesh draw may have in one direction, and the most it may have in
    /// all. Results: at their start the three threadgroup counts of the draw (enough object
    /// threadgroups for the corners of the whole rectangles, one row an instance, 1); at
    /// `NUMBERS_OF_THE_DRAW_IN_RESULTS` the four numbers of the record and a word of
    /// nothing, as the object stage reads them. A draw that would have more threadgroups
    /// than the parameters allow gets none at all and is counted by the native side.
    ThreadgroupsOfRectanglesInOrder = 0,
    /// Reads a record of counts of the game once and writes a copy that the draw or the
    /// dispatch reads in place of the record, so that what was held against the bounds is
    /// what runs.
    ///
    /// Parameters, three numbers of 32 bits: the form of the record (`RecordForm`), the most
    /// its counts multiplied may be (all three of `ThreeCountsMultiplied`; the first two of
    /// a draw; the one of `ARowOfThreadgroups`), and for an indexed draw the indices its index buffer holds, which first index
    /// plus index count may not pass. Results: five numbers, the record's and zeros behind
    /// them. A record beyond a bound gives zeros, which draw nothing, and is counted by the
    /// native side; a record that asks for nothing is beyond no bound.
    BoundedCopyOfARecord = 1,
    /// As `ThreadgroupsOfRectanglesInOrder`, for corners named by indices: it reads the record
    /// of an indexed draw (index count, instance count, first index, base vertex, first
    /// instance) and gives those five numbers at `NUMBERS_OF_THE_DRAW_IN_RESULTS`.
    ///
    /// A fourth parameter: the indices the index list holds, which first index plus index
    /// count may not pass. A record that passes it gets no threadgroups and is counted by the
    /// native side with the records over their bound.
    ThreadgroupsOfRectanglesByIndices = 2,
}

/// What a record of counts holds, as `StepKernel::BoundedCopyOfARecord` is told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum RecordForm {
    /// Three threadgroup counts, each of which counts: no threadgroups where one is 0.
    ThreeCountsMultiplied = 0,
    /// Vertex count, instance count, first vertex, first instance.
    Draw = 1,
    /// Index count, instance count, first index, base vertex, first instance.
    IndexedDraw = 2,
    /// A count of mesh threadgroups in a row. What stands behind it in the record is not
    /// read: the copy says that count, 1 and 1, and three zeros for a count of none. The
    /// third parameter is a number to watch: a row within the bound and above it is drawn
    /// as it is, and counted by the native side.
    ARowOfThreadgroups = 3,
}

impl StepKernel {
    /// Where in the results of the two kernels for rectangles the numbers of the draw start.
    pub const NUMBERS_OF_THE_DRAW_IN_RESULTS: u32 = 16;

    pub const fn parameters_byte_count(self) -> usize {
        match self {
            StepKernel::ThreadgroupsOfRectanglesInOrder | StepKernel::BoundedCopyOfARecord => 12,
            StepKernel::ThreadgroupsOfRectanglesByIndices => 16,
        }
    }

    pub const fn results_byte_count(self) -> usize {
        match self {
            StepKernel::ThreadgroupsOfRectanglesInOrder | StepKernel::ThreadgroupsOfRectanglesByIndices => 36,
            StepKernel::BoundedCopyOfARecord => 20,
        }
    }
}
