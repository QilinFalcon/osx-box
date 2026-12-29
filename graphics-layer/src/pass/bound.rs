//! What the game has bound in a context when it draws or dispatches, read from the context by
//! places discovery found. In sga's own terms: objects of the game by their addresses, numbers
//! as sga keeps them. Nothing here says what the game's own flush has sent to its list.
pub use crate::reading::arguments::BoundArgument;

/// The number of a parameter of a program, as sga counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Parameter(pub u8);

/// The object a program holds for its pipeline, by its address. The layer never looks inside
/// that object; the host knows its own pipeline by the same address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineObject(pub usize);

/// Three counts of threadgroups, along x, y and z.
pub type ThreadgroupCounts = [u32; 3];

/// Where the GPU reads a dispatch's counts from: a place in a buffer, the buffer named by the
/// object the game's list is handed for it. The layer never looks inside that object; the host
/// knows its own buffer by the same address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountsRecord {
    pub buffer_object: usize,
    pub byte_offset: u64,
}

/// How a dispatch says how many threadgroups it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchCounts {
    Given(ThreadgroupCounts),
    InRecord(CountsRecord),
}

/// A view of the game on a texture, by its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewObject(pub usize);

/// A view as the host knows it: the word the game names the view with when it hands it to the
/// host. The host made it when the game made the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewOfTheHost(pub u64);

/// A resource of the game (texture or buffer), by its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceObject(pub usize);

/// The parts of a texture a view names, as sga packs them: first mip and layer, their counts,
/// and the planes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PartRange(pub [u16; 3]);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoundTarget {
    pub view: ViewObject,
    pub of_the_host: ViewOfTheHost,
    pub resource: ResourceObject,
    pub parts: PartRange,
}

/// Which planes of the depth target its view says the draws may only read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ReadOnlyPlanes {
    pub depth: bool,
    pub stencil: bool,
}

/// The depth target of the draws of a context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoundDepthTarget {
    pub target: BoundTarget,
    pub read_only: ReadOnlyPlanes,
    /// The context was told, with the target, that shaders of the pass read it as well. The
    /// view does not say this, and the game asks other states for the target then (depth
    /// tested and read by shaders at once), whatever the view says of its depth plane.
    pub read_by_shaders: bool,
}

/// The targets of the draws of a context. A new set starts a pass.
///
/// sga binds nothing else for a pass: no target to resolve into and no stencil target apart
/// from the depth target. A pass without colours has `colours` empty; a target of one layer
/// or level of a texture has it in its `parts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundTargets {
    /// In slot order, up to the last slot in use; a slot before that one may be empty.
    pub colours: Vec<Option<BoundTarget>>,
    pub depth: Option<BoundDepthTarget>,
}

/// A buffer of the game as a draw uses it: where the GPU finds it, and how much of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundBuffer {
    pub address: u64,
    pub byte_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundIndexBuffer {
    pub buffer: BoundBuffer,
    pub index_byte_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundVertexBuffer {
    /// From the first vertex used on.
    pub buffer: BoundBuffer,
    pub stride: u32,
}

/// Left, top, width, height, nearest and farthest depth, as the context holds them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundViewport(pub [f32; 6]);

/// Left, top, width, height, as the context holds them (not yet kept inside the viewport).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundScissor(pub [i32; 4]);

/// Everything bound for a program, per parameter of that program.
pub type BoundArguments = Vec<(Parameter, BoundArgument)>;

/// Everything a draw runs with besides its targets.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundDrawState {
    /// The pipeline object the game made for this state: the one the context holds, or the
    /// one the game's own lookup gives for the state's key.
    pub pipeline: PipelineObject,
    /// The kind of primitive, by sga's number.
    pub primitive: u8,
    pub index_buffer: Option<BoundIndexBuffer>,
    /// In slot order; a slot may be empty.
    pub vertex_buffers: Vec<Option<BoundVertexBuffer>>,
    pub viewport: BoundViewport,
    pub scissor: BoundScissor,
    pub stencil_reference: u32,
    pub blend_factor: [f32; 4],
    /// Which pixels of every quad of two by two are written, sixteen bits a pixel
    /// (`crate::translation::not_expressed`). The game's flush calls it a sample mask.
    pub quad_mask: u64,
    /// Nothing when the depth state does not test them.
    pub depth_bounds: Option<[f32; 2]>,
    /// sga's word for the shading rate and its two combiners.
    pub shading_rate: u32,
    pub prepared_states: BoundPreparedStates,
    pub arguments: BoundArguments,
}

/// What a draw function was asked to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskedDraw {
    Vertices {
        vertex_count: u32,
        instance_count: u32,
        first_vertex: u32,
    },
    Indexed {
        index_count: u32,
        instance_count: u32,
        first_index: u32,
        base_vertex: i32,
    },
    MeshThreadgroups([u32; 3]),
    /// Counted in a record the GPU reads; the function says which of the three it holds.
    VerticesInRecord(CountsRecord),
    IndexedInRecord(CountsRecord),
    MeshThreadgroupsInRecord(CountsRecord),
}

/// Everything a dispatch runs with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundDispatchState {
    pub pipeline: PipelineObject,
    pub arguments: BoundArguments,
}

/// A raster state as the game prepared it, in the game's own numbers
/// (`crate::render::prepared_states` reads it, `crate::translation::fixed_state` says what
/// the numbers mean).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundRasterState {
    pub fill: u8,
    pub cull: u8,
    /// Whether the front of a triangle is the side its corners go round counter-clockwise.
    pub front_is_counter_clockwise: u8,
    pub depth_bias: i8,
    pub depth_bias_clamp: f32,
    pub depth_bias_slope_scale: f32,
    pub depth_clip: u8,
}

/// What the stencil test does for one side of a triangle, in the game's own numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundStencilFace {
    pub when_the_stencil_test_fails: u8,
    pub when_the_depth_test_fails: u8,
    pub when_both_pass: u8,
    pub compare: u8,
}

/// A depth-stencil state as the game prepared it, in the game's own numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundDepthStencilState {
    pub depth_test: u8,
    pub depth_write: u8,
    pub depth_compare: u8,
    pub stencil_test: u8,
    pub stencil_read_mask: u8,
    pub stencil_write_mask: u8,
    pub front: BoundStencilFace,
    pub back: BoundStencilFace,
}

/// The two prepared states a draw runs with, as the game prepared them: those of the pipeline
/// object the context was told, or those the context names for the key it looks one up by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundPreparedStates {
    pub raster: BoundRasterState,
    pub depth_stencil: BoundDepthStencilState,
}

/// The numbers of the prepared states a draw runs with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundStateNumbers {
    pub raster: u8,
    pub depth_stencil: u16,
}
