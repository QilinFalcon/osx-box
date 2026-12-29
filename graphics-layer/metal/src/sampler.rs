//! A sampler in Metal's own terms, and the entry a translated program finds one by.
//!
//! The description is everything `MTLSamplerDescriptor` is given
//! (`native/metal4_samplers.m` makes the sampler from its words). Minimum and maximum
//! (`MTLSamplerReductionMode`) have no place in it: nothing that reaches the layer asks for
//! them, and whoever translates refuses a sampler that does.
use crate::render_pass::CompareFunction;

/// `MTLSamplerMinMagFilter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MinMagFilter {
    Nearest = 0,
    Linear = 1,
}

/// `MTLSamplerMipFilter`, without "not mipmapped": a sampler that reads one level says so
/// by its range of levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MipFilter {
    Nearest = 1,
    Linear = 2,
}

/// `MTLSamplerAddressMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddressMode {
    ClampToEdge = 0,
    MirrorClampToEdge = 1,
    Repeat = 2,
    MirrorRepeat = 3,
    ClampToBorderColour = 5,
}

/// `MTLSamplerBorderColor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BorderColour {
    TransparentBlack = 0,
    OpaqueBlack = 1,
    OpaqueWhite = 2,
}

/// The words a description crosses to the native side in (`GRAPHICS_LAYER_SAMPLER_WORD_COUNT`).
pub const SAMPLER_WORD_COUNT: usize = 12;

/// Metal's sampler bias counts in steps of 1/64 from -16 (`MTLSamplerDescriptor.lodBias`).
const BIAS_STEPS_IN_ONE: f32 = 64.0;
const LEAST_BIAS: f32 = -16.0;
const MOST_BIAS: f32 = 1023.0 / BIAS_STEPS_IN_ONE;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SamplerDescription {
    pub when_minified: MinMagFilter,
    pub when_magnified: MinMagFilter,
    pub between_levels: MipFilter,
    /// Along s, t and r.
    pub address_modes: [AddressMode; 3],
    /// `Never` for a sampler that does not compare.
    pub compare: CompareFunction,
    /// 1 to 16; 1 is no anisotropic filtering.
    pub most_anisotropy: u8,
    /// The first and the last level read, as the bits of two floats: not below 0, the last
    /// not below the first.
    pub level_range_bits: [u32; 2],
    /// The bias on the level, as the bits of a float. See `SamplerDescription::placed`.
    pub level_bias_bits: u32,
    pub border_colour: BorderColour,
}

impl SamplerDescription {
    /// Linear in every direction, clamped, every level: what an entry nobody has named
    /// holds, so that a program that reads it reads a sampler.
    pub const PLAIN: Self = Self {
        when_minified: MinMagFilter::Linear,
        when_magnified: MinMagFilter::Linear,
        between_levels: MipFilter::Linear,
        address_modes: [AddressMode::ClampToEdge; 3],
        compare: CompareFunction::Never,
        most_anisotropy: 1,
        level_range_bits: [0, f32::MAX.to_bits()],
        level_bias_bits: 0,
        border_colour: BorderColour::TransparentBlack,
    };

    pub fn level_bias(&self) -> f32 {
        f32::from_bits(self.level_bias_bits)
    }

    pub fn with_level_bias(self, bias: f32) -> Self {
        Self {
            // One spelling of no bias, so that equal samplers are one.
            level_bias_bits: if bias == 0.0 { 0 } else { bias.to_bits() },
            ..self
        }
    }

    /// More taps along the line of anisotropy where the game asks for some, never fewer: a
    /// surface seen at a low angle stays sharp further away. A sampler with one tap is not
    /// for such a surface, and one that compares reads depth: both stay as they are.
    pub fn with_anisotropy_of_at_least(self, least: u8) -> Self {
        let is_for_surfaces = self.most_anisotropy > 1 && self.compare == CompareFunction::Never;
        Self {
            most_anisotropy: if is_for_surfaces { self.most_anisotropy.max(least) } else { self.most_anisotropy },
            ..self
        }
    }

