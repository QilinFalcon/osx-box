//! The planes a frame of a video was decoded into, as the game's player of videos keeps them:
//! read from the player where the game's function that flushes those planes from the CPU's
//! cache reads it.
//!
//! Read in the code of the one build; nothing of it ran. The decoder writes each frame into
//! the memory of textures (one set of planes after another, in turn); the game opens and ends
//! its lock of them once, before the first frame. After each frame it calls one function that
//! does nothing but flush the planes of the set decoded into: where the decoder has planes
//! of its own, or the player is in another state than the one frames are decoded in, the
//! function leaves at once, and so does this.
use super::places::{Fields, PlacesError, read_at};
use crate::pass::bound::ResourceObject;

/// WRITTEN DOWN, NOT DERIVED: a set has five planes, and the player keeps the textures of
/// all sets in one row, a set after another. The function multiplies the set's number by
/// five with an instruction that has no operand to read. Listed in the README.
pub const PLANES_OF_A_SET: usize = 5;

/// Where a player keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoPlanesPlaces {
    planes_not_in_textures: usize,
    state: usize,
    state_of_playing: u8,
    set_decoded_into: usize,
    textures: usize,
}

impl VideoPlanesPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            planes_not_in_textures: fields.place("video_player_planes_not_in_textures")?,
            state: fields.place("video_player_state")?,
            state_of_playing: fields.number("video_player_state_of_playing")?,
            set_decoded_into: fields.place("video_player_set_decoded_into")?,
            textures: fields.place("video_player_textures")?,
        })
    }
}

/// The textures of the planes `player` had a frame decoded into last: nothing where the
/// game's function flushes nothing, and none for a plane the video has not.
///
/// # Safety
/// `player` must be the player the game passes to its function that flushes the planes,
/// alive, with the row of its textures.
pub unsafe fn textures_decoded_into(places: &VideoPlanesPlaces, player: usize) -> [Option<ResourceObject>; PLANES_OF_A_SET] {
    let mut planes = [None; PLANES_OF_A_SET];
    // SAFETY: bytes and words of the caller's live player; the row holds every set's textures.
    unsafe {
        let in_textures = read_at::<u8>(player, places.planes_not_in_textures) == 0;
        let playing = read_at::<u8>(player, places.state) == places.state_of_playing;
        let Ok(set) = usize::try_from(read_at::<i32>(player, places.set_decoded_into)) else {
            return planes;
        };
        let row = read_at::<usize>(player, places.textures);
        if !in_textures || !playing || row == 0 {
            return planes;
        }
        for (plane, texture) in planes.iter_mut().enumerate() {
            let address = read_at::<usize>(row, (set * PLANES_OF_A_SET + plane) * size_of::<usize>());
            *texture = (address != 0).then_some(ResourceObject(address));
        }
    }
    planes
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::*;

    const FIELDS: &[(&str, i64)] = &[
        ("video_player_planes_not_in_textures", 0x18),
        ("video_player_state", 0x1c),
        ("video_player_state_of_playing", 9),
        ("video_player_set_decoded_into", 0x8),
        ("video_player_textures", 0x10),
    ];

    fn player(row: &Object, set: i32, state: u8, not_in_textures: u8) -> Object {
        Object::new(0x20)
            .put(0x8, set)
            .put(0x10, row.address())
            .put(0x18, not_in_textures)
            .put(0x1c, state)
    }

    /// Two sets: the second has a first, a second and a fourth plane.
    fn row() -> Object {
        Object::new(2 * PLANES_OF_A_SET * 8)
            .put(0, 0x100usize)
            .put(5 * 8, 0x500usize)
            .put(6 * 8, 0x600usize)
            .put(8 * 8, 0x800usize)
    }

    #[test]
    fn the_planes_are_those_of_the_set_decoded_into_and_a_plane_the_video_has_not_is_none() {
        let places = VideoPlanesPlaces::from_fields(value_of(FIELDS)).unwrap();
        let row = row();
        let playing = player(&row, 1, 9, 0);
        // SAFETY: the player and its row live in this test.
        let planes = unsafe { textures_decoded_into(&places, playing.address()) };
        let texture = |address| Some(ResourceObject(address));
        assert_eq!(planes, [texture(0x500), texture(0x600), None, texture(0x800), None]);
    }

    #[test]
    fn nothing_where_the_games_function_flushes_nothing() {
        let places = VideoPlanesPlaces::from_fields(value_of(FIELDS)).unwrap();
        let row = row();
        for quiet in [player(&row, 1, 8, 0), player(&row, 1, 9, 1), player(&row, -1, 9, 0)] {
            // SAFETY: as above.
            assert_eq!(unsafe { textures_decoded_into(&places, quiet.address()) }, [None; PLANES_OF_A_SET]);
        }
    }
}
