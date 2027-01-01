//! What a program reads through the heap of views and the table of memory by address, on the
//! GPU: every slot the layer writes can be read the way a translated program reads it without
//! a fault. The guards themselves (no entry with the texture id 0, no write past the heap) are
//! tested without a GPU in `view_heap` and `memory_by_address`.
//!
//! The kernel reads as a translated program does: a texture by the id in its entry, the bytes
//! of a buffer only below the byte count in its entry, memory by address through the table,
//! a view with a format through the texture buffer of the book of commits.
//!
//! Short and bounded on purpose: one process, one test, a memory cap, two dispatches of one
//! thread, no loop in the shader, and a stop at the first GPU error or timeout.
//!   cargo test --offline --features gpu-tests --test gpu_view_heap
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

#[allow(dead_code, reason = "the writer of records is for the tests of lists that read counts from one")]
mod gpu_host;

use gpu_host::{SeamsTestList, SeamsTestRun, SharedBuffer, TIMEOUT_MILLISECONDS, TestHost, compute_pipeline};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::{Argument, ArgumentLayout, ArgumentTableIndex, ArgumentValue};
use graphics_layer_metal::heap::HeapEntry;
use graphics_layer_metal::library_memory::NoTextureBuffer;
use graphics_layer_metal::list::{Command, ListRecorder, PipelineHandle, RecordedList};
use graphics_layer_metal::memory_by_address::{MemoryByAddress, ProgramsReadMemory};
use graphics_layer_metal::pixel_format::ColourPixelFormat;
use graphics_layer_metal::view_heap::{
    HeapMemory, HeapTextureStatus, InASlot, KindOfNumbers, ProgramsReadViews, TextureShape, ViewHeap, ViewHeapMaker, WORDS_READ_AS_NUMBERS,
};
use std::ffi::c_void;

const PROGRAMS: ProgramsReadViews = ProgramsReadViews {
    heap_entry_count: 64,
    null_buffer_for_reading: 62,
    null_buffer_for_writing: 61,
};
const MEMORY: ProgramsReadMemory = ProgramsReadMemory {
    page_byte_count_log2: 16,
    pages_of_a_region_log2: 4,
    region_count: 64,
    blocks_beside_the_null_block: 2,
    written_pages_byte_count: 64,
    locks_byte_count: 64,
};

const SLOT_NOBODY_NAMED: u32 = 3;
const SLOT_OF_NO_VOLUME: u32 = 4;
const SLOT_OF_NO_CUBES: u32 = 5;
const SLOT_OF_NO_SAMPLES: u32 = 6;
const SLOT_OF_THE_MEMORY: u32 = 7;
const SLOT_OF_MEMORY_THAT_GOES: u32 = 8;
const SLOT_OF_TYPED_WORDS: u32 = 9;
const SLOT_OF_TYPED_BYTES: u32 = 10;

/// The commit the typed views lie in: whole pages of this system.
const COMMIT_BYTE_COUNT: usize = 64 << 10;
const TYPED_WORDS_BEGIN_AT_BYTE: usize = 64;
const TYPED_WORDS_TEXEL_COUNT: u64 = 256;
const TYPED_WORD_READ: usize = 3;
const TYPED_BYTES_TEXEL_COUNT: u64 = 16;
const TEXEL_OF_BYTES_READ: usize = 2;
/// The bit a stride word has for a format of whole numbers, as this test's programs read it.
const WHOLE_NUMBERS: u32 = 1 << 31;

const WORD_BYTE_COUNT: usize = 4;
const WORDS_OF_THE_MEMORY: usize = 1024;
const WORD_READ: usize = 5;
const STRIDE_OF_WORDS: u32 = WORD_BYTE_COUNT as u32;
/// Where the game has the memory of slot 7, in its own addresses.
const START_IN_THE_GAME: u64 = 5 << 20;
const ADDRESS_NAMED: u64 = START_IN_THE_GAME + (WORD_READ * WORD_BYTE_COUNT) as u64;
const ADDRESS_NOBODY_NAMED: u64 = (9 << 20) + 20;
const ADDRESS_PAST_THE_REGIONS: u64 = (1 << 32) + 20;

