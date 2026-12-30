//! The game's submissions carried to the Metal queue: commits what may run, pays what has run,
//! and stops for good at the first error of the GPU.

use super::list_parts::ListInParts;
use super::order::{GameQueue, GameState, SubmissionOrder, Submitted, SubmittedList};
use super::owed::{CommitNumber, Fence, Payment};
use super::state_of_the_queues::StateOfTheQueues;
use std::time::Instant;

/// The one Metal queue, as the submitter sees it.
pub trait MetalQueue {
    type Work;
    /// Commits the work, behind all work committed before, and gives the commit's number. Others
    /// commit to the same queue, so the numbers here have gaps. An error means that nothing of
    /// it was committed.
    fn commit(&mut self, work: Vec<Self::Work>, handed_in_at: Instant) -> Result<CommitNumber, Stopped>;
    /// The last commit that has run without an error.
    fn finished(&self) -> CommitNumber;
    fn gpu_error(&self) -> bool;
}

/// The game's side: what it reads and is given.
pub trait Game: GameState {
    fn pay(&self, payment: Payment);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// The GPU reported an error: what ran since is not to be believed.
    GpuError,
    /// A list could not be encoded. Leaving it out would let later lists read what it never wrote.
    NotEncoded,
}

pub struct Submitter<Q: MetalQueue> {
    order: SubmissionOrder<Vec<Q::Work>>,
    queue: Q,
    stopped: Option<Stopped>,
}

impl<Q: MetalQueue> Submitter<Q> {
    pub fn new(queue: Q) -> Self {
        Self {
            order: SubmissionOrder::default(),
            queue,
            stopped: None,
        }
    }

    pub fn list(&mut self, queue: GameQueue, list: ListInParts<Q::Work>) {
        for part in list.into_parts() {
            let part = SubmittedList {
                list: part.work,
                waits: part.waits,
                writes: part.writes,
            };
            self.order.submit(queue, Submitted::List(part));
        }
    }

    pub fn signal(&mut self, queue: GameQueue, fence: Fence, value: u64) {
        self.order.submit(queue, Submitted::Signal { fence, value });
    }

    pub fn wait_for_fence(&mut self, queue: GameQueue, fence: Fence, value: u64) {
        self.order.submit(queue, Submitted::WaitForFence { fence, value });
    }

    /// Called after every submission and whenever a commit has run. Once stopped it commits and
    /// pays nothing more: the game then waits, and whoever runs it is told why.
    pub fn go_on(&mut self, game: &impl Game) -> Result<(), Stopped> {
        self.stopped.map_or(Ok(()), Err)?;
        let went = self.pay_and_commit(game);
        self.stopped = went.err();
        went
    }

    fn pay_and_commit(&mut self, game: &impl Game) -> Result<(), Stopped> {
        let finished = self.queue.finished();
        // Asked after the number, so that an error of a commit up to it is seen.
        if self.queue.gpu_error() {
            return Err(Stopped::GpuError);
        }
        self.order.pay(finished, |payment| game.pay(payment));
        let queue = &mut self.queue;
        let mut last = self.order.last_commit();
        self.order.commit_ready(game, |work: Vec<Q::Work>, handed_in_at| {
            // A list that only waits or writes: what it writes is due with the work before it.
            if !work.is_empty() {
                last = queue.commit(work, handed_in_at)?;
            }
            Ok(last)
        })?;
        // What was only signalled or written just now may be owed for work that has run already.
        self.order.pay(finished, |payment| game.pay(payment));
        Ok(())
    }

    /// What the game's queues stand at now, for the report.
    pub fn state(&self, game: &impl Game) -> StateOfTheQueues {
        self.order.state(game)
    }

    pub fn is_idle(&self) -> bool {
        self.order.is_idle()
    }

    /// Every list handed over is committed, with `last_commit` or an earlier commit.
    pub fn all_submitted_is_committed(&self) -> bool {
        self.order.all_submitted_is_committed()
    }

    pub fn stopped(&self) -> Option<Stopped> {
        self.stopped
    }

    /// The first commit the game is owed something for.
    pub fn next_to_finish(&self) -> Option<CommitNumber> {
        self.order.next_to_finish()
    }

