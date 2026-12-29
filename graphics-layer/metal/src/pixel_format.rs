//! The pixel formats of Metal the layer names, by Metal's own numbers (`MTLPixelFormat` in
//! `Metal/MTLPixelFormat.h` of the SDK this is built with). Only formats something of the
//! layer's asks for stand here: a format is added with its first use.

/// A pixel format a colour target can have. Depth and stencil formats are not among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum ColourPixelFormat {
    A8Unorm = 1,
    R8Unorm = 10,
    R8Snorm = 12,
    R8Uint = 13,
    R8Sint = 14,
    R16Unorm = 20,
    R16Snorm = 22,
    R16Uint = 23,
    R16Sint = 24,
    R16Float = 25,
    Rg8Unorm = 30,
    Rg8Snorm = 32,
    Rg8Uint = 33,
    Rg8Sint = 34,
    /// Sixteen bits, four a component: alpha in the lowest, then blue, then green, red in the
    /// highest.
    Abgr4Unorm = 42,
    /// Sixteen bits: blue in the lowest five, then green, then red, alpha in the highest one.
    R32Uint = 53,
    R32Sint = 54,
    R32Float = 55,
    Rg16Unorm = 60,
    Rg16Snorm = 62,
    Rg16Uint = 63,
    Rg16Sint = 64,
    Rg16Float = 65,
    Rgba8Unorm = 70,
    Rgba8UnormSrgb = 71,
    Rgba8Snorm = 72,
    Rgba8Uint = 73,
    Rgba8Sint = 74,
    Bgra8Unorm = 80,
    Bgra8UnormSrgb = 81,
    Rgb10A2Unorm = 90,
    Rgb10A2Uint = 91,
    Rg11B10Float = 92,
    /// Three mantissas of nine bits, red lowest, and one exponent of five bits above them.
    Rgb9E5Float = 93,
    Rg32Uint = 103,
    Rg32Sint = 104,
    Rg32Float = 105,
    Rgba16Unorm = 110,
    Rgba16Snorm = 112,
    Rgba16Uint = 113,
    Rgba16Sint = 114,
    Rgba16Float = 115,
    Rgba32Uint = 123,
    Rgba32Sint = 124,
    Rgba32Float = 125,
}

impl ColourPixelFormat {
    /// Whether Metal lets a program write a texture of this format on an Apple GPU from the
    /// family Apple7 on (every Mac with Apple silicon). From Apple's "Metal feature set
    /// tables" of 23 October 2026, "Texture capabilities by pixel format": every format named
    /// here has Write (alone or within "All") in the columns Apple7 to Apple11, the sRGB forms
    /// and the two packed floats among them, but the packed formats of sixteen bits, which
    /// have Filter, Color, MSAA, Resolve and Blend only.
    pub const fn programs_may_write(self) -> bool {
        !matches!(self, Self::Abgr4Unorm)
    }

    /// The same components read as they are stored, for a format in its sRGB form.
    pub const fn without_srgb(self) -> Self {
        match self {
            Self::Rgba8UnormSrgb => Self::Rgba8Unorm,
            Self::Bgra8UnormSrgb => Self::Bgra8Unorm,
            as_stored => as_stored,
        }
    }

    /// The formats a translated program may do atomic operations on, which Metal is told when
    /// the texture is made (`MTLTextureUsageShaderAtomic`): the three Metal's validation lets
    /// have it. The texture Metal makes does not report the bit in its `usage` (seen on the
    /// M6: asked 0x33, reported 0x13).
    pub const fn may_have_atomic_operations(self) -> bool {
        matches!(self, Self::R32Uint | Self::R32Sint | Self::Rg32Uint)
    }

