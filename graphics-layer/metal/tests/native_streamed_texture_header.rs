//! The words of a streamed texture's description: the native header and the Rust side agree on
//! their count and order. No GPU.
mod header_values;

use graphics_layer_metal::streamed_texture::{STREAMED_TEXTURE_WORD_COUNT, SparsePageSize, StreamedTextureDescription};

const HEADER_TEXT: &str = include_str!("../native/metal4_streamed_textures.h");
const HEAPS_SOURCE_TEXT: &str = include_str!("../native/metal4_tile_heaps.m");

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

#[test]
fn every_word_stands_where_the_header_reads_it() {
    assert_eq!(header_value("GRAPHICS_LAYER_STREAMED_TEXTURE_WORD_COUNT"), STREAMED_TEXTURE_WORD_COUNT as u64);
    let words = StreamedTextureDescription {
        pixel_format_metal_number: 130,
        width: 1024,
        height: 512,
        mip_count: 11,
        layer_count: 3,
        depth: 7,
    }
    .words();
    let word = |name: &str| words[header_value(name) as usize];
    assert_eq!(word("GRAPHICS_LAYER_STREAMED_TEXTURE_PIXEL_FORMAT"), 130);
    assert_eq!(word("GRAPHICS_LAYER_STREAMED_TEXTURE_WIDTH"), 1024);
    assert_eq!(word("GRAPHICS_LAYER_STREAMED_TEXTURE_HEIGHT"), 512);
    assert_eq!(word("GRAPHICS_LAYER_STREAMED_TEXTURE_MIP_COUNT"), 11);
    assert_eq!(word("GRAPHICS_LAYER_STREAMED_TEXTURE_LAYER_COUNT"), 3);
    assert_eq!(word("GRAPHICS_LAYER_STREAMED_TEXTURE_DEPTH"), 7);
}

#[test]
fn every_page_size_is_one_the_native_side_knows_by_its_kibibytes() {
    for page_size in [SparsePageSize::Kibibytes16, SparsePageSize::Kibibytes64, SparsePageSize::Kibibytes256] {
        let its_case = format!("case {}:\n        *pageSize = MTLSparsePageSize{};", page_size.kibibyte_count(), page_size.kibibyte_count());
        assert!(HEAPS_SOURCE_TEXT.contains(&its_case), "{page_size:?} has no case in the native side");
    }
}
