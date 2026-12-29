//! What the game's two functions that write the view of a streamed texture are called with,
//! read as those functions read it at their entry.
//!
//! Read in the code of the one build; nothing compared in the running game:
//!
//! - the function that writes a view again takes the view, and from it the texture; the first
//!   level it is to show is a number, of which one value asks for the last level the texture
//!   has;
//! - the function before it takes the texture and asks whether its count of bytes is zero.
//!   Where it is, the texture has no memory and the view's record becomes the ready record
//!   for "nothing"; the rewrite is not reached.
use super::places::{Fields, PlacesError, read_at};
use super::texture::{TexturePlaces, read_texture};
use crate::pass::bound::{ResourceObject, ViewObject};

/// Where the two functions find what they ask. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamedViewPlaces {
    byte_count_in_texture: usize,
    texture_in_view: usize,
    level_meaning_the_last: u32,
    order_of_the_texture: u32,
    view_in_texture: usize,
    record_in_view: usize,
    element_size_word_in_texture: usize,
    element_size_bits: u16,
}

impl StreamedViewPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            byte_count_in_texture: fields.place("streamed_texture_byte_count")?,
            texture_in_view: fields.place("streamed_view_texture")?,
            level_meaning_the_last: fields.bits32("streamed_view_level_meaning_the_last")?,
            order_of_the_texture: fields.bits32("streamed_view_order_of_the_texture")?,
            view_in_texture: fields.place("streamed_texture_view")?,
            record_in_view: fields.place("streamed_view_record")?,
            element_size_word_in_texture: fields.place("buffer_element_size_word")?,
            element_size_bits: fields.bits16("buffer_element_size_bits")?,
        })
    }
}

/// The bytes the game counts for the memory of `texture`; 0 where it counts none. A texture
/// keeps them as every resource of sga does, as a count of elements and the size of one (read
/// in the function that makes textures, which writes a size as that many elements of 1024
/// bytes). TAKEN, NOT READ: that an element size of 0 means the count is in bytes.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes.
pub unsafe fn byte_count_of_the_memory(places: &StreamedViewPlaces, texture: ResourceObject) -> u64 {
    // SAFETY: two words inside the caller's live texture.
    let (count, size_word) = unsafe {
        (
            read_at::<u32>(texture.0, places.byte_count_in_texture),
            read_at::<u16>(texture.0, places.element_size_word_in_texture),
        )
    };
    u64::from(count) * u64::from((size_word & places.element_size_bits).max(1))
}

/// Whether `view` is the view `texture` keeps for itself.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes.
pub unsafe fn is_the_view_of(places: &StreamedViewPlaces, texture: ResourceObject, view: usize) -> bool {
    // SAFETY: a word inside the caller's live texture.
    view != 0 && unsafe { read_at::<usize>(texture.0, places.view_in_texture) } == view
}

/// The address of the record the view of `texture` is written into, the same for the view's
/// life (the function before the rewrite hands it on as the place to write); nothing where
/// the texture keeps no view.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes; the view it
/// keeps, if any, is live with it.
pub unsafe fn record_of_the_view(places: &StreamedViewPlaces, texture: ResourceObject) -> Option<u64> {
    // SAFETY: a word inside the caller's live texture, and one inside the view it keeps.
    unsafe {
        let view = read_at::<usize>(texture.0, places.view_in_texture);
        (view != 0).then(|| read_at::<u64>(view, places.record_in_view))
    }
}

/// Whether `order_asked`, the word of a view's writing that names the order of the
/// components, leaves them as the texture has them.
pub fn is_the_order_of_the_texture(places: &StreamedViewPlaces, order_asked: u32) -> bool {
    order_asked == places.order_of_the_texture
}

/// Whether the game will write "nothing" for the view of `texture`: it has no memory.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes.
pub unsafe fn has_no_memory(places: &StreamedViewPlaces, texture: ResourceObject) -> bool {
    // SAFETY: a word inside the caller's live texture.
    unsafe { read_at::<u32>(texture.0, places.byte_count_in_texture) == 0 }
}

