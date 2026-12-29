//! A read view on a depth texture of the layer, from what the game said of the view to what a
//! translated program is to find behind its slot: the texture itself, or a view of it in
//! Metal's terms. Only the description; the entry is the id of what is described, and
//! `view_entries` owns what an entry and a mark are.
//!
//! The form (`docs/textures/texture-memory.md`, "Depth textures as textures of the layer", 3a): one
//! Metal texture for each depth texture of the game. A program reads its depth plane through
//! the texture or a view in the texture's own format, and its stencil plane through a view in
//! the format Metal pairs with it. Both were read on the GPU with Metal's checking on, for
//! the three formats of `pixel_format_of_a_depth_target` (`gpu_pass`, the depth read cases).
//!
//! WRITTEN DOWN, NOT DERIVED (README, "Still written down"):
//! - A read view that names both planes shows the depth. sga names a whole resource without
//!   looking at it, and the console reads one plane through one view; the first is the
//!   depth. Not read in the game's code. E3's compare of an entry with the host's is its
//!   check.
//!
//! Not decided here: the type of texture the program declares (flat, an array, a cube). The
//! game says it in the view's record and nothing reads that yet; it is the same question for
//! every texture entry, not one of depth.
//!
//! A depth texture whose format has no line (the one of 16 bits with stencil, which Metal
//! has no format for) is refused with its number: step 4 of the page makes it two textures.
use crate::pass::bound::PartRange;
use crate::resources::parts::{NamedParts, named_parts};
use crate::resources::texture::{SampleMode, TextureFacts, TextureKind};
use crate::translation::target_formats::{FormatNotDescribed, pixel_format_of_a_depth_target};
use graphics_layer_metal::pixel_format::DepthPixelFormat;

/// The plane of a depth texture a program reads through a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaneRead {
    Depth,
    Stencil,
}

/// What a read view on a depth texture shows, in Metal's terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DepthTextureShown {
    /// The format of the texture, which the view is of.
    pub format_of_the_texture: DepthPixelFormat,
    pub plane: PlaneRead,
    pub first_level: u32,
    pub level_count: u32,
    pub first_slice: u32,
    pub slice_count: u32,
    /// The view names every level and every slice the texture has.
    pub of_the_whole_texture: bool,
}

impl DepthTextureShown {
    /// The texture's own id is the entry: its depth, every level and slice. Everything else
    /// is a view made of the texture.
    pub fn is_the_texture_itself(&self) -> bool {
        self.plane == PlaneRead::Depth && self.of_the_whole_texture
    }

    /// The number Metal gives the format the program reads through.
    pub fn metal_number_of_the_format_read(&self) -> u64 {
        match self.plane {
            PlaneRead::Depth => self.format_of_the_texture.metal_number(),
            PlaneRead::Stencil => self
                .format_of_the_texture
                .metal_number_of_its_stencil_view()
                .expect("a stencil plane is shown only of a format that has one"),
        }
    }
}

/// Why a read view on a depth texture has no description. Each is a row for whoever asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DepthViewNotDescribed {
    /// The texture's format has no line among the depth formats; by sga's number.
    Format(u8),
    /// The texture is of a kind without layers of rows and columns; by sga's number.
    KindOfTexture(u8),
    /// The texture has more than one sample a texel; by sga's number of the mode.
    Multisampled(u8),
    /// The view names the second plane of a texture whose format has one plane.
    StencilOfAFormatWithoutOne,
    /// The view names no level or no layer, or some the texture does not have.
    PartsOutsideTheTexture,
}

