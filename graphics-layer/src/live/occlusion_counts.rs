//! The game's queries that count samples, answered by the layer.
//!
//! The game asks its list: a query begins, a query ends, and later the results of a run of
//! queries are to be written into a buffer of the game's, 8 bytes a query, which its code
//! reads back on the processor. A pass of the layer that draws while queries are open on its
//! list counts its samples at a place of the layer's counts
//! (`PassCommand::CountSamples`); when the GPU has run everything recorded up to the resolve,
//! the places of each query are summed (`crate::pass::counted_queries`) and the sum is
//! written where the game asked for it.
//!
//! A pass the thread holds goes into the list in front of every begin, end and resolve, so
//! the queries open do not change inside a pass.
//!
//! A query that is not carried whole is written as `SEEN`: by the game's readers a count of
//! 0 is "not seen" and makes things vanish, and a count too large only costs. A query of a
//! kind that asks nothing about samples is counted here by name and gets no result.
//!
//! One place to be careful about: the result is written into the game's buffer later than
//! the resolve, by whichever thread next looks at the queues, before it pays a fence. The
//! object of the buffer is held meanwhile (`HeldResource`); its bytes are the layer's to
//! keep only where the device brought the memory along. A buffer the game placed at an
//! address of its own is the game's to give away once the fence behind the resolve has
//! moved, which is why the write comes before the fence.
use crate::pass::bound::ResourceObject;
use crate::pass::counted_queries::{AskedOfQueries, EndedQuery, NotCarried, OpenQueries, QueryAsks, QueryOfAHeap, Resolve};
use crate::pass::host::ListObject;
use crate::platform::resource_object::HeldResource;
use crate::platform::start::started;
use crate::report::tally::Tally;
use crate::report::{StageReport, count_name_kept_once};
use crate::submission::lists_of_the_game::Moment;
use graphics_layer_metal::render_pass::SAMPLE_COUNT_PLACES;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// What a query that was not carried whole is answered with: more samples than the game
/// compares a count with anywhere it was read (11 samples; the ratio to the size a shape
/// should cover), so that it reads "fully seen". A choice, not a measured number.
const SEEN: u64 = 1 << 20;
const BYTES_OF_A_RESULT: u64 = 8;

/// Which places of the counts nobody holds.
#[derive(Debug, Default)]
struct FreePlaces {
    /// Every place from this one on was never taken.
    first_never_taken: u32,
    given_back: Vec<u32>,
}

impl FreePlaces {
    fn take(&mut self) -> Option<u32> {
        if let Some(place) = self.given_back.pop() {
            return Some(place);
        }
        let place = self.first_never_taken;
        (place < SAMPLE_COUNT_PLACES).then(|| {
            self.first_never_taken += 1;
            place
        })
    }

    fn in_use(&self) -> u64 {
        u64::from(self.first_never_taken) - self.given_back.len() as u64
    }
}

static FREE_PLACES: Mutex<FreePlaces> = Mutex::new(FreePlaces {
    first_never_taken: 0,
    given_back: Vec::new(),
});

/// A place of the counts while a query holds it; free again when the last holder lets go.
#[derive(Debug)]
struct HeldPlace(u32);

impl Drop for HeldPlace {
    fn drop(&mut self) {
        FREE_PLACES.lock().unwrap_or_else(PoisonError::into_inner).given_back.push(self.0);
    }
}

type Place = Arc<HeldPlace>;

const BEGUN: usize = 0;
const ENDED: usize = 1;
const RESOLVED: usize = 2;
const COUNTED_NOTHING: usize = 3;
const COUNTED_NOTHING_WITHOUT_A_DRAW: usize = 4;
const COUNTED_SOMETHING: usize = 5;
const OF_ANOTHER_KIND: usize = 6;
const RESULTS_WITHOUT_ROOM: usize = 7;
const RESOLVED_BEFORE_THE_QUEUES_STOOD: usize = 8;
const FIRST_NOT_CARRIED: usize = 9;
const OUTCOME_COUNT: usize = FIRST_NOT_CARRIED + NotCarried::ALL.len();

