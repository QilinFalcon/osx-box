//! Streamed textures through the layer's own code, on the GPU: `native/metal4_streamed_textures.m`
//! and `native/metal4_tile_heaps.m` with the bookkeeping of `graphics_layer_metal::tile_heaps`. A texture
//! is made once, its tail and a finer level get tiles of a heap and bytes, the bytes are read
//! back, the finer level's tiles go to a second texture, and the heap goes when its last tile
//! comes back. Also: a texture no larger than a tile is plain; what a description that is not
//! made answers; what happens when the device refuses a heap.
//!
//! What the device answers (tiles, the tail, the page sizes it has) is printed: those are
//! answers and not expectations. Pages of 64 KiB must work; pages of 16 KiB are tried and
//! reported: nothing is asserted of a device that does not make them, and where it does the
//! same road must hold.
//!
//! One process, one test. Textures of 1024 by 1024 that are sparse, heaps of 64 tiles (4 MiB at
//! the most), one buffer of the levels copied: a few MB in all. Every command buffer is waited
//! for before the next is sent; one the GPU does not finish in `STEP_TIMEOUT_MILLISECONDS` ends
//! the process (status 70). No more than `MOST_COMMAND_BUFFERS` are sent.
//!   cargo test --offline --features gpu-tests --test gpu_streamed_textures -- --nocapture
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer_metal::streamed_texture::{SparsePageSize, StreamedTextureDescription};
use graphics_layer_metal::tile_heaps::{HeapAfterAGivingBack, NoTiles, TileHeaps, TileRun};
use std::ffi::c_void;

