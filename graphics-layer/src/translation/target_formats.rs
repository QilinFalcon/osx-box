//! The format of a colour target, from sga's number to Metal's pixel format.
//!
//! Where sga's numbers come from (read in the code of the one build, nothing compared in the
//! running game): the title keeps no table of formats. The function that describes a texture
//! to the console (`texture_describe`) copies the format byte of sga's description unchanged
//! into the format field of the console's description, and tests it against the console's
//! depth formats by their numbers; the clear's two formats with a stencil plane are two of
//! those numbers. So sga's number of a format is the number the console's interface gives it,
//! and its meaning is that interface's published list of formats.
//!
//! WRITTEN DOWN, NOT DERIVED: the table below, number by number from that published list on
//! one side and `Metal/MTLPixelFormat.h` on the other. A pair stands here only where both
//! lists say the same components, widths, kind of number and order in memory. Listed in the
//! README under what is written down. What the host makes for the same view is a check of
//! this table, not its source.
//!
//! A number without a line is refused with its value: formats without a kind of number
//! (the console's "typeless", which a texture may have and a view must not), depth and
//! stencil formats, block formats, and everything Metal has no format of the same layout for.
//!
//! The packed formats of sixteen bits, where the order of the components in the word decides:
//! - 86 (blue in the lowest five bits, green, red, alpha in the highest one) is made in
//!   eight bits a component (`Rgba8Unorm`), not in Metal's format of the same layout: the
//!   game draws into its one texture of this format (1344 by 840 in run 23) AND has
//!   programs write it, and Metal lets no program write its packed formats of sixteen bits.
//!   Eight bits hold every value of five and of one, and a draw, a program and a pipeline
//!   name the same four colours in the same order, so every target, view and pipeline of
//!   this number has the one format and they fit each other. NOT THE SAME, and not seen to
//!   matter: a value is kept finer than the console keeps it, and an alpha between 0 and 1
//!   stays between them where the console keeps 0 or 1. Its bytes are NOT the console's
//!   (four a texel, not two): `texels_are_the_consoles_bytes` says so and the copies with
//!   rows in the CPU's memory refuse it by name.
//! - 115 (blue in the lowest four bits, green, red, alpha highest): Metal's one format of
//!   four bits a component has alpha lowest and red highest. It has a line all the same, for
//!   a texture the GPU writes: what a draw writes and a program reads is the same colour by
//!   name, and such a texture has no bytes of the game's. Its bytes are NOT the console's:
//!   a copy of them into a buffer or into another format would carry the other order;
//!   `texels_are_the_consoles_bytes` says so, for the copies to refuse.
//! - 85 (five, six and five bits) was not asked for yet and has no line.
//!
use crate::resources::texture::Format;
use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat};

/// A format the layer makes no colour target view of, by sga's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormatNotDescribed(pub Format);

const COLOUR_TARGET_FORMATS: [(u8, ColourPixelFormat); 46] = [
    (2, ColourPixelFormat::Rgba32Float),
    (3, ColourPixelFormat::Rgba32Uint),
    (4, ColourPixelFormat::Rgba32Sint),
    (10, ColourPixelFormat::Rgba16Float),
    (11, ColourPixelFormat::Rgba16Unorm),
    (12, ColourPixelFormat::Rgba16Uint),
    (13, ColourPixelFormat::Rgba16Snorm),
    (14, ColourPixelFormat::Rgba16Sint),
    (16, ColourPixelFormat::Rg32Float),
    (17, ColourPixelFormat::Rg32Uint),
    (18, ColourPixelFormat::Rg32Sint),
    (24, ColourPixelFormat::Rgb10A2Unorm),
    (25, ColourPixelFormat::Rgb10A2Uint),
    (26, ColourPixelFormat::Rg11B10Float),
    (28, ColourPixelFormat::Rgba8Unorm),
    (29, ColourPixelFormat::Rgba8UnormSrgb),
    (30, ColourPixelFormat::Rgba8Uint),
    (31, ColourPixelFormat::Rgba8Snorm),
    (32, ColourPixelFormat::Rgba8Sint),
    (34, ColourPixelFormat::Rg16Float),
    (35, ColourPixelFormat::Rg16Unorm),
    (36, ColourPixelFormat::Rg16Uint),
    (37, ColourPixelFormat::Rg16Snorm),
    (38, ColourPixelFormat::Rg16Sint),
    (41, ColourPixelFormat::R32Float),
    (42, ColourPixelFormat::R32Uint),
    (43, ColourPixelFormat::R32Sint),
    (49, ColourPixelFormat::Rg8Unorm),
    (50, ColourPixelFormat::Rg8Uint),
    (51, ColourPixelFormat::Rg8Snorm),
    (52, ColourPixelFormat::Rg8Sint),
    (54, ColourPixelFormat::R16Float),
    (56, ColourPixelFormat::R16Unorm),
    (57, ColourPixelFormat::R16Uint),
    (58, ColourPixelFormat::R16Snorm),
    (59, ColourPixelFormat::R16Sint),
    (61, ColourPixelFormat::R8Unorm),
    (62, ColourPixelFormat::R8Uint),
    (63, ColourPixelFormat::R8Snorm),
    (64, ColourPixelFormat::R8Sint),
    (65, ColourPixelFormat::A8Unorm),
    (67, ColourPixelFormat::Rgb9E5Float),
    (86, ColourPixelFormat::Rgba8Unorm),
    (87, ColourPixelFormat::Bgra8Unorm),
    (91, ColourPixelFormat::Bgra8UnormSrgb),
    // The same components by name in another order of bits (see above); `streamed_formats`
    // refuses the format, since a streamed texture's bytes are the game's.
    (115, ColourPixelFormat::Abgr4Unorm),
];

