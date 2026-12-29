//! The raster and the depth-stencil state a draw runs with, read from where the game keeps
//! its prepared states.
//!
//! Read in the game's code: the game prepares every state once and names it by a number. Its
//! image holds a store for each sort; a store has compact descriptions in line, one after the
//! other, which the game's function for a variant of a pipeline copies out by the number its
//! key holds. A context that was told no pipeline object holds the numbers of its next draw
//! itself (the parts its flush copies into the key). A pipeline object holds a key of its
//! own, and the game makes the object's pipeline from the numbers in that: for a draw with a
//! told object they are read from the object.
//!
//! Every place is witnessed by discovery. Held to here, since no operand spells it out, and
//! listed in the README: the order of the bytes inside the groups the game's code copies as
//! one (the four first bytes of a raster state, its two floats, and the two groups of a
//! depth-stencil state), and that the pointer the function for an object's pipeline takes
//! from the object is the key the function for a variant reads.
use super::draw_state::PlacesError;
use crate::pass::bound::{
    BoundDepthStencilState, BoundPreparedStates, BoundRasterState, BoundStateNumbers, BoundStencilFace, PipelineObject,
};

// WRITTEN DOWN, NOT DERIVED. The order inside the groups of bytes the game's code copies as
// one, read off where that code puts each byte in the description it writes for its list.
/// The first bytes of a raster state: fill, cull, winding, depth bias.
const FILL: usize = 0;
const CULL: usize = 1;
const WINDING: usize = 2;
const DEPTH_BIAS: usize = 3;
/// The two floats of a raster state: the clamp of the depth bias, then its slope scale.
const CLAMP_AMONG_THE_FLOATS: usize = 0;
const SLOPE_SCALE_AMONG_THE_FLOATS: usize = 4;
/// The depth test's byte is the first of a depth-stencil state.
const DEPTH_TEST: usize = 0;
/// The group of the depth compare: the compare, then whether the stencil test is on.
const COMPARE_IN_ITS_GROUP: usize = 0;
const STENCIL_TEST_IN_ITS_GROUP: usize = 1;
/// The group of the faces: the front one, then the back one, each of four bytes: what is done
/// when the stencil test fails, when the depth test fails, when both pass, and the compare.
const FACE_BYTE_COUNT: usize = 4;
/// A depth-stencil state is so many words of this size long.
const BYTE_COUNT_OF_A_COUNTED_WORD: usize = 8;

/// Where the compact descriptions of one store stand: the address of the first, and how long
/// each is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompactStates {
    first: usize,
    state_byte_count: usize,
}

impl CompactStates {
    fn state(&self, number: usize) -> usize {
        self.first + number * self.state_byte_count
    }
}

/// Where the game keeps its prepared states and the numbers of those a draw runs with. From
/// discovery; addresses are those of the image the game runs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedStatePlaces {
    raster: CompactStates,
    floats_in_raster_state: usize,
    depth_clip_in_raster_state: usize,
    depth_stencil: CompactStates,
    write_in_depth_stencil_state: usize,
    compare_group_in_depth_stencil_state: usize,
    read_mask_in_depth_stencil_state: usize,
    write_mask_in_depth_stencil_state: usize,
    faces_in_depth_stencil_state: usize,
    raster_number_in_context: usize,
    depth_stencil_number_in_context: usize,
    raster_number_in_object: usize,
    depth_stencil_number_in_object: usize,
    told_object_in_context: usize,
    last_object_in_context: usize,
    pipeline_in_object: usize,
}

/// The pipeline object the game's flush took the pipeline of a context's last draw from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectOfTheLastDraw {
    pub object: usize,
    /// The context was told the object; otherwise the flush looked it up by the key of the
    /// context's state.
    pub told: bool,
    /// The pipeline the object holds; nothing while it is being made.
    pub pipeline: Option<PipelineObject>,
}

