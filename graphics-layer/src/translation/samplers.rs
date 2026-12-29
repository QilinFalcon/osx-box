//! A sampler, from what sga or a program says of it to Metal's description of one.
//!
//! Two sources and no third: a description of sga's table of samplers
//! (`crate::resources::sampler`), and the four words a program carries for a sampler fixed
//! in it. A sampler Metal has no equal for is refused with the reason, never made nearly.
//!
//! WRITTEN DOWN, NOT DERIVED (README, "Still written down"):
//! - The meaning of sga's filter word, address modes and comparison numbers. They are the
//!   console interface's published numbers for a sampler: the function the fields' places are
//!   read from (`sampler_make`) uses the bits for anisotropic and for linear when magnified
//!   and when minified, and the shift to the reduction, as that list says; the mip bit and
//!   the reduction pass two small tables of the game's data, not read.
//! - One bit of the filter word is sga's own: the filter between the slices of a volume.
//!   Metal filters a volume's third direction as the other two, so the bit is not carried.
//! - The layout of a program's four words: the console GPU's published sampler words.
//!
//! Minimum and maximum are refused from both sources: no run has met one (the host writes a
//! line for each it makes, and seams173 and seams177 have none).
use crate::resources::sampler::SamplerOfSga;
use graphics_layer_metal::arguments::FixedSampler;
use graphics_layer_metal::render_pass::CompareFunction;
use graphics_layer_metal::sampler::{AddressMode, BorderColour, COMPARE_FUNCTIONS, MinMagFilter, MipFilter, SamplerDescription};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SamplerRefused {
    MinimumOrMaximum,
    FilterNotKnown,
    AddressModeMetalHasNot,
    ComparisonNotKnown,
    /// Reached by a border address mode, and none of Metal's three colours.
    BorderColourMetalHasNot,
    /// Point taps along the line of anisotropy, more than one.
    AnisotropicPoints,
}

impl SamplerRefused {
    pub const ALL: [Self; 6] = [
        Self::MinimumOrMaximum,
        Self::FilterNotKnown,
        Self::AddressModeMetalHasNot,
        Self::ComparisonNotKnown,
        Self::BorderColourMetalHasNot,
        Self::AnisotropicPoints,
    ];

    pub const fn in_words(self) -> &'static str {
        match self {
            Self::MinimumOrMaximum => "minimum or maximum",
            Self::FilterNotKnown => "a filter not known",
            Self::AddressModeMetalHasNot => "an address mode Metal has not",
            Self::ComparisonNotKnown => "a comparison not known",
            Self::BorderColourMetalHasNot => "a border colour in use that Metal has not",
            Self::AnisotropicPoints => "anisotropic with point taps",
        }
    }
}

const MOST_ANISOTROPY: u8 = 16;

const SGA_LINEAR_BETWEEN_LEVELS: u16 = 0x1;
const SGA_LINEAR_WHEN_MAGNIFIED: u16 = 0x4;
const SGA_LINEAR_WHEN_MINIFIED: u16 = 0x10;
const SGA_ANISOTROPIC: u16 = 0x40;
const SGA_REDUCTION_SHIFT: u32 = 7;
const SGA_REDUCTION_BITS: u16 = 0x3;
const SGA_REDUCTION_NONE: u16 = 0;
const SGA_REDUCTION_COMPARISON: u16 = 1;
/// sga's own: not carried, see the head of the file.
const SGA_LINEAR_BETWEEN_SLICES: u16 = 0x400;
const SGA_FILTER_BITS: u16 = SGA_LINEAR_BETWEEN_LEVELS
    | SGA_LINEAR_WHEN_MAGNIFIED
    | SGA_LINEAR_WHEN_MINIFIED
    | SGA_ANISOTROPIC
    | SGA_REDUCTION_BITS << SGA_REDUCTION_SHIFT
    | SGA_LINEAR_BETWEEN_SLICES;
/// sga counts its comparisons from 1, in the order of Metal's from 0.
const SGA_FIRST_COMPARISON: u8 = 1;

fn min_mag(linear: bool) -> MinMagFilter {
    if linear { MinMagFilter::Linear } else { MinMagFilter::Nearest }
}

fn sga_address_mode(mode: u8) -> Result<AddressMode, SamplerRefused> {
    match mode {
        1 => Ok(AddressMode::Repeat),
        2 => Ok(AddressMode::MirrorRepeat),
        3 => Ok(AddressMode::ClampToEdge),
        4 => Ok(AddressMode::ClampToBorderColour),
        5 => Ok(AddressMode::MirrorClampToEdge),
        _ => Err(SamplerRefused::AddressModeMetalHasNot),
    }
}

