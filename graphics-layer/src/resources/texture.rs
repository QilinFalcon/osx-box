//! A texture of sga, read from its object: what kind it is, its format, sizes, mips, layers,
//! planes and samples. The game keeps these in one small description inside the object.
use super::places::{Fields, PlacesError, read_at};
use crate::pass::bound::ResourceObject;

/// A format by sga's own number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Format(pub u8);

/// Where a texture keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexturePlaces {
    description: usize,
    width_in_description: usize,
    height_in_description: usize,
    depth_or_layer_count_in_description: usize,
    kind_in_description: usize,
    format_in_description: usize,
    sample_mode_in_description: usize,
    mip_count_in_description: usize,
    kind_of_a_volume: u8,
    /// The two formats that have a stencil plane beside their depth.
    formats_with_stencil: [Format; 2],
}

impl TexturePlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            description: fields.place("texture_description")?,
            width_in_description: fields.place("texture_description_width")?,
            height_in_description: fields.place("texture_description_height")?,
            depth_or_layer_count_in_description: fields.place("texture_description_depth_or_layer_count")?,
            kind_in_description: fields.place("texture_description_kind")?,
            format_in_description: fields.place("texture_description_format")?,
            sample_mode_in_description: fields.place("texture_description_sample_mode")?,
            mip_count_in_description: fields.place("texture_description_mip_count")?,
            kind_of_a_volume: fields.number("texture_kind_of_a_volume")?,
            formats_with_stencil: [
                Format(fields.number("format_with_stencil_first")?),
                Format(fields.number("format_with_stencil_second")?),
            ],
        })
    }
}

/// WRITTEN DOWN, NOT DERIVED: the game asks for this kind by testing its number for zero, which
/// no operand spells out.
const KIND_OF_A_SINGLE_ROW: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureKind {
    /// One row of texels per layer.
    SingleRow,
    /// Rows and columns per layer. sga has more than one number for this (`kind_number`);
    /// what tells them apart was not read.
    Flat,
    /// Rows, columns and depth; no layers.
    Volume,
}

/// How a texture is sampled per texel, by sga's number: zero for one sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SampleMode(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureFacts {
    pub kind: TextureKind,
    pub kind_number: u8,
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layer_count: u32,
    pub mip_count: u32,
    pub sample_mode: SampleMode,
    /// The format has a stencil plane beside the first one.
    pub has_stencil_plane: bool,
}

impl TextureFacts {
    pub fn plane_count(&self) -> u32 {
        if self.has_stencil_plane { 2 } else { 1 }
    }

    /// The parts sga keeps one state for: every mip of every layer, the planes together.
    pub fn part_count_per_plane(&self) -> u32 {
        self.mip_count * self.layer_count
    }
}

/// What `texture` says of itself.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes.
pub unsafe fn read_texture(places: &TexturePlaces, texture: ResourceObject) -> TextureFacts {
    // SAFETY: the description inside the caller's live texture.
    unsafe { read_description(places, texture.0 + places.description) }
}

/// What a description of a texture says, wherever the game keeps it: inside a texture, or
/// where it makes textures from.
///
/// # Safety
/// `description` must be a live description of a texture whose layout `places` describes.
pub unsafe fn read_description(places: &TexturePlaces, description: usize) -> TextureFacts {
    // SAFETY: fields of the caller's live description.
    let (width, height, depth_or_layer_count, kind_number, format, sample_mode, mip_count) = unsafe {
        (
            read_at::<u16>(description, places.width_in_description),
            read_at::<u16>(description, places.height_in_description),
            read_at::<u16>(description, places.depth_or_layer_count_in_description),
            read_at::<u8>(description, places.kind_in_description),
            read_at::<u8>(description, places.format_in_description),
            read_at::<u8>(description, places.sample_mode_in_description),
            read_at::<u8>(description, places.mip_count_in_description),
        )
    };
    let kind = if kind_number == places.kind_of_a_volume {
        TextureKind::Volume
    } else if kind_number == KIND_OF_A_SINGLE_ROW {
        TextureKind::SingleRow
    } else {
        TextureKind::Flat
    };
    let format = Format(format);
    let (depth, layer_count) = match kind {
        TextureKind::Volume => (u32::from(depth_or_layer_count), 1),
        TextureKind::SingleRow | TextureKind::Flat => (1, u32::from(depth_or_layer_count)),
    };
    TextureFacts {
        kind,
        kind_number,
        format,
        width: u32::from(width),
        // The game does not read the height of a single row; it counts one.
        height: if kind == TextureKind::SingleRow { 1 } else { u32::from(height) },
        depth,
        layer_count,
        mip_count: u32::from(mip_count),
        sample_mode: SampleMode(sample_mode),
        has_stencil_plane: places.formats_with_stencil.contains(&format),
    }
}

/// Where the image keeps how many samples a sample mode means. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleCountPlaces {
    /// Where in the image the table starts: per mode after the first, the power of two of
    /// its sample count.
    powers_in_image: usize,
    last_index_of_powers: u8,
}

impl SampleCountPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            powers_in_image: fields.place("sample_count_powers")?,
            last_index_of_powers: fields.number("sample_count_powers_last_index")?,
        })
    }
}