impl PreparedStatePlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure. `image_base` is where the game's image is mapped.
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>, image_base: usize) -> Result<Self, PlacesError> {
        let place = |field: &'static str| -> Result<usize, PlacesError> {
            let value = value_of(field).ok_or(PlacesError::FieldNotKnown { field })?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        // A place the code names from the start of a store, as a place in a state.
        let in_state = |field: &'static str, first_of_the_store: &'static str| -> Result<usize, PlacesError> {
            let in_store = place(field)?;
            in_store
                .checked_sub(place(first_of_the_store)?)
                .ok_or(PlacesError::FieldOutOfRange {
                    field,
                    value: in_store as i64,
                })
        };
        let raster_shift = place("raster_state_shift")?;
        let raster_state_byte_count =
            u32::try_from(raster_shift)
                .ok()
                .and_then(|shift| 1usize.checked_shl(shift))
                .ok_or(PlacesError::FieldOutOfRange {
                    field: "raster_state_shift",
                    value: raster_shift as i64,
                })?;
        let key_in_object = place("pipeline_object_key")?;
        Ok(Self {
            raster: CompactStates {
                first: image_base + place("raster_states")? + place("raster_states_compact")?,
                state_byte_count: raster_state_byte_count,
            },
            floats_in_raster_state: in_state("raster_states_compact_floats", "raster_states_compact")?,
            depth_clip_in_raster_state: in_state("raster_states_compact_depth_clip", "raster_states_compact")?,
            depth_stencil: CompactStates {
                first: image_base + place("depth_stencil_states")? + place("depth_stencil_states_compact")?,
                state_byte_count: place("depth_stencil_state_multiple")? * BYTE_COUNT_OF_A_COUNTED_WORD,
            },
            write_in_depth_stencil_state: place("depth_stencil_state_write")?,
            compare_group_in_depth_stencil_state: place("depth_stencil_state_compare_and_stencil")?,
            read_mask_in_depth_stencil_state: place("depth_stencil_state_read_mask")?,
            write_mask_in_depth_stencil_state: place("depth_stencil_state_write_mask")?,
            faces_in_depth_stencil_state: place("depth_stencil_state_faces")?,
            raster_number_in_context: place("draw_key_raster_state")?,
            depth_stencil_number_in_context: place("draw_key_depth_state")?,
            raster_number_in_object: key_in_object + place("key_raster_state")?,
            depth_stencil_number_in_object: key_in_object + place("key_depth_stencil_state")?,
            told_object_in_context: place("draw_pipeline_object")?,
            last_object_in_context: place("draw_flush_last_pipeline_object")?,
            pipeline_in_object: place("pipeline_object_pipeline")?,
        })
    }
}

/// # Safety
/// `address` must be readable memory that holds a `Value`.
unsafe fn read<Value: Copy>(address: usize) -> Value {
    // SAFETY: passed on from the caller.
    unsafe { (address as *const Value).read_unaligned() }
}

/// The object the game's flush noted for the context's last draw; nothing before the first,
/// and nothing while the context is told another object than the one noted (the note is then
/// of an earlier draw, and only a pointer the game compares: the object may be gone).
///
/// # Safety
/// `context` must be a live graphics context of the game whose layout `places` describe, read
/// on the thread that records into it after a draw function of the game ran for it.
pub unsafe fn object_of_the_last_draw(places: &PreparedStatePlaces, context: usize) -> Option<ObjectOfTheLastDraw> {
    // SAFETY: places inside the caller's live context, and the object its flush noted, which
    // the game keeps alive while a context names it.
    unsafe {
        let object = read::<usize>(context + places.last_object_in_context);
        let told = read::<usize>(context + places.told_object_in_context);
        (object != 0 && (told == 0 || told == object)).then(|| {
            let pipeline = read::<usize>(object + places.pipeline_in_object);
            ObjectOfTheLastDraw {
                object,
                told: told != 0,
                pipeline: (pipeline != 0).then_some(PipelineObject(pipeline)),
            }
        })
    }
}

/// The numbers of the states the next draw of a context that was told no pipeline object
/// runs with.
///
/// # Safety
/// `context` must be a live graphics context of the game whose layout `places` describe.
pub unsafe fn state_numbers_of_a_context(places: &PreparedStatePlaces, context: usize) -> BoundStateNumbers {
    // SAFETY: places inside the caller's live context.
    unsafe {
        BoundStateNumbers {
            raster: read(context + places.raster_number_in_context),
            depth_stencil: read(context + places.depth_stencil_number_in_context),
        }
    }
}

/// The numbers of the states a pipeline object's pipeline was made with.
///
/// # Safety
/// `object` must be a live pipeline object of the game whose layout `places` describe.
pub unsafe fn state_numbers_of_an_object(places: &PreparedStatePlaces, object: usize) -> BoundStateNumbers {
    // SAFETY: places inside the caller's live object.
    unsafe {
        BoundStateNumbers {
            raster: read(object + places.raster_number_in_object),
            depth_stencil: read(object + places.depth_stencil_number_in_object),
        }
    }
}

/// The two prepared states the next draw of a context runs with: those of the pipeline
/// object it was told (`told_object`), or those it names itself when it was told none. Seen
/// live: a told object's numbers are often not the context's, and an object the game looks
/// up by the key has the context's.
///
/// # Safety
/// As `raster_state`; `context` must be a live graphics context of the game whose layout
/// `places` describe, and `told_object` nothing or the live pipeline object it holds.
pub unsafe fn prepared_states_of_a_draw(places: &PreparedStatePlaces, context: usize, told_object: Option<usize>) -> BoundPreparedStates {
    // SAFETY: passed on from the caller; the numbers are of a live context or object.
    unsafe {
        let numbers = match told_object {
            Some(object) => state_numbers_of_an_object(places, object),
            None => state_numbers_of_a_context(places, context),
        };
        BoundPreparedStates {
            raster: raster_state(places, numbers.raster),
            depth_stencil: depth_stencil_state(places, numbers.depth_stencil),
        }
    }
}

