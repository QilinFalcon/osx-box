//! The game's queues in one order. Metal gets one queue; each queue of the game keeps its own
//! order, and only the interleaving of the queues is chosen here. Every commit waits for all
//! work before it, so a list may be committed as soon as its writer is.

use std::collections::VecDeque;
use std::time::Instant;

use super::owed::{CommitNumber, Fence, Owed, Payment, SaidByTheCommitted};
use super::state_of_the_queues::{LastSignal, StateOfAQueue, StateOfTheQueues, WaitsFor};
use super::value_wait::{ValuePlace, ValueWait, ValueWrite};

/// The game's name for one of its queues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameQueue(pub u64);

/// A list, or the part of one between two of its waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmittedList<L> {
    pub list: L,
    pub waits: Vec<ValueWait>,
    pub writes: Vec<ValueWrite>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Submitted<L> {
    List(SubmittedList<L>),
    Signal { fence: Fence, value: u64 },
    WaitForFence { fence: Fence, value: u64 },
}

/// What of the game's state decides whether a wait holds.
pub trait GameState {
    /// The value there now, or nothing where the memory cannot be read.
    fn value(&self, place: ValuePlace) -> Option<u64>;
    fn fence(&self, fence: Fence) -> u64;
}

pub struct SubmissionOrder<L> {
    queues: Vec<QueueOfTheGame<L>>,
    owed: Owed,
    last_commit: CommitNumber,
}

struct QueueOfTheGame<L> {
    name: GameQueue,
    submitted: VecDeque<Submitted<L>>,
    /// When each of `submitted` was handed in, in the same order.
    handed_in_at: VecDeque<Instant>,
    lists_handed_in: u64,
    signals_handed_in: u64,
    taken: u64,
    last_signal: Option<(Fence, u64, Instant)>,
}

impl<L> Default for SubmissionOrder<L> {
    fn default() -> Self {
        Self {
            queues: Vec::new(),
            owed: Owed::default(),
            last_commit: CommitNumber::default(),
        }
    }
}

impl<L> SubmissionOrder<L> {
    pub fn submit(&mut self, queue: GameQueue, submitted: Submitted<L>) {
        let place = match self.queues.iter().position(|known| known.name == queue) {
            Some(place) => place,
            None => {
                self.queues.push(QueueOfTheGame {
                    name: queue,
                    submitted: VecDeque::new(),
                    handed_in_at: VecDeque::new(),
                    lists_handed_in: 0,
                    signals_handed_in: 0,
                    taken: 0,
                    last_signal: None,
                });
                self.queues.len() - 1
            }
        };
        let queue = &mut self.queues[place];
        let now = Instant::now();
        match &submitted {
            Submitted::List(_) => queue.lists_handed_in += 1,
            Submitted::Signal { fence, value } => {
                queue.signals_handed_in += 1;
                queue.last_signal = Some((*fence, *value, now));
            }
            Submitted::WaitForFence { .. } => {}
        }
        queue.submitted.push_back(submitted);
        queue.handed_in_at.push_back(now);
    }

    /// What the queues stand at now, for the report.
    pub fn state(&self, state: &impl GameState) -> StateOfTheQueues {
        let now = Instant::now();
        let queues = self.queues.iter().enumerate().map(|(place, queue)| StateOfAQueue {
            name: queue.name,
            lists_handed_in: queue.lists_handed_in,
            signals_handed_in: queue.signals_handed_in,
            taken: queue.taken,
            waiting: queue.submitted.len(),
            first_waits: queue
                .handed_in_at
                .front()
                .map(|at| (self.what_the_head_waits_for(place, state), now.duration_since(*at))),
            last_signal: queue.last_signal.map(|(fence, asked, at)| LastSignal {
                fence,
                asked,
                reached: state.fence(fence),
                asked_before: now.duration_since(at),
            }),
        });
        StateOfTheQueues {
            queues: queues.collect(),
            owed: self.owed.count(),
            first_owed_for: self.owed.first_commit(),
            last_commit: self.last_commit,
        }
    }

