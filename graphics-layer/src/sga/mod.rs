//! What sga is, as far as the layer knows it: the methods of its interface, the functions called
//! directly, and the meaning of its values. Nothing here knows where anything is in the image.

pub mod direct_functions;
pub mod interface;

/// What the layer does when the game calls a piece of sga.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    /// Answered by this layer's own code (after its answers were compared with the game's).
    Implemented,
    /// Left to the game's code for good: it only edits the context's memory, which the layer reads.
    Forwarded,
    /// Carries GPU work or meaning the layer must own to drive Metal itself, and does not yet.
    /// Until then the call goes to the game's code.
    Missing,
}

/// A resource state as the game numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceState(pub u8);

impl ResourceState {
    /// A state number is six bits wide wherever sga takes one.
    pub const COUNT: usize = 0x40;
    pub const SHADER_READ: ResourceState = ResourceState(0x01);
    pub const COMPUTE_READ: ResourceState = ResourceState(0x02);
    /// The counts of a draw or a dispatch are read from it: no other reading and no writing.
    pub const READ_AS_A_RECORD: ResourceState = ResourceState(0x06);
    pub const INDEX_BUFFER: ResourceState = ResourceState(0x08);
    pub const VERTEX_BUFFER: ResourceState = ResourceState(0x09);
    /// "Not in use": the contents may be lost and the memory may get another owner.
    pub const END_OF_LIFE: ResourceState = ResourceState(0x1c);

    /// The state in the low bits of a value the game passes.
    pub fn from_call_argument(argument: u32) -> ResourceState {
        ResourceState((argument as usize % Self::COUNT) as u8)
    }
}

/// A depth-stencil resource has two planes with their own states; everything else has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plane {
    First,
    Stencil,
}

impl Plane {
    pub const ALL: [Plane; 2] = [Plane::First, Plane::Stencil];
}

/// A context is recorded into by the graphics queue or by an async compute queue; each kind
/// has its own table of the same methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContextKind {
    Graphics,
    Async,
}

impl ContextKind {
    pub const ALL: [ContextKind; 2] = [ContextKind::Graphics, ContextKind::Async];

    /// The name of a function or field that each kind has its own copy of.
    pub fn name_of_its_own(self, name: &str) -> String {
        match self {
            ContextKind::Graphics => name.to_string(),
            ContextKind::Async => format!("async_{name}"),
        }
    }

    /// The name of this kind's interface in a description.
    pub fn interface_name(self) -> &'static str {
        match self {
            ContextKind::Graphics => "graphics",
            ContextKind::Async => "async",
        }
    }
}