/// The samples per texel `mode` means, as the game works it out where it describes a texture:
/// one for mode zero and for a mode its table does not hold.
///
/// # Safety
/// `image_base` must be where the running game's image is mapped, and `places` read from it.
pub unsafe fn sample_count(places: &SampleCountPlaces, image_base: usize, mode: SampleMode) -> u32 {
    let Some(index) = mode.0.checked_sub(1).filter(|index| *index <= places.last_index_of_powers) else {
        return 1;
    };
    // SAFETY: an entry of a table in the mapped image's data, inside the length the game's
    // own code keeps to.
    let power = unsafe { read_at::<u32>(image_base + places.powers_in_image, usize::from(index) * size_of::<u32>()) };
    1u32.checked_shl(power).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::*;

    const DESCRIPTION: usize = 8;
    const VOLUME: u8 = 5;
    const DEPTH_WITH_STENCIL: u8 = 0x33;
    const TEXTURE_BYTE_COUNT: usize = 32;
    const TEXTURE_FIELDS: &[(&str, i64)] = &[
        ("texture_description", DESCRIPTION as i64),
        ("texture_description_width", 2),
        ("texture_description_height", 4),
        ("texture_description_depth_or_layer_count", 6),
        ("texture_description_kind", 0),
        ("texture_description_format", 1),
        ("texture_description_sample_mode", 8),
        ("texture_description_mip_count", 9),
        ("texture_kind_of_a_volume", VOLUME as i64),
        ("format_with_stencil_first", DEPTH_WITH_STENCIL as i64),
        ("format_with_stencil_second", 0x44),
    ];

    /// A texture as `TEXTURE_FIELDS` lays one out.
    fn texture(kind: u8, format: u8, sizes: [u16; 3], mip_count: u8) -> Object {
        Object::new(TEXTURE_BYTE_COUNT)
            .put(DESCRIPTION, kind)
            .put(DESCRIPTION + 1, format)
            .put(DESCRIPTION + 2, sizes[0])
            .put(DESCRIPTION + 4, sizes[1])
            .put(DESCRIPTION + 6, sizes[2])
            .put(DESCRIPTION + 9, mip_count)
    }

    fn texture_places() -> TexturePlaces {
        TexturePlaces::from_fields(value_of(TEXTURE_FIELDS)).unwrap()
    }

    fn read(texture: &Object) -> TextureFacts {
        // SAFETY: the object lives here and is as long as the places need.
        unsafe { read_texture(&texture_places(), ResourceObject(texture.address())) }
    }

    #[test]
    fn a_flat_texture_counts_its_third_size_as_layers() {
        let facts = read(&texture(1, 0x1c, [1344, 840, 6], 11).put(DESCRIPTION + 8, 2u8));
        assert_eq!(facts.kind, TextureKind::Flat);
        assert_eq!((facts.width, facts.height, facts.depth, facts.layer_count), (1344, 840, 1, 6));
        assert_eq!(
            (facts.format, facts.mip_count, facts.sample_mode),
            (Format(0x1c), 11, SampleMode(2))
        );
        assert_eq!((facts.plane_count(), facts.part_count_per_plane()), (1, 66));
    }

    #[test]
    fn a_volume_counts_its_third_size_as_depth() {
        let facts = read(&texture(VOLUME, 0x0a, [64, 32, 16], 3));
        assert_eq!(facts.kind, TextureKind::Volume);
        assert_eq!((facts.depth, facts.layer_count, facts.part_count_per_plane()), (16, 1, 3));
    }

    #[test]
    fn a_single_row_has_a_height_of_one_whatever_its_object_holds() {
        let facts = read(&texture(0, 0x0a, [256, 77, 2], 1));
        assert_eq!(facts.kind, TextureKind::SingleRow);
        assert_eq!((facts.width, facts.height, facts.layer_count), (256, 1, 2));
    }

    #[test]
    fn only_the_two_formats_with_stencil_have_a_second_plane() {
        assert_eq!(read(&texture(1, DEPTH_WITH_STENCIL, [8, 8, 1], 1)).plane_count(), 2);
        assert_eq!(read(&texture(1, 0x44, [8, 8, 1], 1)).plane_count(), 2);
        assert_eq!(read(&texture(1, 0x45, [8, 8, 1], 1)).plane_count(), 1);
    }

    #[test]
    fn a_sample_mode_means_the_power_of_two_the_image_holds_for_it() {
        // An image whose table of powers starts at its ninth byte: for modes 1, 2 and 3.
        let image = Object::new(24).put(8, 1u32).put(12, 2u32).put(16, 4u32);
        let fields: &[(&str, i64)] = &[("sample_count_powers", 8), ("sample_count_powers_last_index", 2)];
        let places = SampleCountPlaces::from_fields(value_of(fields)).unwrap();
        // SAFETY: the table lives here and holds the three entries the places allow.
        let count = |mode| unsafe { sample_count(&places, image.address(), SampleMode(mode)) };
        assert_eq!([count(0), count(1), count(2), count(3)], [1, 2, 4, 16]);
        // Past the table the game counts one sample.
        assert_eq!(count(4), 1);
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let places = TexturePlaces::from_fields(value_of_without(TEXTURE_FIELDS, "texture_description_format"));
        let field = "texture_description_format";
        assert_eq!(places, Err(PlacesError::FieldNotKnown { field }));
    }
}