    /// Metal blends into every format named here but those of whole numbers.
    pub const fn can_be_blended(self) -> bool {
        use ColourPixelFormat::*;
        !matches!(
            self,
            R8Uint | R8Sint
                | R16Uint
                | R16Sint
                | Rg8Uint
                | Rg8Sint
                | R32Uint
                | R32Sint
                | Rg16Uint
                | Rg16Sint
                | Rgba8Uint
                | Rgba8Sint
                | Rgb10A2Uint
                | Rg32Uint
                | Rg32Sint
                | Rgba16Uint
                | Rgba16Sint
                | Rgba32Uint
                | Rgba32Sint
        )
    }

    /// Every format named here.
    pub const ALL: [ColourPixelFormat; 45] = [
        ColourPixelFormat::A8Unorm,
        ColourPixelFormat::R8Unorm,
        ColourPixelFormat::R8Snorm,
        ColourPixelFormat::R8Uint,
        ColourPixelFormat::R8Sint,
        ColourPixelFormat::R16Unorm,
        ColourPixelFormat::R16Snorm,
        ColourPixelFormat::R16Uint,
        ColourPixelFormat::R16Sint,
        ColourPixelFormat::R16Float,
        ColourPixelFormat::Rg8Unorm,
        ColourPixelFormat::Rg8Snorm,
        ColourPixelFormat::Rg8Uint,
        ColourPixelFormat::Rg8Sint,
        ColourPixelFormat::Abgr4Unorm,
        ColourPixelFormat::R32Uint,
        ColourPixelFormat::R32Sint,
        ColourPixelFormat::R32Float,
        ColourPixelFormat::Rg16Unorm,
        ColourPixelFormat::Rg16Snorm,
        ColourPixelFormat::Rg16Uint,
        ColourPixelFormat::Rg16Sint,
        ColourPixelFormat::Rg16Float,
        ColourPixelFormat::Rgba8Unorm,
        ColourPixelFormat::Rgba8UnormSrgb,
        ColourPixelFormat::Rgba8Snorm,
        ColourPixelFormat::Rgba8Uint,
        ColourPixelFormat::Rgba8Sint,
        ColourPixelFormat::Bgra8Unorm,
        ColourPixelFormat::Bgra8UnormSrgb,
        ColourPixelFormat::Rgb10A2Unorm,
        ColourPixelFormat::Rgb10A2Uint,
        ColourPixelFormat::Rg11B10Float,
        ColourPixelFormat::Rgb9E5Float,
        ColourPixelFormat::Rg32Uint,
        ColourPixelFormat::Rg32Sint,
        ColourPixelFormat::Rg32Float,
        ColourPixelFormat::Rgba16Unorm,
        ColourPixelFormat::Rgba16Snorm,
        ColourPixelFormat::Rgba16Uint,
        ColourPixelFormat::Rgba16Sint,
        ColourPixelFormat::Rgba16Float,
        ColourPixelFormat::Rgba32Uint,
        ColourPixelFormat::Rgba32Sint,
        ColourPixelFormat::Rgba32Float,
    ];

    /// The value of `MTLPixelFormat`.
    pub const fn metal_number(self) -> u64 {
        self as u64
    }

    /// How many bytes one texel takes (`native/metal4_format_bytes.h` says the same to the
    /// native side).
    pub const fn byte_count_of_a_texel(self) -> u64 {
        use ColourPixelFormat::*;
        match self {
            A8Unorm | R8Unorm | R8Snorm | R8Uint | R8Sint => 1,
            R16Unorm | R16Snorm | R16Uint | R16Sint | R16Float | Rg8Unorm | Rg8Snorm | Rg8Uint | Rg8Sint | Abgr4Unorm => 2,
            R32Uint | R32Sint | R32Float | Rg16Unorm | Rg16Snorm | Rg16Uint | Rg16Sint | Rg16Float | Rgba8Unorm | Rgba8UnormSrgb
            | Rgba8Snorm | Rgba8Uint | Rgba8Sint | Bgra8Unorm | Bgra8UnormSrgb | Rgb10A2Unorm | Rgb10A2Uint | Rg11B10Float
            | Rgb9E5Float => 4,
            Rg32Uint | Rg32Sint | Rg32Float | Rgba16Unorm | Rgba16Snorm | Rgba16Uint | Rgba16Sint | Rgba16Float => 8,
            Rgba32Uint | Rgba32Sint | Rgba32Float => 16,
        }
    }
}
/// A pixel format a depth target can have, with or without a stencil plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum DepthPixelFormat {
    Depth16Unorm = 250,
    Depth32Float = 252,
    Depth32FloatStencil8 = 260,
}

