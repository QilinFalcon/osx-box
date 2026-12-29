//! The texels of a picture of a frame as numbers: how a pixel format of Metal lies in bytes,
//! every component as the number a program reads there, and what a picture's numbers are
//! together (the least, the greatest, the middle one, and how many are no numbers).
//!
//! A fraction is said as the fraction (255 of a byte is 1), a whole number as itself, a float
//! as it is; an sRGB format as the fraction stored, not made linear. Nothing is clamped:
//! that a value is too large or no number is what the summary is for.
use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat};

/// The most components a texel has.
pub const MOST_COMPONENTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    Fractions,
    FractionsWithSign,
    Whole,
    WholeWithSign,
    Floats,
}

/// How the texels of a format lie in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Texels {
    /// Components of whole bytes one after the other; `blue_first`: blue, green, red, alpha.
    Plain {
        component_count: usize,
        bytes_a_component: usize,
        numbers: Numbers,
        blue_first: bool,
    },
    /// Thirty-two bits: red, green and blue of ten bits from the lowest, alpha of two.
    TenTenTenTwo { whole: bool },
    /// Thirty-two bits of three floats without sign: red and green of eleven bits, blue of ten.
    ElevenElevenTenFloats,
    /// Thirty-two bits: three mantissas of nine bits from the lowest, one exponent of five.
    NineNineNineWithAnExponent,
}

const fn plain(component_count: usize, bytes_a_component: usize, numbers: Numbers) -> Option<Texels> {
    Some(Texels::Plain {
        component_count,
        bytes_a_component,
        numbers,
        blue_first: false,
    })
}

/// How a colour format lies in bytes; nothing for the packed formats of sixteen bits, which
/// no copy of the layer brings into a buffer.
pub const fn texels_of_a_colour(format: ColourPixelFormat) -> Option<Texels> {
    use ColourPixelFormat::*;
    use Numbers::*;
    match format {
        A8Unorm | R8Unorm => plain(1, 1, Fractions),
        R8Snorm => plain(1, 1, FractionsWithSign),
        R8Uint => plain(1, 1, Whole),
        R8Sint => plain(1, 1, WholeWithSign),
        R16Unorm => plain(1, 2, Fractions),
        R16Snorm => plain(1, 2, FractionsWithSign),
        R16Uint => plain(1, 2, Whole),
        R16Sint => plain(1, 2, WholeWithSign),
        R16Float => plain(1, 2, Floats),
        Rg8Unorm => plain(2, 1, Fractions),
        Rg8Snorm => plain(2, 1, FractionsWithSign),
        Rg8Uint => plain(2, 1, Whole),
        Rg8Sint => plain(2, 1, WholeWithSign),
        Abgr4Unorm => None,
        R32Uint => plain(1, 4, Whole),
        R32Sint => plain(1, 4, WholeWithSign),
        R32Float => plain(1, 4, Floats),
        Rg16Unorm => plain(2, 2, Fractions),
        Rg16Snorm => plain(2, 2, FractionsWithSign),
        Rg16Uint => plain(2, 2, Whole),
        Rg16Sint => plain(2, 2, WholeWithSign),
        Rg16Float => plain(2, 2, Floats),
        Rgba8Unorm | Rgba8UnormSrgb => plain(4, 1, Fractions),
        Rgba8Snorm => plain(4, 1, FractionsWithSign),
        Rgba8Uint => plain(4, 1, Whole),
        Rgba8Sint => plain(4, 1, WholeWithSign),
        Bgra8Unorm | Bgra8UnormSrgb => Some(Texels::Plain {
            component_count: 4,
            bytes_a_component: 1,
            numbers: Fractions,
            blue_first: true,
        }),
        Rgb10A2Unorm => Some(Texels::TenTenTenTwo { whole: false }),
        Rgb10A2Uint => Some(Texels::TenTenTenTwo { whole: true }),
        Rg11B10Float => Some(Texels::ElevenElevenTenFloats),
        Rgb9E5Float => Some(Texels::NineNineNineWithAnExponent),
        Rg32Uint => plain(2, 4, Whole),
        Rg32Sint => plain(2, 4, WholeWithSign),
        Rg32Float => plain(2, 4, Floats),
        Rgba16Unorm => plain(4, 2, Fractions),
        Rgba16Snorm => plain(4, 2, FractionsWithSign),
        Rgba16Uint => plain(4, 2, Whole),
        Rgba16Sint => plain(4, 2, WholeWithSign),
        Rgba16Float => plain(4, 2, Floats),
        Rgba32Uint => plain(4, 4, Whole),
        Rgba32Sint => plain(4, 4, WholeWithSign),
        Rgba32Float => plain(4, 4, Floats),
    }
}

/// The colour format whose texels are the bytes of the depth plane of a depth format: what
/// the plane is copied into to be read.
pub const fn numbers_of_the_depth_plane(format: DepthPixelFormat) -> ColourPixelFormat {
    match format {
        DepthPixelFormat::Depth16Unorm => ColourPixelFormat::R16Unorm,
        DepthPixelFormat::Depth32Float | DepthPixelFormat::Depth32FloatStencil8 => ColourPixelFormat::R32Float,
    }
}

