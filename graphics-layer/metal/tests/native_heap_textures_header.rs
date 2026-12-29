//! The statuses, shapes and kinds of numbers of the textures of a heap of views: the native
//! header and the Rust side agree. No GPU.
mod header_values;

use graphics_layer_metal::view_heap::HeapTextureStatus;

const HEADER_TEXT: &str = include_str!("../native/metal4_heap_textures.h");

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

#[test]
fn the_statuses_have_the_headers_numbers() {
    assert_eq!(header_value("SeamsHeapTextureMade"), HeapTextureStatus::Made as u64);
    assert_eq!(header_value("SeamsHeapTextureRefusedByTheDevice"), HeapTextureStatus::RefusedByTheDevice as u64);
}

#[test]
fn the_shapes_and_the_kinds_of_numbers_have_the_headers_numbers() {
    use graphics_layer_metal::view_heap::{KindOfNumbers, TextureShape};
    let shapes = [
        ("SeamsHeapTextureFlat", TextureShape::Flat),
        ("SeamsHeapTextureFlatLayers", TextureShape::FlatLayers),
        ("SeamsHeapTextureFlatOfSamples", TextureShape::FlatOfSamples),
        ("SeamsHeapTextureFlatLayersOfSamples", TextureShape::FlatLayersOfSamples),
        ("SeamsHeapTextureVolume", TextureShape::Volume),
        ("SeamsHeapTextureCube", TextureShape::Cube),
        ("SeamsHeapTextureCubeLayers", TextureShape::CubeLayers),
    ];
    for (name, shape) in shapes {
        assert_eq!(header_value(name), shape as u64, "{name}");
    }
    assert_eq!(header_value("GRAPHICS_LAYER_HEAP_TEXTURE_SHAPE_COUNT"), TextureShape::ALL.len() as u64);
    let numbers = [
        ("SeamsHeapTextureFractions", KindOfNumbers::Fractions),
        ("SeamsHeapTextureWholeWithoutSign", KindOfNumbers::WholeWithoutSign),
        ("SeamsHeapTextureWholeWithSign", KindOfNumbers::WholeWithSign),
    ];
    for (name, kind) in numbers {
        assert_eq!(header_value(name), kind as u64, "{name}");
    }
    assert_eq!(header_value("GRAPHICS_LAYER_HEAP_TEXTURE_NUMBERS_COUNT"), KindOfNumbers::ALL.len() as u64);
}
