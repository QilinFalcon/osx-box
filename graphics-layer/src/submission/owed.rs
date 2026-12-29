//! What the game is owed for lists it submitted: values in its memory and fences, paid in the
//! order of the commits once the GPU has run them. Until then they are known here, so a list that
//! waits for one can be committed behind its writer without the CPU in between.

use std::collections::VecDeque;

use super::value_wait::{ValueWait, ValueWrite};

/// The game's name for a fence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fence(pub u64);

/// The number of a commit: the value the queue's event reaches once the commit has run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CommitNumber(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payment {
    Value(ValueWrite),
    Fence { fence: Fence, value: u64 },
}

/// What the commits still running say about a wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaidByTheCommitted {
    /// None of them writes there: the game's memory has the answer.
    Nothing,
    Holds,
    /// The last of them to write there leaves a value the wait does not hold for, or writes only
    /// a part of it, or a value not known before: known once it is paid.
    NotYet,
}

/// The number of a commit that is being put together: what is owed for it is owed for no
/// commit that has run, until `Owed::number_the_commit` gives it its number.
const NOT_YET_NUMBERED: CommitNumber = CommitNumber(u64::MAX);

#[derive(Default)]
pub struct Owed {
    payments: VecDeque<(CommitNumber, Payment)>,
}

impl Owed {
    pub fn owe(&mut self, commit: CommitNumber, payment: Payment) {
        debug_assert!(
            self.payments.back().is_none_or(|(last, _)| *last <= commit),
            "commits are numbered in their order"
        );
        self.payments.push_back((commit, payment));
    }

    /// Owed for the commit being put together, behind everything owed so far.
    pub fn owe_for_the_next_commit(&mut self, payment: Payment) {
        self.payments.push_back((NOT_YET_NUMBERED, payment));
    }

    /// The commit put together was made as `commit`.
    pub fn number_the_commit(&mut self, commit: CommitNumber) {
        for (number, _) in self.payments.iter_mut().rev().take_while(|(number, _)| *number == NOT_YET_NUMBERED) {
            *number = commit;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.payments.is_empty()
    }

    pub fn count(&self) -> usize {
        self.payments.len()
    }

    pub fn first_commit(&self) -> Option<CommitNumber> {
        self.payments.front().map(|(commit, _)| *commit)
    }

    /// The first payment of a commit that has run. One at a time: a payment is taken out only
    /// when it is made, so a wait never finds it neither here nor in the game's memory.
    pub fn next_due(&self, finished: CommitNumber) -> Option<Payment> {
        self.payments
            .front()
            .filter(|(commit, _)| *commit <= finished)
            .map(|(_, payment)| *payment)
    }

    pub fn paid(&mut self) {
        self.payments.pop_front();
    }

    pub fn says_of(&self, wait: &ValueWait) -> SaidByTheCommitted {
        let last_write = self.payments.iter().rev().find_map(|(_, payment)| match payment {
            Payment::Value(write) if write.place.overlaps(wait.place) => Some(write),
            _ => None,
        });
        match last_write {
            None => SaidByTheCommitted::Nothing,
            Some(write) if write.is_known_to_meet(wait) => SaidByTheCommitted::Holds,
            Some(_) => SaidByTheCommitted::NotYet,
        }
    }

    /// The highest value the commits still running bring the fence to.
    pub fn fence_will_reach(&self, fence: Fence) -> Option<u64> {
        self.payments
            .iter()
            .filter_map(|(_, payment)| match payment {
                Payment::Fence { fence: signalled, value } if *signalled == fence => Some(*value),
                _ => None,
            })
            .max()
    }
}