/// What a read view with `parts` on the depth texture `texture` shows.
pub fn depth_texture_shown(parts: PartRange, texture: &TextureFacts) -> Result<DepthTextureShown, DepthViewNotDescribed> {
    let format_of_the_texture =
        pixel_format_of_a_depth_target(texture.format).map_err(|FormatNotDescribed(format)| DepthViewNotDescribed::Format(format.0))?;
    if texture.kind != TextureKind::Flat {
        return Err(DepthViewNotDescribed::KindOfTexture(texture.kind_number));
    }
    let SampleMode(sample_mode) = texture.sample_mode;
    if sample_mode != 0 {
        return Err(DepthViewNotDescribed::Multisampled(sample_mode));
    }
    let (first_level, level_count, first_slice, slice_count, first_plane) = match named_parts(parts) {
        NamedParts::Everything => (0, texture.mip_count, 0, texture.layer_count, 0),
        NamedParts::Block(block) => (
            block.first_mip,
            block.mip_count,
            block.first_layer,
            block.layer_count,
            block.first_plane,
        ),
    };
    let plane = match first_plane {
        0 => PlaneRead::Depth,
        _ if format_of_the_texture.has_a_stencil_plane() => PlaneRead::Stencil,
        _ => return Err(DepthViewNotDescribed::StencilOfAFormatWithoutOne),
    };
    let ends_inside =
        |first: u32, count: u32, of_the_texture: u32| count != 0 && first.checked_add(count).is_some_and(|end| end <= of_the_texture);
    if !ends_inside(first_level, level_count, texture.mip_count) || !ends_inside(first_slice, slice_count, texture.layer_count) {
        return Err(DepthViewNotDescribed::PartsOutsideTheTexture);
    }
    Ok(DepthTextureShown {
        format_of_the_texture,
        plane,
        first_level,
        level_count,
        first_slice,
        slice_count,
        of_the_whole_texture: level_count == texture.mip_count && slice_count == texture.layer_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::texture::Format;

    const DEPTH_OF_16_BITS: Format = Format(55);
    const DEPTH_OF_FLOATS: Format = Format(40);
    const DEPTH_OF_FLOATS_WITH_STENCIL: Format = Format(20);
    const DEPTH_OF_16_BITS_WITH_STENCIL: Format = Format(118);
    const EVERYTHING: PartRange = PartRange([0, 0, 0xf000]);
    const STENCIL: u16 = 1 << 4;

    fn texture(format: Format, mip_count: u32, layer_count: u32) -> TextureFacts {
        TextureFacts {
            kind: TextureKind::Flat,
            kind_number: 2,
            format,
            width: 1344,
            height: 840,
            depth: 1,
            layer_count,
            mip_count,
            sample_mode: SampleMode(0),
            has_stencil_plane: matches!(format.0, 19 | 20 | 118),
        }
    }

    /// The three words of some mips of some layers of a texture of four mips and six layers;
    /// `planes` goes into the first word (the plane begun at) and `both` into the second.
    fn block(first_mip: u16, mip_count: u16, first_layer: u16, layer_count: u16, planes: u16, both: u16) -> PartRange {
        PartRange([
            first_layer << 5 | planes | first_mip,
            layer_count << 5 | both | mip_count,
            4 << 12 | 6,
        ])
    }

    #[test]
    fn the_depth_of_a_whole_texture_is_the_texture_itself_in_each_format() {
        for (format, of_metal) in [
            (DEPTH_OF_16_BITS, DepthPixelFormat::Depth16Unorm),
            (DEPTH_OF_FLOATS, DepthPixelFormat::Depth32Float),
            (DEPTH_OF_FLOATS_WITH_STENCIL, DepthPixelFormat::Depth32FloatStencil8),
        ] {
            let shown = depth_texture_shown(EVERYTHING, &texture(format, 1, 6)).unwrap();
            assert!(shown.is_the_texture_itself(), "{format:?}");
            assert_eq!((shown.plane, shown.slice_count, shown.level_count), (PlaneRead::Depth, 6, 1));
            assert_eq!(shown.metal_number_of_the_format_read(), of_metal.metal_number());
        }
    }

    #[test]
    fn a_view_that_names_both_planes_shows_the_depth() {
        let with_stencil = texture(DEPTH_OF_FLOATS_WITH_STENCIL, 4, 6);
        let whole = depth_texture_shown(EVERYTHING, &with_stencil).unwrap();
        let of_a_block = depth_texture_shown(block(0, 4, 0, 6, 0, STENCIL), &with_stencil).unwrap();
        assert_eq!(whole, of_a_block);
        assert!(whole.is_the_texture_itself());
        assert_eq!(whole.metal_number_of_the_format_read(), 260);
    }

    #[test]
    fn the_stencil_plane_is_a_view_in_the_format_metal_pairs_with_the_textures() {
        let with_stencil = texture(DEPTH_OF_FLOATS_WITH_STENCIL, 1, 1);
        let shown = depth_texture_shown(block(0, 1, 0, 1, STENCIL, 0), &with_stencil).unwrap();
        assert_eq!(shown.plane, PlaneRead::Stencil);
        assert!(shown.of_the_whole_texture);
        assert!(!shown.is_the_texture_itself());
        assert_eq!(shown.metal_number_of_the_format_read(), 261);
    }

    #[test]
    fn some_levels_of_some_layers_are_a_view_of_those() {
        let shown = depth_texture_shown(block(1, 2, 3, 1, 0, 0), &texture(DEPTH_OF_16_BITS, 4, 6)).unwrap();
        assert_eq!(
            (shown.first_level, shown.level_count, shown.first_slice, shown.slice_count),
            (1, 2, 3, 1)
        );
        assert!(!shown.is_the_texture_itself());
        assert_eq!(shown.metal_number_of_the_format_read(), 250);
    }

    #[test]
    fn the_stencil_of_a_format_without_one_is_refused() {
        let refused = depth_texture_shown(block(0, 1, 0, 1, STENCIL, 0), &texture(DEPTH_OF_FLOATS, 4, 6));
        assert_eq!(refused, Err(DepthViewNotDescribed::StencilOfAFormatWithoutOne));
    }

    #[test]
    fn a_format_without_a_line_is_refused_with_its_number() {
        let of_16_bits_with_stencil = texture(DEPTH_OF_16_BITS_WITH_STENCIL, 1, 1);
        assert_eq!(
            depth_texture_shown(EVERYTHING, &of_16_bits_with_stencil).map(|shown| shown.format_of_the_texture),
            Ok(DepthPixelFormat::Depth32FloatStencil8)
        );
        assert_eq!(
            depth_texture_shown(EVERYTHING, &texture(Format(28), 1, 1)),
            Err(DepthViewNotDescribed::Format(28))
        );
    }

    #[test]
    fn parts_the_texture_does_not_have_are_refused() {
        let of_four_mips_and_six_layers = texture(DEPTH_OF_16_BITS, 4, 6);
        for parts in [
            block(3, 2, 0, 1, 0, 0),
            block(0, 1, 5, 2, 0, 0),
            block(0, 0, 0, 1, 0, 0),
            block(0, 1, 0, 0, 0, 0),
        ] {
            assert_eq!(
                depth_texture_shown(parts, &of_four_mips_and_six_layers),
                Err(DepthViewNotDescribed::PartsOutsideTheTexture),
                "{parts:?}"
            );
        }
    }

    #[test]
    fn a_texture_that_is_no_flat_one_or_has_samples_is_refused_with_its_number() {
        let volume = TextureFacts {
            kind: TextureKind::Volume,
            kind_number: 5,
            ..texture(DEPTH_OF_FLOATS, 1, 1)
        };
        assert_eq!(
            depth_texture_shown(EVERYTHING, &volume),
            Err(DepthViewNotDescribed::KindOfTexture(5))
        );
        let with_samples = TextureFacts {
            sample_mode: SampleMode(2),
            ..texture(DEPTH_OF_FLOATS, 1, 1)
        };
        assert_eq!(
            depth_texture_shown(EVERYTHING, &with_samples),
            Err(DepthViewNotDescribed::Multisampled(2))
        );
    }
}
