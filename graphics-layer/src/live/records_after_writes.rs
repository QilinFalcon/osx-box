//! A draw whose counts come from a record, after a draw of the same pass with a stage that may
//! have written: what stands behind it, counted, and the rule by which the layer records it
//! all the same.
//!
//! The layer's list reads a record through a bounded copy made in front of the list. That is
//! the game's order only if no draw of the list writes the record. The game itself says when
//! that holds, by its own tracking of states:
//! - a program writes a buffer only through a view, and only while the buffer stands in the
//!   state for writing; a record is read only while its buffer stands in the state for
//!   records (`ResourceState::READ_AS_A_RECORD`), which allows no writing;
//! - a change between the two always gives a barrier, and a barrier the game has gathered
//!   ends the layer's list: the pass goes on in a new list behind it;
//! - so a buffer that stands in the state for records at the draw, in a list with a writing
//!   draw before it and no barrier between, was written by no draw of that list. The same
//!   holds for a buffer this recording has asked no state of: reading its record is allowed
//!   only in the state for records, and nothing changed its state in this recording, so it
//!   stood there for the whole list.
//!
//! Both rest on one assumption: the game follows its own rules. A record in the buffer the
//! game fills itself on the CPU needs none of this: no stage writes there.
//!
//! Refused as before: a buffer the game keeps no tracking record for. Refused under a name of
//! its own: a buffer that stands in another state than the one for records.
//!
//! Report `records_after_writes`.
use crate::pass::bound::ResourceObject;
use crate::pass::render_run::WritersOfTheRecord;
use crate::reading::bound_in_tables::{BehindASlot, BoundInTablesPlaces, bound_in_the_tables};
use crate::reading::tables::Category;
use crate::report::tally::Tally;
use crate::report::{StageReport, count_name_kept_once};
use crate::resources::buffer::{BufferPlaces, read_buffer};
use crate::resources::resource::{ResourcePlaces, read_resource};
use crate::resources::tracking::{RecordingPlaces, TrackingPlaces, record_of, recording_of, state_left_by};
use crate::sga::ResourceState;
use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

pub const NAME: &str = "records_after_writes";

/// Where the game keeps what is read here. From discovery.
pub struct Reading {
    pub image_base: usize,
    pub tables: BoundInTablesPlaces,
    pub resources: ResourcePlaces,
    pub buffers: BufferPlaces,
    pub tracking: TrackingPlaces,
    pub recordings: RecordingPlaces,
}

static READING: OnceLock<Reading> = OnceLock::new();

const NAMES: [&str; 15] = [
    "records drawn after a draw of the pass with a stage that may have written",
    "the record is in the buffer the game fills itself on the CPU",
    "the record is in a buffer of sga the call names",
    "where the record is was not noted (no draw function with a record ran on the thread)",
    "buffer of sga: this recording has asked no state of it",
    "buffer of sga: the game keeps no tracking record for it (refused)",
    "buffer of sga: it stands in the state for records",
    "buffer of sga: it stands in another state (refused; by number below)",
    "an earlier draw of the pass has that buffer bound for writing",
    "no earlier draw of the pass has that buffer bound for writing, and every table was seen",
    "no earlier draw seen with it, but a draw before had a table prepared by other code",
    "draws with a stage that writes whose tables were walked",
    "of them: no program bound",
    "records the rule lets follow a stage that writes",
    "of them: in a buffer that is a part of a larger buffer (its barriers go the combined way)",
];
const AFTER_A_WRITE: usize = 0;
const IN_THE_GAMES_OWN_BUFFER: usize = 1;
const IN_A_BUFFER_OF_SGA: usize = 2;
const NOT_NOTED: usize = 3;
const NO_STATE_ASKED: usize = 4;
const NO_TRACKING_RECORD: usize = 5;
const IN_THE_STATE_FOR_RECORDS: usize = 6;
const IN_ANOTHER_STATE: usize = 7;
const WRITTEN_BEFORE: usize = 8;
const NOT_WRITTEN_BEFORE: usize = 9;
const OUT_OF_SIGHT: usize = 10;
const WALKED: usize = 11;
const NO_PROGRAM: usize = 12;
const LET_FOLLOW: usize = 13;
const LET_FOLLOW_IN_A_PART: usize = 14;

static COUNTS: Tally<{ NAMES.len() }> = Tally::new();
static OTHER_STATES: [AtomicU64; ResourceState::COUNT] = [const { AtomicU64::new(0) }; ResourceState::COUNT];

/// Where the record of the draw that a draw function is called with stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordIsIn {
    TheGamesOwnBufferOfRecords,
    ABufferOfSga(ResourceObject),
}

/// What the game's tracking says of a buffer of sga at a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tracked {
    NoTrackingRecord,
    NoStateAsked,
    InTheStateForRecords,
    InAnotherState(ResourceState),
}

