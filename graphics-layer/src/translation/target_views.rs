//! A colour target view of sga, described as the view of a texture Metal is asked for.
//!
//! The rule, from what a target of draws is in each interface: sga's view names a format (its
//! own, or the texture's) and a box of parts; a colour target in Metal is one level of a
//! texture in one format, and the draws go to one slice of it or, layered, to several. So a
//! view is described when it names one mip of the first plane, some whole layers, in a
//! format the table of `target_formats` has, on a texture of rows and columns with one sample
//! a texel. One layer gives a flat view, several an array.
//!
//! Everything else is refused with what it was, to be counted by whoever asks; nothing is
//! guessed. Not decided here: whether the device lets a texture made in one format be seen in
//! the view's (that is Metal's rule over the two pixel formats, asked where the view is made).
use crate::pass::bound::PartRange;
use crate::resources::parts::{NamedParts, named_parts};
use crate::resources::texture::{Format, SampleMode, TextureFacts, TextureKind};
use crate::translation::target_formats::{FormatNotDescribed, pixel_format_of_a_colour_target};
use graphics_layer_metal::texture_view::{ColourTargetView, ViewTextureType};

/// Why a view of sga has no description as a colour target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ViewNotDescribed {
    /// The view's format has no line in the table; by sga's number.
    Format(u8),
    /// The texture is of a kind without layers of rows and columns; by sga's number of the
    /// kind.
    KindOfTexture(u8),
    /// The texture has more than one sample a texel; by sga's number of the mode.
    Multisampled(u8),
    /// The view names this many mips, not one.
    MipCount(u32),
    /// The view names the second plane, or both.
    NotTheFirstPlaneAlone,
    /// The view names a mip or layers the texture does not have.
    PartsOutsideTheTexture,
}

/// The parts of `texture` a view names with `parts`, as one box.
struct NamedBox {
    first_mip: u32,
    mip_count: u32,
    first_layer: u32,
    layer_count: u32,
    first_plane_alone: bool,
}

fn named_box(parts: PartRange, texture: &TextureFacts) -> NamedBox {
    match named_parts(parts) {
        NamedParts::Everything => NamedBox {
            first_mip: 0,
            mip_count: texture.mip_count,
            first_layer: 0,
            layer_count: texture.layer_count,
            first_plane_alone: texture.plane_count() == 1,
        },
        NamedParts::Block(block) => NamedBox {
            first_mip: block.first_mip,
            mip_count: block.mip_count,
            first_layer: block.first_layer,
            layer_count: block.layer_count,
            first_plane_alone: block.first_plane == 0 && block.plane_count == 1,
        },
    }
}

