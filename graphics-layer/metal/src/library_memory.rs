//! The entries of the layer's native library for what is made and kept by handle
//! (`native/library_memory.h`): memory the GPU reads as the CPU has it, and the textures and
//! samplers a heap of views and a heap of samplers hold. Each makes one object and decides
//! nothing; whoever asks holds the handle and gives it back.
use crate::GpuAddress;
use crate::list::BufferHandle;
use crate::native_library::{Entry, NativeLibrary, SharedBuffer};
use crate::depth_stencil::{DEPTH_STENCIL_WORD_COUNT, DepthStencilStatus};
use crate::render_pass::{DepthStencilDescription, DepthStencilStateHandle};
use std::num::NonZeroU64;
use std::ptr::NonNull;
use crate::pixel_format::ColourPixelFormat;
use crate::render_pass::TextureHandle;
use crate::sampler::{SAMPLER_WORD_COUNT, SamplerStatus};
use crate::samplers_of_the_layer::{EntriesMemory, SamplerMaker};
use crate::view_heap::{HeapMemory, HeapTextureStatus, KindOfNumbers, TEXTURE_BUFFER_TEXEL_BYTE_COUNT, TextureShape, ViewHeapMaker};

/// Why there is no buffer over pages (`SeamsBufferOverPagesStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBufferOverPages {
    /// No byte, or the range does not start and end on a page of the system.
    NotWholePages = 1,
    TooLongForTheDevice = 2,
    /// A page of the range is not readable and writable.
    RefusedByTheDevice = 3,
    /// A word the library does not have.
    NotAnswered = 4,
}

impl NoBufferOverPages {
    pub const ALL: [Self; 4] = [Self::NotWholePages, Self::TooLongForTheDevice, Self::RefusedByTheDevice, Self::NotAnswered];

    pub const fn in_words(self) -> &'static str {
        match self {
            Self::NotWholePages => "no byte, or not whole pages",
            Self::TooLongForTheDevice => "longer than the device's longest buffer",
            Self::RefusedByTheDevice => "refused by the device (a page without access)",
            Self::NotAnswered => "the library did not answer",
        }
    }

    pub fn of_word(word: u64) -> Self {
        Self::ALL.into_iter().find(|status| *status as u64 == word).unwrap_or(Self::NotAnswered)
    }
}

/// Why there is no texture buffer (`SeamsTextureBufferStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTextureBuffer {
    /// No texel, or the buffer does not hold that many from that byte.
    OutsideItsBuffer = 1,
    /// The bytes begin where the device lets no texture buffer of the format begin.
    NotWhereOneCanBegin = 2,
    RefusedByTheDevice = 3,
    NotAnswered = 4,
}

impl NoTextureBuffer {
    pub const ALL: [Self; 4] = [Self::OutsideItsBuffer, Self::NotWhereOneCanBegin, Self::RefusedByTheDevice, Self::NotAnswered];

    pub fn of_word(word: u64) -> Self {
        Self::ALL.into_iter().find(|status| *status as u64 == word).unwrap_or(Self::NotAnswered)
    }
}

/// A buffer, held once by whoever asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeBuffer {
    pub buffer: BufferHandle,
    pub gpu_address: GpuAddress,
}

/// A texture, held once by whoever asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeTexture {
    pub texture: TextureHandle,
    /// What an entry of a heap of views names it by; never 0.
    pub resource_id: u64,
}

/// The bytes a texture buffer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TexelsOfABuffer {
    pub byte_offset: u64,
    pub texel_count: u64,
    pub format: ColourPixelFormat,
    /// Programs write through it too.
    pub written: bool,
}

impl TexelsOfABuffer {
    pub fn byte_count(&self) -> u64 {
        self.texel_count.saturating_mul(self.format.byte_count_of_a_texel())
    }
}

#[repr(C)]
#[derive(Default)]
struct BufferOverPagesWords {
    address: u64,
    byte_count: u64,
    status: u64,
    buffer: u64,
    gpu_address: u64,
}

#[repr(C)]
#[derive(Default)]
struct SectionWords {
    byte_count: u64,
    buffer: u64,
    gpu_address: u64,
    bytes: u64,
}

#[repr(C)]
#[derive(Default)]
struct RangeOfAddressesWords {
    byte_count: u64,
    buffer: u64,
    gpu_address: u64,
    longest: u64,
}

