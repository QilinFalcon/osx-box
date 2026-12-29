//! Clears the layer has a pass for and has not put into the game's list yet: each waits for
//! what the list goes on with.
//!
//! When that is a pass of the layer that keeps the cleared part of the cleared texture at its
//! start, the clear becomes the start of that pass (`crate::pass::clear_pass::started_by_the_clear`)
//! and its own pass is never put: nothing stands between the two in the list, so nothing can
//! read the target between them, and the start of a Metal pass clears what the pass of the
//! clear alone cleared. A pass alone writes every pixel of the target out and the pass after
//! it reads them all in again; the start of a pass does neither.
//!
//! Anything else the list goes on with, and its close, puts the clears in first, where the
//! game ran them. A thread holds a pass or a run of dispatches only from after the clears on,
//! since a clear puts in what the thread held (`super::compute_pass::put_in_what_this_thread_holds_for`).
use crate::pass::host::ListObject;
use crate::pass::render_run::RenderRun;
use crate::platform::place_in_a_list::PlaceInAList;
use crate::report::tally::Tally;
use graphics_layer_metal::list::RecordedList;
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::render_pass::PassTargets;
use std::cell::RefCell;

struct Waiting {
    list: ListObject,
    lists: &'static dyn PlaceInAList,
    targets: PassTargets,
    pass: RecordedList,
}

thread_local! {
    static WAITING: RefCell<Vec<Waiting>> = const { RefCell::new(Vec::new()) };
}

pub(super) const COUNT_NAMES: [&str; 3] = [
    "clears that became the start of the pass after them",
    "clears put as a pass alone: something else followed in the list",
    "clears put as a pass alone: the pass after them does not keep the target at its start",
];
const TAKEN_OVER: usize = 0;
const ALONE_OTHER_WORK: usize = 1;
const ALONE_ANOTHER_START: usize = 2;

static OUTCOMES: Tally<{ COUNT_NAMES.len() }> = Tally::new();

pub(super) fn counts() -> impl Iterator<Item = (&'static str, u64)> {
    COUNT_NAMES.into_iter().enumerate().map(|(index, name)| (name, OUTCOMES.count_of(index)))
}

fn of(list: ListObject) -> Vec<Waiting> {
    WAITING.with_borrow_mut(|waiting| {
        if waiting.iter().all(|clear| clear.list != list) {
            return Vec::new();
        }
        let (of_the_list, others) = std::mem::take(waiting).into_iter().partition(|clear| clear.list == list);
        *waiting = others;
        of_the_list
    })
}

/// A clear of `targets` whose pass alone is `pass` waits for what `list` goes on with.
pub(super) fn hold(lists: &'static dyn PlaceInAList, list: ListObject, targets: PassTargets, pass: RecordedList) {
    // Way 1 of a `trial of 2 ways`: every clear is a pass alone, as it was before.
    if crate::frame_book::trial::is_in_way(1) {
        lists.put(list, Work::Pass(pass));
        OUTCOMES.record(ALONE_OTHER_WORK);
        return;
    }
    WAITING.with_borrow_mut(|waiting| waiting.push(Waiting { list, lists, targets, pass }));
}

/// Work that is no pass of the layer's is next in `list`, or the list closes: the clears that
/// wait for it go in first.
pub(super) fn put_those_of(list: ListObject) {
    for clear in of(list) {
        clear.lists.put(clear.list, Work::Pass(clear.pass));
        OUTCOMES.record(ALONE_OTHER_WORK);
    }
}

/// The pass `run` is next in `list`: every clear that waits for the list becomes its start, or
/// goes in before it.
pub(super) fn before_the_pass(list: ListObject, run: &mut RenderRun) {
    for clear in of(list) {
        if run.starts_with_the_clear(&clear.targets) {
            OUTCOMES.record(TAKEN_OVER);
        } else {
            clear.lists.put(clear.list, Work::Pass(clear.pass));
            OUTCOMES.record(ALONE_ANOTHER_START);
        }
    }
}
