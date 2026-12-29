//! What the layer's native library makes by handle, through its one door: a buffer over
//! pages that are somebody's already, a texture buffer over it, the textures of nothing and a
//! sampler. Small bounded work only: one copy of two pages.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer_metal::library_memory::{NoBufferOverPages, NoTextureBuffer, TILE_BYTE_COUNT, TexelsOfABuffer, TilesMapped};
use graphics_layer_metal::list::{BufferBytes, Command, ListRecorder};
use graphics_layer_metal::native_library::{Committed, NativeLibrary, Work};
use graphics_layer_metal::pixel_format::ColourPixelFormat;
use graphics_layer_metal::sampler::SamplerDescription;
use graphics_layer_metal::samplers_of_the_layer::SamplerMaker;
use graphics_layer_metal::view_heap::{KindOfNumbers, TextureShape, ViewHeapMaker};
use graphics_layer_metal::streamed_texture::StreamedTextureDescription;
use graphics_layer_metal::streamed_textures_of_the_layer::{StreamedTextureMaker, TilesOfALevel};
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);

unsafe extern "C" {
    fn graphics_layer_test_library_pages(byte_count: u64) -> *mut c_void;
    fn graphics_layer_test_library_pages_are_gone(pages: *mut c_void, byte_count: u64);
    fn graphics_layer_test_library_halves_shown_in_the_other_order(pages: *const c_void, byte_count: u64) -> *mut c_void;
}

fn value_of_word(index: usize) -> u32 {
    0x5ea0_0000 + index as u32
}

/// The game lets memory go while a list that reads it is recorded and not committed: the GPU
/// reads the pages the buffer was made over, and the buffer goes after that list.
#[test]
fn pages_that_are_unmapped_are_read_through_their_buffer_until_it_is_given_back() {
    let library = NativeLibrary::linked();
    // Whole pages of every Mac: a multiple of 4 and of 16 KiB.
    let page = 0x1_0000;
    let byte_count = 2 * page;
    // SAFETY: plain calls of the test's own native side.
    let pages = unsafe { graphics_layer_test_library_pages(byte_count) };
    assert!(!pages.is_null());
    let address = pages as u64;
    // SAFETY: the pages were just mapped, readable and writable, and are the test's alone.
    let words = unsafe { std::slice::from_raw_parts_mut(pages.cast::<u32>(), (byte_count / 4) as usize) };
    for (index, word) in words.iter_mut().enumerate() {
        *word = value_of_word(index);
    }

    // SAFETY: the pages are the test's and stay mapped during each call.
    unsafe {
        assert_eq!(library.buffer_over_pages(address, 0), Err(NoBufferOverPages::NotWholePages));
        assert_eq!(library.buffer_over_pages(address + 4, page), Err(NoBufferOverPages::NotWholePages));
        assert_eq!(library.buffer_over_pages(address, page + 4), Err(NoBufferOverPages::NotWholePages));
    }
    // SAFETY: as above.
    let over = unsafe { library.buffer_over_pages(address, byte_count) }.expect("a buffer over two pages");
    assert_ne!(over.gpu_address.0, 0);

    let texels = |byte_offset, texel_count| TexelsOfABuffer { byte_offset, texel_count, format: ColourPixelFormat::R32Uint, written: false };
    // SAFETY: `over` was made above and is not given back before the end.
    let view = unsafe { library.texture_buffer(over.buffer, texels(page, 16)) }.expect("a view of sixteen words");
    assert_ne!(view.resource_id, 0);
    // SAFETY: as above.
    unsafe {
        assert_eq!(library.texture_buffer(over.buffer, texels(0, 0)), Err(NoTextureBuffer::OutsideItsBuffer));
        assert_eq!(library.texture_buffer(over.buffer, texels(page, page / 4 + 1)), Err(NoTextureBuffer::OutsideItsBuffer));
        assert_eq!(library.texture_buffer(over.buffer, texels(byte_count + 4, 1)), Err(NoTextureBuffer::OutsideItsBuffer));
    }

    let read_back = library.make_shared_buffer(byte_count).expect("a buffer to copy into");
    let mut list = ListRecorder::new();
    list.record(Command::CopyBuffer {
        source: BufferBytes { buffer: over.buffer, first_byte: 0 },
        target: BufferBytes { buffer: read_back.handle, first_byte: 0 },
        byte_count,
    });
    let list = list.finish();
    // SAFETY: the buffer was made above; the pages are unmapped only after it is resident.
    unsafe {
        library.make_resident(over.buffer.0);
        graphics_layer_test_library_pages_are_gone(pages, byte_count);
    }
    // SAFETY: both buffers were made above, are resident and are given back after the commit.
    let committed = unsafe { library.commit(&[Work::Compute(list)]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    // SAFETY: made above; the one list that names them is committed.
    unsafe {
        library.give_back(view.texture.0);
        library.give_back(over.buffer.0);
    }
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the buffer's own bytes, which the GPU has finished writing.
    let read = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr().cast::<u32>(), (byte_count / 4) as usize) };
    assert!(read.iter().enumerate().all(|(index, word)| *word == value_of_word(index)));
    // SAFETY: made above; the list that named it has run.
    unsafe { library.give_back(read_back.handle.0) };
}