/// What the rule says of the record's writers.
fn writers(place: Option<RecordIsIn>, tracked: impl FnOnce(ResourceObject) -> Tracked) -> (WritersOfTheRecord, Option<Tracked>) {
    match place {
        None => (WritersOfTheRecord::NotKnown, None),
        Some(RecordIsIn::TheGamesOwnBufferOfRecords) => (WritersOfTheRecord::NoStageOfTheList, None),
        Some(RecordIsIn::ABufferOfSga(buffer)) => {
            let tracked = tracked(buffer);
            let writers = match tracked {
                Tracked::NoTrackingRecord => WritersOfTheRecord::NotKnown,
                Tracked::NoStateAsked | Tracked::InTheStateForRecords => WritersOfTheRecord::NoStageOfTheList,
                Tracked::InAnotherState(_) => WritersOfTheRecord::TheBufferStandsInAnotherState,
            };
            (writers, Some(tracked))
        }
    }
}

thread_local! {
    static RECORD_OF_THE_CALL: Cell<Option<RecordIsIn>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnAlready;

/// From now on the passes are told what the rule says, and the counts are kept.
pub fn turn_on(reading: Reading) -> Result<(), OnAlready> {
    READING.set(reading).map_err(|_| OnAlready)
}

pub fn is_on() -> bool {
    READING.get().is_some()
}

/// A draw function of the game was called on this thread with a record that stands there;
/// nothing once the call is over.
pub fn the_record_of_the_call_is_in(place: Option<RecordIsIn>) {
    RECORD_OF_THE_CALL.set(place);
}

/// # Safety
/// `buffer` must be a live buffer of sga, and `context` the live graphics context this thread
/// records into.
unsafe fn tracked(reading: &Reading, context: usize, buffer: ResourceObject) -> Tracked {
    // SAFETY: passed on from the caller; the record of a live resource is alive, and this
    // thread records with the context's slot. A buffer has one part.
    let state = unsafe {
        read_resource(&reading.resources, buffer)
            .tracking_number
            .and_then(|number| record_of(&reading.tracking, reading.image_base, number))
            .map(|record| state_left_by(&reading.tracking, record, recording_of(&reading.recordings, context), 0))
    };
    match state {
        None => Tracked::NoTrackingRecord,
        Some(None) => Tracked::NoStateAsked,
        Some(Some(stored)) if stored.state() == ResourceState::READ_AS_A_RECORD => Tracked::InTheStateForRecords,
        Some(Some(stored)) => Tracked::InAnotherState(stored.state()),
    }
}

/// The whole of a buffer of sga as the GPU finds it by address; nothing while this module is
/// not on, and for a buffer whose bytes are not found so (`BufferFacts::whole`).
///
/// # Safety
/// `buffer` must be a live buffer of sga.
pub unsafe fn whole_buffer_of_sga(buffer: ResourceObject) -> Option<crate::pass::bound::BoundBuffer> {
    // SAFETY: passed on from the caller.
    unsafe { read_buffer(&READING.get()?.buffers, buffer) }.whole()
}

/// What the passes are told of the writers of the record of the draw function this thread is
/// in: not known before `turn_on`, or outside a draw function with a record.
///
/// # Safety
/// `context` must be the live graphics context that draw function was called with on this
/// thread, the buffer it named still alive.
pub unsafe fn writers_of_the_record_of_the_call(context: usize) -> WritersOfTheRecord {
    let Some(reading) = READING.get() else {
        return WritersOfTheRecord::NotKnown;
    };
    // SAFETY: passed on from the caller.
    writers(RECORD_OF_THE_CALL.get(), |buffer| unsafe { tracked(reading, context, buffer) }).0
}

/// The buffers the draws of one pass so far have bound for writing, by the host's object.
#[derive(Default)]
pub struct WrittenInAPass {
    buffers: Vec<usize>,
    a_table_was_out_of_sight: bool,
}

impl WrittenInAPass {
    /// A draw of a pipeline with a stage that writes was sent with `context`.
    ///
    /// # Safety
    /// As `bound_in_the_tables`: the game's function has just sent a draw with the live
    /// graphics `context`, on this thread.
    pub unsafe fn note_a_draw_that_writes(&mut self, context: usize) {
        let Some(reading) = READING.get() else {
            return;
        };
        COUNTS.record(WALKED);
        // SAFETY: passed on from the caller.
        let Some(bound) = (unsafe { bound_in_the_tables(&reading.tables, context) }) else {
            return COUNTS.record(NO_PROGRAM);
        };
        self.a_table_was_out_of_sight |= bound.tables_prepared_by_other_code != 0;
        for entry in bound.entries {
            if let (Category::WrittenView, BehindASlot::Buffer(buffer)) = (entry.category, entry.behind)
                && !self.buffers.contains(&buffer.object_of_the_host)
            {
                self.buffers.push(buffer.object_of_the_host);
            }
        }
    }

    /// A draw from a record was sent after a draw of the pass with a stage that may have
    /// written; `buffer_object` is the host's object of the record's buffer.
    ///
    /// # Safety
    /// `context` must be the live graphics context the game's draw function was just called
    /// with on this thread, the buffer it named still alive.
    pub unsafe fn a_record_came_after_a_write(&self, context: usize, buffer_object: usize) {
        let Some(reading) = READING.get() else {
            return;
        };
        COUNTS.record(AFTER_A_WRITE);
        let place = RECORD_OF_THE_CALL.get();
        // SAFETY: passed on from the caller.
        let (writers, tracked) = writers(place, |buffer| unsafe { tracked(reading, context, buffer) });
        COUNTS.record(match place {
            None => NOT_NOTED,
            Some(RecordIsIn::TheGamesOwnBufferOfRecords) => IN_THE_GAMES_OWN_BUFFER,
            Some(RecordIsIn::ABufferOfSga(_)) => IN_A_BUFFER_OF_SGA,
        });
        match tracked {
            None => {}
            Some(Tracked::NoTrackingRecord) => COUNTS.record(NO_TRACKING_RECORD),
            Some(Tracked::NoStateAsked) => COUNTS.record(NO_STATE_ASKED),
            Some(Tracked::InTheStateForRecords) => COUNTS.record(IN_THE_STATE_FOR_RECORDS),
            Some(Tracked::InAnotherState(state)) => {
                COUNTS.record(IN_ANOTHER_STATE);
                OTHER_STATES[usize::from(state.0)].fetch_add(1, Ordering::Relaxed);
            }
        }
        if writers == WritersOfTheRecord::NoStageOfTheList {
            COUNTS.record(LET_FOLLOW);
            if let Some(RecordIsIn::ABufferOfSga(buffer)) = place
                // SAFETY: the buffer the game passed is alive.
                && unsafe { read_buffer(&reading.buffers, buffer) }.start_in_larger_buffer.is_some()
            {
                COUNTS.record(LET_FOLLOW_IN_A_PART);
            }
        }
        COUNTS.record(if self.buffers.contains(&buffer_object) {
            WRITTEN_BEFORE
        } else if self.a_table_was_out_of_sight {
            OUT_OF_SIGHT
        } else {
            NOT_WRITTEN_BEFORE
        });
    }
}

pub fn report() -> Option<StageReport> {
    READING.get()?;
    let mut counts: Vec<(&'static str, u64)> = NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, COUNTS.count_of(index)))
        .collect();
    counts.extend(OTHER_STATES.iter().enumerate().filter_map(|(number, count)| {
        let count = count.load(Ordering::Relaxed);
        (count != 0).then(|| (count_name_kept_once(format!("another state: the game's number {number:#x}")), count))
    }));
    Some(StageReport {
        name: NAME.to_string(),
        counts,
        first_difference: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUFFER: RecordIsIn = RecordIsIn::ABufferOfSga(ResourceObject(0x1000));

    #[test]
    fn a_record_follows_a_write_only_where_the_games_own_rules_exclude_a_writer() {
        let rule = |place, tracked| writers(place, |_| tracked).0;
        let unasked = || -> Tracked { unreachable!("the CPU's buffer is not tracked and not asked of") };
        assert_eq!(
            writers(Some(RecordIsIn::TheGamesOwnBufferOfRecords), |_| unasked()),
            (WritersOfTheRecord::NoStageOfTheList, None)
        );
        assert_eq!(
            rule(Some(BUFFER), Tracked::InTheStateForRecords),
            WritersOfTheRecord::NoStageOfTheList
        );
        assert_eq!(rule(Some(BUFFER), Tracked::NoStateAsked), WritersOfTheRecord::NoStageOfTheList);
        assert_eq!(rule(Some(BUFFER), Tracked::NoTrackingRecord), WritersOfTheRecord::NotKnown);
        // The state a program writes a buffer in.
        assert_eq!(
            rule(Some(BUFFER), Tracked::InAnotherState(ResourceState(0x05))),
            WritersOfTheRecord::TheBufferStandsInAnotherState
        );
        assert_eq!(writers(None, |_| unasked()), (WritersOfTheRecord::NotKnown, None));
    }

    #[test]
    fn off_nothing_is_told_reported_or_read() {
        // No reading was set in this process: every call returns before it reads anything.
        let mut written = WrittenInAPass::default();
        the_record_of_the_call_is_in(Some(BUFFER));
        // SAFETY: off, neither the context nor the buffer is read.
        unsafe {
            written.note_a_draw_that_writes(0);
            written.a_record_came_after_a_write(0, 1);
            assert_eq!(writers_of_the_record_of_the_call(0), WritersOfTheRecord::NotKnown);
        }
        the_record_of_the_call_is_in(None);
        assert!(!is_on());
        assert!(report().is_none());
        assert!(written.buffers.is_empty());
    }
}