/// The colour beyond the edge, asked only of a sampler that can reach it: Metal has three.
fn border_colour(reached: bool, colour: impl FnOnce() -> Option<BorderColour>) -> Result<BorderColour, SamplerRefused> {
    if reached {
        colour().ok_or(SamplerRefused::BorderColourMetalHasNot)
    } else {
        // One spelling for a colour nothing reads, so that equal samplers are one.
        Ok(BorderColour::TransparentBlack)
    }
}

/// Metal takes no level below 0 and no last level below the first; a number that is none
/// is the level 0 for the first and the first for the last.
fn level_range(first: f32, last: f32) -> [u32; 2] {
    let first = if first >= 0.0 { first } else { 0.0 };
    let last = if last >= first { last } else { first };
    [first.to_bits(), last.to_bits()]
}

pub fn of_sga(sampler: &SamplerOfSga) -> Result<SamplerDescription, SamplerRefused> {
    let filter = sampler.filter;
    if filter & !SGA_FILTER_BITS != 0 {
        return Err(SamplerRefused::FilterNotKnown);
    }
    let compare = match filter >> SGA_REDUCTION_SHIFT & SGA_REDUCTION_BITS {
        SGA_REDUCTION_NONE => CompareFunction::Never,
        SGA_REDUCTION_COMPARISON => *sampler
            .comparison
            .checked_sub(SGA_FIRST_COMPARISON)
            .and_then(|function| COMPARE_FUNCTIONS.get(function as usize))
            .ok_or(SamplerRefused::ComparisonNotKnown)?,
        _ => return Err(SamplerRefused::MinimumOrMaximum),
    };
    let anisotropic = filter & SGA_ANISOTROPIC != 0;
    let [s, t, r] = sampler.address_modes;
    let address_modes = [sga_address_mode(s)?, sga_address_mode(t)?, sga_address_mode(r)?];
    let description = SamplerDescription {
        when_minified: min_mag(anisotropic || filter & SGA_LINEAR_WHEN_MINIFIED != 0),
        when_magnified: min_mag(anisotropic || filter & SGA_LINEAR_WHEN_MAGNIFIED != 0),
        between_levels: if filter & SGA_LINEAR_BETWEEN_LEVELS != 0 {
            MipFilter::Linear
        } else {
            MipFilter::Nearest
        },
        address_modes,
        compare,
        most_anisotropy: if anisotropic {
            sampler.anisotropy.clamp(1, MOST_ANISOTROPY)
        } else {
            1
        },
        level_range_bits: level_range(sampler.level_range[0], sampler.level_range[1]),
        level_bias_bits: 0,
        border_colour: border_colour(address_modes.contains(&AddressMode::ClampToBorderColour), || {
            match sampler.border_colour {
                [0.0, 0.0, 0.0, 0.0] => Some(BorderColour::TransparentBlack),
                [0.0, 0.0, 0.0, 1.0] => Some(BorderColour::OpaqueBlack),
                [1.0, 1.0, 1.0, 1.0] => Some(BorderColour::OpaqueWhite),
                _ => None,
            }
        })?,
    };
    let bias = sampler.level_bias;
    Ok(description.with_level_bias(if bias.is_finite() { bias } else { 0.0 }))
}

/// The bits `count` wide from bit `first` of a program's word.
fn bits(word: u32, first: u32, count: u32) -> u32 {
    word >> first & ((1 << count) - 1)
}

/// Levels and the bias of a program's words count in steps of 1/256.
const PROGRAM_LEVEL_STEPS_IN_ONE: f32 = 256.0;
const PROGRAM_BIAS_BIT_COUNT: u32 = 14;
/// A program's filter when minified or magnified: bit 0 is linear, and from 2 on the taps
/// are repeated along the line of anisotropy.
const PROGRAM_FILTER_ANISOTROPIC_FROM: u32 = 2;
/// The anisotropy is a power of two; the exponent is cut at 16 taps.
const PROGRAM_MOST_ANISOTROPY_EXPONENT: u32 = 4;
const PROGRAM_NO_MIP_FILTER: u32 = 0;
const PROGRAM_BORDER_COLOUR_OF_ITS_OWN: u32 = 3;