    fn what_the_head_waits_for(&self, place: usize, state: &impl GameState) -> WaitsFor {
        match self.queues[place].submitted.front() {
            Some(Submitted::WaitForFence { fence, value }) if !self.head_is_met(place, state) => WaitsFor::Fence {
                fence: *fence,
                value: *value,
                reached: state.fence(*fence),
            },
            Some(Submitted::List(list)) => {
                let unmet = list.waits.iter().find_map(|wait| match self.owed.says_of(wait) {
                    SaidByTheCommitted::Holds => None,
                    SaidByTheCommitted::NotYet => Some(WaitsFor::Value {
                        wait: *wait,
                        there_now: state.value(wait.place),
                        a_commit_writes_it: true,
                    }),
                    SaidByTheCommitted::Nothing => {
                        let there_now = state.value(wait.place);
                        (!there_now.is_some_and(|value| wait.holds_for(value))).then_some(WaitsFor::Value {
                            wait: *wait,
                            there_now,
                            a_commit_writes_it: false,
                        })
                    }
                });
                unmet.unwrap_or(WaitsFor::Nothing)
            }
            _ => WaitsFor::Nothing,
        }
    }

    /// Commits every list that may run now. `commit` is told when the list was handed in, and
    /// gives the number the Metal queue has for its commit; a list it refuses ends this, and nothing behind that list is touched.
    pub fn commit_ready<E>(&mut self, state: &impl GameState, mut commit: impl FnMut(L, Instant) -> Result<CommitNumber, E>) -> Result<(), E> {
        loop {
            let mut moved = false;
            for place in 0..self.queues.len() {
                while self.head_is_met(place, state) {
                    self.take_head(place, &mut commit)?;
                    moved = true;
                }
            }
            if !moved {
                return Ok(());
            }
        }
    }