impl DepthPixelFormat {
    /// The number Metal gives this format.
    pub const fn metal_number(self) -> u64 {
        self as u64
    }

    pub const fn has_a_stencil_plane(self) -> bool {
        matches!(self, DepthPixelFormat::Depth32FloatStencil8)
    }

    /// The number Metal gives the format a program reads this format's stencil plane
    /// through, as a view of the same texture (`MTLPixelFormatX32_Stencil8`); nothing for a
    /// format without the plane.
    pub const fn metal_number_of_its_stencil_view(self) -> Option<u64> {
        match self {
            DepthPixelFormat::Depth32FloatStencil8 => Some(261),
            DepthPixelFormat::Depth16Unorm | DepthPixelFormat::Depth32Float => None,
        }
    }

    /// The bytes of one texel's values: the depth, and one more for the stencil.
    pub const fn byte_count_of_a_texel(self) -> u64 {
        match self {
            DepthPixelFormat::Depth16Unorm => 2,
            DepthPixelFormat::Depth32Float => 4,
            DepthPixelFormat::Depth32FloatStencil8 => 5,
        }
    }
}

/// The pixel format of a texture made as a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetPixelFormat {
    Colour(ColourPixelFormat),
    Depth(DepthPixelFormat),
    /// Only of a view: the stencil plane of a texture of this depth format, as whole
    /// numbers without sign, which a program finds in the second component and nothing in
    /// the first. Metal has the plane in the first component of its format for such a view
    /// (`MTLPixelFormatX32_Stencil8`); the view moves it (`MTLTextureSwizzleChannels`).
    StencilInTheSecondComponent(DepthPixelFormat),
}

impl TargetPixelFormat {
    /// The number Metal gives this format.
    pub const fn metal_number(self) -> u64 {
        match self {
            TargetPixelFormat::Colour(format) => format.metal_number(),
            TargetPixelFormat::Depth(format) => format.metal_number(),
            // A format without the plane has no such view: the maker refuses the number 0.
            TargetPixelFormat::StencilInTheSecondComponent(format) => match format.metal_number_of_its_stencil_view() {
                Some(number) => number,
                None => 0,
            },
        }
    }

    /// Whether a view in this format reads the texture's first component as its second.
    pub const fn the_first_component_is_read_as_the_second(self) -> bool {
        matches!(self, TargetPixelFormat::StencilInTheSecondComponent(_))
    }

    pub const fn byte_count_of_a_texel(self) -> u64 {
        match self {
            TargetPixelFormat::Colour(format) => format.byte_count_of_a_texel(),
            TargetPixelFormat::Depth(format) => format.byte_count_of_a_texel(),
            TargetPixelFormat::StencilInTheSecondComponent(_) => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ColourPixelFormat, DepthPixelFormat, TargetPixelFormat};

    #[test]
    fn a_view_of_the_stencil_plane_has_metals_format_of_the_plane_and_moves_the_first_component() {
        let stencil = TargetPixelFormat::StencilInTheSecondComponent(DepthPixelFormat::Depth32FloatStencil8);
        assert_eq!(stencil.metal_number(), 261);
        assert!(stencil.the_first_component_is_read_as_the_second());
        assert_eq!(TargetPixelFormat::StencilInTheSecondComponent(DepthPixelFormat::Depth32Float).metal_number(), 0);
        assert!(!TargetPixelFormat::Depth(DepthPixelFormat::Depth32FloatStencil8).the_first_component_is_read_as_the_second());
        assert!(!TargetPixelFormat::Colour(ColourPixelFormat::R8Uint).the_first_component_is_read_as_the_second());
    }
}
