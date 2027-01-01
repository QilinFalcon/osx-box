//! What every translated program takes for granted of the layer: the sizes of the tables it
//! reads, one answer for the whole translation.
use super::converter::Target;
use graphics_layer::translation::view_entries::BitsOfTheStrideWord;
use graphics_layer_metal::memory_by_address::ProgramsReadMemory;
use graphics_layer_metal::samplers_of_the_layer::ProgramsReadSamplers;
use graphics_layer_metal::view_heap::ProgramsReadViews;
use hayt_shader::emit;

pub fn views() -> ProgramsReadViews {
    ProgramsReadViews {
        heap_entry_count: emit::HEAP_VIEWS,
        null_buffer_for_reading: emit::NULL_BUFFER_VIEW,
        null_buffer_for_writing: emit::NULL_BUFFER_VIEW - 1,
    }
}

/// The table that says where the game's memory is. Its shape is the translator's
/// (`pagetable`, which is not among what is kept): blocks of 4096 pages of 64 KiB, named by a
/// first level of 4096 words, 512 of them beside the one for no memory.
pub fn memory() -> ProgramsReadMemory {
    const PAGE_BYTE_COUNT_LOG2: u32 = 16;
    const PAGES_OF_A_BLOCK: u32 = 4096;
    const BLOCK_COUNT: u32 = 512;
    let bits_of_written_pages = (BLOCK_COUNT + 1) * PAGES_OF_A_BLOCK;
    ProgramsReadMemory {
        page_byte_count_log2: PAGE_BYTE_COUNT_LOG2,
        pages_of_a_region_log2: PAGES_OF_A_BLOCK.ilog2(),
        region_count: 4096,
        blocks_beside_the_null_block: BLOCK_COUNT,
        written_pages_byte_count: (bits_of_written_pages / u8::BITS).next_multiple_of(1 << PAGE_BYTE_COUNT_LOG2) as usize,
        locks_byte_count: emit::VIEW_WRITES_BYTES as usize,
    }
}

pub fn samplers(target: Target) -> ProgramsReadSamplers {
    ProgramsReadSamplers { heap_entry_count: emit::HEAP_SAMPLERS, adding_the_bias_of_the_entry: target.programs_add_the_bias() }
}

pub fn bits_of_the_stride_word() -> BitsOfTheStrideWord {
    BitsOfTheStrideWord { whole_numbers: emit::VIEW_INTEGER, with_a_sign: emit::VIEW_SIGNED }
}