static OUTCOMES: Tally<OUTCOME_COUNT> = Tally::new();
/// The largest count of one query, and how many stretches that query had.
static LARGEST: Mutex<(u64, usize)> = Mutex::new((0, 0));
/// The queries that have ended and were not resolved since.
static ENDED_QUERIES: Mutex<Option<HashMap<QueryOfAHeap, EndedQuery<Place>>>> = Mutex::new(None);

/// Results the game asked for whose passes the GPU has not run yet.
struct Awaited {
    /// Everything recorded up to here must have run.
    recorded_by: Moment,
    queries: Vec<EndedQuery<Place>>,
    results: HeldResource,
    byte_offset: u64,
}

static AWAITED: Mutex<VecDeque<Awaited>> = Mutex::new(VecDeque::new());

thread_local! {
    static OPEN: RefCell<OpenQueries<Place>> = RefCell::new(OpenQueries::default());
    /// The list a query began or ended on since this thread's last draw looked.
    static CHANGED_ON: std::cell::Cell<Option<ListObject>> = const { std::cell::Cell::new(None) };
}

/// Whether a query began or ended on `list` since the last draw of this thread asked; asking forgets it.
pub(super) fn the_queries_open_changed_on(list: ListObject) -> bool {
    CHANGED_ON.take() == Some(list)
}

/// The counts of the layer's library; nothing before the queues stand, or if it gave none.
fn counts() -> Option<&'static [AtomicU64]> {
    static COUNTS: OnceLock<&'static [AtomicU64]> = OnceLock::new();
    if let Some(counts) = COUNTS.get() {
        return Some(counts);
    }
    let counts = started()?.queue.library().sample_counts()?;
    Some(COUNTS.get_or_init(|| counts))
}

/// The game asks `list` about queries, on the thread that records the list.
pub fn asked_of_a_list(list: ListObject, asked: AskedOfQueries) {
    // The pass held ends here. In way 1 of a trial it goes on over a begin and an end, and its next
    // draw counts at a new place (`the_queries_open_changed_on`): 52 passes a frame fewer, the same GPU
    // time, the frame 0.5 +- 0.4 ms longer (29 Dec, `queries-1`), so not the way without a trial.
    if matches!(asked, AskedOfQueries::Resolved(_)) || !crate::frame_book::trial::is_in_way(1) {
        super::compute_pass::put_in_what_this_thread_holds_for(list);
    } else {
        CHANGED_ON.set(Some(list));
    }
    let (AskedOfQueries::Begins { kind, .. } | AskedOfQueries::Ends { kind, .. } | AskedOfQueries::Resolved(Resolve { kind, .. })) = asked;
    let Some(asks) = QueryAsks::of_the_kind(kind) else {
        OUTCOMES.record(OF_ANOTHER_KIND);
        return;
    };
    match asked {
        AskedOfQueries::Begins { query, .. } => {
            OUTCOMES.record(BEGUN);
            OPEN.with_borrow_mut(|open| open.begin(list, query, asks));
        }
        AskedOfQueries::Ends { query, .. } => {
            OUTCOMES.record(ENDED);
            let ended = OPEN.with_borrow_mut(|open| open.end(list, query));
            let mut queries = ENDED_QUERIES.lock().unwrap_or_else(PoisonError::into_inner);
            queries.get_or_insert_default().insert(query, ended);
        }
        AskedOfQueries::Resolved(resolve) => resolved(resolve),
    }
}

/// Whether `count` results from `byte_offset` on lie within a buffer of `byte_count` bytes.
fn results_have_room(byte_offset: u64, count: u32, byte_count: u64) -> bool {
    let end = u64::from(count)
        .checked_mul(BYTES_OF_A_RESULT)
        .and_then(|bytes| bytes.checked_add(byte_offset));
    byte_offset.is_multiple_of(BYTES_OF_A_RESULT) && end.is_some_and(|end| end <= byte_count)
}

