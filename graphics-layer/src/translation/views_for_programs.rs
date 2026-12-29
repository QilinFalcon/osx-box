//! Which part of a texture the GPU writes a program finds through a view the game has the
//! device write a record for: from the words of the view's description to the levels, the
//! slices and the pixel format of the layer's texture. A view this cannot say exactly is
//! refused by name; its record then shows no texture of the layer's.
//!
//! WRITTEN DOWN, NOT DERIVED, from the console's published description of a view (listed in
//! the README under what is written down): which word holds what, the numbers of the two
//! shapes, the word that says the components are not reordered, and the format a program
//! reads the depth plane of each depth format in.
//!
//! | | a read view | a written view |
//! |---|---|---|
//! | format, 0 for the texture's own | word 0 | word 0 |
//! | shape: 2 one row, 3 one row in layers, 4 flat, 5 flat in layers, 6 flat of samples, 7 the same in layers, 8 a volume, 9 a cube, 10 cubes in layers | word 1 | word 1: 2, 3, 4, 5 or 8 |
//! | order of the components | word 2 | none |
//! | first level, count (-1: all from the first) | words 4, 5 | word 2, one level |
//! | one row: least level | word 6 | none |
//! | one row in layers: first, count, least level | words 6, 7, 8 | words 3, 4, none |
//! | flat: plane, least level a program may read | words 6, 7 | word 3, none |
//! | layers: first, count, plane, least level | words 6, 7, 8, 9 | words 3, 4, 5, none |
//! | flat of samples: nothing; in layers: first, count | none; words 4, 5 | none |
//! | a volume: least level; first slice of depth, count (-1: all from the first) | word 6 | words 3, 4 |
//! | a cube: least level | word 6 | none |
//! | cubes in layers: first face, count of cubes, least level | words 6, 7, 8 | none |
//!
//! A cube is six slices of the texture, which the layer makes as a flat texture in layers
//! whatever sga's kind of it is; the view is of Metal's type of a cube over those slices.
//!
//! A texture of samples has one level and no word of levels; its view is the flat view or
//! the one in layers, which the maker turns into Metal's type of samples.
//!
//! One row of texels is a flat texture one row high (`target_textures` says why), and a view
//! of one is a flat view.
//!
//! A written view of a volume names slices of its depth. Metal has no view of some of a
//! volume's depth, so the view is made where it names all the depth of its level and is
//! refused by name where it names less.
//!
//! The least level is a float counted from the texture's first level, 0 for none. The entry
//! of the heap has it counted from the view's first level, since the view begins there.
//!
//! Read in the game's code (the one build): its maker of read views takes the shape from the
//! texture's kind and layers, the least level from a whole number of the caller's, and the
//! order of the components from a word of the caller's or of the texture's, so each of the
//! three can be asked for. Which callers ask for a least level or another order of a texture
//! the GPU writes was not read: fifty-five functions call that maker.
//!
//! The stencil plane (the second plane, or a format a program reads one in: 22 and 120) is
//! whole numbers a program finds in the SECOND component: the console's published list of
//! formats names the two "X32 typeless, G8, X24" and "X16 typeless, G8": nothing in the
//! first component, the plane in green. Metal's format for a view of the plane has it in
//! the first, so the view moves it (`TargetPixelFormat::StencilInTheSecondComponent`).
//! Not run on the GPU yet; and not checked there: what such a view reads while its texture
//! is the depth and stencil of the pass that reads it (the bytes stored before the pass,
//! or not).
//!
//! NOT COVERED, refused by name: a view that reorders the components, a
//! least level that is no number, and a written view of a plane of depth (those are
//! `written_depth_planes`').
use super::target_formats::pixel_format_of_a_colour_target;
use crate::resources::texture::Format;
use graphics_layer_metal::library_target_textures::ViewOfATargetTexture;
use graphics_layer_metal::pixel_format::{DepthPixelFormat, TargetPixelFormat};
use graphics_layer_metal::target_texture::{TargetTextureDescription, TextureUsage};
use graphics_layer_metal::texture_view::ViewTextureType;

/// The words of a view's description, as the game hands them to the device.
pub const VIEW_WORD_COUNT: usize = 10;

