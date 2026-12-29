//! Textures the GPU writes and the game's own code reads or writes too. On the console both
//! have the same bytes: the game asks for the texels in rows, so that its code finds each one,
//! and waits for a fence before it looks. Here Metal makes such a texture over those very
//! bytes, in the buffer the book of the game's memory has over them. What a draw, a program, a
//! clear or a copy writes is then where the game looks for it, with nothing copied and nothing
//! to keep track of. The water is such a case: its simulation writes the heights, and the code
//! that floats boats and swimmers reads them.
//!
//! **Which:** flat, one level, one layer, one sample, in rows. Metal has no others over a
//! buffer; a volume in rows is copied back instead (`super::textures_the_cpu_reads`).
use super::memory_of_the_game;
use crate::memory::book::NotForTheGpu;
use crate::pass::host::BytesOfTheGame;
use crate::platform::resource_description::{Dimension, ResourceDescription};
use crate::platform::resource_memory::{LayoutOfATexture, asks_for_rows, element_of};
use crate::platform::resource_object::SaidOfAResource;
use crate::resources::texture::Format;
use crate::translation::target_formats::texels_are_the_consoles_bytes;
use graphics_layer_metal::pixel_format::TargetPixelFormat;
use graphics_layer_metal::target_texture::{RowsOfABuffer, StorageMode, TargetTextureDescription};

/// Why a texture the game asks for in rows does not lie on its memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotOnItsMemory {
    /// Of several levels, layers or samples, or not flat.
    MetalHasNoneSoOverABuffer,
    /// The layer's texel has other bytes than the console's.
    TexelsOfOtherBytes,
    NoBufferHoldsIt(&'static str),
}

/// The bytes of a row and of the whole texture.
fn rows_of(described: &ResourceDescription, pixel_format: TargetPixelFormat) -> Result<[u64; 2], NotOnItsMemory> {
    let is_plain = described.dimension() == Some(Dimension::Flat)
        && [described.level_count(), described.depth_or_layer_count(), described.sample_count()] == [1; 3];
    if !is_plain {
        return Err(NotOnItsMemory::MetalHasNoneSoOverABuffer);
    }
    let texel = element_of(described.format()).map(|element| u64::from(element.byte_count));
    let has_the_consoles_bytes = u8::try_from(described.format()).is_ok_and(|format| texels_are_the_consoles_bytes(Format(format)))
        && matches!(pixel_format, TargetPixelFormat::Colour(_))
        && texel == Some(pixel_format.byte_count_of_a_texel());
    match LayoutOfATexture::of(described) {
        Some(LayoutOfATexture::Rows(layout)) if has_the_consoles_bytes => {
            Ok([layout.row_byte_count(0).expect("a texture has its first level"), layout.chain_byte_count()])
        }
        _ => Err(NotOnItsMemory::TexelsOfOtherBytes),
    }
}

/// Where the texture made as `description` is to have its texels, for one the game asks for in
/// rows; `said` is what its object of the device says. Nothing for any other.
pub(super) fn storage_for(description: &TargetTextureDescription, said: &SaidOfAResource) -> Option<Result<StorageMode, NotOnItsMemory>> {
    if !asks_for_rows(&said.description) {
        return None;
    }
    Some(rows_of(&said.description, description.pixel_format).and_then(|[row_byte_count, byte_count]| {
        let bytes = BytesOfTheGame { address: said.address, byte_count };
        let bytes = memory_of_the_game::buffer_over_the_pages(bytes).map_err(|why: NotForTheGpu| NotOnItsMemory::NoBufferHoldsIt(why.in_words()))?;
        Ok(StorageMode::InRowsOfABuffer(RowsOfABuffer { bytes, row_byte_count }))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::pixel_format::ColourPixelFormat;

    const FLAT: u32 = 3;
    const VOLUME: u32 = 4;
    const HALF_FLOATS_BY_FOUR: u32 = 10;
    const FLOATS: TargetPixelFormat = TargetPixelFormat::Colour(ColourPixelFormat::Rgba16Float);

    fn described(dimension: u32, width: u32, layers_and_levels: [u32; 2], format: u32) -> ResourceDescription {
        let [layers, levels] = layers_and_levels;
        ResourceDescription {
            words: [dimension, 0, 0, 0, width, 0, 64, layers | levels << 16, format, 1, 0, 0x100, 4, 0],
        }
    }

    #[test]
    fn a_row_is_as_long_as_the_console_keeps_it() {
        assert_eq!(rows_of(&described(FLAT, 64, [1, 1], HALF_FLOATS_BY_FOUR), FLOATS), Ok([512, 512 * 64]));
        // Rounded up to 256 bytes.
        assert_eq!(rows_of(&described(FLAT, 1, [1, 1], HALF_FLOATS_BY_FOUR), FLOATS), Ok([256, 256 * 64]));
    }

    #[test]
    fn what_metal_has_none_of_over_a_buffer_is_refused() {
        for (dimension, layers_and_levels) in [(FLAT, [1, 2]), (FLAT, [2, 1]), (VOLUME, [1, 1])] {
            let described = described(dimension, 64, layers_and_levels, HALF_FLOATS_BY_FOUR);
            assert_eq!(rows_of(&described, FLOATS), Err(NotOnItsMemory::MetalHasNoneSoOverABuffer));
        }
    }

    #[test]
    fn a_texel_of_other_bytes_is_refused() {
        // 86 is kept in other bytes; the other has a texel of another size.
        for format in [86, 54] {
            assert_eq!(rows_of(&described(FLAT, 64, [1, 1], format), FLOATS), Err(NotOnItsMemory::TexelsOfOtherBytes));
        }
    }
}