const RAN_TO_THE_END: u32 = 0x00C0_FFEE;
const ANSWER_COUNT: usize = 14;

fn shader_source() -> String {
    format!(
        r#"
#include <metal_stdlib>
using namespace metal;
struct EntryOfABuffer {{ ulong address; texture_buffer<uint> typed; ulong byte_count; }};
struct EntryOfFractions {{ ulong address; texture_buffer<float> typed; ulong byte_count; }};
struct EntryFlat {{ ulong address; texture2d<float> shown; ulong least_level; }};
struct EntryVolume {{ ulong address; texture3d<uint> shown; ulong least_level; }};
struct EntryCubes {{ ulong address; texturecube_array<int> shown; ulong least_level; }};
struct EntrySamples {{ ulong address; texture2d_ms<float> shown; ulong least_level; }};
struct Arguments {{
    uint named_low; uint nobody_named_low; uint past_the_regions_low; uint past_the_regions_high;
    device const uint *strides; device const uint *table; device uint *answers;
}};
static uint word_of_a_buffer(device const EntryOfABuffer *heap, uint slot, uint byte_offset) {{
    if (ulong(byte_offset) + 4 > heap[slot].byte_count) {{ return 0; }}
    return ((device const uint *)heap[slot].address)[byte_offset / 4];
}}
static uint word_by_address(device const EntryOfABuffer *heap, device const uint *table, ulong address) {{
    ulong page = address >> {page_log2};
    ulong region = page >> {region_log2};
    uint pair = {pair_of_nothing};
    uint low_word_of_start = 0;
    if (region < {region_count}) {{
        ulong block = table[region];
        ulong word = {region_count} + ((block << {region_log2}) + (page & {region_mask})) * 2;
        pair = table[word];
        low_word_of_start = table[word + 1];
    }}
    return word_of_a_buffer(heap, pair, uint(address) - low_word_of_start);
}}
kernel void read_the_heap(device const EntryOfABuffer *heap [[buffer(0)]], constant Arguments &arguments [[buffer(2)]]) {{
    device uint *answers = arguments.answers;
    answers[0] = as_type<uint>(((device const EntryFlat *)heap)[{nobody}].shown.read(uint2(0, 0)).x);
    answers[1] = ((device const EntryVolume *)heap)[{no_volume}].shown.read(uint3(0, 0, 0)).x;
    answers[2] = uint(((device const EntryCubes *)heap)[{no_cubes}].shown.read(uint2(0, 0), 0, 0).x);
    answers[3] = ((device const EntrySamples *)heap)[{no_samples}].shown.get_width() * 16
        + ((device const EntrySamples *)heap)[{no_samples}].shown.get_num_samples();
    answers[4] = heap[{memory}].typed.read(uint(1)).x;
    answers[5] = word_of_a_buffer(heap, {memory}, {byte_read});
    answers[6] = word_of_a_buffer(heap, {goes}, {byte_read});
    answers[7] = arguments.strides[{goes}];
    answers[8] = word_by_address(heap, arguments.table, ulong(arguments.named_low));
    answers[9] = word_by_address(heap, arguments.table, ulong(arguments.nobody_named_low));
    answers[10] = word_by_address(heap, arguments.table,
                                  ulong(arguments.past_the_regions_high) << 32 | ulong(arguments.past_the_regions_low));
    answers[11] = heap[{typed_words}].typed.read(uint({typed_word_read})).x;
    float4 texel = ((device const EntryOfFractions *)heap)[{typed_bytes}].typed.read(uint({texel_of_bytes_read}));
    uint4 bytes = uint4(round(texel * 255.0));
    answers[12] = bytes.x | bytes.y << 8 | bytes.z << 16 | bytes.w << 24;
    answers[13] = {ran_to_the_end};
}}
"#,
        page_log2 = MEMORY.page_byte_count_log2,
        region_log2 = MEMORY.pages_of_a_region_log2,
        region_mask = (1u32 << MEMORY.pages_of_a_region_log2) - 1,
        region_count = MEMORY.region_count,
        pair_of_nothing = PROGRAMS.null_buffer_for_reading,
        nobody = SLOT_NOBODY_NAMED,
        no_volume = SLOT_OF_NO_VOLUME,
        no_cubes = SLOT_OF_NO_CUBES,
        no_samples = SLOT_OF_NO_SAMPLES,
        memory = SLOT_OF_THE_MEMORY,
        goes = SLOT_OF_MEMORY_THAT_GOES,
        typed_words = SLOT_OF_TYPED_WORDS,
        typed_word_read = TYPED_WORD_READ,
        typed_bytes = SLOT_OF_TYPED_BYTES,
        texel_of_bytes_read = TEXEL_OF_BYTES_READ,
        byte_read = WORD_READ * WORD_BYTE_COUNT,
        ran_to_the_end = RAN_TO_THE_END,
    )
}

