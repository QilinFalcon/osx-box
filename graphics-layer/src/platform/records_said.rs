//! What the game says of a record of a heap of views when it has the device make one, read
//! from the words of the call: what the record shows (`RecordSaid`, which the layer's heap of
//! views makes its entry from) and the four words a program finds that reads the record as
//! numbers, as the console's record has them.
//!
//! The four words: for a view of a buffer the address of its first byte (48 bits, in the
//! first word and the low half of the second) and its count, of bytes for a raw view and of
//! elements for any other; for a ray structure its address; for a view of a texture the
//! width and the height less one (the two highest bits of the second word and the third
//! word), and in the fourth the first and the last level shown and the kind of texture.
//! Anything else has four zeros.
use super::resource_description::{Dimension, ResourceDescription};
use super::resource_memory::element_of;
use super::resource_object::SaidOfAResource;
use crate::translation::view_entries::{ElementsSaid, FormatSaid, RecordSaid};
use graphics_layer_metal::view_heap::{KindOfNumbers, TextureShape, WORDS_READ_AS_NUMBERS};

pub type ReadAsNumbers = [u32; WORDS_READ_AS_NUMBERS];

/// The words of a view's description: 40 bytes. One of memory at an address has six more
/// words, of which the first two are the address.
pub const VIEW_WORD_COUNT: usize = 10;
pub const VIEW_AT_AN_ADDRESS_WORD_COUNT: usize = 16;

/// The dimension of a view of a buffer, of a read and of a written view alike.
const OF_A_BUFFER: u32 = 1;
/// The dimension of a view of a ray structure: words 4 and 5 are the structure's address.
const OF_A_RAY_STRUCTURE: u32 = 11;
/// The dimensions of a view that are a texture's: one row of texels to layers of cubes.
const OF_TEXTURES: std::ops::RangeInclusive<u32> = 2..=10;
/// The flag of a view of a buffer, in word 8: read as words whatever the format.
const RAW: u32 = 1;

fn numbers_of(format: u32) -> KindOfNumbers {
    match format {
        // 22 and 120: the stencil plane of the two depth formats with one.
        3 | 7 | 12 | 17 | 22 | 25 | 30 | 36 | 42 | 50 | 57 | 62 | 120 => KindOfNumbers::WholeWithoutSign,
        4 | 8 | 14 | 18 | 32 | 38 | 43 | 52 | 59 | 64 => KindOfNumbers::WholeWithSign,
        _ => KindOfNumbers::Fractions,
    }
}

/// The shape a program reads through a view of `dimension`: a row of texels as a flat
/// texture, since the game leaves views of the one where its programs read the other.
fn shape_of(dimension: u32) -> TextureShape {
    match dimension {
        3 | 5 => TextureShape::FlatLayers,
        6 => TextureShape::FlatOfSamples,
        7 => TextureShape::FlatLayersOfSamples,
        8 => TextureShape::Volume,
        9 => TextureShape::Cube,
        10 => TextureShape::CubeLayers,
        _ => TextureShape::Flat,
    }
}

/// The shape of a texture seen through no description of a view: the resource's own.
fn shape_of_the_resource(resource: &ResourceDescription) -> TextureShape {
    let (layers, samples) = (resource.depth_or_layer_count() > 1, resource.sample_count() > 1);
    match (resource.dimension(), layers, samples) {
        (Some(Dimension::Volume), _, _) => TextureShape::Volume,
        (_, false, false) => TextureShape::Flat,
        (_, true, false) => TextureShape::FlatLayers,
        (_, false, true) => TextureShape::FlatOfSamples,
        (_, true, true) => TextureShape::FlatLayersOfSamples,
    }
}

/// The elements of a view of a buffer: a read view has them from word 4 on, a written one
/// from word 2; the flags are word 8 in both.
fn elements_of(view: &[u32; VIEW_WORD_COUNT], written: bool) -> ElementsSaid {
    let elements = &view[if written { 2 } else { 4 }..];
    let (structure_byte_count, raw, format) = (elements[3], view[8] & RAW != 0, view[0]);
    let texel = element_of(format).filter(|_| structure_byte_count == 0 && !raw);
    ElementsSaid {
        first: u64::from(elements[0]) | u64::from(elements[1]) << 32,
        count: elements[2],
        structure_byte_count,
        raw,
        format: texel.map(|element| FormatSaid {
            number: format,
            texel_byte_count: element.byte_count,
            numbers: numbers_of(format),
        }),
    }
}

