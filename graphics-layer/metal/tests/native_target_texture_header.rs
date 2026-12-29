//! The words of a target texture's description: the native header and the Rust side agree on
//! their count and order. No GPU.
mod header_values;

use graphics_layer_metal::pixel_format::{ColourPixelFormat, TargetPixelFormat};
use graphics_layer_metal::target_texture::{StorageMode, TARGET_TEXTURE_WORD_COUNT, TargetTextureDescription, TargetTextureMaking, TextureUsage};
use graphics_layer_metal::texture_view::ViewTextureType;

const HEADER_TEXT: &str = include_str!("../native/metal4_target_textures.h");

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

#[test]
fn every_word_stands_where_the_header_reads_it() {
    assert_eq!(header_value("GRAPHICS_LAYER_TARGET_TEXTURE_WORD_COUNT"), TARGET_TEXTURE_WORD_COUNT as u64);
    let description = TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(ColourPixelFormat::Rgba16Float),
        texture_type: ViewTextureType::FlatArray,
        width: 640,
        height: 360,
        depth: 1,
        layer_count: 6,
        mip_count: 4,
        sample_count: 1,
        making: TargetTextureMaking {
            usage: TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ),
            storage_mode: StorageMode::Private,
        },
    };
    let words = description.words();
    let word = |name: &str| words[header_value(name) as usize];
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_PIXEL_FORMAT"), 115);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_TYPE"), 3);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_WIDTH"), 640);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_HEIGHT"), 360);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_LAYER_COUNT"), 6);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_MIP_COUNT"), 4);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_USAGE"), 5);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_STORAGE_MODE"), 2);
    assert_eq!(word("GRAPHICS_LAYER_TARGET_TEXTURE_SAMPLE_COUNT"), 1);
}
