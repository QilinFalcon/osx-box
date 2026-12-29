//! What sga keeps per tracked resource beside its object: the state each recording context
//! last left every part in, and the value the resource is cleared to. Read only; the layer
//! keeps its own tracking and never writes here.
//!
//! What a part of a record is, from the function that makes a record (one build, read in the
//! code; the real-game test checks it reads the fields named here): the function that makes a
//! texture asks for the texture's mips times its layers, one layer for a volume; a buffer gets
//! one part. The planes of a format with stencil are not counted: both share the state of
//! their mip and layer. That is `texture::TextureFacts::part_count_per_plane`, and a part's
//! number here is `parts::Part::number_in_its_plane`. The same function gives a record the
//! bytes of a clear value only when the resource is made as a colour or a depth target.
//!
//! WRITTEN DOWN, NOT DERIVED: that a record of the table is one address, that an entry of the
//! states is a 32-bit state word followed by a 32-bit stamp, and that a clear value is four
//! floats for a colour, or a float and a byte for depth and stencil (operand sizes, which
//! discovery does not read).
use super::places::{Fields, PlacesError, read_at};
use super::resource::{TrackingNumber, Usage};
use crate::sga::ResourceState;

/// Where the image and a tracking record keep what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackingPlaces {
    /// Where in the image the word stands that holds the address of the table of records.
    records_in_image: usize,
    /// Where in the image the number of records stands.
    record_count_in_image: usize,
    /// How far from the table's start the entry of number zero would be: sga counts from one.
    entry_of_number_zero: isize,
    part_count_in_record: usize,
    states_in_record: usize,
    /// The bytes the states of one part take, over all recording contexts. The clear value
    /// follows the states of the last part. The game multiplies the part count and then shifts
    /// it; both are read from that code.
    state_bytes_per_part: usize,
    /// Only the record of a resource made with one of these usages has a clear value.
    usages_with_a_clear_value: u16,
}

impl TrackingPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            records_in_image: fields.place("tracking_records")?,
            record_count_in_image: fields.place("tracking_record_count")?,
            entry_of_number_zero: fields.number("tracking_records_entry_of_number_zero")?,
            part_count_in_record: fields.place("tracking_record_part_count")?,
            states_in_record: fields.place("tracking_record_states")?,
            state_bytes_per_part: {
                let multiple: usize = fields.place("tracking_record_part_states_multiple")?;
                let shift: u32 = fields.number("tracking_record_part_states_shift")?;
                multiple
                    .checked_shl(shift)
                    .filter(|bytes| bytes >> shift == multiple)
                    .ok_or(PlacesError::FieldOutOfRange {
                        field: "tracking_record_part_states_shift",
                        value: i64::from(shift),
                    })?
            },
            usages_with_a_clear_value: fields.bits16("tracking_record_usages_with_a_clear_value")?,
        })
    }
}

/// Where a context keeps which recording it is. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordingPlaces {
    slot_in_context: usize,
    stamp_in_context: usize,
}

impl RecordingPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        Ok(Self {
            slot_in_context: fields.place("context_slot")?,
            stamp_in_context: fields.place("recording_stamp")?,
        })
    }
}

/// The recording a context is making: its slot among the recording contexts, and the stamp
/// that tells this recording's states from those an earlier one left in the same slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Recording {
    pub slot: u32,
    pub stamp: u32,
}

/// # Safety
/// `context` must be a live context of sga whose layout `places` describes.
pub unsafe fn recording_of(places: &RecordingPlaces, context: usize) -> Recording {
    // SAFETY: fields of the caller's live context.
    unsafe {
        Recording {
            slot: read_at(context, places.slot_in_context),
            stamp: read_at(context, places.stamp_in_context),
        }
    }
}

/// The record sga keeps for one tracked resource, by its address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackingRecord(pub usize);

/// A state as sga stores it for a part: the state, and above it which queues may use the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StoredState(pub u32);

impl StoredState {
    pub fn state(self) -> ResourceState {
        ResourceState::from_call_argument(self.0)
    }
}

const STATE_ENTRY_BYTE_COUNT: usize = 8;
const STAMP_IN_STATE_ENTRY: usize = 4;

/// The record of the resource with `number`; nothing when the game has no such record.
///
/// # Safety
/// `image_base` must be where the running game's image is mapped, and `places` read from it.
pub unsafe fn record_of(places: &TrackingPlaces, image_base: usize, number: TrackingNumber) -> Option<TrackingRecord> {
    let number = number.0.get();
    // SAFETY: two words of the mapped image's data.
    let (records, record_count) = unsafe {
        (
            read_at::<usize>(image_base, places.records_in_image),
            read_at::<u16>(image_base, places.record_count_in_image),
        )
    };
    if number > record_count {
        return None;
    }
    let entry = records
        .wrapping_add_signed(places.entry_of_number_zero)
        .wrapping_add(usize::from(number) * size_of::<usize>());
    // SAFETY: an entry of the game's table below its count.
    let record = unsafe { read_at::<usize>(entry, 0) };
    (record != 0).then_some(TrackingRecord(record))
}

