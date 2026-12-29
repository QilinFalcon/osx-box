//! What the layer requires of the host it runs in.

use crate::memory::how_bytes_lie::PutAheadOfTime;
use crate::pass::host::{BytesOfTheGame, PassHost};
use crate::translation::view_entries::BitsOfTheStrideWord;
use graphics_layer_metal::memory_by_address::ProgramsReadMemory;
use graphics_layer_metal::samplers_of_the_layer::ProgramsReadSamplers;
use graphics_layer_metal::streamed_textures_of_the_layer::StreamedTextureMaker;
use graphics_layer_metal::view_heap::ProgramsReadViews;

/// What the host supplies to the layer: what its passes, clears, copies, textures and the
/// showing of a frame go through. Each is a row of the README's table "What we take from
/// WinMac".
#[derive(Clone, Copy, Debug, Default)]
pub struct HostServices {
    /// What the host supplies for passes of the layer (`crate::pass::host`).
    pub pass_host: Option<&'static dyn PassHost>,
    /// What the host's loader passes on of the game's memory.
    pub memory: Option<MemoryOfTheHost>,
    /// Who makes the streamed textures of the layer: the layer's own native library
    /// (`platform::metal_queue::OneQueue::library`). The host makes none.
    pub streamed_textures: Option<&'static (dyn StreamedTextureMaker + Sync)>,
    /// What the host does for the samplers of the layer.
    pub samplers: Option<SamplersOfTheHost>,
    /// What the host does for the layer's heap of views.
    pub views: Option<ViewsOfTheHost>,
}

/// What the host does for the layer's heap of views (`super::heap_of_views`): it has the
/// translation of the programs. The game's calls that make records arrive at the layer's own
/// device (`crate::platform::view_records`).
#[derive(Clone, Copy, Debug)]
pub struct ViewsOfTheHost {
    /// What the translated programs do with the heap of views: one answer for the whole
    /// translation. Nothing while the host has no device to ask.
    pub programs_read_views: fn() -> Option<ProgramsReadViews>,
    /// What they do with the table they find the game's memory by: as above.
    pub programs_read_memory: fn() -> Option<ProgramsReadMemory>,
    /// The two bits of a stride word they read for a format of whole numbers.
    pub bits_of_the_stride_word: fn() -> BitsOfTheStrideWord,
}

/// What the host does for the samplers of the layer (`super::samplers_of_the_layer`): it
/// has the translation of the programs.
#[derive(Clone, Copy, Debug)]
pub struct SamplersOfTheHost {
    /// What the translated programs do with samplers, on this GPU: one answer for the whole
    /// translation. Nothing while the host has no device to ask.
    pub programs_read_samplers: fn() -> Option<ProgramsReadSamplers>,
    /// Which entry of sga's table the ground's materials read their textures with.
    pub sampler_of_the_ground: u32,
    /// The player's wish, 1 to 16: the anisotropy that sampler has at least. 1 leaves it as the
    /// game says; every other sampler always is.
    pub least_anisotropy: u8,
}

/// What the host's loader does for the book of the game's memory
/// (`super::memory_of_the_game`). The loader gives the game its memory and stays the host's
/// (docs/goal.md): it passes on what the game did with memory, and nothing it worked out.
#[derive(Clone, Copy, Debug)]
pub struct MemoryOfTheHost {
    /// From now on the host calls these, each inside the game's call it tells of.
    pub tell: fn(MemoryToldToTheLayer),
}

#[derive(Clone, Copy, Debug)]
pub struct MemoryToldToTheLayer {
    /// The game has reserved these addresses to map views of sections into.
    pub reserved: fn(reservation: BytesOfTheGame),
    /// The game has committed these pages, and they are readable and writable.
    pub committed: fn(commit: BytesOfTheGame),
    /// The game takes these addresses away (a release, a decommit, an unmap): told before
    /// the pages go, with the whole of what goes.
    pub taken_away: fn(bytes: BytesOfTheGame),
    /// The game takes a section of physical pages of that many bytes: the layer makes the
    /// buffer whose pages they are, and the host maps the game's views onto those pages.
    /// Nothing where the layer has none: the host then gives the section pages of its own,
    /// which the GPU never reads.
    pub section_taken: fn(byte_count: u64) -> Option<SectionOfTheLayer>,
    /// The game has freed the section, and no view of it stands.
    pub section_freed: fn(handle: u64),
    /// The game has mapped `view` onto the pages of the section from `offset` on.
    pub view_mapped: fn(view: BytesOfTheGame, section: u64, offset: u64),
    /// The host is about to put bytes of a file there, at an address of the game's or at the
    /// pages' own, on a thread the game does not wait on: this may take a while.
    pub about_to_bring: fn(bytes: BytesOfTheGame),
    /// The host has read these bytes from a file, at an address of the game's or at the pages'
    /// own, and not yet told the game so. `put`: they are a texture's whose levels were put
    /// otherwise than the console has them.
    pub brought: fn(bytes: BytesOfTheGame, put: Option<PutAheadOfTime>),
}

/// A section the layer made for the host's loader.
#[derive(Clone, Copy, Debug)]
pub struct SectionOfTheLayer {
    /// What the host names the section by when it tells of a view or of its end.
    pub handle: u64,
    /// Where the section's pages are in this process.
    pub bytes: u64,
}