const ONE_ROW: u32 = 2;
const ONE_ROW_IN_LAYERS: u32 = 3;
const FLAT: u32 = 4;
const FLAT_IN_LAYERS: u32 = 5;
const FLAT_OF_SAMPLES: u32 = 6;
const FLAT_OF_SAMPLES_IN_LAYERS: u32 = 7;
const VOLUME: u32 = 8;
const CUBE: u32 = 9;
const CUBES_IN_LAYERS: u32 = 10;
const FACES_OF_A_CUBE: u32 = 6;
/// Word 2 of a read view whose four components are the texture's own, in their order.
const COMPONENTS_IN_THEIR_ORDER: u32 = 0x1688;
const ALL_LEVELS_FROM_THE_FIRST: u32 = u32::MAX;
const ALL_THE_DEPTH_FROM_THE_FIRST_SLICE: u32 = u32::MAX;
/// The formats a program reads a stencil plane in: of the depth of floats with stencil, and
/// of the depth of 16 bits with stencil.
const STENCIL_OF_DEPTH_WITH_STENCIL: [u32; 2] = [22, 120];

/// The formats a program reads the depth plane of a texture of `depth` in. Floats with
/// stencil are what the layer makes two of the game's formats in (`target_formats`): its
/// own, read in 21, and 16 bits with stencil, read in 119.
const fn readings_of_the_depth_plane(depth: DepthPixelFormat) -> &'static [u32] {
    match depth {
        DepthPixelFormat::Depth32FloatStencil8 => &[21, 119],
        DepthPixelFormat::Depth32Float => &[41],
        DepthPixelFormat::Depth16Unorm => &[56],
    }
}

/// Why a view shows no texture of the layer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotShown {
    /// By the shape's number.
    AShapeTheLayerMakesNoViewOf(u32),
    SomeOfTheDepthOfAVolume,
    ReordersTheComponents,
    ALeastLevelThatIsNoNumber,
    /// By the plane's number.
    APlaneBehindTheFirst(u32),
    TheStencilPlaneOfAFormatWithoutOne,
    /// By the format's number.
    AFormatWithoutAPixelFormat(u32),
    ADepthTextureInAnotherFormat(u32),
    /// Left to `written_depth_planes`, which gives such a view a texture of numbers.
    AWrittenPlaneOfDepth,
    ATextureNotMadeForProgramsToWrite,
}

impl NotShown {
    pub fn in_words(self) -> String {
        match self {
            Self::AShapeTheLayerMakesNoViewOf(shape) => format!("a view of shape {shape}, which the layer makes none of"),
            Self::SomeOfTheDepthOfAVolume => "a written view of some of the depth of a volume".into(),
            Self::ReordersTheComponents => "a view that reorders the components".into(),
            Self::ALeastLevelThatIsNoNumber => "a view whose least level is no number".into(),
            Self::APlaneBehindTheFirst(plane) => format!("a view of plane {plane}"),
            Self::TheStencilPlaneOfAFormatWithoutOne => "a view of the stencil plane of a format that has none".into(),
            Self::AFormatWithoutAPixelFormat(format) => format!("a view in format {format}, which has no pixel format"),
            Self::ADepthTextureInAnotherFormat(format) => format!("a view of a depth texture in format {format}"),
            Self::AWrittenPlaneOfDepth => "a written view of a plane of depth, left to the written planes of depth".into(),
            Self::ATextureNotMadeForProgramsToWrite => "a written view of a texture not made for programs to write".into(),
        }
    }
}

/// What a program finds through a view: the part of the texture, and the least level it may
/// read, as the bits of a float counted from the view's first level; 0 for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShownToPrograms {
    pub view: ViewOfATargetTexture,
    pub least_level_bits: u32,
}

/// The least level counted from the view's first, from the bits the description has.
fn least_level_from_the_first_of_the_view(bits: u32, first_level: u32) -> Result<u32, NotShown> {
    let least = f32::from_bits(bits);
    if !least.is_finite() {
        return Err(NotShown::ALeastLevelThatIsNoNumber);
    }
    // A least level at or before the view's first level keeps nothing from being read.
    Ok(if least > first_level as f32 {
        (least - first_level as f32).to_bits()
    } else {
        0
    })
}

/// The type, levels, slices, plane and least level a description names, wherever its words are.
struct Named {
    texture_type: ViewTextureType,
    first_level: u32,
    level_count: u32,
    first_slice: u32,
    slice_count: u32,
    plane: u32,
    least_level_bits: u32,
}

