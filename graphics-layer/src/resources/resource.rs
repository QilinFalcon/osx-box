//! What a texture and a buffer of sga have in common: the game keeps both behind one kind of
//! object and tells them apart by bits of one word.
use super::places::{Fields, PlacesError, read_at};
use crate::pass::bound::ResourceObject;
use std::num::NonZeroU16;

/// Where a resource keeps what both kinds have. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourcePlaces {
    kind_word: usize,
    kind_bits: u16,
    /// What the kind bits are for a texture; anything else is a buffer.
    kind_bits_of_a_texture: u16,
    usage: usize,
    tracking_number: usize,
    memory: usize,
    object_of_the_host: usize,
}

impl ResourcePlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            kind_word: fields.place("resource_kind_word")?,
            kind_bits: fields.bits16("resource_kind_bits")?,
            kind_bits_of_a_texture: fields.bits16("resource_kind_bits_of_a_texture")?,
            usage: fields.place("resource_usage")?,
            tracking_number: fields.place("resource_tracking_number")?,
            memory: fields.place("resource_memory")?,
            object_of_the_host: fields.place("resource_object_of_the_host")?,
        })
    }
}

/// Where a resource says that it owns its memory. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryOwnerPlaces {
    word: usize,
    bit: u8,
}

impl MemoryOwnerPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            word: fields.place("resource_owns_its_memory_word")?,
            bit: fields.number("resource_owns_its_memory_bit")?,
        })
    }
}

/// Who took the memory a resource stands on, which decides who is seen to free it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhoseMemory {
    /// sga took it for the resource and frees it when the resource is given back.
    TakenBySga,
    /// The caller gave it. sga never frees it: when the resource is given back the memory is
    /// somebody else's, and what happens to it then is not known.
    GivenByTheCaller,
}

/// Whether sga took the memory of `resource` itself or was given it.
///
/// # Safety
/// `resource` must be a live texture or buffer of sga whose layout `places` describes.
pub unsafe fn read_whose_memory(places: &MemoryOwnerPlaces, resource: ResourceObject) -> WhoseMemory {
    // SAFETY: a field of the caller's live resource.
    let word = unsafe { read_at::<u8>(resource.0, places.word) };
    if word & places.bit != 0 {
        WhoseMemory::TakenBySga
    } else {
        WhoseMemory::GivenByTheCaller
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    Texture,
    Buffer,
}

/// The number sga keeps the states of a resource under. A resource without one is not tracked:
/// sga never asks a state of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackingNumber(pub NonZeroU16);

/// What the game said a resource is for when it made it, as sga's own word of bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Usage(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceFacts {
    pub kind: ResourceKind,
    pub usage: Usage,
    pub tracking_number: Option<TrackingNumber>,
    /// Where the memory of the resource is for the CPU; zero while it has none of its own.
    pub memory_address: usize,
    /// The object the host made for the resource and knows it by; zero while there is none
    /// (most buffers and streamed textures are only memory).
    pub object_of_the_host: usize,
}

/// What `resource` says of itself.
///
/// # Safety
/// `resource` must be a live texture or buffer of sga whose layout `places` describes.
pub unsafe fn read_resource(places: &ResourcePlaces, resource: ResourceObject) -> ResourceFacts {
    let object = resource.0;
    // SAFETY: fields of the caller's live resource.
    let (kind_word, usage, tracking_number, memory_address, object_of_the_host) = unsafe {
        (
            read_at::<u16>(object, places.kind_word),
            read_at::<u16>(object, places.usage),
            read_at::<u16>(object, places.tracking_number),
            read_at::<usize>(object, places.memory),
            read_at::<usize>(object, places.object_of_the_host),
        )
    };
    let is_texture = kind_word & places.kind_bits == places.kind_bits_of_a_texture;
    ResourceFacts {
        kind: if is_texture { ResourceKind::Texture } else { ResourceKind::Buffer },
        usage: Usage(usage),
        tracking_number: NonZeroU16::new(tracking_number).map(TrackingNumber),
        memory_address,
        object_of_the_host,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::*;

    pub const KIND_WORD: usize = 2;
    pub const TEXTURE_KIND: u16 = 0x180;
    pub const RESOURCE_FIELDS: &[(&str, i64)] = &[
        ("resource_kind_word", KIND_WORD as i64),
        ("resource_kind_bits", 0x380),
        ("resource_kind_bits_of_a_texture", TEXTURE_KIND as i64),
        ("resource_usage", 4),
        ("resource_tracking_number", 6),
        ("resource_memory", 8),
        ("resource_object_of_the_host", 16),
    ];

    pub fn resource_places() -> ResourcePlaces {
        ResourcePlaces::from_fields(value_of(RESOURCE_FIELDS)).unwrap()
    }

    #[test]
    fn a_texture_is_told_from_a_buffer_by_the_kind_bits_alone() {
        let texture = Object::new(24).put(KIND_WORD, TEXTURE_KIND | 0x7).put(4, 0x28u16).put(6, 9u16);
        let buffer = Object::new(24)
            .put(KIND_WORD, 0x200u16 | 0x7)
            .put(8, 0x7000usize)
            .put(16, 0x9000usize);
        // SAFETY: both objects live here and are as long as the places need.
        let (texture, buffer) = unsafe {
            (
                read_resource(&resource_places(), ResourceObject(texture.address())),
                read_resource(&resource_places(), ResourceObject(buffer.address())),
            )
        };
        assert_eq!(texture.kind, ResourceKind::Texture);
        assert_eq!(texture.usage, Usage(0x28));
        assert_eq!(texture.tracking_number, NonZeroU16::new(9).map(TrackingNumber));
        assert_eq!(buffer.kind, ResourceKind::Buffer);
        assert_eq!(buffer.tracking_number, None);
        assert_eq!((buffer.memory_address, buffer.object_of_the_host), (0x7000, 0x9000));
    }

    #[test]
    fn a_resource_owns_its_memory_by_one_bit() {
        let places = MemoryOwnerPlaces::from_fields(value_of(&[
            ("resource_owns_its_memory_word", 3),
            ("resource_owns_its_memory_bit", 4),
        ]))
        .unwrap();
        let owning = Object::new(8).put(3, 0x0du8);
        let given = Object::new(8).put(3, 0x09u8);
        // SAFETY: both objects live here and are as long as the places need.
        let (owning, given) = unsafe {
            (
                read_whose_memory(&places, ResourceObject(owning.address())),
                read_whose_memory(&places, ResourceObject(given.address())),
            )
        };
        assert_eq!((owning, given), (WhoseMemory::TakenBySga, WhoseMemory::GivenByTheCaller));
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let places = ResourcePlaces::from_fields(value_of_without(RESOURCE_FIELDS, "resource_usage"));
        assert_eq!(places, Err(PlacesError::FieldNotKnown { field: "resource_usage" }));
    }
}