/// The bytes of one element; nothing for a view of a format the layer knows no element of.
fn element_byte_count(elements: &ElementsSaid) -> Option<u64> {
    match (elements.structure_byte_count, elements.raw, elements.format) {
        (0, true, _) => Some(4),
        (0, false, format) => format.map(|format| u64::from(format.texel_byte_count)),
        (structure, _, _) => Some(u64::from(structure)),
    }
}

/// The words of a view of a buffer whose memory begins at `memory`.
fn numbers_of_a_buffer(memory: u64, elements: &ElementsSaid) -> ReadAsNumbers {
    let Some(element) = element_byte_count(elements) else {
        return [0; WORDS_READ_AS_NUMBERS];
    };
    let address = memory + elements.first * element;
    let count = if elements.raw {
        u64::from(elements.count) * element
    } else {
        u64::from(elements.count)
    };
    [
        address as u32,
        (address >> 32) as u32 & 0xFFFF,
        u32::try_from(count).unwrap_or(0),
        0,
    ]
}

fn numbers_of_a_ray_structure(address: u64) -> ReadAsNumbers {
    [address as u32, (address >> 32) as u32 & 0xFFFF, 0, 0]
}

/// The words of a view of a texture of `resource`, through `view` or, without one, whole.
fn numbers_of_a_texture(resource: &ResourceDescription, view: Option<&[u32; VIEW_WORD_COUNT]>, written: bool) -> ReadAsNumbers {
    let levels = resource.level_count();
    // The console's kinds: 8 a row, 9 flat, 10 a volume, 11 a cube, 12 rows in layers, 13
    // flat layers, 14 flat of samples, 15 flat layers of samples.
    let (kind, first_level, level_count) = match view {
        Some(view) => {
            let kind = [0, 0, 8, 12, 9, 13, 14, 15, 10, 11, 11].get(view[1] as usize).copied().unwrap_or(0);
            match (written, view[1]) {
                (_, 6 | 7) => (kind, 0, 1),
                // A written view shows one level, its third word; a read view's first
                // level and count are words 4 and 5, all levels from the first for a count of -1.
                (true, _) => (kind, view[2], 1),
                (false, _) => (
                    kind,
                    view[4],
                    if view[5] == u32::MAX {
                        levels.saturating_sub(view[4])
                    } else {
                        view[5]
                    },
                ),
            }
        }
        None => {
            let (layers, samples) = (resource.depth_or_layer_count() > 1, resource.sample_count() > 1);
            let kind = match resource.dimension() {
                Some(Dimension::Line) => 8 + 4 * u32::from(layers),
                Some(Dimension::Flat) if samples => 14 + u32::from(layers),
                Some(Dimension::Flat) => 9 + 4 * u32::from(layers),
                _ => 10,
            };
            (kind, 0, if written { 1 } else { levels })
        }
    };
    let (width, height) = (resource.width().saturating_sub(1) as u32, resource.height().saturating_sub(1));
    let last_level = first_level + level_count.max(1) - 1;
    /// The components in their own order.
    const NO_REORDERING: u32 = 0xFAC;
    [
        0,
        (width & 3) << 30,
        (width >> 2 & 0x3FFF) | (height & 0xFFFF) << 14,
        NO_REORDERING | (first_level & 0xF) << 12 | (last_level & 0xF) << 16 | kind << 28,
    ]
}

/// A record of constants; without a description it shows none.
pub fn of_constants(description: Option<[u32; 4]>) -> (RecordSaid, ReadAsNumbers) {
    let (address, byte_count) = description.map_or((0, 0), |words| (u64::from(words[0]) | u64::from(words[1]) << 32, words[2]));
    (RecordSaid::Constants { address, byte_count }, [0; WORDS_READ_AS_NUMBERS])
}