/// No entry of a heap may hold the id 0: every texture of nothing and every sampler has one of
/// its own.
#[test]
fn every_texture_of_nothing_and_a_sampler_have_an_id() {
    let library = NativeLibrary::linked();
    let mut ids = HashSet::new();
    for shape in TextureShape::ALL {
        for numbers in KindOfNumbers::ALL {
            let id = library.texture_of_nothing(shape, numbers).unwrap_or_else(|status| panic!("{shape:?} {numbers:?}: {status:?}"));
            assert!(id != 0 && ids.insert(id), "{shape:?} {numbers:?}: {id:#x}");
        }
    }
    let zeros = ViewHeapMaker::memory(&library, 4096).expect("memory of a heap");
    for numbers in KindOfNumbers::ALL {
        let id = library.texture_buffer_over(&zeros, 256, numbers).unwrap_or_else(|status| panic!("{numbers:?}: {status:?}"));
        assert!(id != 0 && ids.insert(id), "{numbers:?}: {id:#x}");
    }
    assert!(library.texture_buffer_over(&zeros, 257, KindOfNumbers::Fractions).is_err(), "past its buffer");
    let sampler = library.sampler(SamplerDescription::PLAIN.words()).expect("a plain sampler");
    assert_ne!(sampler, 0);
    assert!(library.memory_for_entries(4096).is_some());
}

/// A section of the game's physical pages: zeroed when made, in no residency set until a list
/// reads it, and then read by the GPU as the processor wrote it.
#[test]
fn a_section_is_zeroed_and_read_once_it_is_made_resident() {
    let library = NativeLibrary::linked();
    let byte_count = 0x1_0000;
    assert!(library.section(0).is_none());
    let section = library.section(byte_count).expect("a section");
    assert_ne!(section.address.0, 0);
    // SAFETY: the buffer's own bytes, which nothing else reads or writes yet.
    let words = unsafe { std::slice::from_raw_parts_mut(section.bytes.as_ptr().cast::<u32>(), (byte_count / 4) as usize) };
    assert!(words.iter().all(|word| *word == 0));
    for (index, word) in words.iter_mut().enumerate() {
        *word = value_of_word(index);
    }
    let read_back = library.make_shared_buffer(byte_count).expect("a buffer to copy into");
    let mut list = ListRecorder::new();
    list.record(Command::CopyBuffer {
        source: BufferBytes { buffer: section.handle, first_byte: 0 },
        target: BufferBytes { buffer: read_back.handle, first_byte: 0 },
        byte_count,
    });
    let list = list.finish();
    // SAFETY: made above and not given back; resident before the list that reads it.
    unsafe { library.make_resident(section.handle.0) };
    // SAFETY: both buffers were made above, are resident and are given back after the commit.
    let committed = unsafe { library.commit(&[Work::Compute(list)]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    // SAFETY: made above; the one list that names it is committed.
    unsafe { library.give_back(section.handle.0) };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the buffer's own bytes, which the GPU has finished writing.
    let read = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr().cast::<u32>(), (byte_count / 4) as usize) };
    assert!(read.iter().enumerate().all(|(index, word)| *word == value_of_word(index)));
    // SAFETY: made above; the list that named it has run.
    unsafe { library.give_back(read_back.handle.0) };
}