/// The parts the record keeps a state for: the mips times the layers of a texture, one for a
/// buffer.
///
/// # Safety
/// `record` must be a live tracking record whose layout `places` describes.
pub unsafe fn part_count(places: &TrackingPlaces, record: TrackingRecord) -> u32 {
    // SAFETY: a field of the caller's live record.
    u32::from(unsafe { read_at::<u16>(record.0, places.part_count_in_record) })
}

/// The state `recording` last left a part in, by the part's number in its plane; nothing when
/// this recording has not used the part yet (sga then only notes a first use), or the record
/// has no such part.
///
/// # Safety
/// `record` must be a live tracking record whose layout `places` describes, and no other
/// thread may be recording with `recording`'s slot.
pub unsafe fn state_left_by(
    places: &TrackingPlaces,
    record: TrackingRecord,
    recording: Recording,
    part_number: u32,
) -> Option<StoredState> {
    // SAFETY: the caller's.
    let part_count = unsafe { part_count(places, record) };
    if part_number >= part_count {
        return None;
    }
    let entry_index = recording.slot as usize * part_count as usize + part_number as usize;
    let entry = record.0 + places.states_in_record + entry_index * STATE_ENTRY_BYTE_COUNT;
    // SAFETY: an entry of the record's states: the slot is the context's own, the part below the count.
    let (state, stamp) = unsafe { (read_at::<u32>(entry, 0), read_at::<u32>(entry, STAMP_IN_STATE_ENTRY)) };
    (stamp == recording.stamp).then_some(StoredState(state))
}

/// The value a resource is cleared to. It belongs to the resource: the game sets it when it
/// makes the resource, and its clear function takes no value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClearValue {
    words: [u32; 4],
}

impl ClearValue {
    /// The four words a record keeps: four floats of a colour, or a depth and in the lowest
    /// byte of the next word a stencil value.
    pub const fn from_words(words: [u32; 4]) -> Self {
        Self { words }
    }

    /// As the value of a colour target.
    pub fn colour(&self) -> [f32; 4] {
        self.words.map(f32::from_bits)
    }

    /// As the value of a depth target.
    pub fn depth(&self) -> f32 {
        f32::from_bits(self.words[0])
    }

    pub fn stencil(&self) -> u8 {
        self.words[1].to_le_bytes()[0]
    }
}

