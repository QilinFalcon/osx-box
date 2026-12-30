//! What a copy of sga asks: read from the two records the game hands its copy function, into
//! a value in sga's terms.
//!
//! Who makes copies (the names are those of `crate::sga`):
//!
//! - `copy` (context, record of the target, record of the source): a short entry that turns
//!   the context into its list block and goes on to
//! - `copy_body` (list block, record of the target, record of the source): every copy of
//!   buffers and textures, of both kinds of context.
//! - the method `copy_resource` (target resource, source resource): on a graphics context it
//!   fills two records that say "everything" (`AskedCopy::of_whole_resources`) and calls
//!   `copy`; on an async context the method returns at once and copies nothing.
//! - `ray_build` copies eight bytes per structure itself, without `copy`
//!   (`super::ray_tracing`).
//!
//! `copy_body` asks no state of sga: the game puts both resources into their copy states
//! before it calls, with the state methods. It opens a list when the context has none and
//! sends the barriers gathered so far.
//!
//! How `copy_body` reads what is asked (read in its code in the one build there is):
//!
//! - Whether a side is a texture is told by the resource (`ResourceKind`), not by the record.
//! - Memory to a texture: rows of `row_byte_count` bytes, one per row of the target's box in
//!   every slice of it, to the box's near corner in the target's part.
//! - Memory to a buffer: `byte_count` bytes to the target's first byte.
//! - Buffer to buffer: the source's span to the target's first byte; a span of
//!   `WhatBothSidesHaveLeft` ends where the shorter of the two buffers ends. A side that is a
//!   part of a larger buffer starts where that part starts.
//! - Texture to texture of one format: when at least one side says every part, and the two
//!   are not one resource, the whole source goes to the whole target, whatever the other
//!   side's part and the boxes say. Otherwise one part goes to one part ("every part" then
//!   counts as part 0), the source's box (an empty box is the whole part) to the left and top
//!   of the target's box, at depth 0.
//! - Textures of different formats, or a side that is plain memory for the CPU
//!   (`texture_memory::TextureMemory::PlainForTheCpu`): one copy per mip, layer and plane of
//!   the source's part or parts, same box rule.
//!
//! WRITTEN DOWN, NOT DERIVED: that a box is six 32-bit numbers in the order left, top, front,
//! right, bottom, back; that a part is 32 bits, a first byte and a byte count 64 bits, and the
//! bytes of a row 32 bits (operand sizes); that a side of memory keeps its address where a
//! resource would stand, its byte count where a first byte would and the bytes of a row where a
//! byte count would (the game's function reads the same places for both).
use super::places::{Fields, PlacesError, read_at};
use super::resource::{ResourceKind, ResourcePlaces, read_resource};
use crate::pass::bound::ResourceObject;

/// Where a record of one side of a copy keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyPlaces {
    kind: usize,
    /// The kind of a side that is bytes in the CPU's memory; any other kind is a resource.
    kind_of_memory: u32,
    resource: usize,
    first_byte: usize,
    byte_count: usize,
    texels: usize,
    part: usize,
    every_part: u32,
    every_byte: u64,
}

impl CopyPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            kind: fields.place("copy_side_kind")?,
            kind_of_memory: fields.number("copy_side_kind_of_memory")?,
            resource: fields.place("copy_side_resource")?,
            first_byte: fields.place("copy_side_first_byte")?,
            byte_count: fields.place("copy_side_byte_count")?,
            texels: fields.place("copy_side_texels")?,
            part: fields.place("copy_side_part")?,
            every_part: fields.bits32("copy_side_every_part")?,
            every_byte: fields.bits64("copy_side_every_byte")?,
        })
    }
}

/// A box of texels: from the near corner up to, not including, the far one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TexelBox {
    pub left: u32,
    pub top: u32,
    pub front: u32,
    pub right: u32,
    pub bottom: u32,
    pub back: u32,
}

