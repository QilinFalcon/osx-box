//! Things of the layer's own library that recorded lists may still name: each goes back to
//! the library once every list recorded by the moment it was let go has run.
//!
//! One owner holds one of these beside what it makes. The safety it keeps: nothing is given
//! back while a list can read or write it.
use crate::platform::start::{Started, started};
use crate::submission::lists_of_the_game::Moment;
use crate::submission::owed::CommitNumber;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub(super) struct GivenBackAfterLists {
    /// By the moment each was let go, the oldest first.
    waiting: Mutex<VecDeque<(Moment, u64)>>,
}

impl GivenBackAfterLists {
    pub(super) const fn new() -> Self {
        Self {
            waiting: Mutex::new(VecDeque::new()),
        }
    }

    fn waiting(&self) -> MutexGuard<'_, VecDeque<(Moment, u64)>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `allocation`, a thing the library made for the caller, is let go: it waits here until
    /// the lists recorded so far have run.
    ///
    /// # Safety
    /// Every list that names `allocation` has been put by now, and none recorded later will
    /// name it. The caller's hold on it passes to this.
    pub(super) unsafe fn let_go(&self, allocation: u64) {
        // The layer has started, or the library could not have made it.
        let Some(started) = started() else { return };
        let moment = started.queues.lists.moment();
        self.waiting().push_back((moment, allocation));
    }

    /// Gives back what the lists have run past. How many went.
    pub(super) fn give_back_what_has_run(&self) -> u64 {
        if self.waiting().is_empty() {
            return 0;
        }
        let Some(Started { queue, queues }) = started() else { return 0 };
        let run = queues.lists_run.run_up_to(CommitNumber(queue.library().progress().finished_commit));
        let mut waiting = self.waiting();
        let mut given_back = 0;
        while let Some((_, allocation)) = waiting.front().copied().filter(|(moment, _)| *moment <= run) {
            waiting.pop_front();
            // SAFETY: let go under the promise of `let_go`, and the lists of then have run.
            unsafe { queue.library().give_back(allocation) };
            given_back += 1;
        }
        given_back
    }

    pub(super) fn waiting_count(&self) -> u64 {
        self.waiting().len() as u64
    }
}