/// The arguments of `read_the_heap` as root parameters: four constant words, three addresses.
const ARGUMENTS: [Argument; 4] = [Argument::Constants { word_count: 4 }, Argument::Address, Argument::Address, Argument::Address];

unsafe extern "C" {
    fn graphics_layer_test_host_run_compute_list(host: *mut c_void, list: SeamsTestList, timeout_milliseconds: u32) -> SeamsTestRun;
    fn graphics_layer_test_host_handle_of_the_newest_buffer(host: *mut c_void) -> u64;
    fn graphics_layer_test_host_texture_of_nothing(host: *mut c_void, shape: u32, numbers: u32, status: *mut u32) -> u64;
    fn graphics_layer_test_host_texture_buffer_over(
        host: *mut c_void,
        buffer: u64,
        texel_count: u64,
        texel_byte_count: u64,
        pixel_format: u64,
        status: *mut u32,
    ) -> u64;
    fn graphics_layer_test_host_commit(host: *mut c_void, byte_count: u64, memory: *mut *mut c_void, gpu_address: *mut u64) -> bool;
    fn graphics_layer_test_host_typed_view(
        host: *mut c_void,
        address: u64,
        texel_count: u64,
        texel_byte_count: u64,
        pixel_format: u64,
        written: bool,
        status: *mut u32,
    ) -> u64;
    fn graphics_layer_test_host_commit_is_gone(host: *mut c_void, memory: *mut c_void, byte_count: u64);
}

/// The test host as whoever has the device.
#[derive(Debug)]
struct Maker<'host>(&'host TestHost);

// SAFETY: the test has one thread; the heap asks for `Sync` because the game has many.
unsafe impl Sync for Maker<'_> {}

impl std::fmt::Debug for TestHost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TestHost")
    }
}

fn made(id: u64, status: u32) -> Result<u64, HeapTextureStatus> {
    if id != 0 { Ok(id) } else { Err(HeapTextureStatus::of_word(u64::from(status))) }
}

impl ViewHeapMaker for Maker<'_> {
    fn memory(&self, byte_count: usize) -> Option<HeapMemory> {
        let buffer = self.0.buffer(byte_count)?;
        Some(HeapMemory {
            bytes: buffer.contents,
            gpu_address: buffer.gpu_address,
            // SAFETY: a live host.
            buffer: unsafe { graphics_layer_test_host_handle_of_the_newest_buffer(self.0.native()) },
        })
    }

    fn texture_of_nothing(&self, shape: TextureShape, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
        let mut status = 0;
        // SAFETY: a live host and a place for the status.
        let id = unsafe { graphics_layer_test_host_texture_of_nothing(self.0.native(), shape as u32, numbers as u32, &mut status) };
        made(id, status)
    }

    fn texture_buffer_over(&self, memory: &HeapMemory, texel_count: usize, numbers: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
        let format = match numbers {
            KindOfNumbers::Fractions => ColourPixelFormat::Rgba32Float,
            KindOfNumbers::WholeWithoutSign => ColourPixelFormat::Rgba32Uint,
            KindOfNumbers::WholeWithSign => ColourPixelFormat::Rgba32Sint,
        };
        let mut status = 0;
        // SAFETY: a live host, a buffer it made, and a place for the status.
        let id = unsafe {
            graphics_layer_test_host_texture_buffer_over(
                self.0.native(),
                memory.buffer,
                texel_count as u64,
                format.byte_count_of_a_texel(),
                format.metal_number(),
                &mut status,
            )
        };
        if id != 0 { Ok(id) } else { Err(HeapTextureStatus::OutsideItsBuffer) }
    }
}

