//! A texture the GPU writes (a target, or one programs write), in Metal's terms: what a `MTLTextureDescriptor` is
//! told. `native/metal4_target_textures.m` makes the texture of a description; `words` is the
//! form the description crosses to it in.
use crate::list::BufferBytes;
use crate::pixel_format::TargetPixelFormat;
use crate::texture_view::ViewTextureType;

/// What a texture may be used for (`MTLTextureUsage`), as a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureUsage(u64);

impl TextureUsage {
    /// `MTLTextureUsageShaderRead`.
    pub const SHADER_READ: Self = Self(1 << 0);
    /// `MTLTextureUsageShaderWrite`.
    pub const SHADER_WRITE: Self = Self(1 << 1);
    /// `MTLTextureUsageRenderTarget`.
    pub const RENDER_TARGET: Self = Self(1 << 2);
    /// `MTLTextureUsageShaderAtomic`.
    pub const SHADER_ATOMIC: Self = Self(1 << 5);
    /// `MTLTextureUsagePixelFormatView`.
    pub const PIXEL_FORMAT_VIEW: Self = Self(1 << 4);

    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every use of `other` is among these.
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The number Metal gives this set.
    pub const fn metal_number(self) -> u64 {
        self.0
    }
}

/// Rows of texels in a buffer, which stay the buffer's: whoever has its bytes sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RowsOfABuffer {
    pub bytes: BufferBytes,
    pub row_byte_count: u64,
}

/// Where a texture's memory is (`MTLStorageMode`), of the modes the layer describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageMode {
    /// `MTLStorageModePrivate`: the GPU's alone.
    Private,
    /// `MTLStorageModeShared`, as the buffer: for a flat texture of one mip and one sample.
    InRowsOfABuffer(RowsOfABuffer),
    /// The GPU's alone, at a place it shares with others as the game shares it.
    AtAPlaceTheGameShares(PlaceTheGameShares),
}

/// When in a frame the game uses a texture of its pool of targets. The game's pool (the function at 0x142473E20)
/// gives two textures the same pages of 64 KiB only where the stages of one end before those of the other begin;
/// the pages of one texture lie scattered, so the layer cannot take the game's places. It lays the textures out
/// itself, in heaps of its own, by the same rule: two share bytes only where their stages do not meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlaceTheGameShares {
    /// Which pool of the game, counted from 1: stages of two pools are not compared.
    pub pool: u64,
    /// The first and the last stage of the frame in which the texture is used, both counted in.
    pub first_stage: u64,
    pub last_stage: u64,
}

impl StorageMode {
    /// The number Metal gives this mode.
    pub const fn metal_number(self) -> u64 {
        match self {
            Self::InRowsOfABuffer(_) => 0,
            Self::Private | Self::AtAPlaceTheGameShares(_) => 2,
        }
    }

    /// Whether the texels are the GPU's alone, not bytes of the game.
    pub const fn is_the_gpus_alone(self) -> bool {
        !matches!(self, Self::InRowsOfABuffer(_))
    }

    /// The pool, the first stage and the last; zeros for none. The fourth word is not used.
    const fn place(self) -> [u64; 4] {
        match self {
            Self::AtAPlaceTheGameShares(PlaceTheGameShares { pool, first_stage, last_stage }) => [pool, first_stage, last_stage, 0],
            _ => [0; 4],
        }
    }

