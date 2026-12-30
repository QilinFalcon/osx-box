//! The shape of a function: its instructions with everything a relink or a moved field changes
//! taken out, so that the same source code gives the same shape in another build.
//!
//! Kept: mnemonics, registers, the form of each operand, small immediates (enum values), and the
//! displacement of indirect calls (method numbers). Left out: addresses, branch targets, field
//! offsets and large immediates. What was left out stays readable per instruction, because
//! field offsets are later read from exactly those operands.

mod extent;
mod hash;
mod token;

pub use extent::certain_extent_of_function;
pub use hash::ShapeHash;
use hash::ShapeHasher;

use crate::image::{Image, Rva};
use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, Mnemonic, OpKind, Register};
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::ops::Range;

const LONG_MODE_BITNESS: u32 = 64;
/// A function without an unwind entry is read up to its first return or jump, and no further than this.
const UNLISTED_FUNCTION_INSTRUCTION_LIMIT: usize = 96;
/// How many instructions the cheap first test of a candidate reads.
pub const PREFIX_INSTRUCTION_COUNT: usize = 16;
/// How many levels of called functions take part in a deep hash.
const NEIGHBOUR_DEPTH: u32 = 2;

/// One instruction of a shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapedInstruction {
    pub rva: Rva,
    pub byte_count: u8,
    /// Everything about the instruction that belongs to the shape.
    token: u64,
    /// The displacement of its memory operand, unless that operand is an address.
    pub memory_displacement: Option<i64>,
    pub immediate: Option<i64>,
    /// How many times its memory operand counts the index register: the scale, and one more
    /// when the base is that same register (`[x + 2*x]` counts it three times).
    pub index_multiple: Option<i64>,
    /// The function a direct call or jump goes to.
    pub direct_target: Option<Rva>,
    /// The data address an instruction-relative operand refers to.
    pub referenced_data: Option<Rva>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionShape {
    pub entry: Rva,
    pub instructions: Vec<ShapedInstruction>,
}

impl FunctionShape {
    /// The hash of this function alone.
    pub fn own_hash(&self) -> ShapeHash {
        hash_of_tokens(self.instructions.iter().map(|instruction| instruction.token))
    }

    pub fn prefix_hash(&self) -> ShapeHash {
        hash_of_tokens(
            self.instructions
                .iter()
                .take(PREFIX_INSTRUCTION_COUNT)
                .map(|instruction| instruction.token),
        )
    }

    pub fn extent(&self) -> Range<Rva> {
        let end = self
            .instructions
            .last()
            .map_or(self.entry, |last| last.rva + Rva::from(last.byte_count));
        self.entry..end
    }

    /// The other functions this one calls or jumps to directly, in the order of the instructions.
    pub fn outside_targets(&self) -> impl Iterator<Item = Rva> + '_ {
        let extent = self.extent();
        self.instructions
            .iter()
            .filter_map(|instruction| instruction.direct_target)
            .filter(move |target| !extent.contains(target))
    }
}

fn hash_of_tokens(tokens: impl Iterator<Item = u64>) -> ShapeHash {
    let mut hasher = ShapeHasher::new();
    tokens.for_each(|token| hasher.write_u64(token));
    hasher.finish()
}

/// The bytes a function occupies, as far as they can be known without running it.
fn function_bytes<'bytes>(image: &Image<'bytes>, entry: Rva) -> Option<(&'bytes [u8], bool)> {
    if !image.is_code(entry) {
        return None;
    }
    if let Some(chunk) = image.function_chunk_starting_at(entry) {
        return image.read(entry, (chunk.end - chunk.start) as usize).map(|bytes| (bytes, true));
    }
    let byte_limit = image
        .next_function_chunk_start(entry)
        .map_or(usize::MAX, |next| (next - entry) as usize);
    image.read_up_to(entry, byte_limit).map(|bytes| (bytes, false))
}

fn ends_unlisted_function(instruction: &Instruction) -> bool {
    matches!(
        instruction.flow_control(),
        FlowControl::Return | FlowControl::UnconditionalBranch | FlowControl::IndirectBranch | FlowControl::Interrupt
    )
}

