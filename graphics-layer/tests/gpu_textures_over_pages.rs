//! Textures over pages of the game's memory, by the calls the game's process makes: blocks put as
//! Metal keeps them (`resources::tiles_of_metal`) into pages of two sections, page after page in
//! turned order, are read back through a texture mapped over those pages, level by level.
//!
//! Small bounded work: a handful of copies for each of a few textures of at most 1024 texels, one
//! list at a time, each waited for no longer than `TIMEOUT`. The first error ends the test.
//!   cargo test --offline --features gpu-tests -p graphics-layer --test gpu_textures_over_pages
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer::resources::tiled_levels::{TiledDescription, TiledMode};
use graphics_layer::resources::tiles_of_metal::{TILE_BYTE_COUNT, TilesOfMetal, boxes_of_tiles};
use graphics_layer_metal::list::{BoxBytes, BufferBytes, Command, ListRecorder, TextureLevel};
use graphics_layer_metal::native_library::{Committed, NativeLibrary, Work};
use graphics_layer_metal::streamed_texture::StreamedTextureDescription;
use graphics_layer_metal::streamed_textures_of_the_layer::StreamedTextureMaker;
use graphics_layer_metal::textures_over_pages::{PagesOfABox, PagesOfATexture};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);
const SECTION_BYTE_COUNT: u64 = 4 << 20;
const PAGES_OF_A_SECTION: u32 = (SECTION_BYTE_COUNT / TILE_BYTE_COUNT) as u32;

fn made_up(seed: u32, byte_count: usize) -> Vec<u8> {
    let value = |place: u32| place.wrapping_mul(2_654_435_761).wrapping_add(seed.wrapping_mul(40_503));
    (0..byte_count as u32).map(|place| ((value(place) ^ value(place) >> 15).wrapping_mul(2_246_822_519) >> 24) as u8).collect()
}

/// Metal's number of a format, the bytes of its block, the sides and the count of levels.
const TEXTURES: [(u64, u32, [u32; 2], u32); 8] = [
    (130, 8, [1024, 1024], 11),
    (152, 16, [1024, 1024], 11),
    (152, 16, [512, 256], 10),
    (130, 8, [128, 512], 10),
    (152, 16, [256, 256], 4),
    (130, 8, [64, 64], 7),
    (152, 16, [32, 32], 1),
    (152, 16, [4, 4], 1),
];