/// The texture `view` is on and the first level a rewrite called with `level_asked` gives it.
///
/// # Safety
/// `view` must be a live view of a live texture of sga, in the layouts the places describe.
pub unsafe fn rewrite_asked(
    places: &StreamedViewPlaces,
    texture_places: &TexturePlaces,
    view: ViewObject,
    level_asked: u32,
) -> (ResourceObject, u32) {
    // SAFETY: the caller's live view names its live texture.
    let (texture, level_count) = unsafe {
        let texture = ResourceObject(read_at::<usize>(view.0, places.texture_in_view));
        (texture, read_texture(texture_places, texture).mip_count)
    };
    let first_level = match level_asked {
        asked if asked == places.level_meaning_the_last => level_count.saturating_sub(1),
        asked => asked,
    };
    (texture, first_level)
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::*;

    const FIELDS: &[(&str, i64)] = &[
        ("streamed_texture_byte_count", 0x8),
        ("buffer_element_size_word", 0xc),
        ("buffer_element_size_bits", 0xfff),
        ("streamed_view_texture", 0x8),
        ("streamed_view_level_meaning_the_last", 0xf),
        ("streamed_view_order_of_the_texture", 2),
        ("streamed_texture_view", 0x28),
        ("streamed_view_record", 0x18),
    ];
    const TEXTURE_FIELDS: &[(&str, i64)] = &[
        ("texture_description", 0x38),
        ("texture_description_width", 0),
        ("texture_description_height", 2),
        ("texture_description_depth_or_layer_count", 4),
        ("texture_description_kind", 6),
        ("texture_description_format", 7),
        ("texture_description_sample_mode", 8),
        ("texture_description_mip_count", 10),
        ("texture_kind_of_a_volume", 5),
        ("format_with_stencil_first", 0x33),
        ("format_with_stencil_second", 0x44),
    ];
    const MIP_COUNT: usize = 0x38 + 10;

    #[test]
    fn the_record_is_found_through_the_view_the_texture_keeps() {
        let places = StreamedViewPlaces::from_fields(value_of(FIELDS)).unwrap();
        let view = Object::new(0x20).put(0x18, 0x7700u64);
        let with_a_view = Object::new(0x48).put(0x28, view.address());
        let without = Object::new(0x48);
        // SAFETY: the objects live here and are as long as the places need.
        unsafe {
            assert_eq!(record_of_the_view(&places, ResourceObject(with_a_view.address())), Some(0x7700));
            assert_eq!(record_of_the_view(&places, ResourceObject(without.address())), None);
        }
    }

    #[test]
    fn a_texture_without_bytes_has_no_memory() {
        let places = StreamedViewPlaces::from_fields(value_of(FIELDS)).unwrap();
        let empty = Object::new(0x48);
        let filled = Object::new(0x48).put(0x8, 0x4000u32);
        // SAFETY: both objects live here and are as long as the places need.
        unsafe {
            assert!(has_no_memory(&places, ResourceObject(empty.address())));
            assert!(!has_no_memory(&places, ResourceObject(filled.address())));
        }
    }

    #[test]
    fn the_bytes_of_the_memory_are_elements_of_a_size_and_the_view_is_the_textures_own() {
        let places = StreamedViewPlaces::from_fields(value_of(FIELDS)).unwrap();
        let in_bytes = Object::new(0x48).put(0x8, 0x4000u32);
        let in_elements = Object::new(0x48).put(0x8, 0x40u32).put(0xc, 0x7400u16).put(0x28, 0x9900usize);
        // SAFETY: both objects live here and are as long as the places need.
        unsafe {
            assert_eq!(byte_count_of_the_memory(&places, ResourceObject(in_bytes.address())), 0x4000);
            assert_eq!(
                byte_count_of_the_memory(&places, ResourceObject(in_elements.address())),
                0x40 * 0x400
            );
            assert!(is_the_view_of(&places, ResourceObject(in_elements.address()), 0x9900));
            assert!(!is_the_view_of(&places, ResourceObject(in_elements.address()), 0x9908));
            assert!(!is_the_view_of(&places, ResourceObject(in_bytes.address()), 0));
        }
    }

    #[test]
    fn one_number_is_the_order_of_the_texture() {
        let places = StreamedViewPlaces::from_fields(value_of(FIELDS)).unwrap();
        assert!(is_the_order_of_the_texture(&places, 2));
        assert!(!is_the_order_of_the_texture(&places, 0));
    }

    #[test]
    fn a_rewrite_names_the_texture_of_the_view_and_the_last_level_by_its_number() {
        let places = StreamedViewPlaces::from_fields(value_of(FIELDS)).unwrap();
        let texture_places = TexturePlaces::from_fields(value_of(TEXTURE_FIELDS)).unwrap();
        let texture = Object::new(0x48).put(MIP_COUNT, 11u8);
        let view = Object::new(0x20).put(0x8, texture.address());
        // SAFETY: the view and its texture live here.
        let asked = |level| unsafe { rewrite_asked(&places, &texture_places, ViewObject(view.address()), level) };
        assert_eq!(asked(3), (ResourceObject(texture.address()), 3));
        assert_eq!(asked(0xf), (ResourceObject(texture.address()), 10));
    }
}
