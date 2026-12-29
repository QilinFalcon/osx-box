//! What stands around the game's queues in the game: its memory, its fences, the window's
//! frames, and the GPU's progress.
use super::fence_object::FenceObject;
use super::game_queues::Surroundings;
use super::games_window::GamesWindow;
use super::metal_queue::{OneQueue, WorkOfTheLayer};
use super::page_mappings::{PagesShown, ShowPages};
use super::present::Presenting;
use super::system;
use crate::pass::counted_queries::AskedOfQueries;
use crate::pass::host::ListObject;
use crate::submission::order::GameState;
use crate::submission::owed::{CommitNumber, Fence, Payment};
use crate::submission::submitter::{Game, Stopped};
use crate::submission::value_wait::{ValuePlace, ValueSize, WrittenValue};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

pub struct AroundTheQueues {
    pub queue: &'static OneQueue,
    pub presenting: Presenting,
    pub window: GamesWindow,
    pub show_pages: ShowPages,
    /// Runs of pages the game asked for that its loader could not show.
    pub runs_of_pages_not_shown: AtomicU64,
}

/// The game named the place for the GPU to read or write, in memory both see.
fn read(place: ValuePlace) -> u64 {
    unsafe {
        match place.size {
            ValueSize::FourBytes => (*(place.address as *const AtomicU32)).load(Ordering::Acquire).into(),
            ValueSize::EightBytes => (*(place.address as *const AtomicU64)).load(Ordering::Acquire),
        }
    }
}

/// As `read`. Of a value for four bytes the lower half is written.
fn write(place: ValuePlace, value: u64) {
    unsafe {
        match place.size {
            ValueSize::FourBytes => (*(place.address as *const AtomicU32)).store(value as u32, Ordering::Release),
            ValueSize::EightBytes => (*(place.address as *const AtomicU64)).store(value, Ordering::Release),
        }
    }
}

fn is_a_place(place: ValuePlace) -> bool {
    place.address != 0 && place.address.is_multiple_of(place.size.byte_count())
}

impl GameState for AroundTheQueues {
    fn value(&self, place: ValuePlace) -> Option<u64> {
        is_a_place(place).then(|| read(place))
    }

    fn fence(&self, fence: Fence) -> u64 {
        // SAFETY: every fence the game has is the layer's.
        unsafe { FenceObject::of(fence) }.value()
    }
}

impl Game for AroundTheQueues {
    /// The GPU has no clock of its own for the game: a queue tells the processor's frequency
    /// for it, so both times are the processor's, taken when the work is seen to have run.
    fn pay(&self, payment: Payment) {
        match payment {
            Payment::Fence { fence, value } => {
                // What the work behind the fence read back for the CPU is in the game's
                // memory before the game sees the fence moved.
                crate::live::rows_read_back::write_those_whose_lists_have_run();
                // SAFETY: as above.
                unsafe { FenceObject::of(fence) }.signal(value)
            }
            Payment::Value(due) if is_a_place(due.place) => write(
                due.place,
                match due.value {
                    WrittenValue::Known(value) => value,
                    WrittenValue::TimeOfTheGpu | WrittenValue::TimeOfTheProcessor => system::ticks(),
                },
            ),
            Payment::Value(_) => {}
        }
    }
}

impl Surroundings for AroundTheQueues {
    type Work = WorkOfTheLayer;

    fn frame(&self, plane_count: u32, planes: *const c_void) -> Option<WorkOfTheLayer> {
        if !self
            .window
            .is_there(system::window_of_the_game, |window| self.queue.library().use_window(window))
        {
            return None;
        }
        // SAFETY: called with what the game gave its present, during that call.
        unsafe { self.presenting.frame(plane_count, planes) }.map(WorkOfTheLayer::Frame)
    }

    fn wait_for(&self, commit: CommitNumber, at_most: Duration) -> bool {
        self.queue.has_run(commit, at_most)
    }

    fn wait_for_the_frame_shown_last(&self, at_most: Duration) {
        self.queue.has_run(self.queue.frame_shown_last(), at_most);
    }

    fn stopped(&self, why: Stopped) {
        let said = self.queue.why_it_stopped();
        system::say(&format!(
            "the layer commits nothing more: {why:?}{}{said}",
            if said.is_empty() { "" } else { ": " }
        ));
    }

    fn put_in_what_is_held_for(&self, list: ListObject) {
        crate::rays::calls_that_belong_together::something_else_follows();
        crate::live::compute_pass::put_in_what_this_thread_holds_for(list);
    }

    fn copy_bytes(&self, list: ListObject, target: u64, source: u64, byte_count: u64) {
        crate::live::copies_between_addresses::asked_of_a_list(list, target, source, byte_count);
    }

    fn order_is_asked(&self, _: ListObject) {
        crate::live::compute_pass::order_is_asked_on_this_thread();
    }

    fn queries(&self, list: ListObject, asked: AskedOfQueries) {
        crate::live::occlusion_counts::asked_of_a_list(list, asked);
    }

    fn write_results_of_what_has_run(&self) {
        crate::live::occlusion_counts::write_results_of_what_has_run();
    }

    fn commits_may_have_run(&self) {
        crate::rays::live::commits_finished();
        crate::live::memory_of_the_game::commits_may_have_run();
        crate::live::target_textures_of_the_layer::commits_may_have_run();
        crate::live::written_depth_planes::commits_may_have_run();
    }

    fn time_frequency(&self) -> u64 {
        system::ticks_a_second()
    }

    /// A run that could not be shown is counted and said the first time: the game's bytes
    /// there are then not the ones it meant, and the texture over them shows it.
    fn show_pages(&self, pages: &[PagesShown]) {
        for run in pages {
            if !(self.show_pages)(run.at, run.byte_count, run.pages_at.unwrap_or(0))
                && self.runs_of_pages_not_shown.fetch_add(1, Ordering::Relaxed) == 0
            {
                system::say(&format!(
                    "the game's loader could not show pages at {:#x} ({:#x} bytes); such runs are counted from here on",
                    run.at, run.byte_count
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_of_four_bytes_leaves_its_neighbour() {
        let words = [AtomicU32::new(1), AtomicU32::new(2)];
        let place = ValuePlace {
            address: words[0].as_ptr() as u64,
            size: ValueSize::FourBytes,
        };
        write(place, 0xAAAA_BBBB_0000_0007);
        assert_eq!((read(place), words[1].load(Ordering::Relaxed)), (7, 2));
        assert!(!is_a_place(ValuePlace {
            address: place.address + 2,
            ..place
        }));
    }
}