/// The raster state the game prepared under `number`.
///
/// # Safety
/// `places` must be read from the image the running game is mapped from, with its base, and
/// `number` must be one the game uses for a state.
pub unsafe fn raster_state(places: &PreparedStatePlaces, number: u8) -> BoundRasterState {
    let state = places.raster.state(usize::from(number));
    let floats = state + places.floats_in_raster_state;
    // SAFETY: bytes of the mapped image's data, inside the state of a number the game uses.
    unsafe {
        BoundRasterState {
            fill: read(state + FILL),
            cull: read(state + CULL),
            front_is_counter_clockwise: read(state + WINDING),
            depth_bias: read(state + DEPTH_BIAS),
            depth_bias_clamp: read(floats + CLAMP_AMONG_THE_FLOATS),
            depth_bias_slope_scale: read(floats + SLOPE_SCALE_AMONG_THE_FLOATS),
            depth_clip: read(state + places.depth_clip_in_raster_state),
        }
    }
}

/// The depth-stencil state the game prepared under `number`.
///
/// # Safety
/// As `raster_state`.
pub unsafe fn depth_stencil_state(places: &PreparedStatePlaces, number: u16) -> BoundDepthStencilState {
    let state = places.depth_stencil.state(usize::from(number));
    let compare_group = state + places.compare_group_in_depth_stencil_state;
    // SAFETY (all reads): bytes of the mapped image's data, inside the state of a number the
    // game uses.
    let face = |first: usize| unsafe {
        BoundStencilFace {
            when_the_stencil_test_fails: read(first),
            when_the_depth_test_fails: read(first + 1),
            when_both_pass: read(first + 2),
            compare: read(first + 3),
        }
    };
    let faces = state + places.faces_in_depth_stencil_state;
    unsafe {
        BoundDepthStencilState {
            depth_test: read(state + DEPTH_TEST),
            depth_write: read(state + places.write_in_depth_stencil_state),
            depth_compare: read(compare_group + COMPARE_IN_ITS_GROUP),
            stencil_test: read(compare_group + STENCIL_TEST_IN_ITS_GROUP),
            stencil_read_mask: read(state + places.read_mask_in_depth_stencil_state),
            stencil_write_mask: read(state + places.write_mask_in_depth_stencil_state),
            front: face(faces),
            back: face(faces + FACE_BYTE_COUNT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The made-up image: the raster store at its start, the depth-stencil store behind it.
    const DEPTH_STENCIL_STORE: usize = 0x200;
    const RASTER_COMPACT: usize = 0x6c;
    const DEPTH_STENCIL_COMPACT: usize = 0x3a;
    const KEY_IN_OBJECT: usize = 8;
    const TOLD_OBJECT_IN_CONTEXT: usize = 0x10;
    const LAST_OBJECT_IN_CONTEXT: usize = 0x18;
    const PIPELINE_IN_OBJECT: usize = 0x38;

    fn places(image: &[u8]) -> PreparedStatePlaces {
        let fields = [
            ("raster_states", 0),
            ("raster_state_shift", 4),
            ("raster_states_compact", RASTER_COMPACT),
            ("raster_states_compact_floats", RASTER_COMPACT + 4),
            ("raster_states_compact_depth_clip", RASTER_COMPACT + 12),
            ("depth_stencil_states", DEPTH_STENCIL_STORE),
            ("depth_stencil_state_multiple", 3),
            ("depth_stencil_states_compact", DEPTH_STENCIL_COMPACT),
            ("depth_stencil_state_write", 1),
            ("depth_stencil_state_compare_and_stencil", 2),
            ("depth_stencil_state_read_mask", 4),
            ("depth_stencil_state_write_mask", 5),
            ("depth_stencil_state_faces", 6),
            ("draw_key_raster_state", 0x2c),
            ("draw_key_depth_state", 0x2e),
            ("pipeline_object_key", KEY_IN_OBJECT),
            ("key_raster_state", 0x14),
            ("key_depth_stencil_state", 0x12),
            ("draw_pipeline_object", TOLD_OBJECT_IN_CONTEXT),
            ("draw_flush_last_pipeline_object", LAST_OBJECT_IN_CONTEXT),
            ("pipeline_object_pipeline", PIPELINE_IN_OBJECT),
        ];
        PreparedStatePlaces::from_fields(
            |name| fields.iter().find(|(field, _)| *field == name).map(|(_, value)| *value as i64),
            image.as_ptr() as usize,
        )
        .unwrap()
    }

    #[test]
    fn the_object_of_the_last_draw_is_the_one_the_flush_noted_with_the_pipeline_it_holds() {
        let image = vec![0u8; 0x400];
        let places = places(&image);
        let mut object = [0usize; 8];
        let mut context = [0usize; 8];
        // SAFETY (all three): the context and the object are this test's.
        let last = |context: &[usize; 8]| unsafe { object_of_the_last_draw(&places, context.as_ptr() as usize) };
        assert_eq!(last(&context), None);
        context[LAST_OBJECT_IN_CONTEXT / 8] = object.as_ptr() as usize;
        assert_eq!(
            last(&context),
            Some(ObjectOfTheLastDraw {
                object: object.as_ptr() as usize,
                told: false,
                pipeline: None,
            })
        );
        object[PIPELINE_IN_OBJECT / 8] = 0x7700;
        context[TOLD_OBJECT_IN_CONTEXT / 8] = object.as_ptr() as usize;
        let noted = last(&context).unwrap();
        assert_eq!((noted.told, noted.pipeline), (true, Some(PipelineObject(0x7700))));
        // Told another object since: the note is not followed.
        context[TOLD_OBJECT_IN_CONTEXT / 8] = 0x5000;
        assert_eq!(last(&context), None);
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        assert_eq!(
            PreparedStatePlaces::from_fields(|_| None, 0),
            Err(PlacesError::FieldNotKnown {
                field: "raster_state_shift"
            })
        );
    }

    #[test]
    fn a_raster_state_is_read_by_its_number_from_the_compact_descriptions() {
        let mut image = vec![0u8; 0x400];
        let third = RASTER_COMPACT + 2 * 16;
        image[third..third + 4].copy_from_slice(&[3, 2, 1, (-5i8) as u8]);
        image[third + 4..third + 8].copy_from_slice(&0.25f32.to_ne_bytes());
        image[third + 8..third + 12].copy_from_slice(&1.5f32.to_ne_bytes());
        image[third + 12] = 1;
        // SAFETY: the image is this test's, and the state lies inside it.
        let state = unsafe { raster_state(&places(&image), 2) };
        assert_eq!(
            state,
            BoundRasterState {
                fill: 3,
                cull: 2,
                front_is_counter_clockwise: 1,
                depth_bias: -5,
                depth_bias_clamp: 0.25,
                depth_bias_slope_scale: 1.5,
                depth_clip: 1,
            }
        );
    }

    #[test]
    fn a_depth_stencil_state_is_read_by_its_number_with_both_faces() {
        let mut image = vec![0u8; 0x400];
        let second = DEPTH_STENCIL_STORE + DEPTH_STENCIL_COMPACT + 24;
        image[second..second + 14].copy_from_slice(&[1, 1, 4, 1, 0xf0, 0x0f, 1, 2, 3, 8, 5, 6, 7, 2]);
        // SAFETY: as above.
        let state = unsafe { depth_stencil_state(&places(&image), 1) };
        assert_eq!(
            state,
            BoundDepthStencilState {
                depth_test: 1,
                depth_write: 1,
                depth_compare: 4,
                stencil_test: 1,
                stencil_read_mask: 0xf0,
                stencil_write_mask: 0x0f,
                front: BoundStencilFace {
                    when_the_stencil_test_fails: 1,
                    when_the_depth_test_fails: 2,
                    when_both_pass: 3,
                    compare: 8,
                },
                back: BoundStencilFace {
                    when_the_stencil_test_fails: 5,
                    when_the_depth_test_fails: 6,
                    when_both_pass: 7,
                    compare: 2,
                },
            }
        );
    }

    #[test]
    fn the_numbers_come_from_the_context_or_from_the_key_a_told_object_holds() {
        let image = vec![0u8; 0x400];
        let places = places(&image);
        let mut context = [0u8; 0x40];
        context[0x2c] = 7;
        context[0x2e..0x30].copy_from_slice(&300u16.to_ne_bytes());
        let mut object = [0u8; 0x40];
        object[KEY_IN_OBJECT + 0x14] = 9;
        object[KEY_IN_OBJECT + 0x12..KEY_IN_OBJECT + 0x14].copy_from_slice(&41u16.to_ne_bytes());
        // SAFETY: blocks of this test, as long as the places reach.
        let (of_the_context, of_the_object) = unsafe {
            (
                state_numbers_of_a_context(&places, context.as_ptr() as usize),
                state_numbers_of_an_object(&places, object.as_ptr() as usize),
            )
        };
        assert_eq!(
            of_the_context,
            BoundStateNumbers {
                raster: 7,
                depth_stencil: 300
            }
        );
        assert_eq!(
            of_the_object,
            BoundStateNumbers {
                raster: 9,
                depth_stencil: 41
            }
        );
    }
}
