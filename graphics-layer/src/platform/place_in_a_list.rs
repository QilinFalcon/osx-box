//! Where finished work of the layer goes: to the end of what is recorded so far for a list of
//! the game's. Nothing is committed here; that happens when the game submits the list.
//!
//! The order is the order of the calls: the layer answers the game's functions on the thread
//! that records the list, so a piece put here stands behind everything put for that list
//! before. Every piece waits for all work before it (`metal4_work.m`), so no barrier is asked.
//!
//! What a thread still holds for a list (a run of dispatches, a render pass not ended) is put
//! in by its holder before anything else is put for that list, and by the list itself before
//! a wait and at its close (`Surroundings::put_in_what_is_held_for`).
use super::metal_queue::WorkOfTheLayer;
use super::start::started;
use crate::pass::host::ListObject;
use crate::submission::lists_of_the_game::ListsOfTheGame;
use graphics_layer_metal::native_library::Work;

/// What the work names lives until the GPU has run it; whoever recorded it sees to that
/// (`ListsOfTheGame::moment`).
pub trait PlaceInAList: Sync {
    fn put(&self, list: ListObject, work: Work);
}

impl PlaceInAList for ListsOfTheGame<WorkOfTheLayer> {
    fn put(&self, list: ListObject, work: Work) {
        self.record(list, |list| list.work(WorkOfTheLayer::Recorded(work)));
    }
}

/// The lists of the running game; nothing before the layer has started (`start::start`).
pub fn lists_of_the_running_game() -> Option<&'static dyn PlaceInAList> {
    started().map(|started| &started.queues.lists as &'static dyn PlaceInAList)
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use std::sync::Mutex;

    /// Keeps what was put, in the order it was put.
    #[derive(Default)]
    pub struct PutInLists(pub Mutex<Vec<(ListObject, Work)>>);

    impl PlaceInAList for PutInLists {
        fn put(&self, list: ListObject, work: Work) {
            self.0.lock().expect("not poisoned").push((list, work));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::list::ListRecorder;

    #[test]
    fn work_stands_in_the_list_it_was_put_into_in_the_order_it_was_put() {
        let lists = ListsOfTheGame::default();
        let (one, other) = (ListObject(1), ListObject(2));
        lists.put(one, Work::Compute(ListRecorder::new().finish()));
        lists.put(other, Work::Pass(ListRecorder::new().finish()));
        lists.put(one, Work::Pass(ListRecorder::new().finish()));
        let kinds = |list| -> Vec<&str> {
            let work = lists.take(list).into_parts().into_iter().flat_map(|part| part.work);
            work.map(|work| match work {
                WorkOfTheLayer::Recorded(Work::Compute(_)) => "dispatches",
                WorkOfTheLayer::Recorded(Work::Pass(_)) => "pass",
                other => panic!("{other:?}"),
            })
            .collect()
        };
        assert_eq!(kinds(one), ["dispatches", "pass"]);
        assert_eq!(kinds(other), ["pass"]);
    }
}