#[repr(C)]
struct MapTilesWords {
    range: u64,
    section: u64,
    tiles: *const TilesMapped,
    count: u64,
    are_mapped: u64,
}

/// A tile of a range of addresses and of a section.
pub const TILE_BYTE_COUNT: u64 = 0x1_0000;

/// Tiles of a range that show tiles of a section, in the same order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilesMapped {
    pub first_tile: u64,
    pub tile_count: u64,
    /// Nothing is shown where no section is named; then this says nothing.
    pub first_tile_in_the_section: u64,
}

#[repr(C)]
#[derive(Default)]
struct TextureBufferWords {
    buffer: u64,
    byte_offset: u64,
    texel_count: u64,
    texel_byte_count: u64,
    pixel_format: u64,
    written: u64,
    status: u64,
    texture: u64,
    resource_id: u64,
}

#[repr(C)]
#[derive(Default)]
struct TextureOfNothingWords {
    shape: u64,
    numbers: u64,
    status: u64,
    texture: u64,
    resource_id: u64,
}

#[repr(C)]
struct DepthStencilStateWords {
    words: [u64; DEPTH_STENCIL_WORD_COUNT],
    status: u64,
    state: u64,
}

#[repr(C)]
struct SamplerWords {
    words: [u64; SAMPLER_WORD_COUNT],
    status: u64,
    sampler: u64,
    resource_id: u64,
}

/// Four numbers of 32 bits a texel, as a program reads them.
const fn format_of_four_numbers(numbers: KindOfNumbers) -> ColourPixelFormat {
    match numbers {
        KindOfNumbers::Fractions => ColourPixelFormat::Rgba32Float,
        KindOfNumbers::WholeWithoutSign => ColourPixelFormat::Rgba32Uint,
        KindOfNumbers::WholeWithSign => ColourPixelFormat::Rgba32Sint,
    }
}

impl NativeLibrary {
    /// The buffer over `[address, address + byte_count)`: the same pages, no copy. It is in
    /// no residency set.
    ///
    /// # Safety
    /// The range is memory of this process that is nobody's to move while the call runs.
    pub unsafe fn buffer_over_pages(&self, address: u64, byte_count: u64) -> Result<MadeBuffer, NoBufferOverPages> {
        let mut words = BufferOverPagesWords { address, byte_count, ..Default::default() };
        self.enter(Entry::BufferOverPages, &mut words);
        if words.status != 0 || words.buffer == 0 {
            return Err(NoBufferOverPages::of_word(words.status));
        }
        Ok(MadeBuffer { buffer: BufferHandle(words.buffer), gpu_address: GpuAddress(words.gpu_address) })
    }

    /// Whole tiles of zeroed pages, shared with the CPU, that a range of addresses can show.
    /// Resident only from `make_resident` on. Its maker gives it back.
    pub fn section(&self, byte_count: u64) -> Option<SharedBuffer> {
        let mut words = SectionWords { byte_count, ..Default::default() };
        self.enter(Entry::Section, &mut words);
        let bytes = NonNull::new(words.bytes as *mut u8)?;
        (words.buffer != 0).then_some(SharedBuffer { handle: BufferHandle(words.buffer), address: GpuAddress(words.gpu_address), bytes })
    }

    /// Addresses for the GPU with nothing behind them yet, resident from their making: a read
    /// gives 0 and a write is dropped where no tile is mapped (`map_tiles`).
    pub fn range_of_addresses(&self, byte_count: u64) -> Option<MadeBuffer> {
        let mut words = RangeOfAddressesWords { byte_count, ..Default::default() };
        self.enter(Entry::RangeOfAddresses, &mut words);
        (words.buffer != 0).then_some(MadeBuffer { buffer: BufferHandle(words.buffer), gpu_address: GpuAddress(words.gpu_address) })
    }

    /// How many bytes a range of addresses can have, in whole tiles.
    pub fn longest_range_of_addresses(&self) -> u64 {
        let mut words = RangeOfAddressesWords::default();
        self.enter(Entry::RangeOfAddresses, &mut words);
        words.longest
    }