/// A float of sixteen bits.
pub fn half(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = u32::from(bits >> 10 & 0x1f);
    let mantissa = u32::from(bits & 0x3ff);
    let magnitude = match exponent {
        // Below the least exponent the mantissa counts steps of two to the minus 24.
        0 => (mantissa as f32 * f32::from_bits(0x3380_0000)).to_bits(),
        31 => 0x7f80_0000 | mantissa << 13,
        exponent => (exponent + 112) << 23 | mantissa << 13,
    };
    f32::from_bits(sign | magnitude)
}

/// A float without a sign of five bits of exponent above `mantissa_bits` of mantissa: the
/// float of sixteen bits with the same exponent and the mantissa's upper bits.
fn small_float(bits: u32, mantissa_bits: u32) -> f32 {
    half((bits << (10 - mantissa_bits)) as u16)
}

fn whole_of(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |number, byte| number << 8 | u32::from(*byte))
}

fn component(bytes: &[u8], numbers: Numbers) -> f32 {
    let bit_count = bytes.len() as u32 * 8;
    let bits = whole_of(bytes);
    let with_sign = ((bits << (32 - bit_count)) as i32 >> (32 - bit_count)) as f32;
    let greatest = ((1u64 << bit_count) - 1) as f32;
    match numbers {
        Numbers::Fractions => bits as f32 / greatest,
        // The least value of all stands for minus one as the one above it does.
        Numbers::FractionsWithSign => (with_sign / ((1u64 << (bit_count - 1)) - 1) as f32).max(-1.0),
        Numbers::Whole => bits as f32,
        Numbers::WholeWithSign => with_sign,
        Numbers::Floats if bytes.len() == 2 => half(bits as u16),
        Numbers::Floats => f32::from_bits(bits),
    }
}

impl Texels {
    pub const fn byte_count_of_a_texel(&self) -> usize {
        match self {
            Texels::Plain {
                component_count,
                bytes_a_component,
                ..
            } => *component_count * *bytes_a_component,
            Texels::TenTenTenTwo { .. } | Texels::ElevenElevenTenFloats | Texels::NineNineNineWithAnExponent => 4,
        }
    }

    pub const fn component_count(&self) -> usize {
        match self {
            Texels::Plain { component_count, .. } => *component_count,
            Texels::TenTenTenTwo { .. } => 4,
            Texels::ElevenElevenTenFloats | Texels::NineNineNineWithAnExponent => 3,
        }
    }

    /// Whether a float of sixteen bits holds every value of a component as it is.
    pub const fn fits_floats_of_sixteen_bits(&self) -> bool {
        match self {
            Texels::Plain {
                bytes_a_component,
                numbers,
                ..
            } => *bytes_a_component == 1 || (*bytes_a_component == 2 && matches!(numbers, Numbers::Floats)),
            Texels::ElevenElevenTenFloats => true,
            Texels::TenTenTenTwo { .. } | Texels::NineNineNineWithAnExponent => false,
        }
    }

    /// The components of the texel in `bytes`, red first.
    pub fn components(&self, bytes: &[u8]) -> [f32; MOST_COMPONENTS] {
        let mut components = [0.0; MOST_COMPONENTS];
        match *self {
            Texels::Plain {
                component_count,
                bytes_a_component,
                numbers,
                blue_first,
            } => {
                for (index, of_one) in bytes.chunks_exact(bytes_a_component).take(component_count).enumerate() {
                    let place = if blue_first && index < 3 { 2 - index } else { index };
                    components[place] = component(of_one, numbers);
                }
            }
            Texels::TenTenTenTwo { whole } => {
                let bits = whole_of(bytes);
                let parts = [bits & 0x3ff, bits >> 10 & 0x3ff, bits >> 20 & 0x3ff, bits >> 30];
                let greatest = [1023.0, 1023.0, 1023.0, 3.0];
                for index in 0..4 {
                    components[index] = if whole {
                        parts[index] as f32
                    } else {
                        parts[index] as f32 / greatest[index]
                    };
                }
            }
            Texels::ElevenElevenTenFloats => {
                let bits = whole_of(bytes);
                components[0] = small_float(bits & 0x7ff, 6);
                components[1] = small_float(bits >> 11 & 0x7ff, 6);
                components[2] = small_float(bits >> 22, 5);
            }
            Texels::NineNineNineWithAnExponent => {
                let bits = whole_of(bytes);
                let scale = 2f32.powi((bits >> 27) as i32 - 15 - 9);
                for index in 0..3 {
                    components[index] = (bits >> (9 * index) & 0x1ff) as f32 * scale;
                }
            }
        }
        components
    }
}

/// What the numbers of one component of a picture are together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// Among the numbers that are finite; nothing where none is.
    pub least_middle_greatest: Option<[f32; 3]>,
    pub not_numbers: u64,
    pub infinite: u64,
}