/// A view on a resource, or on none: of a buffer where the view's dimension is a buffer's,
/// or without a description where the resource is one; else of a texture.
pub fn of_a_view(resource: Option<&SaidOfAResource>, view: Option<&[u32; VIEW_WORD_COUNT]>, written: bool) -> (RecordSaid, ReadAsNumbers) {
    let nothing = [0; WORDS_READ_AS_NUMBERS];
    let is_a_buffer = |resource: &SaidOfAResource| resource.description.dimension() == Some(Dimension::Buffer);
    let Some(view) = view else {
        return match resource {
            None => (RecordSaid::SomethingElse, nothing),
            Some(resource) if is_a_buffer(resource) => (RecordSaid::BufferOfAResource { written }, nothing),
            Some(resource) => {
                let description = &resource.description;
                let said = RecordSaid::Texture {
                    written,
                    shape: shape_of_the_resource(description),
                    numbers: numbers_of(description.format()),
                };
                (said, numbers_of_a_texture(description, None, written))
            }
        };
    };
    let (format, dimension) = (view[0], view[1]);
    match (resource, dimension) {
        (None, OF_A_BUFFER) => (
            RecordSaid::NothingOfABuffer {
                elements: elements_of(view, written),
            },
            nothing,
        ),
        (Some(resource), OF_A_BUFFER) if is_a_buffer(resource) => {
            let elements = elements_of(view, written);
            let said = RecordSaid::BufferOfMemory {
                address: resource.address,
                memory_byte_count: resource.description.width(),
                elements,
                written,
            };
            (said, numbers_of_a_buffer(resource.address, &elements))
        }
        (Some(_), OF_A_BUFFER) => (RecordSaid::BufferOfAResource { written }, nothing),
        (_, OF_A_RAY_STRUCTURE) => {
            let address = u64::from(view[4]) | u64::from(view[5]) << 32;
            (RecordSaid::RayStructure { address }, numbers_of_a_ray_structure(address))
        }
        (_, dimension) if !OF_TEXTURES.contains(&dimension) => (RecordSaid::SomethingElse, nothing),
        (None, _) => (
            RecordSaid::NothingOfATexture {
                shape: shape_of(dimension),
                numbers: numbers_of(format),
            },
            nothing,
        ),
        (Some(resource), _) if is_a_buffer(resource) => (RecordSaid::SomethingElse, nothing),
        (Some(resource), _) => {
            // A view without a format of its own has the resource's.
            let format = if format == 0 { resource.description.format() } else { format };
            let said = RecordSaid::Texture {
                written,
                shape: shape_of(dimension),
                numbers: numbers_of(format),
            };
            (said, numbers_of_a_texture(&resource.description, Some(view), written))
        }
    }
}