fn program_address_mode(mode: u32) -> Result<AddressMode, SamplerRefused> {
    match mode {
        0 => Ok(AddressMode::Repeat),
        1 => Ok(AddressMode::MirrorRepeat),
        2 => Ok(AddressMode::ClampToEdge),
        3 => Ok(AddressMode::MirrorClampToEdge),
        6 => Ok(AddressMode::ClampToBorderColour),
        // The forms that clamp to half the border colour.
        _ => Err(SamplerRefused::AddressModeMetalHasNot),
    }
}

pub fn of_program_words(fixed: &FixedSampler) -> Result<SamplerDescription, SamplerRefused> {
    let [addressing, levels, filtering, border] = fixed.words;
    if bits(addressing, 29, 2) != 0 {
        return Err(SamplerRefused::MinimumOrMaximum);
    }
    let (magnified, minified) = (bits(filtering, 20, 2), bits(filtering, 22, 2));
    let anisotropic = |filter: u32| filter >= PROGRAM_FILTER_ANISOTROPIC_FROM;
    let most_anisotropy = if anisotropic(magnified) || anisotropic(minified) {
        1u8 << bits(addressing, 9, 3).min(PROGRAM_MOST_ANISOTROPY_EXPONENT)
    } else {
        1
    };
    let points_along_the_line = |filter: u32| anisotropic(filter) && filter & 1 == 0 && most_anisotropy > 1;
    if points_along_the_line(magnified) || points_along_the_line(minified) {
        return Err(SamplerRefused::AnisotropicPoints);
    }
    let address_modes = [
        program_address_mode(bits(addressing, 0, 3))?,
        program_address_mode(bits(addressing, 3, 3))?,
        program_address_mode(bits(addressing, 6, 3))?,
    ];
    let level = |first_bit: u32| bits(levels, first_bit, 12) as f32 / PROGRAM_LEVEL_STEPS_IN_ONE;
    let mip_filter = bits(filtering, 26, 2);
    let description = SamplerDescription {
        when_minified: min_mag(minified & 1 != 0),
        when_magnified: min_mag(magnified & 1 != 0),
        between_levels: match mip_filter {
            // Without a filter between levels the first level is read: said by the range.
            PROGRAM_NO_MIP_FILTER | 1 => MipFilter::Nearest,
            2 => MipFilter::Linear,
            _ => return Err(SamplerRefused::FilterNotKnown),
        },
        address_modes,
        compare: if fixed.compares {
            COMPARE_FUNCTIONS[bits(addressing, 12, 3) as usize]
        } else {
            CompareFunction::Never
        },
        most_anisotropy,
        level_range_bits: if mip_filter == PROGRAM_NO_MIP_FILTER {
            level_range(0.0, 0.0)
        } else {
            level_range(level(0), level(12))
        },
        level_bias_bits: 0,
        border_colour: border_colour(address_modes.contains(&AddressMode::ClampToBorderColour), || {
            match bits(border, 30, 2) {
                0 => Some(BorderColour::TransparentBlack),
                1 => Some(BorderColour::OpaqueBlack),
                2 => Some(BorderColour::OpaqueWhite),
                PROGRAM_BORDER_COLOUR_OF_ITS_OWN => None,
                _ => unreachable!("two bits"),
            }
        })?,
    };
    let unused = u32::BITS - PROGRAM_BIAS_BIT_COUNT;
    let bias = ((bits(filtering, 0, PROGRAM_BIAS_BIT_COUNT) << unused) as i32 >> unused) as f32 / PROGRAM_LEVEL_STEPS_IN_ONE;
    Ok(description.with_level_bias(bias))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linear everywhere, repeating, every level: what sga's table holds before the game
    /// describes anything.
    fn sga() -> SamplerOfSga {
        SamplerOfSga {
            filter: 0x15,
            address_modes: [1, 1, 1],
            level_bias: 0.0,
            anisotropy: 1,
            comparison: 1,
            border_colour: [0.0; 4],
            level_range: [0.0, 12.0],
        }
    }

    #[test]
    fn sgas_filter_bits_say_point_or_linear_for_each_direction() {
        let linear = of_sga(&sga()).unwrap();
        assert_eq!(
            linear,
            SamplerDescription {
                address_modes: [AddressMode::Repeat; 3],
                level_range_bits: [0, 12.0f32.to_bits()],
                ..SamplerDescription::PLAIN
            }
        );
        let point = of_sga(&SamplerOfSga { filter: 0, ..sga() }).unwrap();
        assert_eq!(
            (point.when_minified, point.when_magnified, point.between_levels),
            (MinMagFilter::Nearest, MinMagFilter::Nearest, MipFilter::Nearest)
        );
        let mixed = of_sga(&SamplerOfSga { filter: 0x4, ..sga() }).unwrap();
        assert_eq!(
            (mixed.when_minified, mixed.when_magnified),
            (MinMagFilter::Nearest, MinMagFilter::Linear)
        );
        // The filter between slices changes nothing.
        assert_eq!(of_sga(&SamplerOfSga { filter: 0x415, ..sga() }), Ok(linear));
    }

    #[test]
    fn anisotropy_counts_only_for_an_anisotropic_filter() {
        let sixteen = SamplerOfSga { anisotropy: 16, ..sga() };
        assert_eq!(of_sga(&sixteen).unwrap().most_anisotropy, 1);
        let anisotropic = of_sga(&SamplerOfSga { filter: 0x40, ..sixteen }).unwrap();
        assert_eq!(
            (anisotropic.most_anisotropy, anisotropic.when_minified, anisotropic.when_magnified),
            (16, MinMagFilter::Linear, MinMagFilter::Linear)
        );
        let none = SamplerOfSga {
            filter: 0x55,
            anisotropy: 0,
            ..sga()
        };
        assert_eq!(of_sga(&none).unwrap().most_anisotropy, 1);
        let beyond = SamplerOfSga {
            filter: 0x55,
            anisotropy: 31,
            ..sga()
        };
        assert_eq!(of_sga(&beyond).unwrap().most_anisotropy, 16);
    }

    #[test]
    fn a_comparison_is_the_samplers_only_with_the_filters_word_for_it() {
        let named = SamplerOfSga { comparison: 4, ..sga() };
        assert_eq!(of_sga(&named).unwrap().compare, CompareFunction::Never);
        let compares = |comparison| {
            of_sga(&SamplerOfSga {
                filter: 0x95,
                comparison,
                ..sga()
            })
            .map(|sampler| sampler.compare)
        };
        assert_eq!(compares(4), Ok(CompareFunction::LessEqual));
        assert_eq!(compares(1), Ok(CompareFunction::Never));
        assert_eq!(compares(8), Ok(CompareFunction::Always));
        assert_eq!(compares(0), Err(SamplerRefused::ComparisonNotKnown));
        assert_eq!(compares(9), Err(SamplerRefused::ComparisonNotKnown));
    }

    #[test]
    fn what_metal_has_no_equal_for_is_refused() {
        let refused = |sampler: SamplerOfSga| of_sga(&sampler).unwrap_err();
        assert_eq!(refused(SamplerOfSga { filter: 0x115, ..sga() }), SamplerRefused::MinimumOrMaximum);
        assert_eq!(refused(SamplerOfSga { filter: 0x195, ..sga() }), SamplerRefused::MinimumOrMaximum);
        assert_eq!(refused(SamplerOfSga { filter: 0x215, ..sga() }), SamplerRefused::FilterNotKnown);
        let no_mode = SamplerOfSga {
            address_modes: [1, 0, 1],
            ..sga()
        };
        assert_eq!(refused(no_mode), SamplerRefused::AddressModeMetalHasNot);
    }

    #[test]
    fn a_border_colour_matters_only_where_an_address_mode_reaches_it() {
        let red = SamplerOfSga {
            border_colour: [1.0, 0.0, 0.0, 0.0],
            ..sga()
        };
        assert_eq!(of_sga(&red).unwrap().border_colour, BorderColour::TransparentBlack);
        let reached = SamplerOfSga {
            address_modes: [3, 4, 5],
            ..red
        };
        assert_eq!(of_sga(&reached), Err(SamplerRefused::BorderColourMetalHasNot));
        let white = of_sga(&SamplerOfSga {
            border_colour: [1.0; 4],
            ..reached
        })
        .unwrap();
        assert_eq!(white.border_colour, BorderColour::OpaqueWhite);
        assert_eq!(
            white.address_modes,
            [
                AddressMode::ClampToEdge,
                AddressMode::ClampToBorderColour,
                AddressMode::MirrorClampToEdge
            ]
        );
    }

    #[test]
    fn levels_and_bias_are_numbers_metal_takes() {
        let odd = SamplerOfSga {
            level_range: [-1.0, f32::NAN],
            level_bias: f32::NAN,
            ..sga()
        };
        let described = of_sga(&odd).unwrap();
        assert_eq!((described.level_range_bits, described.level_bias_bits), ([0, 0], 0));
        let biased = SamplerOfSga {
            level_range: [2.0, 1.0],
            level_bias: -0.75,
            ..sga()
        };
        let described = of_sga(&biased).unwrap();
        assert_eq!(described.level_range_bits, [2.0f32.to_bits(); 2]);
        assert_eq!(described.level_bias(), -0.75);
    }

    fn fixed(words: [u32; 4]) -> FixedSampler {
        FixedSampler { words, compares: false }
    }

    /// Words the console's compiler wrote for samplers of known descriptions.
    #[test]
    fn a_programs_words_are_read_field_by_field() {
        let point = of_program_words(&fixed([0x3088, 0x0054_0100, 0x1400_0080, 0x8000_0000])).unwrap();
        assert_eq!(
            point,
            SamplerDescription {
                when_minified: MinMagFilter::Nearest,
                when_magnified: MinMagFilter::Nearest,
                between_levels: MipFilter::Nearest,
                address_modes: [AddressMode::Repeat, AddressMode::MirrorRepeat, AddressMode::ClampToEdge],
                level_range_bits: [1.0f32.to_bits(), 5.25f32.to_bits()],
                ..SamplerDescription::PLAIN
            }
            .with_level_bias(0.5)
        );
        let anisotropic = of_program_words(&fixed([0x369E, 0x00FF_F000, 0x18F0_3E00, 0x8000_0000])).unwrap();
        assert_eq!(
            (anisotropic.most_anisotropy, anisotropic.when_minified, anisotropic.between_levels),
            (8, MinMagFilter::Linear, MipFilter::Linear)
        );
        assert_eq!(
            anisotropic.address_modes,
            [
                AddressMode::ClampToBorderColour,
                AddressMode::MirrorClampToEdge,
                AddressMode::ClampToEdge
            ]
        );
        assert_eq!(anisotropic.border_colour, BorderColour::OpaqueWhite);
        assert_eq!(anisotropic.level_bias(), -2.0);
        assert_eq!(anisotropic.level_range_bits, [0, (4095.0f32 / 256.0).to_bits()]);
    }

    #[test]
    fn a_program_compares_through_a_sampler_only_where_its_translation_says_so() {
        let words = [0x3006, 0x00FF_F000, 0x1450_0000, 0x4000_0000];
        assert_eq!(of_program_words(&fixed(words)).unwrap().compare, CompareFunction::Never);
        let compares = FixedSampler { words, compares: true };
        let described = of_program_words(&compares).unwrap();
        assert_eq!(described.compare, CompareFunction::LessEqual);
        assert_eq!(described.address_modes[0], AddressMode::ClampToBorderColour);
        assert_eq!(described.border_colour, BorderColour::OpaqueBlack);
    }

    #[test]
    fn a_program_without_a_filter_between_levels_reads_the_first_level() {
        let described = of_program_words(&fixed([0x3002, 0x00FF_F000, 0x1010_0000, 0])).unwrap();
        assert_eq!((described.between_levels, described.level_range_bits), (MipFilter::Nearest, [0, 0]));
        assert_eq!(described.when_magnified, MinMagFilter::Linear);
    }

    #[test]
    fn of_a_programs_words_too_what_metal_has_no_equal_for_is_refused() {
        let refused = |words| of_program_words(&fixed(words)).unwrap_err();
        assert_eq!(
            refused([0x2000_3003, 0x00FF_F000, 0x1850_0000, 0x8000_0000]),
            SamplerRefused::MinimumOrMaximum
        );
        // Clamp to half the border colour.
        assert_eq!(refused([0x3004, 0, 0x1450_0000, 0]), SamplerRefused::AddressModeMetalHasNot);
        // A colour of the program's own behind a border address mode.
        assert_eq!(
            refused([0x3006, 0, 0x1450_0000, 0xC000_0000]),
            SamplerRefused::BorderColourMetalHasNot
        );
        assert!(of_program_words(&fixed([0x3002, 0, 0x1450_0000, 0xC000_0000])).is_ok());
        // Point taps along the line: none at one tap, refused at more.
        assert_eq!(refused([0x3200, 0, 0x14A0_0000, 0]), SamplerRefused::AnisotropicPoints);
        let one_tap = of_program_words(&fixed([0x3000, 0, 0x14A0_0000, 0])).unwrap();
        assert_eq!((one_tap.when_minified, one_tap.most_anisotropy), (MinMagFilter::Nearest, 1));
    }
}