    /// The tiles of `range` show those of `section`, or nothing, for every commit made from now
    /// on. No two of `tiles` name the same tile of the range. False, and nothing changes, where
    /// they run past the end of either.
    ///
    /// # Safety
    /// `range` is of `range_of_addresses` and `section` of `section`, neither given back; a
    /// section goes back only when no range shows it any more.
    pub unsafe fn map_tiles(&self, range: BufferHandle, section: Option<BufferHandle>, tiles: &[TilesMapped]) -> bool {
        let mut words = MapTilesWords {
            range: range.0,
            section: section.map_or(0, |section| section.0),
            tiles: tiles.as_ptr(),
            count: tiles.len() as u64,
            are_mapped: 0,
        };
        self.enter(Entry::MapTiles, &mut words);
        words.are_mapped != 0
    }

    /// The depth-stencil state of `description`. It stands as long as the device; whoever
    /// asks keeps the handle and asks once for a description.
    pub fn depth_stencil_state(&self, description: &DepthStencilDescription) -> Result<DepthStencilStateHandle, DepthStencilStatus> {
        let mut words = DepthStencilStateWords { words: description.words(), status: 0, state: 0 };
        self.enter(Entry::DepthStencilState, &mut words);
        match (words.status, NonZeroU64::new(words.state)) {
            (0, Some(state)) => Ok(DepthStencilStateHandle(state)),
            (status, _) => Err(DepthStencilStatus::of_word(status)),
        }
    }

    /// A texture buffer that shows `texels` of `over` and holds no bytes of its own.
    ///
    /// # Safety
    /// `over` is a buffer the library made that was not given back.
    pub unsafe fn texture_buffer(&self, over: BufferHandle, texels: TexelsOfABuffer) -> Result<MadeTexture, NoTextureBuffer> {
        let mut words = TextureBufferWords {
            buffer: over.0,
            byte_offset: texels.byte_offset,
            texel_count: texels.texel_count,
            texel_byte_count: texels.format.byte_count_of_a_texel(),
            pixel_format: texels.format.metal_number(),
            written: texels.written.into(),
            ..Default::default()
        };
        self.enter(Entry::TextureBuffer, &mut words);
        if words.status != 0 || words.texture == 0 || words.resource_id == 0 {
            return Err(NoTextureBuffer::of_word(words.status));
        }
        Ok(MadeTexture { texture: TextureHandle(words.texture), resource_id: words.resource_id })
    }
}

impl ViewHeapMaker for NativeLibrary {
    fn memory(&self, byte_count: usize) -> Option<HeapMemory> {
        let made = self.make_shared_buffer(byte_count as u64)?;
        Some(HeapMemory { bytes: made.bytes, gpu_address: made.address, buffer: made.handle.0 })
    }

    fn texture_of_nothing(&self, shape: TextureShape, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
        let mut words = TextureOfNothingWords { shape: shape as u64, numbers: numbers as u64, ..Default::default() };
        self.enter(Entry::TextureOfNothing, &mut words);
        match (words.status, words.texture, words.resource_id) {
            (0, 0, _) | (0, _, 0) => Err(HeapTextureStatus::NotAnswered),
            (0, _, resource_id) => Ok(resource_id),
            (status, ..) => Err(HeapTextureStatus::of_word(status)),
        }
    }

    fn texture_buffer_over(&self, memory: &HeapMemory, texel_count: usize, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
        const _: () = assert!(TEXTURE_BUFFER_TEXEL_BYTE_COUNT == 16);
        let texels = TexelsOfABuffer {
            byte_offset: 0,
            texel_count: texel_count as u64,
            format: format_of_four_numbers(numbers),
            written: false,
        };
        // SAFETY: the memory of a heap of views is a buffer `memory` above made, never given back.
        match unsafe { self.texture_buffer(BufferHandle(memory.buffer), texels) } {
            Ok(made) => Ok(made.resource_id),
            Err(NoTextureBuffer::OutsideItsBuffer | NoTextureBuffer::NotWhereOneCanBegin) => Err(HeapTextureStatus::OutsideItsBuffer),
            Err(NoTextureBuffer::RefusedByTheDevice) => Err(HeapTextureStatus::RefusedByTheDevice),
            Err(NoTextureBuffer::NotAnswered) => Err(HeapTextureStatus::NotAnswered),
        }
    }
}