    /// The sampler to make and the entry's bias, by who adds the bias: the translated
    /// programs themselves (they add the entry's third word, and the sampler has none), or
    /// the sampler, in the steps Metal counts it in.
    pub fn placed(self, programs_add_the_bias: bool) -> (Self, f32) {
        if programs_add_the_bias {
            (self.with_level_bias(0.0), self.level_bias())
        } else {
            let in_steps = (self.level_bias().clamp(LEAST_BIAS, MOST_BIAS) * BIAS_STEPS_IN_ONE).round() / BIAS_STEPS_IN_ONE;
            (self.with_level_bias(in_steps), 0.0)
        }
    }

    pub fn words(&self) -> [u64; SAMPLER_WORD_COUNT] {
        let [s, t, r] = self.address_modes;
        [
            self.when_minified as u64,
            self.when_magnified as u64,
            self.between_levels as u64,
            s as u64,
            t as u64,
            r as u64,
            self.compare as u64,
            u64::from(self.most_anisotropy),
            u64::from(self.level_range_bits[0]),
            u64::from(self.level_range_bits[1]),
            u64::from(self.level_bias_bits),
            self.border_colour as u64,
        ]
    }

    /// The description words say, or the place of the first word that is no value of its
    /// field. For words that come from somebody else's Metal numbers.
    pub fn of_words(words: &[u64; SAMPLER_WORD_COUNT]) -> Result<Self, usize> {
        let min_mag = |at: usize| match words[at] {
            0 => Ok(MinMagFilter::Nearest),
            1 => Ok(MinMagFilter::Linear),
            _ => Err(at),
        };
        let address = |at: usize| match words[at] {
            0 => Ok(AddressMode::ClampToEdge),
            1 => Ok(AddressMode::MirrorClampToEdge),
            2 => Ok(AddressMode::Repeat),
            3 => Ok(AddressMode::MirrorRepeat),
            5 => Ok(AddressMode::ClampToBorderColour),
            _ => Err(at),
        };
        let bits = |at: usize| u32::try_from(words[at]).map_err(|_| at);
        Ok(Self {
            when_minified: min_mag(0)?,
            when_magnified: min_mag(1)?,
            between_levels: match words[2] {
                1 => MipFilter::Nearest,
                2 => MipFilter::Linear,
                _ => return Err(2),
            },
            address_modes: [address(3)?, address(4)?, address(5)?],
            compare: *COMPARE_FUNCTIONS.get(words[6] as usize).ok_or(6usize)?,
            most_anisotropy: u8::try_from(words[7]).ok().filter(|most| (1..=16).contains(most)).ok_or(7usize)?,
            level_range_bits: [bits(8)?, bits(9)?],
            level_bias_bits: bits(10)?,
            border_colour: match words[11] {
                0 => BorderColour::TransparentBlack,
                1 => BorderColour::OpaqueBlack,
                2 => BorderColour::OpaqueWhite,
                _ => return Err(11),
            },
        })
    }
}

/// In the order of `MTLCompareFunction`'s numbers.
pub const COMPARE_FUNCTIONS: [CompareFunction; 8] = [
    CompareFunction::Never,
    CompareFunction::Less,
    CompareFunction::Equal,
    CompareFunction::LessEqual,
    CompareFunction::Greater,
    CompareFunction::NotEqual,
    CompareFunction::GreaterEqual,
    CompareFunction::Always,
];

/// The names of the words, for whoever reports a difference by field.
pub const SAMPLER_WORD_NAMES: [&str; SAMPLER_WORD_COUNT] = [
    "filter when minified",
    "filter when magnified",
    "filter between levels",
    "address mode along s",
    "address mode along t",
    "address mode along r",
    "comparison",
    "anisotropy",
    "first level",
    "last level",
    "bias",
    "border colour",
];

/// What became of a sampler asked of the native side (`SeamsSamplerStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum SamplerStatus {
    Made = 0,
    /// The description has a bias and the GPU has no sampler bias: whoever asked did not
    /// place the bias by what the programs do on this GPU.
    WithABiasTheGpuHasNot = 1,
    RefusedByTheDevice = 2,
    /// The one who has the device made nothing and said nothing.
    NotAnswered = 3,
}

impl SamplerStatus {
    pub const ALL: [Self; 4] = [
        Self::Made,
        Self::WithABiasTheGpuHasNot,
        Self::RefusedByTheDevice,
        Self::NotAnswered,
    ];