fn named(words: &[u32; VIEW_WORD_COUNT], written: bool, texture: &TargetTextureDescription) -> Result<Named, NotShown> {
    let level_count_of_the_texture = texture.mip_count;
    let not_made = NotShown::AShapeTheLayerMakesNoViewOf(words[1]);
    let of_samples = matches!(words[1], FLAT_OF_SAMPLES | FLAT_OF_SAMPLES_IN_LAYERS);
    let (first_level, level_count) = match (written, words[5]) {
        (false, _) if of_samples => (0, 1),
        (true, _) => (words[2], 1),
        (false, ALL_LEVELS_FROM_THE_FIRST) => (words[4], level_count_of_the_texture.saturating_sub(words[4])),
        (false, count) => (words[4], count),
    };
    let (texture_type, first_slice, slice_count, plane, least_level_bits) = match (words[1], written) {
        (ONE_ROW, false) => (ViewTextureType::Flat, 0, 1, 0, words[6]),
        (ONE_ROW, true) => (ViewTextureType::Flat, 0, 1, 0, 0),
        (ONE_ROW_IN_LAYERS, false) => (ViewTextureType::FlatArray, words[6], words[7], 0, words[8]),
        (ONE_ROW_IN_LAYERS, true) => (ViewTextureType::FlatArray, words[3], words[4], 0, 0),
        (FLAT, false) => (ViewTextureType::Flat, 0, 1, words[6], words[7]),
        (FLAT, true) => (ViewTextureType::Flat, 0, 1, words[3], 0),
        (FLAT_IN_LAYERS, false) => (ViewTextureType::FlatArray, words[6], words[7], words[8], words[9]),
        (FLAT_IN_LAYERS, true) => (ViewTextureType::FlatArray, words[3], words[4], words[5], 0),
        (FLAT_OF_SAMPLES, false) => (ViewTextureType::Flat, 0, 1, 0, 0),
        (FLAT_OF_SAMPLES_IN_LAYERS, false) => (ViewTextureType::FlatArray, words[4], words[5], 0, 0),
        (VOLUME, false) => (ViewTextureType::Volume, 0, 1, 0, words[6]),
        (VOLUME, true) => {
            let depth_of_the_level = texture.depth.checked_shr(first_level).unwrap_or(0).max(1);
            let all_the_depth = words[3] == 0 && (words[4] == ALL_THE_DEPTH_FROM_THE_FIRST_SLICE || words[4] == depth_of_the_level);
            if !all_the_depth {
                return Err(NotShown::SomeOfTheDepthOfAVolume);
            }
            (ViewTextureType::Volume, 0, 1, 0, 0)
        }
        (CUBE, false) => (ViewTextureType::Cube, 0, FACES_OF_A_CUBE, 0, words[6]),
        (CUBES_IN_LAYERS, false) => {
            let face_count = words[7].checked_mul(FACES_OF_A_CUBE).ok_or(not_made)?;
            (ViewTextureType::CubeArray, words[6], face_count, 0, words[8])
        }
        _ => return Err(not_made),
    };
    Ok(Named {
        texture_type,
        first_level,
        level_count,
        first_slice,
        slice_count,
        plane,
        least_level_bits,
    })
}

fn pixel_format_shown(of_the_texture: TargetPixelFormat, format: u32, plane: u32, written: bool) -> Result<TargetPixelFormat, NotShown> {
    let of_the_texture = match of_the_texture {
        // No texture is made in the format of a view of its stencil plane.
        TargetPixelFormat::StencilInTheSecondComponent(depth) => TargetPixelFormat::Depth(depth),
        made_in => made_in,
    };
    match of_the_texture {
        TargetPixelFormat::StencilInTheSecondComponent(_) => unreachable!("turned into its depth format above"),
        TargetPixelFormat::Depth(_) if written => Err(NotShown::AWrittenPlaneOfDepth),
        TargetPixelFormat::Depth(depth) if plane == 1 || STENCIL_OF_DEPTH_WITH_STENCIL.contains(&format) => {
            match depth.has_a_stencil_plane() {
                true => Ok(TargetPixelFormat::StencilInTheSecondComponent(depth)),
                false => Err(NotShown::TheStencilPlaneOfAFormatWithoutOne),
            }
        }
        _ if plane != 0 => Err(NotShown::APlaneBehindTheFirst(plane)),
        _ if format == 0 => Ok(of_the_texture),
        TargetPixelFormat::Depth(depth) if readings_of_the_depth_plane(depth).contains(&format) => Ok(of_the_texture),
        TargetPixelFormat::Depth(_) => Err(NotShown::ADepthTextureInAnotherFormat(format)),
        TargetPixelFormat::Colour(_) => u8::try_from(format)
            .ok()
            .and_then(|number| pixel_format_of_a_colour_target(Format(number)).ok())
            .map(TargetPixelFormat::Colour)
            .ok_or(NotShown::AFormatWithoutAPixelFormat(format)),
    }
}

