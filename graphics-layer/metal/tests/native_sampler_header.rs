//! The words of a sampler's description and the statuses of its making: the native header
//! and the Rust side agree on their count, order and numbers. No GPU.
mod header_values;

use graphics_layer_metal::render_pass::CompareFunction;
use graphics_layer_metal::sampler::{AddressMode, BorderColour, MinMagFilter, MipFilter, SAMPLER_WORD_COUNT, SamplerDescription, SamplerStatus};

const HEADER_TEXT: &str = include_str!("../native/metal4_samplers.h");

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

#[test]
fn every_word_stands_where_the_header_reads_it() {
    assert_eq!(header_value("GRAPHICS_LAYER_SAMPLER_WORD_COUNT"), SAMPLER_WORD_COUNT as u64);
    let description = SamplerDescription {
        when_minified: MinMagFilter::Linear,
        when_magnified: MinMagFilter::Nearest,
        between_levels: MipFilter::Linear,
        address_modes: [AddressMode::Repeat, AddressMode::MirrorRepeat, AddressMode::ClampToBorderColour],
        compare: CompareFunction::LessEqual,
        most_anisotropy: 8,
        level_range_bits: [1.0f32.to_bits(), 9.0f32.to_bits()],
        level_bias_bits: 0,
        border_colour: BorderColour::OpaqueWhite,
    }
    .with_level_bias(-0.5);
    let words = description.words();
    let word = |name: &str| words[header_value(name) as usize];
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_FILTER_WHEN_MINIFIED"), 1);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_FILTER_WHEN_MAGNIFIED"), 0);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_FILTER_BETWEEN_LEVELS"), 2);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_S"), 2);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_T"), 3);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_ADDRESS_MODE_R"), 5);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_COMPARE"), 3);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_MOST_ANISOTROPY"), 8);
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_FIRST_LEVEL"), u64::from(1.0f32.to_bits()));
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_LAST_LEVEL"), u64::from(9.0f32.to_bits()));
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_LEVEL_BIAS"), u64::from((-0.5f32).to_bits()));
    assert_eq!(word("GRAPHICS_LAYER_SAMPLER_BORDER_COLOUR"), 2);
}

#[test]
fn the_statuses_have_the_headers_numbers() {
    assert_eq!(header_value("SeamsSamplerMade"), SamplerStatus::Made as u64);
    assert_eq!(header_value("SeamsSamplerWithABiasTheGpuHasNot"), SamplerStatus::WithABiasTheGpuHasNot as u64);
    assert_eq!(header_value("SeamsSamplerRefusedByTheDevice"), SamplerStatus::RefusedByTheDevice as u64);
}
