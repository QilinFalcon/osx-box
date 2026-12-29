//! How far the game's lists have run, counted in moments of their recording: what a list may
//! name is let go by this, since the commit a recorded list will run with has no number yet.
//!
//! Whoever commits says, whenever nothing submitted waits, up to which moment every list is
//! committed and with which commit at the latest. Once the GPU has run that commit, everything
//! recorded up to that moment has run.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::lists_of_the_game::Moment;
use super::owed::CommitNumber;

#[derive(Default)]
struct Told {
    /// Moments and commits both rising.
    committed: VecDeque<(Moment, CommitNumber)>,
    run: Moment,
}

#[derive(Default)]
pub struct ListsRun {
    told: Mutex<Told>,
}

impl ListsRun {
    /// Every list that had something recorded at `up_to` or before is committed with `by` or an
    /// earlier commit, or was begun anew and never runs. Told in the order of the commits.
    pub fn committed(&self, up_to: Moment, by: CommitNumber) {
        let mut told = self.told();
        let last = told.committed.back().map_or(told.run, |(moment, _)| *moment);
        // The same moment again comes with a later commit, which says less.
        if up_to > last {
            told.committed.push_back((up_to, by));
        }
    }

    /// The last moment up to which everything recorded has run, the GPU having run `finished`.
    pub fn run_up_to(&self, finished: CommitNumber) -> Moment {
        let mut told = self.told();
        while let Some((moment, _)) = told.committed.pop_front_if(|(_, by)| *by <= finished) {
            told.run = moment;
        }
        told.run
    }

    fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_has_run_once_the_commit_it_was_told_with_first_has() {
        let lists = ListsRun::default();
        assert_eq!(lists.run_up_to(CommitNumber(100)), Moment::BEFORE_ALL_LISTS);
        lists.committed(Moment(3), CommitNumber(10));
        lists.committed(Moment(3), CommitNumber(12));
        lists.committed(Moment(5), CommitNumber(14));
        assert_eq!(lists.run_up_to(CommitNumber(9)), Moment(0));
        assert_eq!(lists.run_up_to(CommitNumber(10)), Moment(3));
        assert_eq!(lists.run_up_to(CommitNumber(13)), Moment(3));
        // What has run stays run, whatever is asked or told later.
        lists.committed(Moment(4), CommitNumber(20));
        assert_eq!(lists.run_up_to(CommitNumber(14)), Moment(5));
        assert_eq!(lists.run_up_to(CommitNumber(0)), Moment(5));
    }
}
