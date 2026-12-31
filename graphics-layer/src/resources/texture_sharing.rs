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

/// When in a frame the game uses a texture of its pool of targets: which pool, and the first and the last stage,
/// both counted in. The pool gives two textures the same memory only where these do not meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StagesInAPool {
    pub pool: u8,
    pub first: u32,
    pub last: u32,
}

/// Where a node of the tag of sharers keeps the stages and the pool. Read in the code of the one build: the
/// function that puts a texture into the pool (0x141DEFED0) writes the first stage at +8 and the last at +0xC of
/// the node it hangs on the texture, and the pool's layout (0x142473E20) reads them there; a node made for a
/// texture outside the pool (0x14146F230) has the stages 0 and 0xFFFFFFFF and the pool 0xFF.
const FIRST_STAGE_IN_NODE: usize = 8;
const LAST_STAGE_IN_NODE: usize = 12;
const POOL_IN_NODE: usize = 0x11;
const NO_POOL: u8 = 0xFF;
/// More nodes than a texture has: the walk ends there whatever the links say.
const MOST_NODES: usize = 16;

/// The stages of `texture` in the game's pool of targets, or `None` for a texture outside it. The nodes of a
/// texture are a chain, each word 0 the address of the next with a tag in the low bits; the game walks it to
/// the first node of the tag of sharers (as in 0x14131A270), and so does this.
///
/// # Safety
/// As `read_sharers`; every node of the chain is the game's and alive as long as the texture.
pub unsafe fn read_stages_in_a_pool(places: &SharersPlaces, texture: ResourceObject) -> Option<StagesInAPool> {
    // SAFETY: a byte of the caller's live texture.
    if unsafe { read_at::<u8>(texture.0, places.not_asked_byte_in_texture) } & places.not_asked_bit != 0 {
        // A texture that owns its memory: what stands at the place of the node is not known.
        return None;
    }
    // SAFETY: a word of the caller's live texture.
    let mut node = unsafe { read_at::<usize>(texture.0, places.node_in_texture) };
    for _ in 0..MOST_NODES {
        if node == 0 {
            return None;
        }
        // SAFETY: a node the live texture names, which lives as long as it.
        let word = unsafe { read_at::<u64>(node, places.tag_word_in_node) };
        if word & places.tag_bits == places.tag_of_sharers {
            // SAFETY: as above; a node of this tag is at least this long.
            let (first, last, pool) = unsafe {
                (read_at::<u32>(node, FIRST_STAGE_IN_NODE), read_at::<u32>(node, LAST_STAGE_IN_NODE), read_at::<u8>(node, POOL_IN_NODE))
            };
            return (pool != NO_POOL && first <= last).then_some(StagesInAPool { pool, first, last });
        }
        node = (word & !places.tag_bits) as usize;
    }
    None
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
    fn the_stages_are_read_from_the_first_node_of_the_tag_of_sharers_in_the_chain() {
        let places = SharersPlaces::from_fields(value_of(FIELDS)).unwrap();
        let pooled = Object::new(24).put(0, 2u64).put(8, 0x4fu32).put(12, 0x50u32).put(0x11, 0u8);
        let before = Object::new(24).put(0, pooled.address() as u64 | 1);
        let texture = Object::new(16).put(8, before.address());
        // SAFETY: the objects live here and are as long as the places need.
        let read = |texture: &Object| unsafe { read_stages_in_a_pool(&places, ResourceObject(texture.address())) };
        assert_eq!(read(&texture), Some(StagesInAPool { pool: 0, first: 0x4f, last: 0x50 }));
        let outside = Object::new(24).put(0, 2u64).put(8, 0u32).put(12, u32::MAX).put(0x11, 0xffu8);
        assert_eq!(read(&Object::new(16).put(8, outside.address())), None);
        assert_eq!(read(&Object::new(16)), None);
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