/// The pixel format of a colour target view whose format sga numbers `format`.
pub fn pixel_format_of_a_colour_target(format: Format) -> Result<ColourPixelFormat, FormatNotDescribed> {
    COLOUR_TARGET_FORMATS
        .iter()
        .find(|(number, _)| *number == format.0)
        .map(|(_, pixel_format)| *pixel_format)
        .ok_or(FormatNotDescribed(format))
}

/// Whether a texel of a target of this format lies in the layer's texture as in the
/// console's: the same bytes in the same order. Not so for the two packed formats of sixteen
/// bits (the file's first lines say why); a copy between such a texture and bytes of the
/// game's must not be made as a copy of bytes.
pub fn texels_are_the_consoles_bytes(format: Format) -> bool {
    !matches!(format.0, 86 | 115)
}

/// The pixel format of a texture the game says is a depth target, whose format sga numbers
/// `format`.
///
/// WRITTEN DOWN, NOT DERIVED, as the table of colours: from the console's published list
/// and `Metal/MTLPixelFormat.h`. A depth target's texture has either the depth format itself
/// or the format without a kind of number that its views read as depth (the published list
/// pairs them); both give the one Metal format of that layout. The format of 24 bits of
/// depth has no line: Metal has none of that layout on this device.
///
/// The depth of 16 bits with stencil (118) has no layout of Metal's either. It is made as
/// floats with stencil: the depth a draw writes and a program reads is the same number from
/// 0 to 1 in both, kept finer here than the game's 16 bits keep it, and the stencil is the
/// same byte. NOT THE SAME, and nobody's yet: a depth bias counts in the smallest step of the
/// format, which is far smaller for floats than one of 65,536, so a bias the game set for
/// this texture moves a draw less than on the console.
pub fn pixel_format_of_a_depth_target(format: Format) -> Result<DepthPixelFormat, FormatNotDescribed> {
    match format.0 {
        19 | 20 | 118 => Ok(DepthPixelFormat::Depth32FloatStencil8),
        39 | 40 => Ok(DepthPixelFormat::Depth32Float),
        53 | 55 => Ok(DepthPixelFormat::Depth16Unorm),
        _ => Err(FormatNotDescribed(format)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_bits_a_colour_are_held_in_a_format_programs_may_write_and_are_not_the_consoles_bytes() {
        let held_in = pixel_format_of_a_colour_target(Format(86)).unwrap();
        assert!(held_in.programs_may_write());
        assert_eq!(held_in, ColourPixelFormat::Rgba8Unorm);
        assert!(!texels_are_the_consoles_bytes(Format(86)));
        assert!(!texels_are_the_consoles_bytes(Format(115)));
        assert!(texels_are_the_consoles_bytes(Format(28)));
    }

    #[test]
    fn a_format_with_a_line_gives_metals_format_of_the_same_layout() {
        assert_eq!(pixel_format_of_a_colour_target(Format(26)), Ok(ColourPixelFormat::Rg11B10Float));
        assert_eq!(
            pixel_format_of_a_colour_target(Format(10)).map(ColourPixelFormat::metal_number),
            Ok(115)
        );
        assert_eq!(pixel_format_of_a_colour_target(Format(87)), Ok(ColourPixelFormat::Bgra8Unorm));
    }

    #[test]
    fn a_format_without_a_line_is_refused_with_its_number() {
        // Without a kind of number, a depth format, a block format, components in another
        // order than Metal has them, and no format at all.
        for number in [27, 40, 71, 0, 255] {
            assert_eq!(
                pixel_format_of_a_colour_target(Format(number)),
                Err(FormatNotDescribed(Format(number)))
            );
        }
    }

    #[test]
    fn every_number_stands_once_and_every_format_but_the_one_that_holds_five_bits_too() {
        for (index, (number, pixel_format)) in COLOUR_TARGET_FORMATS.iter().enumerate() {
            let later = &COLOUR_TARGET_FORMATS[index + 1..];
            assert!(later.iter().all(|(other, _)| other > number), "numbers rise: {number}");
            assert!(
                later
                    .iter()
                    .all(|(other_number, other)| other != pixel_format || *other_number == 86),
                "{pixel_format:?} twice"
            );
        }
    }

    #[test]
    fn a_depth_target_has_metals_depth_format_whether_its_texture_names_a_kind_of_number_or_not() {
        assert_eq!(pixel_format_of_a_depth_target(Format(39)), Ok(DepthPixelFormat::Depth32Float));
        assert_eq!(pixel_format_of_a_depth_target(Format(40)), Ok(DepthPixelFormat::Depth32Float));
        assert_eq!(
            pixel_format_of_a_depth_target(Format(19)),
            Ok(DepthPixelFormat::Depth32FloatStencil8)
        );
        assert_eq!(pixel_format_of_a_depth_target(Format(55)), Ok(DepthPixelFormat::Depth16Unorm));
        // 16 bits with stencil: Metal has no such layout, floats with stencil hold both planes.
        assert_eq!(
            pixel_format_of_a_depth_target(Format(118)),
            Ok(DepthPixelFormat::Depth32FloatStencil8)
        );
        assert_eq!(pixel_format_of_a_depth_target(Format(45)), Err(FormatNotDescribed(Format(45))));
        assert_eq!(pixel_format_of_a_depth_target(Format(41)), Err(FormatNotDescribed(Format(41))));
    }
}