fn resolved(resolve: Resolve) {
    OUTCOMES.record_many(RESOLVED, u64::from(resolve.count));
    let queries: Vec<EndedQuery<Place>> = {
        let mut ended = ENDED_QUERIES.lock().unwrap_or_else(PoisonError::into_inner);
        let ended = ended.get_or_insert_default();
        let slots = resolve.first..resolve.first.saturating_add(resolve.count);
        slots
            .map(|slot| QueryOfAHeap { heap: resolve.heap, slot })
            .map(|query| {
                ended
                    .remove(&query)
                    .unwrap_or_else(|| EndedQuery::not_carried(NotCarried::ResolvedWithoutAnEnd))
            })
            .collect()
    };
    // SAFETY: the game names the buffer its set of queries had the device make, and holds it
    // during this call.
    let results = unsafe { HeldResource::of(ResourceObject(resolve.target.0)) };
    let said = results.said();
    if said.address == 0 || !results_have_room(resolve.byte_offset, resolve.count, said.description.width()) {
        OUTCOMES.record_many(RESULTS_WITHOUT_ROOM, u64::from(resolve.count));
        return;
    }
    let Some(started) = started() else {
        OUTCOMES.record_many(RESOLVED_BEFORE_THE_QUEUES_STOOD, u64::from(resolve.count));
        return;
    };
    let awaited = Awaited {
        recorded_by: started.queues.lists.moment(),
        queries,
        results,
        byte_offset: resolve.byte_offset,
    };
    AWAITED.lock().unwrap_or_else(PoisonError::into_inner).push_back(awaited);
}

/// The results whose passes the GPU has run are written. Called before the queues pay a
/// fence (`Surroundings::write_results_of_what_has_run`): the game reads them once the fence
/// behind their list has moved.
pub fn write_results_of_what_has_run() {
    let Some(started) = started() else { return };
    let run = started.lists_run_by_now();
    loop {
        let next = AWAITED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front_if(|awaited| awaited.recorded_by <= run);
        let Some(awaited) = next else { return };
        let counts = counts().unwrap_or_default();
        let first = awaited.results.said().address + awaited.byte_offset;
        for (at, query) in awaited.queries.iter().enumerate() {
            let result = judge(query, |place| {
                counts.get(place.0 as usize).map(|count| count.load(Ordering::Relaxed))
            });
            // SAFETY: the buffer is held and has room for every result from the offset on
            // (`results_have_room`, asked at the resolve); the game reads whole numbers of 8
            // bytes there and nothing else writes them.
            unsafe { ((first + at as u64 * BYTES_OF_A_RESULT) as *mut u64).write_unaligned(result) };
        }
    }
}

/// Counts what became of a resolved query, and gives what the game is to read for it.
/// `counted_at` reads a place; nothing where the counts are not there.
fn judge<P>(query: &EndedQuery<P>, counted_at: impl Fn(&P) -> Option<u64>) -> u64 {
    let all_read = query.stretches.iter().all(|place| counted_at(place).is_some());
    let count = match all_read {
        true => query.count(|place| counted_at(place).unwrap_or_default()),
        false => Err(NotCarried::NoPlaceToCountAt),
    };
    match count {
        Err(why) => OUTCOMES.record(FIRST_NOT_CARRIED + why.index()),
        Ok(0) if query.stretches.is_empty() => OUTCOMES.record(COUNTED_NOTHING_WITHOUT_A_DRAW),
        Ok(0) => OUTCOMES.record(COUNTED_NOTHING),
        Ok(count) => {
            OUTCOMES.record(COUNTED_SOMETHING);
            let mut largest = LARGEST.lock().unwrap_or_else(PoisonError::into_inner);
            if count > largest.0 {
                *largest = (count, query.stretches.len());
            }
        }
    }
    count.unwrap_or(SEEN)
}

/// A pass of the layer is about to record its first draw for `list`: the place its samples
/// are to be counted at, if a query open on the list is carried.
pub(super) fn place_for_a_pass_that_draws_first_on(list: ListObject) -> Option<u32> {
    let take_a_place = || {
        let counts = counts()?;
        let place = FREE_PLACES.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        counts.get(place as usize)?.store(0, Ordering::Relaxed);
        Some(Arc::new(HeldPlace(place)))
    };
    OPEN.with_borrow_mut(|open| open.place_for_a_pass_on(list, take_a_place))
        .map(|place| place.0)
}