    pub fn of_word(word: u64) -> Self {
        Self::ALL.get(word as usize).copied().unwrap_or(Self::NotAnswered)
    }

    pub const fn in_words(self) -> &'static str {
        match self {
            Self::Made => "made",
            Self::WithABiasTheGpuHasNot => "not made: a bias in the sampler, and the GPU has none",
            Self::RefusedByTheDevice => "not made: refused by the device",
            Self::NotAnswered => "not made: no answer from who has the device",
        }
    }
}

/// How many bytes an entry of the heap of samplers or of a table of fixed samplers has.
pub const SAMPLER_ENTRY_BYTE_COUNT: usize = 24;

/// The entry a translated program finds a sampler by: the sampler's resource id, a word
/// nothing reads, and the bias the program adds itself, as the bits of a float.
pub fn sampler_entry(resource_id: u64, bias_the_program_adds: f32) -> [u8; SAMPLER_ENTRY_BYTE_COUNT] {
    let mut entry = [0; SAMPLER_ENTRY_BYTE_COUNT];
    entry[..8].copy_from_slice(&resource_id.to_le_bytes());
    entry[16..].copy_from_slice(&u64::from(bias_the_program_adds.to_bits()).to_le_bytes());
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_comes_back_from_its_words() {
        let description = SamplerDescription {
            when_minified: MinMagFilter::Nearest,
            between_levels: MipFilter::Nearest,
            address_modes: [AddressMode::Repeat, AddressMode::MirrorClampToEdge, AddressMode::ClampToBorderColour],
            compare: CompareFunction::GreaterEqual,
            most_anisotropy: 16,
            level_range_bits: [1.0f32.to_bits(), 5.25f32.to_bits()],
            border_colour: BorderColour::OpaqueWhite,
            ..SamplerDescription::PLAIN
        }
        .with_level_bias(-0.75);
        assert_eq!(SamplerDescription::of_words(&description.words()), Ok(description));
        let mut words = description.words();
        words[4] = 4;
        assert_eq!(SamplerDescription::of_words(&words), Err(4));
        words[4] = 1;
        words[7] = 17;
        assert_eq!(SamplerDescription::of_words(&words), Err(7));
    }

    #[test]
    fn the_bias_goes_where_the_programs_do_not_add_it_twice() {
        let biased = SamplerDescription::PLAIN.with_level_bias(-0.8);
        let (in_the_entry, entry_bias) = biased.placed(true);
        assert_eq!((in_the_entry, entry_bias), (SamplerDescription::PLAIN, -0.8));
        let (in_the_sampler, entry_bias) = biased.placed(false);
        assert_eq!((in_the_sampler.level_bias(), entry_bias), (-51.0 / 64.0, 0.0));
        assert_eq!(SamplerDescription::PLAIN.with_level_bias(-40.0).placed(false).0.level_bias(), -16.0);
        assert_eq!(SamplerDescription::PLAIN.with_level_bias(-0.0).level_bias_bits, 0);
        assert_eq!(SamplerDescription::PLAIN.with_level_bias(0.001).placed(false).0, SamplerDescription::PLAIN);
    }

    #[test]
    fn only_samplers_for_surfaces_get_more_anisotropy_and_none_gets_less() {
        let of = |most_anisotropy, compare| SamplerDescription { most_anisotropy, compare, ..SamplerDescription::PLAIN };
        for (own, compare, least, expected) in [
            (4, CompareFunction::Never, 16, 16),
            (16, CompareFunction::Never, 8, 16),
            (4, CompareFunction::Never, 1, 4),
            (1, CompareFunction::Never, 16, 1),
            (4, CompareFunction::Less, 16, 4),
        ] {
            let raised = of(own, compare).with_anisotropy_of_at_least(least);
            assert_eq!(raised, of(expected, compare), "{own} {compare:?} {least}");
        }
    }

    #[test]
    fn an_entry_is_the_id_a_word_nobody_reads_and_the_bias() {
        let entry = sampler_entry(0x1122_3344_5566_7788, -0.5);
        assert_eq!(entry[..8], 0x1122_3344_5566_7788u64.to_le_bytes());
        assert_eq!(entry[8..16], [0; 8]);
        assert_eq!(entry[16..20], (-0.5f32).to_bits().to_le_bytes());
        assert_eq!(entry[20..], [0; 4]);
    }
}