/// The game maps pages of a section side by side in an order of its own, and a buffer of its
/// runs through them: a second buffer, over the addresses the game sees, reads the same pages
/// in the game's order. One copy of two pages.
#[test]
fn pages_of_a_section_shown_in_another_order_are_read_in_that_order_through_a_buffer_over_where_they_are_shown() {
    let library = NativeLibrary::linked();
    let half = 0x1_0000;
    let byte_count = 2 * half;
    let section = library.section(byte_count).expect("a section");
    // SAFETY: the buffer's own bytes, which nothing else reads or writes yet.
    let words = unsafe { std::slice::from_raw_parts_mut(section.bytes.as_ptr().cast::<u32>(), (byte_count / 4) as usize) };
    for (index, word) in words.iter_mut().enumerate() {
        *word = value_of_word(index);
    }
    // SAFETY: whole pages of the section, which lives to the end of the test.
    let shown = unsafe { graphics_layer_test_library_halves_shown_in_the_other_order(section.bytes.as_ptr().cast(), byte_count) };
    assert!(!shown.is_null(), "the system shows the pages again");
    // SAFETY: the pages were just mapped and stay so until the end.
    let over = unsafe { library.buffer_over_pages(shown as u64, byte_count) }.expect("a buffer over pages of two mappings");
    assert_ne!(over.gpu_address.0, section.address.0);

    let read_back = library.make_shared_buffer(byte_count).expect("a buffer to copy into");
    let mut list = ListRecorder::new();
    list.record(Command::CopyBuffer {
        source: BufferBytes { buffer: over.buffer, first_byte: 0 },
        target: BufferBytes { buffer: read_back.handle, first_byte: 0 },
        byte_count,
    });
    let list = list.finish();
    // SAFETY: made above and not given back; resident before the list that reads it.
    unsafe { library.make_resident(over.buffer.0) };
    // SAFETY: both buffers were made above, are resident and are given back after the commit.
    let committed = unsafe { library.commit(&[Work::Compute(list)]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    // SAFETY: made above; the one list that names it is committed.
    unsafe { library.give_back(over.buffer.0) };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the buffer's own bytes, which the GPU has finished writing.
    let read = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr().cast::<u32>(), (byte_count / 4) as usize) };
    let words_of_a_half = (half / 4) as usize;
    assert!(read.iter().enumerate().all(|(index, word)| *word == value_of_word((index + words_of_a_half) % (2 * words_of_a_half))));
    // SAFETY: made above; the list that named them has run. The pages shown are the test's.
    unsafe {
        library.give_back(read_back.handle.0);
        library.give_back(section.handle.0);
        graphics_layer_test_library_pages_are_gone(shown, byte_count);
    }
}