/// What became of the queries so far; nothing while the game has asked for none.
pub fn report() -> Option<StageReport> {
    let asked = [BEGUN, ENDED, RESOLVED, OF_ANOTHER_KIND]
        .iter()
        .any(|outcome| OUTCOMES.count_of(*outcome) != 0);
    if !asked {
        return None;
    }
    let (largest_count, stretches_of_the_largest) = *LARGEST.lock().unwrap_or_else(PoisonError::into_inner);
    let not_carried = NotCarried::ALL.map(|why| (why, OUTCOMES.count_of(FIRST_NOT_CARRIED + why.index())));
    let reasons: Vec<String> = not_carried
        .iter()
        .map(|(why, count)| format!("{count} {}", why.said_shortly()))
        .collect();
    let not_carried_name = count_name_kept_once(format!("not carried, answered as seen ({})", reasons.join("; ")));
    Some(StageReport {
        name: "occlusion_counts".to_string(),
        counts: vec![
            ("begun", OUTCOMES.count_of(BEGUN)),
            ("ended", OUTCOMES.count_of(ENDED)),
            ("resolved", OUTCOMES.count_of(RESOLVED)),
            ("carried whole and counted 0 under draws", OUTCOMES.count_of(COUNTED_NOTHING)),
            (
                "carried whole and counted 0 without a draw",
                OUTCOMES.count_of(COUNTED_NOTHING_WITHOUT_A_DRAW),
            ),
            ("carried whole and counted more than 0", OUTCOMES.count_of(COUNTED_SOMETHING)),
            (not_carried_name, not_carried.iter().map(|(_, count)| count).sum()),
            ("the largest count of one query", largest_count),
            ("passes of ours that query was counted in", stretches_of_the_largest as u64),
            (
                "places of the counts held now",
                FREE_PLACES.lock().unwrap_or_else(PoisonError::into_inner).in_use(),
            ),
            (
                "NOT ANSWERED: calls about queries of a kind that asks nothing about samples",
                OUTCOMES.count_of(OF_ANOTHER_KIND),
            ),
            (
                "NOT WRITTEN: results the game's buffer has no room for",
                OUTCOMES.count_of(RESULTS_WITHOUT_ROOM),
            ),
            (
                "NOT WRITTEN: results asked for before the layer's queues stood",
                OUTCOMES.count_of(RESOLVED_BEFORE_THE_QUEUES_STOOD),
            ),
        ],
        first_difference: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_given_until_none_is_left_and_one_given_back_is_given_again() {
        let mut free = FreePlaces::default();
        let all: Vec<u32> = std::iter::from_fn(|| free.take()).collect();
        assert_eq!(all.len() as u32, SAMPLE_COUNT_PLACES);
        assert_eq!((all[0], all[all.len() - 1]), (0, SAMPLE_COUNT_PLACES - 1));
        assert_eq!(free.in_use(), u64::from(SAMPLE_COUNT_PLACES));
        free.given_back.push(5);
        assert_eq!(
            (free.in_use(), free.take(), free.take()),
            (u64::from(SAMPLE_COUNT_PLACES) - 1, Some(5), None)
        );
    }

    #[test]
    fn results_have_room_only_whole_and_inside_the_buffer() {
        assert!(results_have_room(0, 4, 32));
        assert!(results_have_room(16, 2, 32));
        assert!(!results_have_room(16, 3, 32));
        assert!(!results_have_room(4, 1, 32));
        assert!(!results_have_room(u64::MAX - 7, 2, u64::MAX));
        assert!(results_have_room(32, 0, 32));
    }

    #[test]
    fn a_query_carried_whole_is_answered_with_its_sum_and_any_other_as_seen() {
        let counts = [3u64, 0, 40];
        let counted_at = |place: &usize| counts.get(*place).copied();
        let carried = EndedQuery {
            stretches: vec![0, 2],
            not_carried: None,
        };
        assert_eq!(judge(&carried, counted_at), 43);
        let without_a_draw = EndedQuery::<usize> {
            stretches: Vec::new(),
            not_carried: None,
        };
        assert_eq!(judge(&without_a_draw, counted_at), 0);
        let not_carried = EndedQuery::<usize>::not_carried(NotCarried::AsksWhetherAnySample);
        assert_eq!(judge(&not_carried, counted_at), SEEN);
        // A place the counts do not have: the sum of the others would be too small.
        let beyond_the_counts = EndedQuery {
            stretches: vec![0, 3],
            not_carried: None,
        };
        assert_eq!(judge(&beyond_the_counts, counted_at), SEEN);
    }
}