impl SamplerMaker for NativeLibrary {
    fn sampler(&self, words: [u64; SAMPLER_WORD_COUNT]) -> Result<u64, SamplerStatus> {
        let mut words = SamplerWords { words, status: 0, sampler: 0, resource_id: 0 };
        self.enter(Entry::Sampler, &mut words);
        match (words.status, words.sampler, words.resource_id) {
            (0, 0, _) | (0, _, 0) => Err(SamplerStatus::NotAnswered),
            (0, _, resource_id) => Ok(resource_id),
            (status, ..) => Err(SamplerStatus::of_word(status)),
        }
    }

    fn memory_for_entries(&self, byte_count: usize) -> Option<EntriesMemory> {
        let made = self.make_shared_buffer(byte_count as u64)?;
        Some(EntriesMemory { bytes: made.bytes, gpu_address: made.address })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_have_the_same_numbers() {
        let entries = include_str!("../native/library_memory.h");
        let memory = include_str!("../native/metal4_memory.h");
        for (header, name, number) in [
            (entries, "GRAPHICS_LAYER_LIBRARY_BUFFER_OVER_PAGES", Entry::BufferOverPages as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_TEXTURE_BUFFER", Entry::TextureBuffer as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_TEXTURE_OF_NOTHING", Entry::TextureOfNothing as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_SAMPLER", Entry::Sampler as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_SECTION", Entry::Section as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_RANGE_OF_ADDRESSES", Entry::RangeOfAddresses as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_MAP_TILES", Entry::MapTiles as u64),
            (memory, "GRAPHICS_LAYER_TILE_OF_A_RANGE_BYTE_COUNT", TILE_BYTE_COUNT),
            (entries, "GRAPHICS_LAYER_LIBRARY_SAMPLER_WORD_COUNT", SAMPLER_WORD_COUNT as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_STATE", Entry::DepthStencilState as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_DEPTH_STENCIL_WORD_COUNT", DEPTH_STENCIL_WORD_COUNT as u64),
            (memory, "SeamsBufferOverPagesMade", 0),
            (memory, "SeamsBufferOverPagesNotWholePages", NoBufferOverPages::NotWholePages as u64),
            (memory, "SeamsBufferOverPagesTooLongForTheDevice", NoBufferOverPages::TooLongForTheDevice as u64),
            (memory, "SeamsBufferOverPagesRefusedByTheDevice", NoBufferOverPages::RefusedByTheDevice as u64),
            (memory, "SeamsBufferOverPagesStatusCount", NoBufferOverPages::NotAnswered as u64),
            (memory, "SeamsTextureBufferMade", 0),
            (memory, "SeamsTextureBufferOutsideItsBuffer", NoTextureBuffer::OutsideItsBuffer as u64),
            (memory, "SeamsTextureBufferNotWhereOneCanBegin", NoTextureBuffer::NotWhereOneCanBegin as u64),
            (memory, "SeamsTextureBufferRefusedByTheDevice", NoTextureBuffer::RefusedByTheDevice as u64),
            (memory, "SeamsTextureBufferStatusCount", NoTextureBuffer::NotAnswered as u64),
        ] {
            let hexadecimal = format!("{name} = {number:#x}");
            let line = format!("{name} = {number}");
            assert!(header.contains(&line) || header.contains(&hexadecimal), "{line}");
        }
    }

    #[test]
    fn a_word_the_library_does_not_have_is_no_answer() {
        assert_eq!(NoBufferOverPages::of_word(1), NoBufferOverPages::NotWholePages);
        assert_eq!(NoBufferOverPages::of_word(0), NoBufferOverPages::NotAnswered);
        assert_eq!(NoBufferOverPages::of_word(9), NoBufferOverPages::NotAnswered);
        assert_eq!(NoTextureBuffer::of_word(2), NoTextureBuffer::NotWhereOneCanBegin);
        assert_eq!(NoTextureBuffer::of_word(0), NoTextureBuffer::NotAnswered);
    }

    #[test]
    fn the_bytes_a_texture_buffer_shows_are_its_texels_times_their_size() {
        let texels = TexelsOfABuffer { byte_offset: 64, texel_count: 3, format: ColourPixelFormat::Rgba32Uint, written: false };
        assert_eq!(texels.byte_count(), 48);
    }
}