/// The game's blocks lie in a section in an order of its own. A range shows them side by side,
/// gives 0 where nothing is mapped, and shows other blocks to the commit after a change.
#[test]
fn a_range_shows_the_tiles_of_a_section_in_the_order_they_are_mapped_and_zeros_elsewhere() {
    const WORDS_OF_A_TILE: usize = (TILE_BYTE_COUNT / 4) as usize;
    let library = NativeLibrary::linked();
    assert!(library.section(TILE_BYTE_COUNT + 4).is_none(), "whole tiles only");
    let section = library.section(4 * TILE_BYTE_COUNT).expect("a section");
    // SAFETY: the buffer's own bytes, which nothing else reads or writes yet.
    let words = unsafe { std::slice::from_raw_parts_mut(section.bytes.as_ptr().cast::<u32>(), 4 * WORDS_OF_A_TILE) };
    for (index, word) in words.iter_mut().enumerate() {
        *word = value_of_word(index);
    }
    let longest = library.longest_range_of_addresses();
    assert!(longest >= 1 << 32 && longest.is_multiple_of(TILE_BYTE_COUNT));
    assert!(library.range_of_addresses(longest + TILE_BYTE_COUNT).is_none());
    let range = library.range_of_addresses(longest).expect("a range as long as they can be");
    let first_tile = longest / TILE_BYTE_COUNT - 3;
    let mapped = |place, tile_count, first_tile_in_the_section| TilesMapped {
        first_tile: first_tile + place,
        tile_count,
        first_tile_in_the_section,
    };
    let read_back = library.make_shared_buffer(3 * TILE_BYTE_COUNT).expect("a buffer to copy into");
    let tiles_read = || {
        let mut list = ListRecorder::new();
        list.record(Command::CopyBuffer {
            source: BufferBytes { buffer: range.buffer, first_byte: first_tile * TILE_BYTE_COUNT },
            target: BufferBytes { buffer: read_back.handle, first_byte: 0 },
            byte_count: 3 * TILE_BYTE_COUNT,
        });
        // SAFETY: all three buffers were made above, are resident and are given back at the end.
        let committed = unsafe { library.commit(&[Work::Compute(list.finish())]) };
        let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
        assert!(library.wait(commit, TIMEOUT));
        assert_eq!(library.progress().error, None);
        // SAFETY: the buffer's own bytes, which the GPU has finished writing.
        let read = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr().cast::<u32>(), 3 * WORDS_OF_A_TILE) };
        let tile_shown = |words: &[u32]| match words[0] {
            0 => words.iter().all(|word| *word == 0).then_some(None),
            first => {
                let first = (first - value_of_word(0)) as usize;
                let follow = words.iter().enumerate().all(|(index, word)| *word == value_of_word(first + index));
                follow.then_some(Some(first / WORDS_OF_A_TILE))
            }
        };
        read.chunks(WORDS_OF_A_TILE).map(|words| tile_shown(words).expect("one tile, whole")).collect::<Vec<_>>()
    };
    // SAFETY: made above, resident before the commits that read them.
    unsafe {
        library.make_resident(section.handle.0);
        assert!(!library.map_tiles(range.buffer, Some(section.handle), &[mapped(0, 1, 4)]), "past the section");
        assert!(!library.map_tiles(range.buffer, Some(section.handle), &[mapped(3, 1, 0)]), "past the range");
        assert!(library.map_tiles(range.buffer, Some(section.handle), &[mapped(0, 1, 2), mapped(1, 1, 1)]));
    }
    assert_eq!(tiles_read(), [Some(2), Some(1), None]);
    // SAFETY: as above.
    unsafe {
        assert!(library.map_tiles(range.buffer, None, &[mapped(0, 1, 0)]));
        assert!(library.map_tiles(range.buffer, Some(section.handle), &[mapped(1, 2, 2)]));
    }
    assert_eq!(tiles_read(), [None, Some(2), Some(3)]);
    // SAFETY: as above; every list that read them has run, and the range shows nothing any more.
    unsafe {
        assert!(library.map_tiles(range.buffer, None, &[mapped(1, 2, 0)]));
        library.give_back(read_back.handle.0);
        library.give_back(range.buffer.0);
        library.give_back(section.handle.0);
    }
}