const STEP_TIMEOUT_MILLISECONDS: u32 = 3_000;
const MOST_COMMAND_BUFFERS: u32 = 100;
const TILES_IN_A_HEAP: u32 = 64;
const RGBA8: u64 = 70;
const BC1: u64 = 130;
const BC7: u64 = 152;
const STATUS_MADE: u32 = 0;
const STATUS_OF_AN_EXTENT_NOT_MADE: u32 = 1;
const STATUS_OF_A_PAGE_SIZE_NOT_MADE: u32 = 2;
const LEVELS_DONE: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Measures {
    gives_pages_of_a_heap: u64,
    tile_byte_count: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Texture {
    handle: u64,
    status: u32,
    is_sparse: u32,
    tile_width: u32,
    tile_height: u32,
    first_level_in_the_tail: u32,
    tail_tile_count: u32,
    sparse_tier: u32,
    unused_padding: u32,
    allocated_byte_count: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct View {
    made: u32,
    width: u32,
    height: u32,
    level_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Levels {
    status: u32,
    byte_count: u64,
    different_byte_count: u64,
}

unsafe extern "C" {
    fn graphics_layer_streamed_host_create(step_timeout_milliseconds: u32) -> *mut c_void;
    fn graphics_layer_streamed_host_destroy(host: *mut c_void);
    fn graphics_layer_streamed_host_command_buffers_sent(host: *const c_void) -> u32;
    fn graphics_layer_streamed_host_measures(host: *mut c_void, page_kibibyte_count: u32) -> Measures;
    fn graphics_layer_streamed_host_heap(host: *mut c_void, tile_count: u32, page_kibibyte_count: u32) -> u64;
    fn graphics_layer_streamed_host_let_a_heap_go(host: *mut c_void, heap: u64);
    fn graphics_layer_streamed_host_allocated_byte_count(host: *mut c_void) -> u64;
    fn graphics_layer_streamed_host_texture(host: *mut c_void, words: *const u64, page_kibibyte_count: u32) -> Texture;
    fn graphics_layer_streamed_host_let_a_texture_go(host: *mut c_void, texture: u64);
    fn graphics_layer_streamed_host_tile_count_of_a_level(host: *mut c_void, texture: u64, level: u32) -> u32;
    fn graphics_layer_streamed_host_change_the_tiles(
        host: *mut c_void,
        texture: u64,
        heap: u64,
        gives: *const u32,
        give_count: u32,
        taken_levels: *const u32,
        take_count: u32,
    ) -> u32;
    fn graphics_layer_streamed_host_wait_for_the_queue(host: *mut c_void) -> bool;
    fn graphics_layer_streamed_host_view_from(host: *mut c_void, texture: u64, first_level: u32) -> View;
    fn graphics_layer_streamed_host_write_levels(host: *mut c_void, texture: u64, first_level: u32, end_level: u32, seed: u32) -> Levels;
    fn graphics_layer_streamed_host_read_levels(host: *mut c_void, texture: u64, first_level: u32, end_level: u32, seed: u32) -> Levels;
}

/// The native host. Every call is to a host that lives as long as this value.
struct Host(*mut c_void);

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: the host this value made, not used afterwards.
        unsafe { graphics_layer_streamed_host_destroy(self.0) }
    }
}

impl Host {
    fn texture(&self, description: StreamedTextureDescription, page_kibibyte_count: u32) -> Texture {
        let words = description.words();
        // SAFETY: a live host and the words of a description, as many as the native side reads.
        unsafe { graphics_layer_streamed_host_texture(self.0, words.as_ptr(), page_kibibyte_count) }
    }

    fn tile_count(&self, texture: &Texture, level: u32) -> u32 {
        // SAFETY: a live host; a handle it does not know answers 0.
        unsafe { graphics_layer_streamed_host_tile_count_of_a_level(self.0, texture.handle, level) }
    }

    fn give(&self, texture: &Texture, level: u32, heap: u64, run: TileRun) {
        assert_eq!(run.tile_count, self.tile_count(texture, level), "the run is the level's");
        // SAFETY: a live host; handles it does not know change nothing.
        let gives = [level, run.first_tile];
        // SAFETY: a live host; handles it does not know change nothing; one pair of words.
        unsafe { graphics_layer_streamed_host_change_the_tiles(self.0, texture.handle, heap, gives.as_ptr(), 1, std::ptr::null(), 0) };
    }

    fn take_away(&self, texture: &Texture, level: u32) {
        // SAFETY: as above.
        unsafe { graphics_layer_streamed_host_change_the_tiles(self.0, texture.handle, 0, std::ptr::null(), 0, &level, 1) };
    }

    fn view_from(&self, texture: &Texture, first_level: u32) -> View {
        // SAFETY: as above.
        unsafe { graphics_layer_streamed_host_view_from(self.0, texture.handle, first_level) }
    }

    /// Writes the levels; a road that cannot goes no further.
    fn write(&self, texture: &Texture, levels: std::ops::Range<u32>, seed: u32) -> Result<(), String> {
        // SAFETY: as above; the host bounds the levels by the texture's.
        let written = unsafe { graphics_layer_streamed_host_write_levels(self.0, texture.handle, levels.start, levels.end, seed) };
        (written.status == LEVELS_DONE)
            .then_some(())
            .ok_or_else(|| format!("writing levels {levels:?} ended with status {}", written.status))
    }

    /// How many bytes of the levels are not what the writing of `seed` put there.
    fn different_bytes(&self, texture: &Texture, levels: std::ops::Range<u32>, seed: u32) -> Result<u64, String> {
        // SAFETY: as above.
        let read = unsafe { graphics_layer_streamed_host_read_levels(self.0, texture.handle, levels.start, levels.end, seed) };
        (read.status == LEVELS_DONE && read.byte_count > 0)
            .then_some(read.different_byte_count)
            .ok_or_else(|| format!("reading levels {levels:?} ended with status {}", read.status))
    }

    fn let_go(&self, texture: &Texture) {
        // SAFETY: as above.
        unsafe { graphics_layer_streamed_host_let_a_texture_go(self.0, texture.handle) }
    }
}

const LARGE: u32 = 1024;
const LARGE_MIP_COUNT: u32 = 11;

fn large(pixel_format_metal_number: u64) -> StreamedTextureDescription {
    StreamedTextureDescription {
        pixel_format_metal_number,
        width: LARGE,
        height: LARGE,
        mip_count: LARGE_MIP_COUNT,
        layer_count: 1,
        depth: 1,
    }
}

/// One format at one page size: a texture's life with its tail and one finer level, and a
/// second texture on the tiles the first gave back. An error says where the road ended.
fn the_road_of(host: &Host, pixel_format_metal_number: u64, page_size: SparsePageSize) -> Result<(), String> {
    let page = page_size.kibibyte_count();
    // SAFETY: a live host.
    let measures = unsafe { graphics_layer_streamed_host_measures(host.0, page) };
    println!("format {pixel_format_metal_number}, pages of {page} KiB: {measures:?}");
    if measures.gives_pages_of_a_heap == 0 || measures.tile_byte_count == 0 {
        return Err("the device gives no pages of this size".to_string());
    }
    let first = host.texture(large(pixel_format_metal_number), page);
    println!("  {first:?}");
    if first.status != STATUS_MADE || first.is_sparse == 0 {
        return Err(format!("no sparse texture was made (status {})", first.status));
    }
    let tail = first.first_level_in_the_tail;
    if !(1..LARGE_MIP_COUNT).contains(&tail) || first.tail_tile_count == 0 {
        return Err(format!("the tail begins at level {tail}: no level above it and a tail to try"));
    }
    let finer = tail - 1;

    // A view shows the size of its first level, and there is none from a level the texture has not.
    for first_level in [tail, finer] {
        let expected = View {
            made: 1,
            width: LARGE >> first_level,
            height: LARGE >> first_level,
            level_count: LARGE_MIP_COUNT - first_level,
        };
        assert_eq!(host.view_from(&first, first_level), expected);
    }
    assert_eq!(host.view_from(&first, LARGE_MIP_COUNT).made, 0);
    // The tail's tiles are its first level's; a level further in, and no level, take none.
    assert_eq!(host.tile_count(&first, tail), first.tail_tile_count);
    assert_eq!(host.tile_count(&first, tail + 1), 0);

    let mut heaps = TileHeaps::new(TILES_IN_A_HEAP);
    let of_the_tail = heaps.take(first.tail_tile_count).map_err(|why| format!("{why:?}"))?;
    assert!(of_the_tail.begins_a_heap);
    // SAFETY: a live host.
    let heap = unsafe { graphics_layer_streamed_host_heap(host.0, TILES_IN_A_HEAP, page) };
    if heap == 0 {
        heaps.the_heap_could_not_be_made(of_the_tail.run);
        return Err("the device refused a heap of 64 tiles".to_string());
    }
    host.give(&first, tail, heap, of_the_tail.run);
    host.write(&first, tail..LARGE_MIP_COUNT, 1)?;
    assert_eq!(host.different_bytes(&first, tail..LARGE_MIP_COUNT, 1)?, 0, "the tail reads what was written");

    // A finer level comes: the tail is what it was.
    let of_the_finer = heaps.take(host.tile_count(&first, finer)).map_err(|why| format!("{why:?}"))?;
    assert!(!of_the_finer.begins_a_heap);
    host.give(&first, finer, heap, of_the_finer.run);
    host.write(&first, finer..tail, 2)?;
    assert_eq!(host.different_bytes(&first, finer..tail, 2)?, 0, "the finer level reads what was written");
    assert_eq!(host.different_bytes(&first, tail..LARGE_MIP_COUNT, 1)?, 0, "the tail is what it was");

    // The finer level goes after its last reader (every reading above was waited for), and
    // its tiles are a second texture's.
    host.take_away(&first, finer);
    assert_eq!(heaps.give_back(of_the_finer.run), HeapAfterAGivingBack::StillHoldsTiles);
    let second = host.texture(large(pixel_format_metal_number), page);
    assert_eq!((second.status, second.is_sparse), (STATUS_MADE, 1));
    let of_the_second = heaps.take(host.tile_count(&second, finer)).map_err(|why| format!("{why:?}"))?;
    assert_eq!(of_the_second.run, of_the_finer.run, "the same tiles");
    host.give(&second, finer, heap, of_the_second.run);
    host.write(&second, finer..tail, 3)?;
    assert_eq!(host.different_bytes(&second, finer..tail, 3)?, 0, "the second texture reads its own bytes");
    assert_eq!(host.different_bytes(&first, tail..LARGE_MIP_COUNT, 1)?, 0, "the first texture's tail is what it was");

    assert_eq!(heaps.take(TILES_IN_A_HEAP + 1), Err(NoTiles::MoreThanAHeapHolds));

    // Everything comes back; the heap ends with its last tile.
    host.take_away(&second, finer);
    assert_eq!(heaps.give_back(of_the_second.run), HeapAfterAGivingBack::StillHoldsTiles);
    host.take_away(&first, tail);
    assert_eq!(heaps.give_back(of_the_tail.run), HeapAfterAGivingBack::Empty);
    // The queue's last changes of pages are behind us before the heap goes.
    // SAFETY: a live host.
    if !unsafe { graphics_layer_streamed_host_wait_for_the_queue(host.0) } {
        return Err("the GPU reported an error after the pages were taken away".to_string());
    }
    host.let_go(&second);
    host.let_go(&first);
    // SAFETY: a live host.
    unsafe { graphics_layer_streamed_host_let_a_heap_go(host.0, heap) };
    assert_eq!(heaps.heap_count(), 0);
    Ok(())
}

fn a_texture_no_larger_than_a_tile_is_plain_and_the_next_larger_is_sparse(host: &Host) {
    let small = |pixel_format_metal_number| StreamedTextureDescription {
        pixel_format_metal_number,
        width: 256,
        height: 256,
        mip_count: 9,
        layer_count: 1,
        depth: 1,
    };
    // 43,704 bytes with all its levels.
    let plain = host.texture(small(BC1), 64);
    println!("256 by 256 at half a byte a texel: {plain:?}");
    assert_eq!((plain.status, plain.is_sparse), (STATUS_MADE, 0));
    assert_eq!(host.tile_count(&plain, 0), 0);
    host.write(&plain, 0..9, 5).unwrap();
    assert_eq!(host.different_bytes(&plain, 0..9, 5).unwrap(), 0);
    let from_the_fourth = View {
        made: 1,
        width: 32,
        height: 32,
        level_count: 6,
    };
    assert_eq!(host.view_from(&plain, 3), from_the_fourth);
    host.let_go(&plain);
    // 87,408 bytes with all its levels.
    let sparse = host.texture(small(BC7), 64);
    println!("256 by 256 at a byte a texel: {sparse:?}");
    assert_eq!((sparse.status, sparse.is_sparse), (STATUS_MADE, 1));
    host.let_go(&sparse);
}

fn a_description_that_is_not_made_makes_nothing(host: &Host) {
    let too_many_mips = StreamedTextureDescription {
        mip_count: LARGE_MIP_COUNT + 1,
        ..large(RGBA8)
    };
    let no_texel = StreamedTextureDescription { width: 0, ..large(RGBA8) };
    for description in [too_many_mips, no_texel] {
        let made = host.texture(description, 64);
        assert_eq!((made.handle, made.status), (0, STATUS_OF_AN_EXTENT_NOT_MADE));
    }
    let of_no_page_size = host.texture(large(RGBA8), 32);
    assert_eq!((of_no_page_size.handle, of_no_page_size.status), (0, STATUS_OF_A_PAGE_SIZE_NOT_MADE));
}

/// A heap of 2^48 bytes is more than a process has addresses for: the device refuses it, the
/// bookkeeping forgets it, and nothing was taken.
fn a_heap_the_device_refuses_leaves_nothing(host: &Host) {
    const MORE_TILES_THAN_THERE_IS_ROOM_FOR: u32 = u32::MAX;
    let mut heaps = TileHeaps::new(MORE_TILES_THAN_THERE_IS_ROOM_FOR);
    let taken = heaps.take(1).unwrap();
    assert!(taken.begins_a_heap);
    // SAFETY: a live host.
    let (before, heap, after) = unsafe {
        let before = graphics_layer_streamed_host_allocated_byte_count(host.0);
        let heap = graphics_layer_streamed_host_heap(host.0, MORE_TILES_THAN_THERE_IS_ROOM_FOR, 64);
        (before, heap, graphics_layer_streamed_host_allocated_byte_count(host.0))
    };
    println!("a heap of 2^48 bytes: handle {heap}, allocated {before} bytes before and {after} after");
    assert_eq!(heap, 0, "the device made a heap larger than there are addresses");
    assert_eq!(after, before);
    heaps.the_heap_could_not_be_made(taken.run);
    assert_eq!(heaps.heap_count(), 0);
}

#[test]
fn a_streamed_texture_lives_on_tiles_that_come_and_go() {
    // SAFETY: no argument to be wrong about.
    let native = unsafe { graphics_layer_streamed_host_create(STEP_TIMEOUT_MILLISECONDS) };
    assert!(!native.is_null(), "this Mac has no Metal 4 device");
    let host = Host(native);

    a_description_that_is_not_made_makes_nothing(&host);
    a_heap_the_device_refuses_leaves_nothing(&host);
    a_texture_no_larger_than_a_tile_is_plain_and_the_next_larger_is_sparse(&host);
    for pixel_format in [RGBA8, BC1, BC7] {
        the_road_of(&host, pixel_format, SparsePageSize::Kibibytes64)
            .unwrap_or_else(|why| panic!("format {pixel_format} with pages of 64 KiB: {why}"));
    }
    // An answer, not an expectation: what this device does with the smallest pages.
    for pixel_format in [RGBA8, BC1, BC7] {
        match the_road_of(&host, pixel_format, SparsePageSize::Kibibytes16) {
            Ok(()) => println!("format {pixel_format} with pages of 16 KiB: the same road, nothing different"),
            Err(why) => {
                println!("format {pixel_format} with pages of 16 KiB: {why}; no more is tried at this size");
                break;
            }
        }
    }
    // SAFETY: a live host.
    let sent = unsafe { graphics_layer_streamed_host_command_buffers_sent(host.0) };
    println!("{sent} command buffers");
    assert!(sent <= MOST_COMMAND_BUFFERS);
}