    /// As `commit_ready`, with every list that may run now in ONE commit, in the order they would
    /// have been committed in. A list behind a write of the same commit goes with it, as it would
    /// have gone behind it. `commit` is told when the first of them was handed in. What they owe
    /// is paid when the whole commit has run.
    /// `at_most`: how many lists go into the commit; what else may run stays for the next call.
    pub fn commit_ready_together<E>(&mut self, state: &impl GameState, at_most: usize, commit: impl FnOnce(Vec<L>, Instant) -> Result<CommitNumber, E>) -> Result<(), E> {
        let mut lists = Vec::new();
        let mut first_handed_in_at: Option<Instant> = None;
        loop {
            let mut moved = false;
            for place in 0..self.queues.len() {
                while lists.len() < at_most && self.head_is_met(place, state) {
                    let queue = &mut self.queues[place];
                    let handed_in_at = queue.handed_in_at.pop_front().unwrap_or_else(Instant::now);
                    queue.taken += 1;
                    match queue.submitted.pop_front() {
                        Some(Submitted::List(list)) => {
                            first_handed_in_at = Some(first_handed_in_at.map_or(handed_in_at, |first| first.min(handed_in_at)));
                            lists.push(list.list);
                            for write in list.writes {
                                self.owed.owe_for_the_next_commit(Payment::Value(write));
                            }
                        }
                        Some(Submitted::Signal { fence, value }) if lists.is_empty() => self.owed.owe(self.last_commit, Payment::Fence { fence, value }),
                        Some(Submitted::Signal { fence, value }) => self.owed.owe_for_the_next_commit(Payment::Fence { fence, value }),
                        Some(Submitted::WaitForFence { .. }) | None => {}
                    }
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        if let Some(handed_in_at) = first_handed_in_at {
            self.last_commit = commit(lists, handed_in_at)?;
            self.owed.number_the_commit(self.last_commit);
        }
        Ok(())
    }

    /// Pays what the finished commits owe. `pay` makes each payment before it is forgotten here.
    pub fn pay(&mut self, finished: CommitNumber, mut pay: impl FnMut(Payment)) {
        while let Some(payment) = self.owed.next_due(finished) {
            pay(payment);
            self.owed.paid();
        }
    }

    pub fn next_to_finish(&self) -> Option<CommitNumber> {
        self.owed.first_commit()
    }

    pub fn last_commit(&self) -> CommitNumber {
        self.last_commit
    }

    pub fn is_idle(&self) -> bool {
        self.owed.is_empty() && self.all_submitted_is_committed()
    }

    /// Nothing submitted waits for its commit.
    pub fn all_submitted_is_committed(&self) -> bool {
        self.queues.iter().all(|queue| queue.submitted.is_empty())
    }

    fn head_is_met(&self, place: usize, state: &impl GameState) -> bool {
        match self.queues[place].submitted.front() {
            None => false,
            Some(Submitted::Signal { .. }) => true,
            Some(Submitted::WaitForFence { fence, value }) => {
                state.fence(*fence) >= *value || self.owed.fence_will_reach(*fence).is_some_and(|reached| reached >= *value)
            }
            Some(Submitted::List(list)) => list.waits.iter().all(|wait| match self.owed.says_of(wait) {
                SaidByTheCommitted::Holds => true,
                SaidByTheCommitted::Nothing => state.value(wait.place).is_some_and(|value| wait.holds_for(value)),
                SaidByTheCommitted::NotYet => false,
            }),
        }
    }

    fn take_head<E>(&mut self, place: usize, commit: &mut impl FnMut(L, Instant) -> Result<CommitNumber, E>) -> Result<(), E> {
        let queue = &mut self.queues[place];
        let handed_in_at = queue.handed_in_at.pop_front().unwrap_or_else(Instant::now);
        queue.taken += 1;
        match queue.submitted.pop_front() {
            Some(Submitted::List(list)) => {
                self.last_commit = commit(list.list, handed_in_at)?;
                for write in list.writes {
                    self.owed.owe(self.last_commit, Payment::Value(write));
                }
            }
            // Behind everything committed so far, which holds the queue's own lists before it.
            Some(Submitted::Signal { fence, value }) => self.owed.owe(self.last_commit, Payment::Fence { fence, value }),
            Some(Submitted::WaitForFence { .. }) | None => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;
    use crate::submission::value_wait::{Comparison, ValueSize, WrittenValue};

    const GRAPHICS: GameQueue = GameQueue(1);
    const COMPUTE: GameQueue = GameQueue(2);
    const FENCE: Fence = Fence(7);
    const WORD: ValuePlace = ValuePlace {
        address: 0x1000,
        size: ValueSize::EightBytes,
    };

    #[derive(Default)]
    struct Game {
        memory: RefCell<HashMap<u64, u64>>,
        fences: RefCell<HashMap<u64, u64>>,
    }

    impl Game {
        fn take(&self, payment: Payment) {
            match payment {
                Payment::Value(write) => {
                    let WrittenValue::Known(value) = write.value else {
                        panic!("no time is written here")
                    };
                    self.memory.borrow_mut().insert(write.place.address, value);
                }
                Payment::Fence { fence, value } => drop(self.fences.borrow_mut().insert(fence.0, value)),
            }
        }
    }

    impl GameState for Game {
        fn value(&self, place: ValuePlace) -> Option<u64> {
            Some(self.memory.borrow().get(&place.address).copied().unwrap_or(0))
        }
        fn fence(&self, fence: Fence) -> u64 {
            self.fences.borrow().get(&fence.0).copied().unwrap_or(0)
        }
    }

    fn at_least(reference: u64) -> ValueWait {
        ValueWait {
            place: WORD,
            comparison: Comparison::GreaterOrEqual,
            mask: u64::MAX,
            reference,
        }
    }

    fn list(name: &'static str, waits: &[ValueWait], writes: &[u64]) -> Submitted<&'static str> {
        let writes = writes
            .iter()
            .map(|&value| ValueWrite {
                place: WORD,
                value: WrittenValue::Known(value),
            })
            .collect();
        Submitted::List(SubmittedList {
            list: name,
            waits: waits.to_vec(),
            writes,
        })
    }

    /// The lists committed now, numbered on from what was committed before.
    fn all(order: &mut SubmissionOrder<&'static str>, game: &Game) -> Vec<&'static str> {
        let mut committed = Vec::new();
        let first = order.last_commit().0;
        let went = order.commit_ready(game, |list, _| {
            committed.push(list);
            Ok::<_, std::convert::Infallible>(CommitNumber(first + committed.len() as u64))
        });
        assert_eq!(went, Ok(()));
        committed
    }

    #[test]
    fn a_waiting_list_goes_behind_its_writer_without_the_cpu() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        order.submit(COMPUTE, list("reads", &[at_least(5)], &[]));
        assert_eq!(all(&mut order, &game), [""; 0]);
        order.submit(GRAPHICS, list("writes", &[], &[5]));
        assert_eq!(all(&mut order, &game), ["writes", "reads"]);
    }

    #[test]
    fn a_queue_never_overtakes_itself() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        order.submit(COMPUTE, list("waits", &[at_least(1)], &[]));
        order.submit(COMPUTE, list("free", &[], &[]));
        order.submit(GRAPHICS, list("other", &[], &[]));
        assert_eq!(all(&mut order, &game), ["other"]);
    }

    #[test]
    fn the_last_write_decides_and_not_an_earlier_one() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        order.submit(GRAPHICS, list("five", &[], &[5]));
        order.submit(GRAPHICS, list("one", &[], &[1]));
        order.submit(GRAPHICS, list("waits", &[at_least(5)], &[]));
        assert_eq!(all(&mut order, &game), ["five", "one"]);
    }

    #[test]
    fn a_write_of_a_part_is_waited_out() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        let half = ValuePlace {
            address: WORD.address + 4,
            size: ValueSize::FourBytes,
        };
        let write = ValueWrite {
            place: half,
            value: WrittenValue::Known(u64::MAX),
        };
        order.submit(
            GRAPHICS,
            Submitted::List(SubmittedList {
                list: "half",
                waits: vec![],
                writes: vec![write],
            }),
        );
        order.submit(COMPUTE, list("waits", &[at_least(0)], &[]));
        assert_eq!(all(&mut order, &game), ["half"]);
        order.pay(CommitNumber(1), |payment| game.take(payment));
        assert_eq!(all(&mut order, &game), ["waits"]);
    }

    #[test]
    fn nothing_is_paid_before_its_commit_has_run_and_all_in_order() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        order.submit(GRAPHICS, list("a", &[], &[1]));
        order.submit(GRAPHICS, Submitted::Signal { fence: FENCE, value: 1 });
        order.submit(GRAPHICS, list("b", &[], &[2]));
        order.submit(GRAPHICS, Submitted::Signal { fence: FENCE, value: 2 });
        all(&mut order, &game);
        order.pay(CommitNumber(0), |_| panic!("no commit has run"));
        order.pay(CommitNumber(1), |payment| game.take(payment));
        assert_eq!((game.value(WORD), game.fence(FENCE)), (Some(1), 1));
        assert!(!order.is_idle());
        order.pay(CommitNumber(2), |payment| game.take(payment));
        assert_eq!((game.value(WORD), game.fence(FENCE)), (Some(2), 2));
        assert!(order.is_idle());
    }

    #[test]
    fn a_fence_met_by_running_work_lets_the_next_list_go() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        order.submit(COMPUTE, Submitted::WaitForFence { fence: FENCE, value: 3 });
        order.submit(COMPUTE, list("after", &[], &[]));
        order.submit(COMPUTE, list("later", &[], &[]));
        assert_eq!(all(&mut order, &game), [""; 0]);
        order.submit(GRAPHICS, list("before", &[], &[]));
        order.submit(GRAPHICS, Submitted::Signal { fence: FENCE, value: 3 });
        assert_eq!(all(&mut order, &game), ["before", "after", "later"]);
    }

    #[test]
    fn a_wait_already_met_in_memory_holds_nothing_back() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        game.memory.borrow_mut().insert(WORD.address, 9);
        order.submit(COMPUTE, list("reads", &[at_least(5)], &[]));
        assert_eq!(all(&mut order, &game), ["reads"]);
    }

    #[test]
    fn a_payment_waits_for_the_number_the_queue_gave() {
        let (mut order, game) = (SubmissionOrder::default(), Game::default());
        order.submit(GRAPHICS, list("a", &[], &[1]));
        // Others committed to the same queue in between.
        assert_eq!(order.commit_ready(&game, |_, _| Ok::<_, ()>(CommitNumber(8))), Ok(()));
        order.pay(CommitNumber(7), |_| panic!("it has not run"));
        order.pay(CommitNumber(8), |payment| game.take(payment));
        assert_eq!(game.value(WORD), Some(1));
    }
}