/// The status of the test host where no commit of its own holds the first byte.
const IN_NO_COMMIT: u32 = 100;

/// A new texture buffer over bytes of a commit of the host's. `Err(None)`: in no commit.
fn typed_view(host: &TestHost, address: u64, texel_count: u64, format: ColourPixelFormat) -> Result<u64, Option<NoTextureBuffer>> {
    let mut status = 0;
    // SAFETY: a live host and a place for the status.
    let id = unsafe {
        graphics_layer_test_host_typed_view(
            host.native(),
            address,
            texel_count,
            format.byte_count_of_a_texel(),
            format.metal_number(),
            format.programs_may_write(),
            &mut status,
        )
    };
    match (id, status) {
        (0, IN_NO_COMMIT) => Err(None),
        (0, status) => Err(Some(NoTextureBuffer::of_word(u64::from(status)))),
        (id, _) => Ok(id),
    }
}

fn typed_in_a_slot(heap: &ViewHeap, address: GpuAddress, texel_count: u64, format: ColourPixelFormat, texture_id: u64, bits: u32) -> InASlot {
    let texel_byte_count = format.byte_count_of_a_texel();
    InASlot {
        entry: HeapEntry {
            texture_id,
            ..heap.entry_of_a_buffer(address, texel_count * texel_byte_count)
        },
        stride_word: texel_byte_count as u32 | bits,
        read_as_numbers: [0; WORDS_READ_AS_NUMBERS],
    }
}

/// Never a word whose four bytes are the same, so that the order of the bytes shows.
fn value_of_the_commit(index: usize) -> u32 {
    (index as u32).wrapping_mul(0x0102_0305) ^ 0x1122_3344
}

fn value_of_the_memory(index: usize) -> u32 {
    index as u32 * 11 + 3
}

fn value_of_the_memory_that_goes(index: usize) -> u32 {
    index as u32 * 13 + 7
}

fn memory_of(host: &TestHost, value: fn(usize) -> u32) -> SharedBuffer {
    let mut memory = host.buffer(WORDS_OF_THE_MEMORY * WORD_BYTE_COUNT).expect("inside the memory cap");
    for (index, word) in memory.numbers::<u32>().iter_mut().enumerate() {
        *word = value(index);
    }
    memory
}

fn buffer_in_a_slot(heap: &ViewHeap, memory: &SharedBuffer) -> InASlot {
    InASlot {
        entry: heap.entry_of_a_buffer_read_as(memory.gpu_address, memory.byte_count as u64, KindOfNumbers::WholeWithoutSign),
        stride_word: STRIDE_OF_WORDS,
        read_as_numbers: [0; WORDS_READ_AS_NUMBERS],
    }
}

fn nothing_of(heap: &ViewHeap, shape: TextureShape, numbers: KindOfNumbers) -> InASlot {
    InASlot {
        entry: heap.entry_of_nothing_of(shape, numbers),
        ..heap.nothing()
    }
}

fn list_reading(pipeline: PipelineHandle, heap: &ViewHeap, table: GpuAddress, answers: GpuAddress) -> RecordedList {
    let layout = ArgumentLayout::of(&ARGUMENTS).unwrap();
    let mut recorder = ListRecorder::new();
    recorder.record(Command::SetComputePipeline(pipeline));
    let (piece, offset) = recorder.upload(layout.byte_count()).expect("room in the list's upload bytes");
    let constants = [
        ADDRESS_NAMED as u32,
        ADDRESS_NOBODY_NAMED as u32,
        ADDRESS_PAST_THE_REGIONS as u32,
        (ADDRESS_PAST_THE_REGIONS >> 32) as u32,
    ];
    let values = [
        ArgumentValue::Constants(&constants),
        ArgumentValue::Address(heap.strides()),
        ArgumentValue::Address(table),
        ArgumentValue::Address(answers),
    ];
    layout.write(&values, piece).unwrap();
    recorder.record(Command::SetArgumentAddress {
        index: ArgumentTableIndex::ResourceHeap,
        address: heap.entries(),
    });
    recorder.record(Command::SetArgumentToUpload {
        index: ArgumentTableIndex::ArgumentBuffer,
        offset,
    });
    recorder.record(Command::Dispatch {
        threadgroup_counts: [1, 1, 1],
        threads_per_threadgroup: [1, 1, 1],
    });
    recorder.finish()
}