/// The view of `texture` that a colour target view of sga with `format` and `parts` is.
/// `format` is the view's own: the texture's where the view was made without one.
pub fn colour_target_view(format: Format, parts: PartRange, texture: &TextureFacts) -> Result<ColourTargetView, ViewNotDescribed> {
    let pixel_format = pixel_format_of_a_colour_target(format).map_err(|FormatNotDescribed(format)| ViewNotDescribed::Format(format.0))?;
    if texture.kind != TextureKind::Flat {
        return Err(ViewNotDescribed::KindOfTexture(texture.kind_number));
    }
    let SampleMode(sample_mode) = texture.sample_mode;
    if sample_mode != 0 {
        return Err(ViewNotDescribed::Multisampled(sample_mode));
    }
    let named = named_box(parts, texture);
    if named.mip_count != 1 {
        return Err(ViewNotDescribed::MipCount(named.mip_count));
    }
    if !named.first_plane_alone {
        return Err(ViewNotDescribed::NotTheFirstPlaneAlone);
    }
    let layers_end = named.first_layer.checked_add(named.layer_count);
    let inside = named.first_mip < texture.mip_count && named.layer_count != 0 && layers_end.is_some_and(|end| end <= texture.layer_count);
    if !inside {
        return Err(ViewNotDescribed::PartsOutsideTheTexture);
    }
    Ok(ColourTargetView {
        pixel_format,
        texture_type: if named.layer_count == 1 {
            ViewTextureType::Flat
        } else {
            ViewTextureType::FlatArray
        },
        level: named.first_mip,
        first_slice: named.first_layer,
        slice_count: named.layer_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::pixel_format::ColourPixelFormat;

    const RGBA16_FLOAT: Format = Format(10);
    const RGBA8_UNORM: Format = Format(28);
    const RGBA8_WITHOUT_A_KIND_OF_NUMBER: Format = Format(27);
    const EVERYTHING: PartRange = PartRange([0, 0, 0xf000]);

    fn texture(format: Format, mip_count: u32, layer_count: u32) -> TextureFacts {
        TextureFacts {
            kind: TextureKind::Flat,
            kind_number: 2,
            format,
            width: 256,
            height: 128,
            depth: 1,
            layer_count,
            mip_count,
            sample_mode: SampleMode(0),
            has_stencil_plane: false,
        }
    }

    /// The three words of `mip_count` mips from `first_mip` of `layer_count` layers from
    /// `first_layer`, in the first plane, of a texture of four mips and six layers.
    fn block(first_mip: u16, mip_count: u16, first_layer: u16, layer_count: u16) -> PartRange {
        PartRange([first_layer << 5 | first_mip, layer_count << 5 | mip_count, 4 << 12 | 6])
    }

    #[test]
    fn a_view_of_a_whole_texture_of_one_mip_and_layer_is_flat_in_its_format() {
        let view = colour_target_view(RGBA16_FLOAT, EVERYTHING, &texture(RGBA16_FLOAT, 1, 1));
        let expected = ColourTargetView {
            pixel_format: ColourPixelFormat::Rgba16Float,
            texture_type: ViewTextureType::Flat,
            level: 0,
            first_slice: 0,
            slice_count: 1,
        };
        assert_eq!(view, Ok(expected));
    }

    #[test]
    fn the_format_is_the_views_and_not_the_textures() {
        let of_the_texture = texture(RGBA8_WITHOUT_A_KIND_OF_NUMBER, 1, 1);
        let view = colour_target_view(RGBA8_UNORM, EVERYTHING, &of_the_texture).unwrap();
        assert_eq!(view.pixel_format, ColourPixelFormat::Rgba8Unorm);
        let refused = colour_target_view(of_the_texture.format, EVERYTHING, &of_the_texture);
        assert_eq!(refused, Err(ViewNotDescribed::Format(27)));
    }

    #[test]
    fn one_mip_of_one_layer_is_a_flat_view_of_that_level_and_slice() {
        let view = colour_target_view(RGBA8_UNORM, block(2, 1, 5, 1), &texture(RGBA8_UNORM, 4, 6)).unwrap();
        assert_eq!(
            (view.texture_type, view.level, view.first_slice, view.slice_count),
            (ViewTextureType::Flat, 2, 5, 1)
        );
    }

    #[test]
    fn one_mip_of_several_layers_is_an_array() {
        let view = colour_target_view(RGBA8_UNORM, block(0, 1, 2, 4), &texture(RGBA8_UNORM, 4, 6)).unwrap();
        assert_eq!(
            (view.texture_type, view.level, view.first_slice, view.slice_count),
            (ViewTextureType::FlatArray, 0, 2, 4)
        );
        let whole = colour_target_view(RGBA8_UNORM, EVERYTHING, &texture(RGBA8_UNORM, 1, 6)).unwrap();
        assert_eq!(
            (whole.texture_type, whole.first_slice, whole.slice_count),
            (ViewTextureType::FlatArray, 0, 6)
        );
    }

    #[test]
    fn more_mips_than_one_are_refused_with_their_count() {
        let of_four_mips = texture(RGBA8_UNORM, 4, 6);
        assert_eq!(
            colour_target_view(RGBA8_UNORM, EVERYTHING, &of_four_mips),
            Err(ViewNotDescribed::MipCount(4))
        );
        assert_eq!(
            colour_target_view(RGBA8_UNORM, block(1, 2, 0, 1), &of_four_mips),
            Err(ViewNotDescribed::MipCount(2))
        );
    }

    #[test]
    fn a_texture_that_is_no_flat_one_or_has_samples_is_refused_with_its_number() {
        let volume = TextureFacts {
            kind: TextureKind::Volume,
            kind_number: 5,
            depth: 16,
            ..texture(RGBA8_UNORM, 1, 1)
        };
        assert_eq!(
            colour_target_view(RGBA8_UNORM, EVERYTHING, &volume),
            Err(ViewNotDescribed::KindOfTexture(5))
        );
        let with_samples = TextureFacts {
            sample_mode: SampleMode(3),
            ..texture(RGBA8_UNORM, 1, 1)
        };
        assert_eq!(
            colour_target_view(RGBA8_UNORM, EVERYTHING, &with_samples),
            Err(ViewNotDescribed::Multisampled(3))
        );
    }

    #[test]
    fn the_second_plane_is_refused() {
        let second_plane = PartRange([1 << 4, 1 << 5 | 1, 1 << 12 | 1]);
        let both_planes = PartRange([0, 1 << 5 | 1 << 4 | 1, 1 << 12 | 1]);
        for parts in [second_plane, both_planes] {
            let refused = colour_target_view(RGBA8_UNORM, parts, &texture(RGBA8_UNORM, 1, 1));
            assert_eq!(refused, Err(ViewNotDescribed::NotTheFirstPlaneAlone));
        }
    }

    #[test]
    fn parts_the_texture_does_not_have_are_refused() {
        let of_four_mips = texture(RGBA8_UNORM, 4, 6);
        for parts in [block(4, 1, 0, 1), block(0, 1, 5, 2), block(0, 1, 0, 0)] {
            assert_eq!(
                colour_target_view(RGBA8_UNORM, parts, &of_four_mips),
                Err(ViewNotDescribed::PartsOutsideTheTexture)
            );
        }
    }
}
