//! What ray tracing needs from the rest of the layer: memory with residency, and the order of
//! the game's lists. Two small things, so that nothing here knows how the base keeps its
//! queue or the game's memory.

use super::memory::GameRange;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::list::{BufferHandle, Command, UploadOffset};
use graphics_layer_metal::ray_structures::{StructureHandle, StructureMaker};
use std::ptr::NonNull;

pub use crate::submission::lists_of_the_game::Moment;

/// The list the game named in a call, by the game's own name for it. Only the base knows
/// which list of the layer that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ListOfTheGame(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOnTheGpu {
    Read,
    Written,
}

/// Memory of the layer's own that the CPU writes and the GPU reads and writes: zeroed when
/// made, resident for every list from then on, at one address for its whole life.
#[derive(Clone, Copy, Debug)]
pub struct LayerBuffer {
    pub handle: BufferHandle,
    pub address: GpuAddress,
    pub byte_count: u64,
    /// Writable for `byte_count` bytes until the buffer is given back.
    pub bytes: NonNull<u8>,
}

// SAFETY: the bytes are memory of a buffer of the base's that stays where it is until the
// buffer is given back; no thread owns it. Whoever holds the `LayerBuffer` says who writes.
unsafe impl Send for LayerBuffer {}

impl LayerBuffer {
    /// Copies `bytes` to `offset`. False, and nothing written, if they would not lie inside.
    pub fn write(&self, offset: u64, bytes: &[u8]) -> bool {
        let inside = offset.checked_add(bytes.len() as u64).is_some_and(|end| end <= self.byte_count);
        if inside {
            // SAFETY: the base gave `byte_count` writable bytes at `self.bytes` that stay until
            // the buffer is given back, and the range was just held against that count. Bytes a
            // list already committed may read are never written here: the callers write only
            // ranges nothing recorded names yet.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.bytes.as_ptr().add(offset as usize), bytes.len()) };
        }
        inside
    }

    /// Eight bytes at `offset` as the GPU last left them; nothing outside the buffer.
    pub fn u64_at(&self, offset: u64) -> Option<u64> {
        let inside = offset.checked_add(8).is_some_and(|end| end <= self.byte_count);
        // SAFETY: as in `write`; a read of bytes the GPU may be writing gives some value, which
        // the caller holds against its own bounds before it uses it.
        inside.then(|| unsafe { self.bytes.as_ptr().add(offset as usize).cast::<u64>().read_unaligned() })
    }
}

pub trait Base: StructureMaker {
    // Memory with residency.

    /// Where the GPU has this range of the game's memory, all of it, resident for the list in
    /// hand until that list has run. Nothing if any byte of it is not memory the GPU has: the
    /// caller then records nothing that names it.
    fn resident(&mut self, list: ListOfTheGame, range: GameRange, how: UseOnTheGpu) -> Option<GpuAddress>;
    fn make_buffer(&mut self, byte_count: u64) -> Option<LayerBuffer>;
    /// Addresses of `byte_count` bytes at one place for the GPU, with no memory behind them yet: a read gives 0
    /// and a write is dropped until `make_step` put memory there. Nothing where the base has no such buffer.
    fn make_stepped_buffer(&mut self, _byte_count: u64) -> Option<(BufferHandle, GpuAddress)> {
        None
    }
    /// Zeroed memory behind `byte_count` bytes of `stepped` from `first_byte` on, both whole tiles, for every
    /// list committed from now on. The same bytes for the CPU, as long as the process.
    fn make_step(&mut self, _stepped: BufferHandle, _first_byte: u64, _byte_count: u64) -> Option<NonNull<u8>> {
        None
    }
    /// Called only when every commit that may name it has run.
    fn give_back_buffer(&mut self, buffer: BufferHandle);
    fn give_back_structure(&mut self, structure: StructureHandle);

    // The order of the game's lists.

    /// Appends a command to the work of the game's call on `list`, which runs at the place of
    /// the call. False if there is no such list: the caller then gives up the whole call.
    fn record(&mut self, list: ListOfTheGame, command: Command) -> bool;
    /// A piece of that work's upload bytes holding `bytes`.
    fn upload(&mut self, list: ListOfTheGame, bytes: &[u8]) -> Option<UploadOffset>;
    /// The game's call on `list` is answered: what was recorded for it stands in the list.
    fn call_ended(&mut self, list: ListOfTheGame);
    /// Now. No list recorded from here on names what the caller has taken away before it
    /// asked; the lists recorded so far may, and none of them has a commit yet.
    fn moment(&mut self) -> Moment;
    /// The last moment such that every list recorded by then has run on the GPU, or never
    /// will.
    fn lists_run_up_to(&self) -> Moment;
}