    /// The buffer, the first byte in it and the bytes of a row; zeros for none.
    const fn rows(self) -> [u64; 3] {
        match self {
            Self::InRowsOfABuffer(RowsOfABuffer { bytes, row_byte_count }) => [bytes.buffer.0, bytes.first_byte, row_byte_count],
            _ => [0; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TargetTextureMaking {
    pub usage: TextureUsage,
    pub storage_mode: StorageMode,
}

/// A whole texture for targets: rows and columns in layers, or a volume of them in depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TargetTextureDescription {
    pub pixel_format: TargetPixelFormat,
    /// Flat for one layer, an array for several, a volume for rows and columns in depth.
    pub texture_type: ViewTextureType,
    pub width: u32,
    pub height: u32,
    /// How deep a volume is at its first mip; 1 for every other type.
    pub depth: u32,
    /// 1 for a volume, which has no layers.
    pub layer_count: u32,
    pub mip_count: u32,
    /// The samples of a texel: 1, or 2, 4 or 8 for a texture of one mip that draws alone
    /// write (Metal lets no program write samples). The type stays flat or an array; Metal's
    /// types of samples are the native side's to name.
    pub sample_count: u32,
    pub making: TargetTextureMaking,
}

/// How many words a description crosses to the native side in (`SeamsTargetTextureWords`).
pub const TARGET_TEXTURE_WORD_COUNT: usize = 17;

impl TargetTextureDescription {
    /// The description as the native side reads it: pixel format, type, width, height,
    /// layers, mips, usage, storage mode, each by Metal's number, the samples of a texel,
    /// the depth, and of rows in a buffer the buffer, their first byte and the bytes of a row.
    pub fn words(&self) -> [u64; TARGET_TEXTURE_WORD_COUNT] {
        let [buffer, first_byte, row_byte_count] = self.making.storage_mode.rows();
        let [pool, first_stage, last_stage, not_used] = self.making.storage_mode.place();
        [
            self.pixel_format.metal_number(),
            self.texture_type.metal_number(),
            u64::from(self.width),
            u64::from(self.height),
            u64::from(self.layer_count),
            u64::from(self.mip_count),
            self.making.usage.metal_number(),
            self.making.storage_mode.metal_number(),
            u64::from(self.sample_count),
            u64::from(self.depth),
            buffer,
            first_byte,
            row_byte_count,
            pool,
            first_stage,
            last_stage,
            not_used,
        ]
    }

    /// The bytes of all its texels, every sample of every mip of every layer, a mip of a volume
    /// as deep as it is. What Metal takes for the texture is at least this; how much more is
    /// the device's to say.
    pub fn byte_count_of_the_texels(&self) -> u64 {
        let of_a_mip = |mip: u32| [self.width, self.height, self.depth].iter().map(|&extent| u64::from((extent >> mip).max(1))).product::<u64>();
        let of_a_layer: u64 = (0..self.mip_count).map(of_a_mip).sum();
        of_a_layer * u64::from(self.layer_count) * u64::from(self.sample_count) * self.pixel_format.byte_count_of_a_texel()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_are_those_of_every_mip_of_every_layer() {
        let description = TargetTextureDescription {
            pixel_format: TargetPixelFormat::Colour(crate::pixel_format::ColourPixelFormat::Rgba16Float),
            texture_type: ViewTextureType::FlatArray,
            width: 8,
            height: 2,
            depth: 1,
            layer_count: 3,
            mip_count: 3,
            sample_count: 1,
            making: TargetTextureMaking {
                usage: TextureUsage::RENDER_TARGET,
                storage_mode: StorageMode::Private,
            },
        };
        // 8 by 2, 4 by 1 and 2 by 1 texels, eight bytes each, three layers.
        assert_eq!(description.byte_count_of_the_texels(), (16 + 4 + 2) * 8 * 3);
        assert_eq!(description.words(), [115, 3, 8, 2, 3, 3, 4, 2, 1, 1, 0, 0, 0]);
        let of_samples = TargetTextureDescription {
            mip_count: 1,
            sample_count: 4,
            ..description
        };
        assert_eq!(of_samples.byte_count_of_the_texels(), 16 * 8 * 3 * 4);
        assert_eq!(of_samples.words()[8], 4);
    }

    #[test]
    fn a_mip_of_a_volume_is_half_as_deep_as_the_one_before() {
        let volume = TargetTextureDescription {
            pixel_format: TargetPixelFormat::Colour(crate::pixel_format::ColourPixelFormat::Rgba16Float),
            texture_type: ViewTextureType::Volume,
            width: 8,
            height: 4,
            depth: 4,
            layer_count: 1,
            mip_count: 4,
            sample_count: 1,
            making: TargetTextureMaking {
                usage: TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE),
                storage_mode: StorageMode::Private,
            },
        };
        // 8 by 4 by 4, 4 by 2 by 2, 2 by 1 by 1 and 1 by 1 by 1 texels, eight bytes each.
        assert_eq!(volume.byte_count_of_the_texels(), (128 + 16 + 2 + 1) * 8);
        assert_eq!(volume.words(), [115, 7, 8, 4, 1, 4, 3, 2, 1, 4, 0, 0, 0]);
    }
}
