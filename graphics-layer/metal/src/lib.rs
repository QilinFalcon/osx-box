//! The Metal 4 back end of the layer.
//!
//! Two halves with one narrow crossing between them:
//!
//! - This crate is the Windows side. It writes what Metal reads directly into shared memory
//!   (argument buffers, heap entries: `arguments`, `heap`, `upload`) and records the commands
//!   of one list as words (`list`; a whole render pass: `pass_list`).
//! - `native/metal4_encoder.m` is the native side. It turns the words of one list into Metal 4
//!   calls. It is handed a whole list at a time, so the crossing happens once per list and
//!   never per command.
//!
//! The crate knows Metal's values and nothing else: no game image, no sga. The device, the
//! queue, the pipelines and the order of submission belong to the host that links the native
//! side (in the game: WinMac's native library; in the tests: `native/test_host.m`).

pub mod arguments;
pub mod depth_stencil;
pub mod fast_hash;
pub mod heap;
pub mod library_memory;
pub mod library_target_textures;
pub mod memory_by_address;
pub mod memory_use;
pub mod view_heap;
pub mod counted;
pub mod kept_for_reuse;
pub mod list;
pub mod native_library;
pub mod pass_list;
mod pass_words;
pub mod pipeline_description;
pub mod pixel_format;
pub mod present;
pub mod ray_structures;
pub mod ray_triangles;
pub mod ray_words;
pub mod render_pass;
pub mod sampler;
pub mod samplers_of_the_layer;
pub mod stages;
pub mod streamed_texture;
pub mod streamed_texture_book;
pub mod streamed_textures_of_the_layer;
mod target_words;
pub mod target_texture;
pub mod texture_view;
pub mod textures_over_pages;
pub mod tile_heaps;
pub mod translated_pipeline;
pub mod upload;
pub mod upscale;
mod words;

/// An address in the GPU's address space (`MTLGPUAddress`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GpuAddress(pub u64);

impl GpuAddress {
    pub const NONE: GpuAddress = GpuAddress(0);

    pub fn offset_by(self, byte_count: u64) -> GpuAddress {
        GpuAddress(self.0 + byte_count)
    }
}

/// The address of memory a command reads on the GPU: an index buffer, a vertex buffer.
///
/// Such memory may be somewhere else for the GPU when the list is submitted than when it was
/// recorded, so a recorder leaves the operand open (`Late`): its word stays empty, the recorder
/// says where in the finished words it stands (`list::LateWords`), and whoever submits the
/// list fills it in (`RecordedList::fill`), every time it submits it. The native side leaves
/// out exactly the dispatch or draw that would read a word still empty, counts it, and encodes
/// the rest of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    /// In the word already. Read back from a list that was filled; recorded for memory that is
    /// where it says for the list's whole life: memory of a host of tests
    /// (`Address::known`), and memory of a game under a buffer of the layer's own, which
    /// never moves (`Address::in_a_commit_buffer`).
    Known(KnownAddress),
    /// Filled in when the list is submitted.
    Late,
}

/// An address that stands in a word of a list. Never `GpuAddress::NONE`: that is the empty word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KnownAddress(GpuAddress);

impl KnownAddress {
    pub fn gpu_address(self) -> GpuAddress {
        self.0
    }
}

impl Address {
    /// For the tests' host only, which owns the memory it names until the GPU has finished the
    /// list: the feature of the GPU tests gives it, and no other build has it.
    #[cfg(any(test, feature = "gpu-tests"))]
    pub const fn known(address: GpuAddress) -> Address {
        Address::Known(KnownAddress(address))
    }

    /// For bytes under a buffer the layer made over a commit of the game's memory
    /// (`commit_buffers`): the buffer's address plus the offset. Such a buffer stands until
    /// the last list that could name it has run. Nothing for the empty word.
    pub fn in_a_commit_buffer(address: GpuAddress) -> Option<Address> {
        (address != GpuAddress::NONE).then_some(Address::Known(KnownAddress(address)))
    }

    /// What a submitter filled in, or nothing while the word is open.
    pub fn filled(self) -> Option<GpuAddress> {
        match self {
            Address::Known(known) => Some(known.0),
            Address::Late => None,
        }
    }

    /// The word of an operand: empty while the address is open.
    pub(crate) fn word(self) -> u64 {
        self.filled().unwrap_or(GpuAddress::NONE).0
    }

    pub(crate) fn from_word(word: u64) -> Address {
        if word == GpuAddress::NONE.0 {
            Address::Late
        } else {
            Address::Known(KnownAddress(GpuAddress(word)))
        }
    }

    /// Whether the address is a multiple of `byte_count`; an open one passes.
    pub(crate) fn is_aligned_to(self, byte_count: u64) -> bool {
        self.filled().is_none_or(|address| address.0.is_multiple_of(byte_count))
    }
}
