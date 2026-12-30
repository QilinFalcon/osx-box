//! What was recorded into the game's lists and not yet submitted, by the list's object. The game
//! records each list on one thread, many lists at a time, and submits them on another.

use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::list_parts::ListInParts;
use crate::pass::host::ListObject;

/// A moment in the recording of the game's lists; a later one is greater. Whoever takes
/// something away that recorded lists may name asks for the moment, and lets it go once
/// every list that had something recorded by then has run (`lists_run`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(pub u64);

impl Moment {
    /// Before anything was recorded: nothing has to run for it.
    pub const BEFORE_ALL_LISTS: Self = Self(0);
}

/// What reached a list out of the order of its recording. Whoever records answers the game on
/// the recording thread and keeps a pass open there until the list's close asks for it; a
/// close on another thread finds nothing, and the pass comes when its thread next does
/// something. All 0 where the game closes each list on the thread that recorded it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutOfOrder {
    /// Put after the list's close and before it was submitted: it runs, behind all the rest.
    pub put_after_the_close: u64,
    /// Put after the list was submitted: it runs with the list's next submission, or never.
    pub put_after_the_submission: u64,
    /// Lists begun anew that held work never submitted, which is dropped.
    pub begun_anew_holding_work: u64,
}

struct Recorded<W> {
    /// Each with the moment it was begun at, or its first piece recorded.
    lists: HashMap<ListObject, (Moment, ListInParts<W>)>,
    /// The lists closed and not begun anew since.
    closed: HashSet<ListObject>,
    out_of_order: OutOfOrder,
    now: Moment,
}

pub struct ListsOfTheGame<W> {
    recorded: Mutex<Recorded<W>>,
}

impl<W> Default for ListsOfTheGame<W> {
    fn default() -> Self {
        Self {
            recorded: Mutex::new(Recorded {
                lists: HashMap::default(),
                closed: HashSet::default(),
                out_of_order: OutOfOrder::default(),
                now: Moment(1),
            }),
        }
    }
}

impl<W> ListsOfTheGame<W> {
    /// Adds to the list at the place the game's recording has reached.
    pub fn record(&self, list: ListObject, add: impl FnOnce(&mut ListInParts<W>)) {
        let mut recorded = self.recorded();
        let now = recorded.now;
        if recorded.closed.contains(&list) {
            match recorded.lists.contains_key(&list) {
                true => recorded.out_of_order.put_after_the_close += 1,
                false => recorded.out_of_order.put_after_the_submission += 1,
            }
        }
        add(&mut recorded.lists.entry(list).or_insert_with(|| (now, ListInParts::default())).1);
    }

    /// The game closes the list: nothing is recorded into it until it is begun anew.
    pub fn closed(&self, list: ListObject) {
        self.recorded().closed.insert(list);
    }

    pub fn out_of_order(&self) -> OutOfOrder {
        self.recorded().out_of_order
    }

    /// Now: every list begun so far counts for it, and a list begun later comes after it.
    pub fn moment(&self) -> Moment {
        let mut recorded = self.recorded();
        let now = recorded.now;
        recorded.now = Moment(now.0 + 1);
        now
    }

    /// The last moment by which every list that had something recorded has been taken, or
    /// begun anew.
    pub fn all_taken_up_to(&self) -> Moment {
        let recorded = self.recorded();
        let first_not_taken = recorded.lists.values().map(|(begun, _)| *begun).min().unwrap_or(recorded.now);
        Moment(first_not_taken.0 - 1)
    }

    /// All of it, once: the game records a list anew before it submits it again.
    pub fn take(&self, list: ListObject) -> ListInParts<W> {
        if crate::frame_book::uses::is_on() {
            crate::frame_book::uses::say(format_args!("handed in: list {list:x?}"));
        }
        self.recorded().lists.remove(&list).map(|(_, list)| list).unwrap_or_default()
    }

    /// The game begins the list anew: what it held and never submitted is not to run. The list
    /// counts for every moment from here on, before anything is recorded into it: what the
    /// game stages for it may already name something.
    pub fn begun_anew(&self, list: ListObject) {
        let mut recorded = self.recorded();
        let now = recorded.now;
        recorded.closed.remove(&list);
        if recorded
            .lists
            .insert(list, (now, ListInParts::default()))
            .is_some_and(|(_, held)| held.holds_work())
        {
            recorded.out_of_order.begun_anew_holding_work += 1;
        }
    }

    fn recorded(&self) -> MutexGuard<'_, Recorded<W>> {
        self.recorded.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: ListObject = ListObject(0x10);

    fn works(list: ListInParts<u32>) -> Vec<u32> {
        list.into_parts().into_iter().flat_map(|part| part.work).collect()
    }

    #[test]
    fn a_list_is_taken_once_and_holds_only_what_was_recorded_since_it_began() {
        let lists = ListsOfTheGame::default();
        lists.record(LIST, |list| list.work(1));
        lists.begun_anew(LIST);
        lists.record(LIST, |list| list.work(2));
        lists.record(ListObject(0x20), |list| list.work(9));
        lists.record(LIST, |list| list.work(3));
        assert_eq!(works(lists.take(LIST)), [2, 3]);
        assert_eq!(works(lists.take(LIST)), []);
    }

    #[test]
    fn work_put_for_a_list_after_its_close_is_counted_by_whether_the_list_was_submitted_by_then() {
        let lists = ListsOfTheGame::default();
        lists.record(LIST, |list| list.work(1));
        lists.closed(LIST);
        // The pass another thread held: it still reaches the submission.
        lists.record(LIST, |list| list.work(2));
        assert_eq!(works(lists.take(LIST)), [1, 2]);
        // After the submission it waits for the next one, and the game begins the list anew first.
        lists.record(LIST, |list| list.work(3));
        lists.begun_anew(LIST);
        lists.record(LIST, |list| list.work(4));
        assert_eq!(works(lists.take(LIST)), [4]);
        assert_eq!(
            lists.out_of_order(),
            OutOfOrder {
                put_after_the_close: 1,
                put_after_the_submission: 1,
                begun_anew_holding_work: 1
            }
        );
    }

    #[test]
    fn a_moment_is_passed_once_every_list_recorded_by_then_is_taken_or_begun_anew() {
        let lists = ListsOfTheGame::default();
        let other = ListObject(0x20);
        assert_eq!(lists.all_taken_up_to(), Moment::BEFORE_ALL_LISTS);
        lists.record(LIST, |list| list.work(1));
        let first = lists.moment();
        lists.record(other, |_| {});
        let second = lists.moment();
        assert!(first < second && lists.all_taken_up_to() < first);
        // Recorded on, the list is still the one from before the first moment.
        lists.record(LIST, |list| list.work(2));
        lists.take(LIST);
        assert!(lists.all_taken_up_to() >= first && lists.all_taken_up_to() < second);
        // Recorded anew, it comes after both moments.
        lists.record(LIST, |list| list.work(3));
        lists.begun_anew(other);
        assert_eq!(lists.all_taken_up_to(), second);
        // Begun and still empty, a list counts for the next moment.
        lists.take(LIST);
        let third = lists.moment();
        assert_eq!(lists.all_taken_up_to(), second);
        lists.take(other);
        assert_eq!(lists.all_taken_up_to(), third);
    }
}