/// A view of memory the game placed itself: the description of what lies there, then the
/// view's, which ends with the memory's address.
pub fn of_a_view_at_an_address(
    resource: &ResourceDescription,
    view: &[u32; VIEW_AT_AN_ADDRESS_WORD_COUNT],
    written: bool,
) -> (RecordSaid, ReadAsNumbers) {
    let nothing = [0; WORDS_READ_AS_NUMBERS];
    let address = u64::from(view[10]) | u64::from(view[11]) << 32;
    let words: &[u32; VIEW_WORD_COUNT] = view[..VIEW_WORD_COUNT].try_into().expect("ten of sixteen words");
    let (format, dimension) = (if words[0] == 0 { resource.format() } else { words[0] }, words[1]);
    match (resource.dimension() == Some(Dimension::Buffer), dimension == OF_A_BUFFER) {
        (true, true) => {
            let elements = elements_of(words, written);
            let said = RecordSaid::BufferOfMemory {
                address,
                memory_byte_count: resource.width(),
                elements,
                written,
            };
            (said, numbers_of_a_buffer(address, &elements))
        }
        (true, false) => (RecordSaid::SomethingElse, nothing),
        (false, _) if !OF_TEXTURES.contains(&dimension) => (RecordSaid::SomethingElse, nothing),
        (false, _) => {
            let (shape, numbers) = (shape_of(dimension), numbers_of(format));
            let said = if address == 0 {
                RecordSaid::NothingOfATexture { shape, numbers }
            } else {
                RecordSaid::Texture { written, shape, numbers }
            };
            (said, numbers_of_a_texture(resource, Some(words), written))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::resource_description::tests::described;
    use super::*;

    #[test]
    fn a_view_of_the_stencil_plane_is_of_whole_numbers_and_one_of_the_depth_plane_of_fractions() {
        for of_the_stencil in [22, 120] {
            assert_eq!(numbers_of(of_the_stencil), KindOfNumbers::WholeWithoutSign);
        }
        for of_the_depth in [21, 119] {
            assert_eq!(numbers_of(of_the_depth), KindOfNumbers::Fractions);
        }
    }

    fn resource(description: ResourceDescription, address: u64) -> SaidOfAResource {
        SaidOfAResource { description, address }
    }

    /// A read view of a buffer: elements from `first`, `count` of them.
    fn read_view_of_a_buffer(format: u32, first: u64, count: u32, structure: u32, flags: u32) -> [u32; VIEW_WORD_COUNT] {
        [
            format,
            OF_A_BUFFER,
            0,
            0,
            first as u32,
            (first >> 32) as u32,
            count,
            structure,
            flags,
            0,
        ]
    }

    #[test]
    fn constants_are_said_by_address_and_size_and_none_without_a_description() {
        assert_eq!(
            of_constants(Some([0x1000, 0x2, 256, 0])).0,
            RecordSaid::Constants {
                address: 0x2_0000_1000,
                byte_count: 256
            }
        );
        assert_eq!(of_constants(None).0, RecordSaid::Constants { address: 0, byte_count: 0 });
    }

    #[test]
    fn a_view_of_a_buffer_names_its_first_byte_and_its_count() {
        let buffer = resource(described(1, 0x1000, 1, 1, 1, 0, 1, 0), 0x12_3456_0000);
        let (said, numbers) = of_a_view(Some(&buffer), Some(&read_view_of_a_buffer(0, 3, 10, 24, 0)), false);
        let elements = ElementsSaid {
            first: 3,
            count: 10,
            structure_byte_count: 24,
            raw: false,
            format: None,
        };
        assert_eq!(
            said,
            RecordSaid::BufferOfMemory {
                address: 0x12_3456_0000,
                memory_byte_count: 0x1000,
                elements,
                written: false
            }
        );
        assert_eq!(numbers, [0x3456_0000 + 72, 0x12, 10, 0]);
        // A raw view counts in bytes.
        let (_, numbers) = of_a_view(Some(&buffer), Some(&read_view_of_a_buffer(39, 2, 10, 0, RAW)), false);
        assert_eq!(numbers, [0x3456_0008, 0x12, 40, 0]);
        // A view of a format has the format's texel; a written one has its elements two words earlier.
        let written = [42, OF_A_BUFFER, 4, 0, 6, 0, 0, 0, 0, 0];
        let (said, numbers) = of_a_view(Some(&buffer), Some(&written), true);
        let format = FormatSaid {
            number: 42,
            texel_byte_count: 4,
            numbers: KindOfNumbers::WholeWithoutSign,
        };
        let elements = ElementsSaid {
            first: 4,
            count: 6,
            structure_byte_count: 0,
            raw: false,
            format: Some(format),
        };
        assert_eq!(
            said,
            RecordSaid::BufferOfMemory {
                address: 0x12_3456_0000,
                memory_byte_count: 0x1000,
                elements,
                written: true
            }
        );
        assert_eq!(numbers, [0x3456_0010, 0x12, 6, 0]);
    }

    #[test]
    fn a_view_on_nothing_or_without_a_description_is_said_as_what_it_is() {
        let view = read_view_of_a_buffer(0, 0, 4, 16, 0);
        assert!(matches!(of_a_view(None, Some(&view), false).0, RecordSaid::NothingOfABuffer { .. }));
        assert_eq!(of_a_view(None, None, false).0, RecordSaid::SomethingElse);
        let buffer = resource(described(1, 64, 1, 1, 1, 0, 1, 0), 0x1000);
        assert_eq!(
            of_a_view(Some(&buffer), None, true).0,
            RecordSaid::BufferOfAResource { written: true }
        );
        let layers = resource(described(3, 64, 64, 6, 1, 30, 0, 0), 0x1000);
        let whole = RecordSaid::Texture {
            written: false,
            shape: TextureShape::FlatLayers,
            numbers: KindOfNumbers::WholeWithoutSign,
        };
        assert_eq!(of_a_view(Some(&layers), None, false).0, whole);
        let cube = [0, 9, 0, 0, 0, 0, u32::MAX, 0, 0, 0];
        assert_eq!(
            of_a_view(None, Some(&cube), false).0,
            RecordSaid::NothingOfATexture {
                shape: TextureShape::Cube,
                numbers: KindOfNumbers::Fractions
            }
        );
        let structure = [0, OF_A_RAY_STRUCTURE, 0, 0, 0x8000, 0x1, 0, 0, 0, 0];
        assert_eq!(
            of_a_view(None, Some(&structure), false),
            (RecordSaid::RayStructure { address: 0x1_0000_8000 }, [0x8000, 1, 0, 0])
        );
    }

    #[test]
    fn a_view_of_a_texture_names_its_extent_its_levels_and_its_kind() {
        let texture = resource(described(3, 1024, 512, 1, 0, 28, 0, 0), 0x1000);
        // Flat, levels 2 to the last (11 levels in all).
        let view = [0, 4, 0, 0, 2, u32::MAX, 0, 0, 0, 0];
        let (said, numbers) = of_a_view(Some(&texture), Some(&view), false);
        assert_eq!(
            said,
            RecordSaid::Texture {
                written: false,
                shape: TextureShape::Flat,
                numbers: KindOfNumbers::Fractions
            }
        );
        assert_eq!(numbers, [0, 3 << 30, 255 | 511 << 14, 0xFAC | 2 << 12 | 10 << 16 | 9 << 28]);
        // Written: the one level of its third word.
        let written = [0, 4, 3, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            of_a_view(Some(&texture), Some(&written), true).1[3],
            0xFAC | 3 << 12 | 3 << 16 | 9 << 28
        );
        // Whole, without a description.
        assert_eq!(of_a_view(Some(&texture), None, false).1[3], 0xFAC | 10 << 16 | 9 << 28);
    }

    #[test]
    fn a_view_of_memory_at_an_address_is_a_buffers_or_a_textures_by_what_lies_there() {
        let mut view = [0u32; VIEW_AT_AN_ADDRESS_WORD_COUNT];
        view[..VIEW_WORD_COUNT].copy_from_slice(&read_view_of_a_buffer(0, 1, 8, 16, 0));
        (view[10], view[11]) = (0x4000, 0x3);
        let (said, numbers) = of_a_view_at_an_address(&described(1, 0x800, 1, 1, 1, 0, 1, 0), &view, false);
        assert!(matches!(
            said,
            RecordSaid::BufferOfMemory {
                address: 0x3_0000_4000,
                memory_byte_count: 0x800,
                ..
            }
        ));
        assert_eq!(numbers, [0x4010, 3, 8, 0]);
        let texture = described(3, 64, 64, 1, 1, 30, 0, 0);
        assert_eq!(of_a_view_at_an_address(&texture, &view, false).0, RecordSaid::SomethingElse);
        (view[0], view[1], view[4], view[5]) = (0, 4, 0, 1);
        let shown = RecordSaid::Texture {
            written: false,
            shape: TextureShape::Flat,
            numbers: KindOfNumbers::WholeWithoutSign,
        };
        assert_eq!(of_a_view_at_an_address(&texture, &view, false).0, shown);
        (view[10], view[11]) = (0, 0);
        let nothing = RecordSaid::NothingOfATexture {
            shape: TextureShape::Flat,
            numbers: KindOfNumbers::WholeWithoutSign,
        };
        assert_eq!(of_a_view_at_an_address(&texture, &view, false).0, nothing);
    }
}