/// The summary of `values`, which it reorders.
pub fn summary_of(values: &mut Vec<f32>) -> Summary {
    let not_numbers = values.iter().filter(|value| value.is_nan()).count() as u64;
    let infinite = values.iter().filter(|value| value.is_infinite()).count() as u64;
    values.retain(|value| value.is_finite());
    let least_middle_greatest = (!values.is_empty()).then(|| {
        let middle_place = values.len() / 2;
        let (below, middle, above) = values.select_nth_unstable_by(middle_place, f32::total_cmp);
        let middle = *middle;
        let least = below.iter().copied().fold(middle, f32::min);
        let greatest = above.iter().copied().fold(middle, f32::max);
        [least, middle, greatest]
    });
    Summary {
        least_middle_greatest,
        not_numbers,
        infinite,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texels(format: ColourPixelFormat) -> Texels {
        texels_of_a_colour(format).unwrap()
    }

    #[test]
    fn a_fraction_is_said_as_the_fraction_and_a_whole_number_as_itself() {
        assert_eq!(
            texels(ColourPixelFormat::Rgba8Unorm).components(&[255, 0, 51, 255]),
            [1.0, 0.0, 0.2, 1.0]
        );
        assert_eq!(
            texels(ColourPixelFormat::Bgra8Unorm).components(&[255, 0, 51, 255]),
            [0.2, 0.0, 1.0, 1.0]
        );
        assert_eq!(texels(ColourPixelFormat::Rg8Snorm).components(&[0x81, 0x80])[..2], [-1.0, -1.0]);
        assert_eq!(texels(ColourPixelFormat::R16Uint).components(&[0x34, 0x12])[0], 4660.0);
        assert_eq!(texels(ColourPixelFormat::R32Sint).components(&(-7i32).to_le_bytes())[0], -7.0);
        assert_eq!(texels(ColourPixelFormat::R16Unorm).components(&[0xff, 0xff])[0], 1.0);
    }

    #[test]
    fn floats_are_said_as_they_are_also_where_they_are_no_numbers() {
        assert_eq!(texels(ColourPixelFormat::R32Float).components(&1.5e9f32.to_le_bytes())[0], 1.5e9);
        // Sixteen bits: 1, -2, the greatest, infinity, and the smallest that is not zero.
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0xc000), -2.0);
        assert_eq!(half(0x7bff), 65504.0);
        assert_eq!(half(0x7c00), f32::INFINITY);
        assert!(half(0x7e00).is_nan());
        assert_eq!(half(0x0001), 2f32.powi(-24));
        let texel = [0x00, 0x3c, 0x00, 0x7e, 0x00, 0xfc, 0x00, 0x00];
        let [one, no_number, infinite, zero] = texels(ColourPixelFormat::Rgba16Float).components(&texel);
        assert!(one == 1.0 && no_number.is_nan() && infinite == f32::NEG_INFINITY && zero == 0.0);
    }

    #[test]
    fn the_packed_formats_of_32_bits_are_taken_apart() {
        let ten = texels(ColourPixelFormat::Rgb10A2Unorm).components(&(0x3ffu32 | 1 << 30).to_le_bytes());
        assert_eq!(ten, [1.0, 0.0, 0.0, 1.0 / 3.0]);
        // Eleven bits: exponent 15 and no mantissa is one; ten bits in blue: exponent 16 is two.
        let floats = texels(ColourPixelFormat::Rg11B10Float).components(&(15u32 << 6 | (16u32 << 5) << 22).to_le_bytes());
        assert_eq!(floats[..3], [1.0, 0.0, 2.0]);
        // Mantissa 256 of 512 with the exponent of one: a half.
        let shared = texels(ColourPixelFormat::Rgb9E5Float).components(&(256u32 | 15 << 27).to_le_bytes());
        assert_eq!(shared[..3], [0.5, 0.0, 0.0]);
        assert_eq!(texels_of_a_colour(ColourPixelFormat::Abgr4Unorm), None);
    }

    #[test]
    fn every_format_says_as_many_bytes_as_metal4_counts_for_its_texel() {
        for format in ColourPixelFormat::ALL {
            if let Some(texels) = texels_of_a_colour(format) {
                assert_eq!(texels.byte_count_of_a_texel() as u64, format.byte_count_of_a_texel(), "{format:?}");
            }
        }
    }

    #[test]
    fn the_summary_counts_what_is_no_number_apart_and_orders_the_rest() {
        let mut values = vec![3.0, f32::NAN, -1.0, f32::INFINITY, 7.0, 2.0, 2.5];
        let summary = summary_of(&mut values);
        assert_eq!(summary.least_middle_greatest, Some([-1.0, 2.5, 7.0]));
        assert_eq!((summary.not_numbers, summary.infinite), (1, 1));
        let nothing = summary_of(&mut vec![f32::NAN]);
        assert_eq!((nothing.least_middle_greatest, nothing.not_numbers), (None, 1));
    }
}