fn answers_of(host: &TestHost, list: &RecordedList, answers: &mut SharedBuffer) -> [u32; ANSWER_COUNT] {
    answers.numbers::<u32>().fill(u32::MAX);
    // SAFETY: a live host and a list that outlives the call.
    let run = unsafe { graphics_layer_test_host_run_compute_list(host.native(), SeamsTestList::crossing(list), TIMEOUT_MILLISECONDS) };
    run.assert_ran_to_the_end();
    answers.numbers::<u32>()[..ANSWER_COUNT].try_into().unwrap()
}

#[test]
fn a_program_reads_every_kind_of_slot_without_a_fault() {
    let host = TestHost::new();
    let maker = Maker(&host);
    let heap = ViewHeap::new(&maker, PROGRAMS).expect("the device makes every texture of the heap");
    let by_address = MemoryByAddress::new(&maker, MEMORY, PROGRAMS.null_buffer_for_reading).expect("inside the memory cap");
    for slot in 0..PROGRAMS.heap_entry_count {
        assert_ne!(heap.at(slot).unwrap().entry.texture_id, 0, "slot {slot} of a new heap");
    }

    let memory = memory_of(&host, value_of_the_memory);
    let memory_that_goes = memory_of(&host, value_of_the_memory_that_goes);
    heap.write(SLOT_OF_NO_VOLUME, nothing_of(&heap, TextureShape::Volume, KindOfNumbers::WholeWithoutSign)).unwrap();
    heap.write(SLOT_OF_NO_CUBES, nothing_of(&heap, TextureShape::CubeLayers, KindOfNumbers::WholeWithSign)).unwrap();
    heap.write(SLOT_OF_NO_SAMPLES, nothing_of(&heap, TextureShape::FlatOfSamples, KindOfNumbers::Fractions)).unwrap();
    heap.write(SLOT_OF_THE_MEMORY, buffer_in_a_slot(&heap, &memory)).unwrap();
    heap.write(SLOT_OF_MEMORY_THAT_GOES, buffer_in_a_slot(&heap, &memory_that_goes)).unwrap();
    let named = by_address.name(START_IN_THE_GAME, memory.byte_count as u64, SLOT_OF_THE_MEMORY);
    assert_eq!((named.pages_named, named.pages_without_a_place), (1, 0));

    let (mut commit, mut commit_for_the_gpu) = (std::ptr::null_mut(), 0);
    // SAFETY: a live host and two places for the answers.
    assert!(unsafe { graphics_layer_test_host_commit(host.native(), COMMIT_BYTE_COUNT as u64, &mut commit, &mut commit_for_the_gpu) });
    // SAFETY: the host mapped that many bytes there, and only the test writes them.
    let words_of_the_commit = unsafe { std::slice::from_raw_parts_mut(commit.cast::<u32>(), COMMIT_BYTE_COUNT / WORD_BYTE_COUNT) };
    for (index, word) in words_of_the_commit.iter_mut().enumerate() {
        *word = value_of_the_commit(index);
    }
    let address_of_the_commit = commit as u64;
    let words_begin = address_of_the_commit + TYPED_WORDS_BEGIN_AT_BYTE as u64;
    let words = typed_view(&host, words_begin, TYPED_WORDS_TEXEL_COUNT, ColourPixelFormat::R32Uint).expect("a view of words");
    let bytes = typed_view(&host, address_of_the_commit, TYPED_BYTES_TEXEL_COUNT, ColourPixelFormat::Rgba8Unorm).expect("a view of bytes");
    assert_ne!(words, bytes);
    let past_the_commit = (COMMIT_BYTE_COUNT / WORD_BYTE_COUNT) as u64 + 1;
    assert_eq!(
        typed_view(&host, address_of_the_commit, past_the_commit, ColourPixelFormat::R32Uint),
        Err(Some(NoTextureBuffer::OutsideItsBuffer))
    );
    assert_eq!(typed_view(&host, address_of_the_commit + COMMIT_BYTE_COUNT as u64, 1, ColourPixelFormat::R32Uint), Err(None));
    let words_for_the_gpu = GpuAddress(commit_for_the_gpu + TYPED_WORDS_BEGIN_AT_BYTE as u64);
    heap.write(
        SLOT_OF_TYPED_WORDS,
        typed_in_a_slot(&heap, words_for_the_gpu, TYPED_WORDS_TEXEL_COUNT, ColourPixelFormat::R32Uint, words, WHOLE_NUMBERS),
    )
    .unwrap();
    heap.write(
        SLOT_OF_TYPED_BYTES,
        typed_in_a_slot(&heap, GpuAddress(commit_for_the_gpu), TYPED_BYTES_TEXEL_COUNT, ColourPixelFormat::Rgba8Unorm, bytes, 0),
    )
    .unwrap();

    let pipeline = compute_pipeline(&host, &shader_source(), "read_the_heap");
    let mut answers = host.buffer(ANSWER_COUNT * WORD_BYTE_COUNT).expect("inside the memory cap");
    let list = list_reading(pipeline, &heap, by_address.table(), answers.gpu_address);

    const ONE_TEXEL_WIDE_WITH_TWO_SAMPLES: u32 = 16 + 2;
    let while_the_memory_stands = answers_of(&host, &list, &mut answers);
    assert_eq!(
        while_the_memory_stands,
        [
            0,
            0,
            0,
            ONE_TEXEL_WIDE_WITH_TWO_SAMPLES,
            0,
            value_of_the_memory(WORD_READ),
            value_of_the_memory_that_goes(WORD_READ),
            STRIDE_OF_WORDS,
            value_of_the_memory(WORD_READ),
            0,
            0,
            value_of_the_commit(TYPED_WORDS_BEGIN_AT_BYTE / WORD_BYTE_COUNT + TYPED_WORD_READ),
            value_of_the_commit(TEXEL_OF_BYTES_READ),
            RAN_TO_THE_END,
        ]
    );

    // The memory of one slot goes, and the memory the table names: both name nothing before
    // anything is freed, and the same list reads zeros there. So for the commit: its slots
    // show no bytes, with zeros of their kind for a typed read, before the book lets go of
    // the buffer and its views and the pages are unmapped.
    heap.write(SLOT_OF_MEMORY_THAT_GOES, heap.no_buffer()).unwrap();
    assert_eq!(by_address.unname(START_IN_THE_GAME, memory.byte_count as u64, SLOT_OF_THE_MEMORY), 1);
    let read_as = |stride_word: u32| match stride_word & WHOLE_NUMBERS {
        0 => KindOfNumbers::Fractions,
        _ => KindOfNumbers::WholeWithoutSign,
    };
    let last_slot = PROGRAMS.heap_entry_count - 1;
    let in_the_commit = |entry: &HeapEntry| entry.address.wrapping_sub(commit_for_the_gpu) < COMMIT_BYTE_COUNT as u64;
    assert_eq!(heap.show_no_bytes_where(last_slot, read_as, in_the_commit), 2);
    // SAFETY: a live host and the commit it made; its words are not read again.
    unsafe { graphics_layer_test_host_commit_is_gone(host.native(), commit, COMMIT_BYTE_COUNT as u64) };
    assert_eq!(
        typed_view(&host, words_begin, TYPED_WORDS_TEXEL_COUNT, ColourPixelFormat::R32Uint),
        Err(None)
    );
    let after_the_memory_went = answers_of(&host, &list, &mut answers);
    assert_eq!(
        after_the_memory_went,
        [
            0,
            0,
            0,
            ONE_TEXEL_WIDE_WITH_TWO_SAMPLES,
            0,
            value_of_the_memory(WORD_READ),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            RAN_TO_THE_END,
        ]
    );
}