impl TexelBox {
    /// The game takes a source box whose corners are one point as "the whole part".
    pub fn is_one_point(&self) -> bool {
        self.left == self.right && self.top == self.bottom && self.front == self.back
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CopiedPart {
    Every,
    /// One part by sga's number (`super::parts::Part::from_number`).
    Numbered(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureSide {
    pub texture: ResourceObject,
    pub part: CopiedPart,
    pub texels: TexelBox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpanLength {
    Bytes(u64),
    /// As far as the shorter of the two buffers goes on.
    WhatBothSidesHaveLeft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BufferSide {
    pub buffer: ResourceObject,
    /// Counted from the start of this buffer, also when it is a part of a larger one.
    pub first_byte: u64,
    /// Asked on the source's side; the game does not read a target's.
    pub length: SpanLength,
}

/// Bytes in the CPU's memory, which the game's function moves to where the GPU reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemorySource {
    pub address: usize,
    /// Read for a copy to a buffer.
    pub byte_count: u64,
    /// Read for a copy to a texture: the bytes of one row of texels.
    pub row_byte_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CopySource {
    Memory(MemorySource),
    Buffer(BufferSide),
    Texture(TextureSide),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CopyTarget {
    Buffer(BufferSide),
    Texture(TextureSide),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AskedCopy {
    pub target: CopyTarget,
    pub source: CopySource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyNotRead {
    /// A record names no resource.
    NoResource,
}

/// A side that is a resource, as its record holds it.
#[derive(Clone, Copy)]
struct ResourceSide {
    resource: ResourceObject,
    kind: ResourceKind,
    first_byte: u64,
    length: SpanLength,
    part: CopiedPart,
    texels: TexelBox,
}

impl ResourceSide {
    /// A whole resource, as the method `copy_resource` fills a record.
    fn whole(resource: ResourceObject, kind: ResourceKind) -> Self {
        Self {
            resource,
            kind,
            first_byte: 0,
            length: SpanLength::WhatBothSidesHaveLeft,
            part: CopiedPart::Every,
            texels: TexelBox::default(),
        }
    }

    fn buffer(&self) -> BufferSide {
        BufferSide {
            buffer: self.resource,
            first_byte: self.first_byte,
            length: self.length,
        }
    }

    fn texture(&self) -> TextureSide {
        TextureSide {
            texture: self.resource,
            part: self.part,
            texels: self.texels,
        }
    }

    fn as_target(&self) -> CopyTarget {
        match self.kind {
            ResourceKind::Buffer => CopyTarget::Buffer(self.buffer()),
            ResourceKind::Texture => CopyTarget::Texture(self.texture()),
        }
    }

    fn as_source(&self) -> CopySource {
        match self.kind {
            ResourceKind::Buffer => CopySource::Buffer(self.buffer()),
            ResourceKind::Texture => CopySource::Texture(self.texture()),
        }
    }
}

/// The forms a copy can be asked in, by what the game's function does for each (see the head of
/// this file). Whether two textures have one format is not asked here: the resources say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CopyForm {
    MemoryToBuffer,
    MemoryToTexture,
    /// A span of the source of so many bytes.
    BufferToBufferBytes,
    /// As far as the shorter of the two buffers goes on.
    BufferToBufferWhatBothHaveLeft,
    BufferToTexture,
    TextureToBuffer,
    /// A side says every part, and the two are not one resource.
    TextureToTextureEveryPart,
    /// One part to one part, the whole part of the source.
    TextureToTextureOneWholePart,
    /// One part to one part, a box of the source.
    TextureToTextureABoxOfOnePart,
}

impl CopyForm {
    pub const ALL: [CopyForm; 9] = [
        CopyForm::MemoryToBuffer,
        CopyForm::MemoryToTexture,
        CopyForm::BufferToBufferBytes,
        CopyForm::BufferToBufferWhatBothHaveLeft,
        CopyForm::BufferToTexture,
        CopyForm::TextureToBuffer,
        CopyForm::TextureToTextureEveryPart,
        CopyForm::TextureToTextureOneWholePart,
        CopyForm::TextureToTextureABoxOfOnePart,
    ];

    pub fn name(self) -> &'static str {
        match self {
            CopyForm::MemoryToBuffer => "memory of the CPU to a buffer",
            CopyForm::MemoryToTexture => "memory of the CPU to a texture",
            CopyForm::BufferToBufferBytes => "buffer to buffer, a span of bytes",
            CopyForm::BufferToBufferWhatBothHaveLeft => "buffer to buffer, as far as both go on",
            CopyForm::BufferToTexture => "buffer to texture",
            CopyForm::TextureToBuffer => "texture to buffer",
            CopyForm::TextureToTextureEveryPart => "texture to texture, every part",
            CopyForm::TextureToTextureOneWholePart => "texture to texture, one whole part",
            CopyForm::TextureToTextureABoxOfOnePart => "texture to texture, a box of one part",
        }
    }
}

impl AskedCopy {
    pub fn form(&self) -> CopyForm {
        match (self.target, self.source) {
            (CopyTarget::Buffer(_), CopySource::Memory(_)) => CopyForm::MemoryToBuffer,
            (CopyTarget::Texture(_), CopySource::Memory(_)) => CopyForm::MemoryToTexture,
            (CopyTarget::Buffer(_), CopySource::Buffer(source)) => match source.length {
                SpanLength::Bytes(_) => CopyForm::BufferToBufferBytes,
                SpanLength::WhatBothSidesHaveLeft => CopyForm::BufferToBufferWhatBothHaveLeft,
            },
            (CopyTarget::Texture(_), CopySource::Buffer(_)) => CopyForm::BufferToTexture,
            (CopyTarget::Buffer(_), CopySource::Texture(_)) => CopyForm::TextureToBuffer,
            (CopyTarget::Texture(target), CopySource::Texture(source)) => {
                let names_every_part = target.part == CopiedPart::Every || source.part == CopiedPart::Every;
                if names_every_part && target.texture != source.texture {
                    CopyForm::TextureToTextureEveryPart
                } else if source.texels.is_one_point() {
                    CopyForm::TextureToTextureOneWholePart
                } else {
                    CopyForm::TextureToTextureABoxOfOnePart
                }
            }
        }
    }

    /// What the method `copy_resource` asks on a graphics context.
    pub fn of_whole_resources(target: (ResourceObject, ResourceKind), source: (ResourceObject, ResourceKind)) -> AskedCopy {
        AskedCopy {
            target: ResourceSide::whole(target.0, target.1).as_target(),
            source: ResourceSide::whole(source.0, source.1).as_source(),
        }
    }
}

/// # Safety
/// `record` must be a live record of a side of a copy that names a resource, and that resource
/// live, both of the layouts the places describe.
unsafe fn read_resource_side(places: &CopyPlaces, resources: &ResourcePlaces, record: usize) -> Result<ResourceSide, CopyNotRead> {
    // SAFETY: fields of the caller's live record.
    let (resource, first_byte, byte_count, corners, part) = unsafe {
        (
            read_at::<usize>(record, places.resource),
            read_at::<u64>(record, places.first_byte),
            read_at::<u64>(record, places.byte_count),
            read_at::<[u32; 6]>(record, places.texels),
            read_at::<u32>(record, places.part),
        )
    };
    if resource == 0 {
        return Err(CopyNotRead::NoResource);
    }
    let resource = ResourceObject(resource);
    let [left, top, front, right, bottom, back] = corners;
    Ok(ResourceSide {
        resource,
        // SAFETY: the record's resource is live, by the caller's word.
        kind: unsafe { read_resource(resources, resource) }.kind,
        first_byte,
        length: if byte_count == places.every_byte {
            SpanLength::WhatBothSidesHaveLeft
        } else {
            SpanLength::Bytes(byte_count)
        },
        part: if part == places.every_part {
            CopiedPart::Every
        } else {
            CopiedPart::Numbered(part)
        },
        texels: TexelBox {
            left,
            top,
            front,
            right,
            bottom,
            back,
        },
    })
}

/// What the game asks of `copy` or `copy_body` with these two records.
///
/// # Safety
/// Both must be live records of the sides of a copy as the game hands them to its copy
/// function, of the layout `places` describes, and the resources they name live resources of
/// the layout `resources` describes.
pub unsafe fn read_copy(
    places: &CopyPlaces,
    resources: &ResourcePlaces,
    target_record: usize,
    source_record: usize,
) -> Result<AskedCopy, CopyNotRead> {
    // SAFETY: the caller's records and their resources.
    unsafe {
        let target = read_resource_side(places, resources, target_record)?.as_target();
        let source = if read_at::<u32>(source_record, places.kind) == places.kind_of_memory {
            CopySource::Memory(MemorySource {
                address: read_at(source_record, places.resource),
                byte_count: read_at(source_record, places.first_byte),
                row_byte_count: read_at(source_record, places.byte_count),
            })
        } else {
            read_resource_side(places, resources, source_record)?.as_source()
        };
        Ok(AskedCopy { target, source })
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::super::resource::tests::{KIND_WORD, TEXTURE_KIND, resource_places};
    use super::*;

    const MEMORY: u32 = 7;
    const EVERY_PART: u32 = 0xffff_fffe;
    const COPY_FIELDS: &[(&str, i64)] = &[
        ("copy_side_kind", 4),
        ("copy_side_kind_of_memory", MEMORY as i64),
        ("copy_side_resource", 8),
        ("copy_side_first_byte", 24),
        ("copy_side_byte_count", 16),
        ("copy_side_texels", 36),
        ("copy_side_part", 32),
        ("copy_side_every_part", EVERY_PART as i32 as i64),
        ("copy_side_every_byte", -1),
    ];
    const BOX: TexelBox = TexelBox {
        left: 1,
        top: 2,
        front: 3,
        right: 11,
        bottom: 12,
        back: 13,
    };

    fn places() -> CopyPlaces {
        CopyPlaces::from_fields(value_of(COPY_FIELDS)).unwrap()
    }

    fn resource(kind_word: u16) -> Object {
        Object::new(24).put(KIND_WORD, kind_word)
    }

    fn side(resource: &Object, first_byte: u64, byte_count: u64, part: u32, texels: TexelBox) -> Object {
        let corners = [texels.left, texels.top, texels.front, texels.right, texels.bottom, texels.back];
        Object::new(60)
            .put(8, resource.address())
            .put(24, first_byte)
            .put(16, byte_count)
            .put(32, part)
            .put(36, corners)
    }

    fn read(target: &Object, source: &Object) -> Result<AskedCopy, CopyNotRead> {
        // SAFETY: records and resources live in the test.
        unsafe { read_copy(&places(), &resource_places(), target.address(), source.address()) }
    }

    #[test]
    fn a_span_of_a_buffer_goes_to_a_place_in_another() {
        let (to, from) = (resource(0), resource(0));
        let asked = read(
            &side(&to, 64, 0, 0, TexelBox::default()),
            &side(&from, 128, 4096, 0, TexelBox::default()),
        )
        .unwrap();
        let CopySource::Buffer(source) = asked.source else {
            panic!("a buffer");
        };
        assert_eq!(source.buffer, ResourceObject(from.address()));
        assert_eq!((source.first_byte, source.length), (128, SpanLength::Bytes(4096)));
        let CopyTarget::Buffer(target) = asked.target else {
            panic!("a buffer");
        };
        assert_eq!((target.buffer, target.first_byte), (ResourceObject(to.address()), 64));
    }

    #[test]
    fn the_mark_for_every_byte_means_what_both_sides_have_left() {
        let (to, from) = (resource(0), resource(0));
        let asked = read(
            &side(&to, 0, 0, 0, TexelBox::default()),
            &side(&from, 8, u64::MAX, 0, TexelBox::default()),
        )
        .unwrap();
        let CopySource::Buffer(source) = asked.source else {
            panic!("a buffer");
        };
        assert_eq!(source.length, SpanLength::WhatBothSidesHaveLeft);
    }

    #[test]
    fn a_box_of_one_part_of_a_texture_goes_to_a_part_of_another() {
        let (to, from) = (resource(TEXTURE_KIND), resource(TEXTURE_KIND));
        let asked = read(&side(&to, 0, 0, EVERY_PART, TexelBox::default()), &side(&from, 0, 0, 5, BOX)).unwrap();
        let source = TextureSide {
            texture: ResourceObject(from.address()),
            part: CopiedPart::Numbered(5),
            texels: BOX,
        };
        assert_eq!(asked.source, CopySource::Texture(source));
        let CopyTarget::Texture(target) = asked.target else {
            panic!("a texture");
        };
        assert_eq!(target.part, CopiedPart::Every);
        assert!(target.texels.is_one_point() && !BOX.is_one_point());
    }

    #[test]
    fn memory_of_the_cpu_is_a_source_with_its_bytes_and_rows() {
        let to = resource(TEXTURE_KIND);
        let source = Object::new(60)
            .put(4, MEMORY)
            .put(8, 0x7000_1000usize)
            .put(24, 512u64)
            .put(16, 64u64);
        let asked = read(&side(&to, 0, 0, 2, BOX), &source).unwrap();
        let memory = MemorySource {
            address: 0x7000_1000,
            byte_count: 512,
            row_byte_count: 64,
        };
        assert_eq!(asked.source, CopySource::Memory(memory));
    }

    #[test]
    fn a_record_without_a_resource_is_not_read_as_a_copy() {
        let from = resource(0);
        let empty = Object::new(60);
        assert_eq!(read(&empty, &side(&from, 0, 0, 0, BOX)), Err(CopyNotRead::NoResource));
        assert_eq!(read(&side(&from, 0, 0, 0, BOX), &empty), Err(CopyNotRead::NoResource));
    }

    #[test]
    fn a_whole_resource_copy_says_everything_on_both_sides() {
        let (to, from) = (ResourceObject(0x1000), ResourceObject(0x2000));
        let textures = AskedCopy::of_whole_resources((to, ResourceKind::Texture), (from, ResourceKind::Texture));
        let whole = |texture| TextureSide {
            texture,
            part: CopiedPart::Every,
            texels: TexelBox::default(),
        };
        assert_eq!(textures.target, CopyTarget::Texture(whole(to)));
        assert_eq!(textures.source, CopySource::Texture(whole(from)));
        let buffers = AskedCopy::of_whole_resources((to, ResourceKind::Buffer), (from, ResourceKind::Buffer));
        let all = BufferSide {
            buffer: from,
            first_byte: 0,
            length: SpanLength::WhatBothSidesHaveLeft,
        };
        assert_eq!(buffers.source, CopySource::Buffer(all));
    }

    #[test]
    fn a_copy_has_the_form_the_games_function_takes_it_in() {
        let (first, second) = (ResourceObject(0x1000), ResourceObject(0x2000));
        let whole = AskedCopy::of_whole_resources((first, ResourceKind::Texture), (second, ResourceKind::Texture));
        assert_eq!(whole.form(), CopyForm::TextureToTextureEveryPart);
        let (CopyTarget::Texture(target), CopySource::Texture(source)) = (whole.target, whole.source) else {
            panic!("two textures were asked");
        };
        // Every part of one resource onto itself is taken as part 0.
        let onto_itself = AskedCopy {
            target: CopyTarget::Texture(TextureSide { texture: second, ..target }),
            source: CopySource::Texture(source),
        };
        assert_eq!(onto_itself.form(), CopyForm::TextureToTextureOneWholePart);
        let a_box = TexelBox {
            right: 4,
            bottom: 4,
            back: 1,
            ..TexelBox::default()
        };
        let numbered = |part| AskedCopy {
            target: CopyTarget::Texture(TextureSide {
                part: CopiedPart::Numbered(part),
                ..target
            }),
            source: CopySource::Texture(TextureSide {
                part: CopiedPart::Numbered(part),
                texels: a_box,
                ..source
            }),
        };
        assert_eq!(numbered(2).form(), CopyForm::TextureToTextureABoxOfOnePart);
        let buffers = AskedCopy::of_whole_resources((first, ResourceKind::Buffer), (second, ResourceKind::Buffer));
        assert_eq!(buffers.form(), CopyForm::BufferToBufferWhatBothHaveLeft);
        let mixed = AskedCopy::of_whole_resources((first, ResourceKind::Buffer), (second, ResourceKind::Texture));
        assert_eq!(mixed.form(), CopyForm::TextureToBuffer);
        assert_eq!(
            CopyForm::ALL
                .map(CopyForm::name)
                .iter()
                .collect::<graphics_layer_metal::fast_hash::Set<_>>()
                .len(),
            CopyForm::ALL.len()
        );
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let field = "copy_side_part";
        let places = CopyPlaces::from_fields(value_of_without(COPY_FIELDS, field));
        assert_eq!(places, Err(PlacesError::FieldNotKnown { field }));
    }
}