/// The clear value of the resource `record` is of; nothing for a resource that was not made
/// as a target, whose record ends with its states.
///
/// # Safety
/// `record` must be a live tracking record whose layout `places` describes, and `usage` the
/// usage of the resource it belongs to.
pub unsafe fn clear_value(places: &TrackingPlaces, record: TrackingRecord, usage: Usage) -> Option<ClearValue> {
    if usage.0 & places.usages_with_a_clear_value == 0 {
        return None;
    }
    // SAFETY: the caller's; the record of a target has the value behind the states of its last part.
    let words = unsafe {
        let part_count = part_count(places, record) as usize;
        let value = record.0 + places.states_in_record + part_count * places.state_bytes_per_part;
        read_at(value, 0)
    };
    Some(ClearValue::from_words(words))
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::*;
    use std::num::NonZeroU16;

    const PART_COUNT_PLACE: usize = 16;
    const STATES: usize = 24;
    const COLOUR_TARGET: u16 = 0x2;
    const DEPTH_TARGET: u16 = 0x8;
    /// Three recording contexts in this made-up game.
    const STATE_BYTES_PER_PART: usize = 3 << PART_STATES_SHIFT;
    const PART_STATES_SHIFT: u32 = STATE_ENTRY_BYTE_COUNT.trailing_zeros();
    const TRACKING_FIELDS: &[(&str, i64)] = &[
        ("tracking_records", 8),
        ("tracking_record_count", 4),
        ("tracking_records_entry_of_number_zero", -8),
        ("tracking_record_part_count", PART_COUNT_PLACE as i64),
        ("tracking_record_states", STATES as i64),
        ("tracking_record_part_states_multiple", 3),
        ("tracking_record_part_states_shift", PART_STATES_SHIFT as i64),
        ("tracking_record_usages_with_a_clear_value", (COLOUR_TARGET | DEPTH_TARGET) as i64),
    ];

    fn tracking_places() -> TrackingPlaces {
        TrackingPlaces::from_fields(value_of(TRACKING_FIELDS)).unwrap()
    }

    /// A record of `part_count` parts with a clear value behind its states.
    fn record(part_count: u16, clear_words: [u32; 4]) -> Object {
        let states_byte_count = usize::from(part_count) * STATE_BYTES_PER_PART;
        Object::new(STATES + states_byte_count + 16)
            .put(PART_COUNT_PLACE, part_count)
            .put(STATES + states_byte_count, clear_words)
    }

    /// An image whose table holds `records` for the numbers from one on.
    fn image_with(table: &[usize]) -> Object {
        Object::new(16).put(4, table.len() as u16).put(8, table.as_ptr() as usize)
    }

    fn number(number: u16) -> TrackingNumber {
        TrackingNumber(NonZeroU16::new(number).unwrap())
    }

    #[test]
    fn a_number_leads_to_its_record_counted_from_one() {
        let table = [0x1000usize, 0x2000, 0];
        let image = image_with(&table);
        // SAFETY: image and table live here.
        let record = |of| unsafe { record_of(&tracking_places(), image.address(), number(of)) };
        assert_eq!(record(1), Some(TrackingRecord(0x1000)));
        assert_eq!(record(2), Some(TrackingRecord(0x2000)));
        // An empty entry and a number past the table are no record.
        assert_eq!(record(3), None);
        assert_eq!(record(4), None);
    }

    #[test]
    fn a_state_counts_only_for_the_recording_that_stored_it() {
        // Two parts; slot 1 holds for part 1 a state stored with stamp 77.
        let entry = STATES + (2 + 1) * STATE_ENTRY_BYTE_COUNT;
        let record = record(2, [0; 4]).put(entry, 0x1000_000eu32).put(entry + 4, 77u32);
        let record = TrackingRecord(record.address());
        // SAFETY: the record lives here; nothing else uses it.
        let state = |slot, stamp, part| unsafe { state_left_by(&tracking_places(), record, Recording { slot, stamp }, part) };
        assert_eq!(state(1, 77, 1), Some(StoredState(0x1000_000e)));
        assert_eq!(state(1, 77, 1).unwrap().state(), ResourceState(0x0e));
        assert_eq!(state(1, 78, 1), None);
        assert_eq!(state(1, 77, 0), None);
        assert_eq!(state(0, 77, 1), None);
        assert_eq!(state(1, 77, 2), None);
    }

    #[test]
    fn the_clear_value_stands_behind_the_states_of_the_last_part() {
        let colour = [0.25f32, 0.5, 0.75, 1.0].map(f32::to_bits);
        let of_a_colour = record(3, colour);
        let of_a_depth = record(1, [1.0f32.to_bits(), 0xab, 0, 0]);
        // SAFETY: both records live here.
        let (colour, depth) = unsafe {
            (
                clear_value(
                    &tracking_places(),
                    TrackingRecord(of_a_colour.address()),
                    Usage(COLOUR_TARGET | 0x1),
                ),
                clear_value(&tracking_places(), TrackingRecord(of_a_depth.address()), Usage(DEPTH_TARGET)),
            )
        };
        assert_eq!(colour.unwrap().colour(), [0.25, 0.5, 0.75, 1.0]);
        let depth = depth.unwrap();
        assert_eq!((depth.depth(), depth.stencil()), (1.0, 0xab));
    }

    #[test]
    fn a_record_of_a_resource_that_is_no_target_is_not_read_past_its_states() {
        // The record ends with the states of its one part: no bytes of a clear value follow.
        let record = Object::new(STATES + STATE_BYTES_PER_PART).put(PART_COUNT_PLACE, 1u16);
        // SAFETY: the record lives here; with this usage nothing behind it is read.
        let value = unsafe { clear_value(&tracking_places(), TrackingRecord(record.address()), Usage(0x1)) };
        assert_eq!(value, None);
    }

    #[test]
    fn a_context_says_which_recording_it_makes() {
        let fields: &[(&str, i64)] = &[("context_slot", 8), ("recording_stamp", 12)];
        let places = RecordingPlaces::from_fields(value_of(fields)).unwrap();
        let context = Object::new(16).put(8, 5u32).put(12, 4242u32);
        // SAFETY: the object lives here and is as long as the places need.
        let recording = unsafe { recording_of(&places, context.address()) };
        assert_eq!(recording, Recording { slot: 5, stamp: 4242 });
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        let field = "tracking_record_states";
        let places = TrackingPlaces::from_fields(value_of_without(TRACKING_FIELDS, field));
        assert_eq!(places, Err(PlacesError::FieldNotKnown { field }));
    }
}
