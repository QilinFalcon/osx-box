//! The textures a texture shares its memory with, as sga keeps them: a texture names a list
//! of the others, and before one of them is used the game hands the memory over from the
//! rest.
//!
//! Read in the code of the one build (the function that builds a barrier); nothing compared
//! in the running game: where one bit of a byte of the texture is clear, the texture holds the
//! address of a node (a plain address, no tag in it); a word of the node carries a tag in its
//! low bits; a node of the tag of sharers keeps how many they are. The function takes any
//! other tag there for a mistake of the game's. With the bit set the function does not look
//! at the place of the node, and what stands there then is not known; neither is the bit's
//! meaning.
use super::places::{Fields, PlacesError, read_at};
use crate::pass::bound::ResourceObject;

/// Where a texture keeps its list of sharers and the node its count. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharersPlaces {
    not_asked_byte_in_texture: usize,
    not_asked_bit: u8,
    node_in_texture: usize,
    tag_word_in_node: usize,
    tag_bits: u64,
    tag_of_sharers: u64,
    count_in_node: usize,
}

impl SharersPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            not_asked_byte_in_texture: fields.place("texture_sharers_not_asked_byte")?,
            not_asked_bit: fields.number("texture_sharers_not_asked_bit")?,
            node_in_texture: fields.place("texture_sharers_node")?,
            tag_word_in_node: fields.place("texture_sharers_node_tag_word")?,
            tag_bits: fields.number("texture_sharers_node_tag_bits")?,
            tag_of_sharers: fields.number("texture_sharers_node_tag")?,
            count_in_node: fields.place("texture_sharers_count")?,
        })
    }
}

/// What a texture says of the textures it shares memory with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sharers {
    None,
    /// The texture has the bit at which the game does not look for a node: nothing read.
    NotAskedByTheGame,
    Count(u32),
    /// The node has another tag than the one of sharers: not read further.
    NodeOfAnotherTag(u8),
}

/// The sharers `texture` names.
///
/// # Safety
/// `texture` must be a live texture of sga whose layout `places` describes; the node it names,
/// if any, is the game's and alive as long as the texture (it is read once, two words).
pub unsafe fn read_sharers(places: &SharersPlaces, texture: ResourceObject) -> Sharers {
    // SAFETY: a byte of the caller's live texture.
    if unsafe { read_at::<u8>(texture.0, places.not_asked_byte_in_texture) } & places.not_asked_bit != 0 {
        return Sharers::NotAskedByTheGame;
    }
    // SAFETY: a word of the caller's live texture.
    let node = unsafe { read_at::<usize>(texture.0, places.node_in_texture) };
    if node == 0 {
        return Sharers::None;
    }
    // SAFETY: the node the live texture names, which lives as long as it.
    let tag = unsafe { read_at::<u64>(node, places.tag_word_in_node) } & places.tag_bits;
    if tag != places.tag_of_sharers {
        return Sharers::NodeOfAnotherTag(tag as u8);
    }
    // SAFETY: as above.
    match unsafe { read_at::<u32>(node, places.count_in_node) } {
        0 => Sharers::None,
        count => Sharers::Count(count),
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::*;

    const FIELDS: &[(&str, i64)] = &[
        ("texture_sharers_not_asked_byte", 4),
        ("texture_sharers_not_asked_bit", 4),
        ("texture_sharers_node_tag_word", 0),
        ("texture_sharers_node", 8),
        ("texture_sharers_node_tag_bits", 7),
        ("texture_sharers_node_tag", 2),
        ("texture_sharers_count", 12),
    ];

    fn sharers_of(node: Option<&Object>) -> Sharers {
        let places = SharersPlaces::from_fields(value_of(FIELDS)).unwrap();
        let texture = Object::new(16).put(8, node.map_or(0, Object::address));
        // SAFETY: the objects live here and are as long as the places need.
        unsafe { read_sharers(&places, ResourceObject(texture.address())) }
    }

    #[test]
    fn the_count_is_read_from_a_node_of_the_tag_of_sharers_only() {
        assert_eq!(sharers_of(None), Sharers::None);
        let three = Object::new(16).put(0, 0x7000_0002u64).put(12, 3u32);
        assert_eq!(sharers_of(Some(&three)), Sharers::Count(3));
        let empty = Object::new(16).put(0, 2u64);
        assert_eq!(sharers_of(Some(&empty)), Sharers::None);
        let other = Object::new(16).put(0, 0x7000_0005u64).put(12, 3u32);
        assert_eq!(sharers_of(Some(&other)), Sharers::NodeOfAnotherTag(5));
    }

    #[test]
    fn nothing_is_read_of_a_texture_with_the_bit_the_game_does_not_ask_at() {
        let places = SharersPlaces::from_fields(value_of(FIELDS)).unwrap();
        let texture = Object::new(16).put(4, 0x14u8).put(8, 0x1234usize);
        // SAFETY: the texture lives here; the word that is no node must not be followed.
        assert_eq!(
            unsafe { read_sharers(&places, ResourceObject(texture.address())) },
            Sharers::NotAskedByTheGame
        );
    }
}