/// Ranges are mapped by the thread that commits next, while other threads commit and change the
/// tiles of textures on the same queue. No mapping is lost by that.
#[test]
fn no_mapping_of_a_range_is_lost_while_other_threads_use_the_queue() {
    const TILES_OF_THE_RANGE: u64 = 4096;
    const TILES_OF_THE_SECTION: u64 = 256;
    const CHANGES: u64 = 60_000;
    let library = NativeLibrary::linked();
    let section = library.section(TILES_OF_THE_SECTION * TILE_BYTE_COUNT).expect("a section");
    for tile in 0..TILES_OF_THE_SECTION {
        // SAFETY: the buffer's own bytes, which nothing else reads or writes yet.
        unsafe { section.bytes.as_ptr().add((tile * TILE_BYTE_COUNT) as usize).cast::<u32>().write(tile as u32 + 1) };
    }
    let range = library.range_of_addresses(TILES_OF_THE_RANGE * TILE_BYTE_COUNT).expect("a range");
    let read_back = library.make_shared_buffer(4 * TILES_OF_THE_RANGE).expect("a buffer to copy into");
    let elsewhere = library.make_shared_buffer(256).expect("a buffer other lists copy in");
    // SAFETY: made above.
    unsafe { library.make_resident(section.handle.0) };
    let description = StreamedTextureDescription {
        pixel_format_metal_number: ColourPixelFormat::Rgba8Unorm.metal_number(),
        width: 1024,
        height: 1024,
        mip_count: 1,
        layer_count: 1,
        depth: 1,
    };
    let texture = library.texture(description).expect("a texture of tiles");
    let heap = library.heap(texture.tile_counts[0]).expect("a heap of tiles");
    let commit = |copies: &[(BufferBytes, BufferBytes)]| {
        let mut list = ListRecorder::new();
        for (source, target) in copies {
            list.record(Command::CopyBuffer { source: *source, target: *target, byte_count: 4 });
        }
        // SAFETY: every buffer was made above and stays until the end of the test.
        unsafe { library.commit(&[Work::Compute(list.finish())]) }.expect("a commit").commit
    };
    let mut mapped = vec![0_u32; TILES_OF_THE_RANGE as usize];
    let are_done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !are_done.load(Ordering::Relaxed) {
                library.change_the_tiles(texture.handle, Some(heap), &[TilesOfALevel { level: 0, first_tile: 0 }], &[]);
                library.change_the_tiles(texture.handle, None, &[], &[0]);
            }
        });
        scope.spawn(|| {
            let at = |first_byte| BufferBytes { buffer: elsewhere.handle, first_byte };
            while !are_done.load(Ordering::Relaxed) {
                library.wait(commit(&[(at(0), at(128))]), TIMEOUT);
            }
        });
        for change in 0..CHANGES {
            let place = change * 1597 % TILES_OF_THE_RANGE;
            let shown = change * 11 % TILES_OF_THE_SECTION;
            let shows = change / TILES_OF_THE_RANGE % 2 == 0 || change % 3 == 0;
            let tiles = [TilesMapped { first_tile: place, tile_count: 1, first_tile_in_the_section: shown }];
            // SAFETY: made above, resident before the commits that read them.
            assert!(unsafe { library.map_tiles(range.buffer, shows.then_some(section.handle), &tiles) });
            mapped[place as usize] = if shows { shown as u32 + 1 } else { 0 };
        }
        are_done.store(true, Ordering::Relaxed);
    });
    let of = |buffer, stride: u64| (0..TILES_OF_THE_RANGE).map(move |tile| BufferBytes { buffer, first_byte: tile * stride });
    let copies: Vec<_> = of(range.buffer, TILE_BYTE_COUNT).zip(of(read_back.handle, 4)).collect();
    assert!(library.wait(commit(&copies), TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the buffer's own bytes, which the GPU has finished writing.
    let read = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr().cast::<u32>(), mapped.len()) };
    let lost = read.iter().zip(&mapped).filter(|(read, mapped)| read != mapped).count();
    assert_eq!(lost, 0, "tiles of {TILES_OF_THE_RANGE} are not as they were mapped last");
}

/// A depth-stencil state is made of a description and has a handle; the device says of itself
/// whether it tests depth bounds. No work of the GPU.
#[test]
fn a_depth_stencil_state_has_a_handle_and_the_device_says_whether_it_tests_depth_bounds() {
    use graphics_layer_metal::render_pass::{CompareFunction, DepthStencilDescription};
    let library = NativeLibrary::linked();
    let tested = DepthStencilDescription { depth_compare: CompareFunction::GreaterEqual, depth_write: true, front: None, back: None };
    let state = library.depth_stencil_state(&tested).expect("a state that tests depth");
    let other = library.depth_stencil_state(&DepthStencilDescription::NOTHING_TESTED).expect("a state that tests nothing");
    assert_ne!(state, other);
    println!("the device tests depth bounds: {}", library.gpu_tests_depth_bounds());
}