/// The view of `texture` a program finds through a view of `description`, read or written;
/// without a description all of the texture to read and its first level to write. Whether
/// the levels and slices lie in the texture, and whether it can be seen in the format, is
/// the maker's to refuse.
pub fn view_for_programs(
    texture: &TargetTextureDescription,
    description: Option<&[u32; VIEW_WORD_COUNT]>,
    written: bool,
) -> Result<ShownToPrograms, NotShown> {
    if written && !texture.making.usage.has(TextureUsage::SHADER_WRITE) {
        return Err(match texture.pixel_format {
            TargetPixelFormat::Depth(_) | TargetPixelFormat::StencilInTheSecondComponent(_) => NotShown::AWrittenPlaneOfDepth,
            TargetPixelFormat::Colour(_) => NotShown::ATextureNotMadeForProgramsToWrite,
        });
    }
    let Some(words) = description else {
        return Ok(ShownToPrograms {
            view: ViewOfATargetTexture {
                pixel_format: pixel_format_shown(texture.pixel_format, 0, 0, written)?,
                texture_type: texture.texture_type,
                first_level: 0,
                level_count: if written { 1 } else { texture.mip_count },
                first_slice: 0,
                slice_count: texture.layer_count,
            },
            least_level_bits: 0,
        });
    };
    let named = named(words, written, texture)?;
    if !written && words[2] != COMPONENTS_IN_THEIR_ORDER {
        return Err(NotShown::ReordersTheComponents);
    }
    Ok(ShownToPrograms {
        view: ViewOfATargetTexture {
            pixel_format: pixel_format_shown(texture.pixel_format, words[0], named.plane, written)?,
            texture_type: named.texture_type,
            first_level: named.first_level,
            level_count: named.level_count,
            first_slice: named.first_slice,
            slice_count: named.slice_count,
        },
        least_level_bits: least_level_from_the_first_of_the_view(named.least_level_bits, named.first_level)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::pixel_format::ColourPixelFormat;
    use graphics_layer_metal::target_texture::{StorageMode, TargetTextureMaking};

    const RGBA16_FLOAT: u32 = 10;
    const RGBA8: u32 = 28;
    const RGBA8_SRGB: u32 = 29;

    fn texture(pixel_format: TargetPixelFormat, layer_count: u32, mip_count: u32, written_by_programs: bool) -> TargetTextureDescription {
        let read = TextureUsage::SHADER_READ.with(TextureUsage::RENDER_TARGET);
        TargetTextureDescription {
            pixel_format,
            texture_type: if layer_count == 1 {
                ViewTextureType::Flat
            } else {
                ViewTextureType::FlatArray
            },
            width: 512,
            height: 256,
            depth: 1,
            layer_count,
            mip_count,
            sample_count: 1,
            making: TargetTextureMaking {
                usage: if written_by_programs {
                    read.with(TextureUsage::SHADER_WRITE)
                } else {
                    read
                },
                storage_mode: StorageMode::Private,
            },
        }
    }

    fn colour(layer_count: u32, mip_count: u32) -> TargetTextureDescription {
        texture(
            TargetPixelFormat::Colour(ColourPixelFormat::Rgba8Unorm),
            layer_count,
            mip_count,
            true,
        )
    }

    fn depth(format: DepthPixelFormat) -> TargetTextureDescription {
        texture(TargetPixelFormat::Depth(format), 1, 1, false)
    }

    fn read_flat(format: u32, first_level: u32, level_count: u32) -> [u32; VIEW_WORD_COUNT] {
        [format, FLAT, COMPONENTS_IN_THEIR_ORDER, 0, first_level, level_count, 0, 0, 0, 0]
    }

    fn read_layers(format: u32, levels: [u32; 2], slices: [u32; 2]) -> [u32; VIEW_WORD_COUNT] {
        [
            format,
            FLAT_IN_LAYERS,
            COMPONENTS_IN_THEIR_ORDER,
            0,
            levels[0],
            levels[1],
            slices[0],
            slices[1],
            0,
            0,
        ]
    }

    #[test]
    fn a_read_view_names_its_levels_and_all_from_the_first_for_a_count_of_minus_one() {
        let texture = colour(1, 6);
        let some = view_for_programs(&texture, Some(&read_flat(RGBA8, 2, 3)), false).unwrap().view;
        assert_eq!(
            (some.first_level, some.level_count, some.first_slice, some.slice_count),
            (2, 3, 0, 1)
        );
        let all_from_the_second = view_for_programs(&texture, Some(&read_flat(RGBA8, 1, u32::MAX)), false)
            .unwrap()
            .view;
        assert_eq!((all_from_the_second.first_level, all_from_the_second.level_count), (1, 5));
        assert_eq!(some.texture_type, ViewTextureType::Flat);
    }

    #[test]
    fn a_view_in_layers_names_its_slices_read_and_written() {
        let texture = colour(8, 4);
        let read = view_for_programs(&texture, Some(&read_layers(0, [1, 2], [3, 4])), false)
            .unwrap()
            .view;
        assert_eq!(
            read,
            ViewOfATargetTexture {
                pixel_format: texture.pixel_format,
                texture_type: ViewTextureType::FlatArray,
                first_level: 1,
                level_count: 2,
                first_slice: 3,
                slice_count: 4,
            }
        );
        let written = view_for_programs(&texture, Some(&[RGBA8, FLAT_IN_LAYERS, 2, 5, 3, 0, 0, 0, 0, 0]), true)
            .unwrap()
            .view;
        assert_eq!(
            (written.first_level, written.level_count, written.first_slice, written.slice_count),
            (2, 1, 5, 3)
        );
    }

    #[test]
    fn a_written_flat_view_shows_one_level_and_no_word_of_it_is_an_order_of_components() {
        let written = view_for_programs(&colour(1, 4), Some(&[RGBA8, FLAT, 3, 0, 0, 0, 0, 0, 0, 0]), true)
            .unwrap()
            .view;
        assert_eq!((written.first_level, written.level_count, written.slice_count), (3, 1, 1));
        assert_eq!(
            view_for_programs(&colour(1, 4), Some(&[RGBA8, FLAT, 3, 1, 0, 0, 0, 0, 0, 0]), true),
            Err(NotShown::APlaneBehindTheFirst(1))
        );
    }

    #[test]
    fn a_format_of_the_views_own_is_the_views_pixel_format_and_none_the_textures() {
        let texture = colour(1, 1);
        let as_srgb = view_for_programs(&texture, Some(&read_flat(RGBA8_SRGB, 0, 1)), false).unwrap().view;
        assert_eq!(as_srgb.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::Rgba8UnormSrgb));
        let its_own = view_for_programs(&texture, Some(&read_flat(0, 0, 1)), false).unwrap().view;
        assert_eq!(its_own.pixel_format, texture.pixel_format);
        assert_eq!(
            view_for_programs(&texture, Some(&read_flat(27, 0, 1)), false),
            Err(NotShown::AFormatWithoutAPixelFormat(27))
        );
        assert_eq!(
            view_for_programs(&texture, Some(&read_flat(300, 0, 1)), false),
            Err(NotShown::AFormatWithoutAPixelFormat(300))
        );
    }

    #[test]
    fn the_depth_plane_is_read_in_the_reading_format_of_its_depth_format_alone() {
        for (format, reading) in [
            (DepthPixelFormat::Depth32Float, 41),
            (DepthPixelFormat::Depth32FloatStencil8, 21),
            (DepthPixelFormat::Depth32FloatStencil8, 119),
            (DepthPixelFormat::Depth16Unorm, 56),
        ] {
            let texture = depth(format);
            let view = view_for_programs(&texture, Some(&read_flat(reading, 0, 1)), false).unwrap().view;
            assert_eq!(view.pixel_format, texture.pixel_format);
            assert_eq!(
                view_for_programs(&texture, Some(&read_flat(RGBA16_FLOAT, 0, 1)), false),
                Err(NotShown::ADepthTextureInAnotherFormat(RGBA16_FLOAT))
            );
        }
    }

    #[test]
    fn the_stencil_plane_is_shown_in_the_second_component_and_a_written_plane_of_depth_is_not_shown() {
        let with_stencil = depth(DepthPixelFormat::Depth32FloatStencil8);
        let stencil = TargetPixelFormat::StencilInTheSecondComponent(DepthPixelFormat::Depth32FloatStencil8);
        let mut of_plane_one = read_flat(21, 0, 1);
        of_plane_one[6] = 1;
        for a_view in [read_flat(22, 0, 1), read_flat(120, 0, 1), of_plane_one] {
            let shown = view_for_programs(&with_stencil, Some(&a_view), false).unwrap().view;
            assert_eq!(shown.pixel_format, stencil);
            assert_eq!((shown.first_level, shown.level_count, shown.slice_count), (0, 1, 1));
        }
        assert_eq!(
            view_for_programs(&depth(DepthPixelFormat::Depth32Float), Some(&of_plane_one), false),
            Err(NotShown::TheStencilPlaneOfAFormatWithoutOne)
        );
        assert_eq!(
            view_for_programs(&with_stencil, Some(&[41, FLAT, 0, 0, 0, 0, 0, 0, 0, 0]), true),
            Err(NotShown::AWrittenPlaneOfDepth)
        );
        assert_eq!(view_for_programs(&with_stencil, None, true), Err(NotShown::AWrittenPlaneOfDepth));
    }

    /// The words of run 24: textures programs write as whole numbers of 32 bits, read
    /// through a second view as floats with a shared exponent, which are 32 bits too.
    #[test]
    fn whole_numbers_of_32_bits_are_seen_as_floats_with_a_shared_exponent_flat_as_a_cube_and_as_a_volume() {
        const SHARED_EXPONENT: u32 = 67;
        let numbers = |layer_count, mip_count| texture(TargetPixelFormat::Colour(ColourPixelFormat::R32Uint), layer_count, mip_count, true);
        let volume = TargetTextureDescription {
            texture_type: ViewTextureType::Volume,
            depth: 64,
            ..numbers(1, 1)
        };
        let seen = |texture: &TargetTextureDescription, shape, level_count| {
            let words = [SHARED_EXPONENT, shape, COMPONENTS_IN_THEIR_ORDER, 0, 0, level_count, 0, 0, 0, 0];
            let view = view_for_programs(texture, Some(&words), false).unwrap().view;
            assert_eq!(view.pixel_format, TargetPixelFormat::Colour(ColourPixelFormat::Rgb9E5Float));
            (view.texture_type, view.level_count, view.slice_count)
        };
        assert_eq!(seen(&numbers(1, 4), FLAT, 4), (ViewTextureType::Flat, 4, 1));
        assert_eq!(seen(&numbers(6, 1), CUBE, 1), (ViewTextureType::Cube, 1, 6));
        assert_eq!(seen(&volume, VOLUME, 1), (ViewTextureType::Volume, 1, 1));
    }

    #[test]
    fn a_cube_is_six_slices_and_cubes_in_layers_begin_at_a_face_and_count_cubes() {
        let texture = colour(18, 3);
        let mut a_cube = read_flat(RGBA8, 1, 2);
        a_cube[1] = CUBE;
        assert_eq!(
            view_for_programs(&texture, Some(&a_cube), false).unwrap().view,
            ViewOfATargetTexture {
                pixel_format: texture.pixel_format,
                texture_type: ViewTextureType::Cube,
                first_level: 1,
                level_count: 2,
                first_slice: 0,
                slice_count: 6,
            }
        );
        let mut cubes = read_flat(0, 0, u32::MAX);
        (cubes[1], cubes[6], cubes[7]) = (CUBES_IN_LAYERS, 6, 2);
        let shown = view_for_programs(&texture, Some(&cubes), false).unwrap().view;
        assert_eq!(
            (shown.texture_type, shown.level_count, shown.first_slice, shown.slice_count),
            (ViewTextureType::CubeArray, 3, 6, 12)
        );
    }

    #[test]
    fn a_view_of_one_row_is_a_flat_view_and_has_no_word_of_a_plane() {
        let texture = colour(4, 3);
        let read = [0, ONE_ROW, COMPONENTS_IN_THEIR_ORDER, 0, 1, 2, 2.0f32.to_bits(), 0, 0, 0];
        let shown = view_for_programs(&texture, Some(&read), false).unwrap();
        assert_eq!(
            (
                shown.view.texture_type,
                shown.view.first_level,
                shown.view.level_count,
                shown.view.slice_count
            ),
            (ViewTextureType::Flat, 1, 2, 1)
        );
        assert_eq!(shown.least_level_bits, 1.0f32.to_bits());
        let read_layers = [0, ONE_ROW_IN_LAYERS, COMPONENTS_IN_THEIR_ORDER, 0, 0, u32::MAX, 1, 2, 0, 0];
        let layers = view_for_programs(&texture, Some(&read_layers), false).unwrap().view;
        assert_eq!(
            (layers.texture_type, layers.level_count, layers.first_slice, layers.slice_count),
            (ViewTextureType::FlatArray, 3, 1, 2)
        );
        let written = |shape, first, count| {
            view_for_programs(&texture, Some(&[0, shape, 2, first, count, 7, 0, 0, 0, 0]), true)
                .unwrap()
                .view
        };
        let one = written(ONE_ROW, 9, 9);
        assert_eq!(
            (one.texture_type, one.first_level, one.level_count, one.first_slice, one.slice_count),
            (ViewTextureType::Flat, 2, 1, 0, 1)
        );
        let some = written(ONE_ROW_IN_LAYERS, 1, 3);
        assert_eq!(
            (some.texture_type, some.first_level, some.first_slice, some.slice_count),
            (ViewTextureType::FlatArray, 2, 1, 3)
        );
    }

    #[test]
    fn a_view_of_samples_is_of_the_one_level_whatever_its_words_of_levels_hold() {
        let texture = TargetTextureDescription {
            sample_count: 4,
            ..colour(6, 1)
        };
        let flat = view_for_programs(
            &texture,
            Some(&[0, FLAT_OF_SAMPLES, COMPONENTS_IN_THEIR_ORDER, 0, 0, 0, 0, 0, 0, 0]),
            false,
        )
        .unwrap();
        assert_eq!(
            (
                flat.view.texture_type,
                flat.view.first_level,
                flat.view.level_count,
                flat.view.slice_count
            ),
            (ViewTextureType::Flat, 0, 1, 1)
        );
        assert_eq!(flat.least_level_bits, 0);
        let layers = [0, FLAT_OF_SAMPLES_IN_LAYERS, COMPONENTS_IN_THEIR_ORDER, 0, 2, 3, 0, 0, 0, 0];
        let layers = view_for_programs(&texture, Some(&layers), false).unwrap().view;
        assert_eq!(
            (layers.texture_type, layers.level_count, layers.first_slice, layers.slice_count),
            (ViewTextureType::FlatArray, 1, 2, 3)
        );
    }

    #[test]
    fn a_volume_is_seen_whole_in_depth_and_a_written_view_of_some_of_its_depth_is_refused() {
        let volume = TargetTextureDescription {
            texture_type: ViewTextureType::Volume,
            depth: 64,
            making: TargetTextureMaking {
                usage: TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE),
                storage_mode: StorageMode::Private,
            },
            ..colour(1, 4)
        };
        let read = [0, VOLUME, COMPONENTS_IN_THEIR_ORDER, 0, 1, u32::MAX, 2.0f32.to_bits(), 0, 0, 0];
        let shown = view_for_programs(&volume, Some(&read), false).unwrap();
        assert_eq!(
            (shown.view.texture_type, shown.view.first_level, shown.view.level_count),
            (ViewTextureType::Volume, 1, 3)
        );
        assert_eq!((shown.view.first_slice, shown.view.slice_count), (0, 1));
        assert_eq!(shown.least_level_bits, 1.0f32.to_bits());
        let written = |level, first, count| view_for_programs(&volume, Some(&[0, VOLUME, level, first, count, 0, 0, 0, 0, 0]), true);
        // The second level is 16 deep: named by its count or by minus one.
        for all_the_depth in [16, u32::MAX] {
            let shown = written(2, 0, all_the_depth).unwrap().view;
            assert_eq!(
                (shown.texture_type, shown.first_level, shown.level_count, shown.slice_count),
                (ViewTextureType::Volume, 2, 1, 1)
            );
        }
        assert_eq!(written(2, 0, 8), Err(NotShown::SomeOfTheDepthOfAVolume));
        assert_eq!(written(2, 4, u32::MAX), Err(NotShown::SomeOfTheDepthOfAVolume));
        let whole = view_for_programs(&volume, None, false).unwrap().view;
        assert_eq!(
            (whole.texture_type, whole.level_count, whole.slice_count),
            (ViewTextureType::Volume, 4, 1)
        );
    }

    #[test]
    fn the_least_level_is_counted_from_the_first_level_of_the_view_wherever_its_word_is() {
        let texture = colour(12, 8);
        let least = |words: [u32; VIEW_WORD_COUNT]| view_for_programs(&texture, Some(&words), false).unwrap().least_level_bits;
        let mut flat = read_flat(RGBA8, 2, u32::MAX);
        assert_eq!(least(flat), 0);
        flat[7] = 3.5f32.to_bits();
        assert_eq!(least(flat), 1.5f32.to_bits());
        // At or before the view's first level, and below zero: nothing is kept from being read.
        flat[7] = 2.0f32.to_bits();
        assert_eq!(least(flat), 0);
        flat[7] = (-1.0f32).to_bits();
        assert_eq!(least(flat), 0);
        let mut layers = read_layers(RGBA8, [1, 4], [0, 6]);
        layers[9] = 2.0f32.to_bits();
        assert_eq!(least(layers), 1.0f32.to_bits());
        let mut a_cube = read_flat(RGBA8, 0, 4);
        (a_cube[1], a_cube[6]) = (CUBE, 1.0f32.to_bits());
        assert_eq!(least(a_cube), 1.0f32.to_bits());
        let mut cubes = read_flat(RGBA8, 0, 4);
        (cubes[1], cubes[6], cubes[7], cubes[8]) = (CUBES_IN_LAYERS, 0, 2, 3.0f32.to_bits());
        assert_eq!(least(cubes), 3.0f32.to_bits());
    }

    #[test]
    fn what_the_layer_cannot_say_exactly_is_refused_by_name() {
        let texture = colour(6, 3);
        let mut of_a_ray_structure = read_flat(RGBA8, 0, 1);
        of_a_ray_structure[1] = 11;
        assert_eq!(
            view_for_programs(&texture, Some(&of_a_ray_structure), false),
            Err(NotShown::AShapeTheLayerMakesNoViewOf(11))
        );
        // No view programs write is of samples.
        assert_eq!(
            view_for_programs(&texture, Some(&[RGBA8, FLAT_OF_SAMPLES, 0, 0, 0, 0, 0, 0, 0, 0]), true),
            Err(NotShown::AShapeTheLayerMakesNoViewOf(FLAT_OF_SAMPLES))
        );
        // No view programs write is a cube.
        assert_eq!(
            view_for_programs(&texture, Some(&[RGBA8, CUBE, 0, 0, 0, 0, 0, 0, 0, 0]), true),
            Err(NotShown::AShapeTheLayerMakesNoViewOf(CUBE))
        );
        let mut more_cubes_than_faces_can_be_counted = read_flat(RGBA8, 0, 1);
        more_cubes_than_faces_can_be_counted[1] = CUBES_IN_LAYERS;
        more_cubes_than_faces_can_be_counted[7] = u32::MAX;
        assert_eq!(
            view_for_programs(&texture, Some(&more_cubes_than_faces_can_be_counted), false),
            Err(NotShown::AShapeTheLayerMakesNoViewOf(CUBES_IN_LAYERS))
        );
        let mut reordered = read_flat(RGBA8, 0, 1);
        reordered[2] = 0x1000;
        assert_eq!(
            view_for_programs(&texture, Some(&reordered), false),
            Err(NotShown::ReordersTheComponents)
        );
        let mut least_level_that_is_no_number = read_flat(RGBA8, 0, 3);
        least_level_that_is_no_number[7] = f32::NAN.to_bits();
        assert_eq!(
            view_for_programs(&texture, Some(&least_level_that_is_no_number), false),
            Err(NotShown::ALeastLevelThatIsNoNumber)
        );
        let read_only = self::texture(texture.pixel_format, 1, 1, false);
        assert_eq!(
            view_for_programs(&read_only, Some(&[RGBA8, FLAT, 0, 0, 0, 0, 0, 0, 0, 0]), true),
            Err(NotShown::ATextureNotMadeForProgramsToWrite)
        );
    }

    #[test]
    fn without_a_description_all_of_the_texture_is_read_and_its_first_level_written() {
        let texture = colour(4, 5);
        let read = view_for_programs(&texture, None, false).unwrap().view;
        assert_eq!(
            (read.first_level, read.level_count, read.first_slice, read.slice_count),
            (0, 5, 0, 4)
        );
        assert_eq!((read.pixel_format, read.texture_type), (texture.pixel_format, texture.texture_type));
        let written = view_for_programs(&texture, None, true).unwrap().view;
        assert_eq!((written.first_level, written.level_count, written.slice_count), (0, 1, 4));
    }
}