    pub fn last_commit(&self) -> CommitNumber {
        self.order.last_commit()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use graphics_layer_metal::fast_hash::{Map as HashMap};

    use super::*;
    use crate::submission::value_wait::{Comparison, ValuePlace, ValueSize, ValueWait, ValueWrite, WrittenValue};

    #[derive(Default)]
    struct FakeQueue {
        commits: Vec<Vec<u32>>,
        finished: u64,
        gpu_error: bool,
        refuses: Option<u32>,
    }

    impl MetalQueue for FakeQueue {
        type Work = u32;
        fn commit(&mut self, work: Vec<u32>, _: Instant) -> Result<CommitNumber, Stopped> {
            if self.refuses.is_some_and(|refused| work.contains(&refused)) {
                return Err(Stopped::NotEncoded);
            }
            self.commits.push(work);
            Ok(CommitNumber(self.commits.len() as u64))
        }
        fn finished(&self) -> CommitNumber {
            CommitNumber(self.finished)
        }
        fn gpu_error(&self) -> bool {
            self.gpu_error
        }
    }

    #[derive(Default)]
    struct FakeGame {
        memory: RefCell<HashMap<u64, u64>>,
        payments: Cell<u32>,
    }

    impl GameState for FakeGame {
        fn value(&self, place: ValuePlace) -> Option<u64> {
            Some(self.memory.borrow().get(&place.address).copied().unwrap_or(0))
        }
        fn fence(&self, fence: Fence) -> u64 {
            self.memory.borrow().get(&fence.0).copied().unwrap_or(0)
        }
    }

    impl Game for FakeGame {
        fn pay(&self, payment: Payment) {
            self.payments.set(self.payments.get() + 1);
            let (address, value) = match payment {
                Payment::Value(ValueWrite {
                    place,
                    value: WrittenValue::Known(value),
                }) => (place.address, value),
                Payment::Value(_) => panic!("no time is written here"),
                Payment::Fence { fence, value } => (fence.0, value),
            };
            self.memory.borrow_mut().insert(address, value);
        }
    }

    const QUEUES: [GameQueue; 5] = [GameQueue(0), GameQueue(1), GameQueue(2), GameQueue(3), GameQueue(4)];

    fn place(address: u64) -> ValuePlace {
        ValuePlace {
            address,
            size: ValueSize::EightBytes,
        }
    }

    fn wait(address: u64, reference: u64) -> ValueWait {
        ValueWait {
            place: place(address),
            comparison: Comparison::GreaterOrEqual,
            mask: u64::MAX,
            reference,
        }
    }

    fn write(address: u64, value: u64) -> ValueWrite {
        ValueWrite {
            place: place(address),
            value: WrittenValue::Known(value),
        }
    }

    fn of_work(work: u32) -> ListInParts<u32> {
        let mut list = ListInParts::default();
        list.work(work);
        list
    }

    #[test]
    fn two_queues_that_wait_for_each_other_in_turn_run_without_the_cpu() {
        let mut submitter = Submitter::new(FakeQueue::default());
        let game = FakeGame::default();
        let mut graphics = of_work(1);
        graphics.write_behind_the_work(write(0x10, 1));
        graphics.wait(wait(0x20, 1));
        graphics.work(3);
        let mut compute = ListInParts::default();
        compute.wait(wait(0x10, 1));
        compute.work(2);
        compute.write_behind_the_work(write(0x20, 1));
        submitter.list(QUEUES[0], graphics);
        submitter.list(QUEUES[1], compute);
        assert_eq!(submitter.go_on(&game), Ok(()));
        assert_eq!(submitter.queue.commits, [[1], [2], [3]]);
        assert_eq!(game.payments.get(), 0);
    }

    #[test]
    fn after_an_error_nothing_is_paid_or_committed_any_more() {
        let mut submitter = Submitter::new(FakeQueue::default());
        let game = FakeGame::default();
        submitter.list(QUEUES[0], of_work(1));
        submitter.signal(QUEUES[0], Fence(0x99), 1);
        assert_eq!(submitter.go_on(&game), Ok(()));
        submitter.queue.finished = 1;
        submitter.queue.gpu_error = true;
        submitter.list(QUEUES[0], of_work(2));
        assert_eq!(submitter.go_on(&game), Err(Stopped::GpuError));
        submitter.queue.gpu_error = false;
        assert_eq!(submitter.go_on(&game), Err(Stopped::GpuError));
        assert_eq!((submitter.queue.commits.len(), game.payments.get()), (1, 0));
    }

    #[test]
    fn a_list_that_cannot_be_encoded_stops_what_stands_behind_it() {
        let mut submitter = Submitter::new(FakeQueue {
            refuses: Some(2),
            ..FakeQueue::default()
        });
        let game = FakeGame::default();
        for work in 1..=3 {
            submitter.list(QUEUES[0], of_work(work));
        }
        assert_eq!(submitter.go_on(&game), Err(Stopped::NotEncoded));
        assert_eq!(submitter.queue.commits, [[1]]);
    }

    /// Five queues, each list waiting for a random earlier list of any queue: every list runs
    /// once, behind the list it waits for, and in the order of its own queue.
    #[test]
    fn random_waits_are_kept_whenever_the_gpu_finishes() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        for _ in 0..50 {
            let mut submitter = Submitter::new(FakeQueue::default());
            let game = FakeGame::default();
            let count = 200_u32;
            let mut of_queue = Vec::new();
            let mut waits_for = Vec::new();
            // Handed over from the last to the first in blocks, so that waits come before writers.
            let mut lists: Vec<(GameQueue, ListInParts<u32>)> = Vec::new();
            for index in 0..count {
                let queue = QUEUES[random(5) as usize];
                let mut list = ListInParts::default();
                let earlier = (index > 0 && random(3) == 0).then(|| random(u64::from(index)) as u32);
                if let Some(earlier) = earlier {
                    list.wait(wait(0x1_0000 + u64::from(earlier) * 8, 1));
                }
                list.work(index);
                list.write_behind_the_work(write(0x1_0000 + u64::from(index) * 8, 1));
                of_queue.push(queue);
                waits_for.push(earlier);
                lists.push((queue, list));
            }
            for queue in QUEUES.iter().rev() {
                for (_, list) in lists.iter().filter(|(of, _)| of == queue) {
                    submitter.list(*queue, list.clone());
                    submitter.queue.finished = random(submitter.queue.commits.len() as u64 + 1).max(submitter.queue.finished);
                    submitter.go_on(&game).expect("no error");
                }
            }
            submitter.queue.finished = u64::from(count);
            submitter.go_on(&game).expect("no error");
            assert!(submitter.is_idle());
            assert_eq!(submitter.last_commit(), CommitNumber(u64::from(count)));
            let ran: Vec<u32> = submitter.queue.commits.iter().map(|work| work[0]).collect();
            let place_of = |list: u32| ran.iter().position(|&other| other == list).expect("every list runs");
            for index in 0..count {
                if let Some(earlier) = waits_for[index as usize] {
                    assert!(place_of(earlier) < place_of(index));
                }
            }
            for queue in QUEUES {
                let own: Vec<u32> = ran.iter().copied().filter(|&list| of_queue[list as usize] == queue).collect();
                assert!(own.is_sorted());
            }
        }
    }
}