#[test]
fn a_texture_shows_the_blocks_that_lie_in_the_pages_of_sections() {
    let library = NativeLibrary::linked();
    let sections = [(); 2].map(|()| library.section(SECTION_BYTE_COUNT).expect("a section"));
    let read_back = library.make_shared_buffer(SECTION_BYTE_COUNT).expect("a buffer to copy into");
    let mut tried = 0;
    for (number, (format, element_byte_count, [width, height], level_count)) in TEXTURES.into_iter().enumerate() {
        for mode in [TiledMode::Blocks4KibStandard, TiledMode::Blocks64KibStandard, TiledMode::Blocks64KibDisplay] {
            let of = TiledDescription { width, height, level_count, element_byte_count, texels_along_an_element: 4, mode };
            let Some(tiles) = TilesOfMetal::new(of) else { continue };
            tried += 1;
            let rows: Vec<Vec<u8>> =
                (0..level_count).map(|level| made_up(number as u32 * 16 + level, tiles.row_byte_count(level).unwrap() as usize)).collect();
            let mut memory = vec![0; tiles.byte_count_from(0).unwrap().next_multiple_of(TILE_BYTE_COUNT) as usize];
            rows.iter().enumerate().for_each(|(level, rows)| tiles.put(level as u32, rows, &mut memory).expect("the level's rows"));

            // Every other page in the other section, the last first.
            let page_of = |tile: u32| (tile as usize % 2, PAGES_OF_A_SECTION - 1 - tile);
            for (tile, bytes) in memory.chunks_exact(TILE_BYTE_COUNT as usize).enumerate() {
                let (section, page) = page_of(tile as u32);
                // SAFETY: a page inside the section, which no list reads: each was waited for.
                unsafe { sections[section].bytes.as_ptr().add(page as usize * bytes.len()).copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) }
            }
            let description =
                StreamedTextureDescription { pixel_format_metal_number: format, width, height, mip_count: level_count, layer_count: 1, depth: 1 };
            let made = library.texture_over_pages(description).expect("a texture");
            assert_eq!((made.first_level_in_the_tail, &made.tile_counts), (tiles.first_level_of_the_tail(), &tiles.tile_counts()), "{of:?}");
            let mut boxes = Vec::new();
            for level in (0..level_count).filter(|level| *level <= made.first_level_in_the_tail) {
                let bytes = tiles.bytes_of_the_tiles(level).unwrap();
                for tile in 0..made.tile_counts[level as usize] {
                    let (section, first_page) = page_of((bytes.start / TILE_BYTE_COUNT) as u32 + tile);
                    let place = boxes_of_tiles(tile, 1, tiles.tiles_across(level).unwrap())[0];
                    boxes.push(PagesOfABox { level, tiles: place, section: sections[section].handle, first_page });
                }
            }
            assert_eq!(library.map_pages(&[PagesOfATexture { texture: made.handle, boxes }]), [true]);

            let mut list = ListRecorder::new();
            let mut first_byte = 0;
            for level in 0..level_count {
                let size = [width, height].map(|side| (side >> level).max(1));
                let row_byte_count = size[0].div_ceil(4) * element_byte_count;
                list.record(Command::CopyTextureToBuffer {
                    source: TextureLevel { texture: made.handle, slice: 0, mip_level: level },
                    source_origin: [0, 0, 0],
                    size: [size[0], size[1], 1],
                    target: BoxBytes {
                        bytes: BufferBytes { buffer: read_back.handle, first_byte },
                        row_byte_count,
                        image_byte_count: row_byte_count * size[1].div_ceil(4),
                    },
                });
                first_byte += rows[level as usize].len() as u64;
            }
            // SAFETY: all it names was made above, is resident, and is given back after its commit.
            let committed = unsafe { library.commit(&[Work::Compute(list.finish())]) };
            let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
            library.let_a_texture_go(made.handle);
            assert!(library.wait(commit, TIMEOUT));
            assert_eq!(library.progress().error, None);
            let expected = rows.concat();
            // SAFETY: the buffer's own bytes, which the GPU has finished writing.
            let read = unsafe { std::slice::from_raw_parts(read_back.bytes.as_ptr(), expected.len()) };
            let different = read.iter().zip(&expected).filter(|(read, expected)| read != expected).count();
            assert_eq!(different, 0, "{of:?}");
        }
    }
    println!("{tried} textures");
    let past_the_end = PagesOfABox { level: 0, tiles: [0, 0, 1, 1], section: sections[0].handle, first_page: PAGES_OF_A_SECTION };
    let description = StreamedTextureDescription { pixel_format_metal_number: 152, width: 32, height: 32, mip_count: 1, layer_count: 1, depth: 1 };
    let made = [(); 3].map(|()| library.texture_over_pages(description).expect("a texture").handle);
    let inside = PagesOfABox { first_page: 0, ..past_the_end };
    let each = [inside, past_the_end, inside];
    let pages: Vec<_> = made.iter().zip(each).map(|(texture, one)| PagesOfATexture { texture: *texture, boxes: vec![one] }).collect();
    assert_eq!(library.map_pages(&pages), [true, false, true], "one that is not mapped leaves the others theirs");
    made.into_iter().for_each(|texture| library.let_a_texture_go(texture));
    // SAFETY: made above; every list that named them has run.
    sections.iter().chain([&read_back]).for_each(|buffer| unsafe { library.give_back(buffer.handle.0) });
}