/// Reads the shape of the function at `entry`, at most `instruction_limit` instructions of it.
fn read_shape(image: &Image<'_>, entry: Rva, instruction_limit: usize) -> Option<FunctionShape> {
    let (bytes, listed) = function_bytes(image, entry)?;
    let instruction_limit = if listed {
        instruction_limit
    } else {
        instruction_limit.min(UNLISTED_FUNCTION_INSTRUCTION_LIMIT)
    };
    let mut decoder = Decoder::with_ip(LONG_MODE_BITNESS, bytes, u64::from(entry), DecoderOptions::NONE);
    let mut instructions = Vec::new();
    let mut pending: Option<Instruction> = None;
    while instructions.len() < instruction_limit {
        let Some(instruction) = pending.take().or_else(|| decoder.can_decode().then(|| decoder.decode())) else {
            break;
        };
        if instruction.is_invalid() {
            break;
        }
        let follower = decoder.can_decode().then(|| decoder.decode());
        let (shaped, follower_used) = token::shape_instruction(image, &instruction, follower.as_ref());
        instructions.push(shaped);
        if !listed && ends_unlisted_function(&instruction) {
            break;
        }
        if !follower_used {
            pending = follower;
        }
    }
    (!instructions.is_empty()).then_some(FunctionShape { entry, instructions })
}

pub fn shape_of_function(image: &Image<'_>, entry: Rva) -> Option<FunctionShape> {
    read_shape(image, entry, usize::MAX)
}

/// The prefix hash of the function at `entry`, without reading the rest of it.
pub fn prefix_hash_of_function(image: &Image<'_>, entry: Rva) -> Option<ShapeHash> {
    read_shape(image, entry, PREFIX_INSTRUCTION_COUNT).map(|shape| shape.prefix_hash())
}

/// Reads shapes once and hashes functions together with what they call.
pub struct ShapeReader<'image, 'bytes> {
    image: &'image Image<'bytes>,
    shapes: HashMap<Rva, Option<std::rc::Rc<FunctionShape>>>,
}

impl<'image, 'bytes> ShapeReader<'image, 'bytes> {
    pub fn new(image: &'image Image<'bytes>) -> Self {
        Self {
            image,
            shapes: HashMap::default(),
        }
    }

    pub fn image(&self) -> &'image Image<'bytes> {
        self.image
    }

    pub fn shape(&mut self, entry: Rva) -> Option<std::rc::Rc<FunctionShape>> {
        let image = self.image;
        self.shapes
            .entry(entry)
            .or_insert_with(|| shape_of_function(image, entry).map(std::rc::Rc::new))
            .clone()
    }

    /// The hash of a function and, in order, of the functions it calls, to a fixed depth.
    /// Two functions with the same instructions that call different code get different hashes.
    pub fn deep_hash(&mut self, entry: Rva) -> Option<ShapeHash> {
        self.deep_hash_to_depth(entry, NEIGHBOUR_DEPTH)
    }

    fn deep_hash_to_depth(&mut self, entry: Rva, depth: u32) -> Option<ShapeHash> {
        let shape = self.shape(entry)?;
        let mut hasher = ShapeHasher::new();
        hasher.write_u64(shape.own_hash().0);
        if depth > 0 {
            for target in shape.outside_targets() {
                let target_hash = self.deep_hash_to_depth(target, depth - 1).map_or(0, |hash| hash.0);
                hasher.write_u64(target_hash);
            }
        }
        Some(hasher.finish())
    }
}

fn is_register_operand(instruction: &Instruction, operand: u32) -> bool {
    instruction.op_kind(operand) == OpKind::Register
}

/// Whether the instruction loads the thread's storage pointer (`mov register, gs:[constant]`).
fn reads_thread_storage(instruction: &Instruction) -> bool {
    instruction.mnemonic() == Mnemonic::Mov
        && instruction.op_count() == 2
        && is_register_operand(instruction, 0)
        && instruction.op_kind(1) == OpKind::Memory
        && instruction.segment_prefix() == Register::GS
        && instruction.memory_base() == Register::None
        && instruction.memory_index() == Register::None
}

#[cfg(test)]
mod tests;
