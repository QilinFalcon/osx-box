//! The game's queues answered by the layer: what the game submits, signals and presents goes, in
//! its order, to the one Metal queue, and what the GPU has run is paid by a thread of its own.
//!
//! Nothing here waits inside a call of the game's. A list that must wait stays in its queue; a
//! frame does too, since the list that lets it go may be the next the same thread submits.

use std::ffi::c_void;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use super::list_object::ListCalls;
use super::page_mappings::PagesShown;
use super::queue_object::QueueCalls;
use crate::pass::counted_queries::AskedOfQueries;
use crate::pass::host::ListObject;
use crate::submission::list_parts::ListInParts;
use crate::submission::lists_of_the_game::ListsOfTheGame;
use crate::submission::lists_run::ListsRun;
use crate::submission::order::GameQueue;
use crate::submission::owed::{CommitNumber, Fence};
use crate::submission::state_of_the_queues::StateOfTheQueues;
use crate::submission::submitter::{Game, MetalQueue, Stopped, Submitter};
use crate::submission::value_wait::{ValueWait, ValueWrite};

/// How long the paying thread sleeps at most before it looks again whether the GPU reported an
/// error, which does not move the number it waits for.
const LONGEST_SLEEP: Duration = Duration::from_millis(100);

/// How long it sleeps while a list waits and no work runs: the processor writes the value then,
/// and tells nobody.
const SLEEP_WHILE_A_LIST_WAITS: Duration = Duration::from_millis(1);

/// What stands around the queue.
pub trait Surroundings: Game + Sync {
    type Work;
    /// The frame a present asks for as work of the queue, read during the game's call. Nothing
    /// where no plane has a picture.
    fn frame(&self, plane_count: u32, planes: *const c_void) -> Option<Self::Work>;
    /// Whether the GPU has run the commit within the time. Called without a lock.
    fn wait_for(&self, commit: CommitNumber, at_most: Duration) -> bool;
    /// Returns when the GPU has run the frame shown last, or after the time. Called without a lock.
    fn wait_for_the_frame_shown_last(&self, at_most: Duration);
    /// The layer commits nothing more. Said once.
    fn stopped(&self, why: Stopped);
    /// A thread may hold a pass it has not put into `list` yet: it goes in now. Called on the
    /// thread that records the list, without a lock.
    fn put_in_what_is_held_for(&self, list: ListObject);
    /// The game asks `list` for a copy of bytes between two addresses of its memory. Called
    /// on the thread that records the list, without a lock.
    fn copy_bytes(&self, list: ListObject, target: u64, source: u64, byte_count: u64);
    /// The game asks `list` that later work waits for earlier work. Called as `copy_bytes` is.
    fn order_is_asked(&self, list: ListObject);
    /// The game asks `list` about queries. Called as `copy_bytes` is.
    fn queries(&self, list: ListObject, asked: AskedOfQueries);
    /// What the GPU has counted for lists that have run is written into the game's memory
    /// now. Called before anything is paid, under the queues' lock: a fence tells the game
    /// that its results are there and that their buffer is its own again.
    fn write_results_of_what_has_run(&self);
    /// The GPU may have run more commits: whoever holds something until lists have run looks
    /// again. Called by the paying thread, without a lock.
    fn commits_may_have_run(&self);
    /// Ticks a second of the times the lists write.
    fn time_frequency(&self) -> u64;
    /// The game's addresses show these pages from now on. Called on the game's thread,
    /// without a lock.
    fn show_pages(&self, pages: &[PagesShown]);
}

pub struct GameQueues<Q: MetalQueue, S> {
    submitter: Mutex<Submitter<Q>>,
    /// Told whenever something was committed.
    committed: Condvar,
    pub lists: ListsOfTheGame<Q::Work>,
    /// How far what was recorded into `lists` is committed.
    pub lists_run: ListsRun,
    surroundings: S,
}

impl<Q, S> GameQueues<Q, S>
where
    Q: MetalQueue + Send,
    Q::Work: Send,
    S: Surroundings<Work = Q::Work>,
{
    pub fn new(queue: Q, surroundings: S) -> Self {
        Self {
            submitter: Mutex::new(Submitter::new(queue)),
            committed: Condvar::new(),
            lists: ListsOfTheGame::default(),
            lists_run: ListsRun::default(),
            surroundings,
        }
    }

    /// See `Submitter::commit_together_when`.
    pub fn commit_together_when(&self, when: fn() -> bool, first_alone_when: fn() -> bool) {
        let mut submitter = self.submitter();
        submitter.commit_together_when(when);
        submitter.commit_the_first_alone_when(first_alone_when);
    }

    pub fn surroundings(&self) -> &S {
        &self.surroundings
    }

    /// Pays what the GPU has run, and commits what waited for it, until the layer stops: for a
    /// thread of its own.
    pub fn pay_until_stopped(&self) {
        let mut paid_up_to = CommitNumber::default();
        loop {
            let mut submitter = self.submitter();
            while submitter.stopped().is_none() && submitter.last_commit() == paid_up_to {
                if submitter.all_submitted_is_committed() {
                    submitter = self.committed.wait(submitter).unwrap_or_else(PoisonError::into_inner);
                } else {
                    let slept = self.committed.wait_timeout(submitter, SLEEP_WHILE_A_LIST_WAITS);
                    self.go_on(slept.unwrap_or_else(PoisonError::into_inner).0);
                    submitter = self.submitter();
                }
            }
            if submitter.stopped().is_some() {
                return;
            }
            let next = submitter.next_to_finish().unwrap_or(submitter.last_commit());
            drop(submitter);
            let has_run = self.surroundings.wait_for(next, LONGEST_SLEEP);
            self.go_on(self.submitter());
            self.surroundings.commits_may_have_run();
            if has_run {
                paid_up_to = next;
            }
        }
    }

    /// What the queues stand at, and whether the layer has stopped; nothing while a call holds
    /// them (a commit being encoded, a payment). Never waits: it is asked when nothing moves.
    pub fn state(&self) -> Option<(StateOfTheQueues, Option<Stopped>)> {
        let submitter = match self.submitter.try_lock() {
            Ok(submitter) => submitter,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        Some((submitter.state(&self.surroundings), submitter.stopped()))
    }

    fn submitter(&self) -> MutexGuard<'_, Submitter<Q>> {
        self.submitter.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn go_on(&self, mut submitter: MutexGuard<'_, Submitter<Q>>) {
        let had_stopped = submitter.stopped().is_some();
        self.surroundings.write_results_of_what_has_run();
        let went = submitter.go_on(&self.surroundings);
        // Under the submitter's lock, which a list is taken and handed over under: a list is
        // then in `lists`, or waits here, or is committed.
        if submitter.all_submitted_is_committed() {
            self.lists_run.committed(self.lists.all_taken_up_to(), submitter.last_commit());
        }
        drop(submitter);
        self.committed.notify_all();
        if let (Err(why), false) = (went, had_stopped) {
            self.surroundings.stopped(why);
        }
    }
}

impl<Q, S> QueueCalls for GameQueues<Q, S>
where
    Q: MetalQueue + Send,
    Q::Work: Send,
    S: Surroundings<Work = Q::Work>,
{
    fn submit(&self, queue: GameQueue, lists: &[ListObject], _frame_token: u64) {
        let mut submitter = self.submitter();
        for &list in lists {
            submitter.list(queue, self.lists.take(list));
        }
        self.go_on(submitter);
    }

    fn signal(&self, queue: GameQueue, fence: Fence, value: u64) {
        let mut submitter = self.submitter();
        submitter.signal(queue, fence, value);
        self.go_on(submitter);
    }

    fn present(&self, queue: GameQueue, plane_count: u32, planes: *const c_void, _parameters: *const c_void) {
        let Some(frame) = self.surroundings.frame(plane_count, planes) else {
            return;
        };
        let mut list = ListInParts::default();
        list.work(frame);
        let mut submitter = self.submitter();
        submitter.list(queue, list);
        self.go_on(submitter);
    }

    /// Without the queues' lock: what the GPU has run meanwhile is paid.
    fn the_frame_shown_last_has_run(&self, at_most: Duration) {
        self.surroundings.wait_for_the_frame_shown_last(at_most);
    }

    fn time_frequency(&self) -> u64 {
        self.surroundings.time_frequency()
    }

    /// The console asks for this before it puts the game to sleep; here the game never sleeps.
    fn suspend(&self) {}

    fn resume(&self) {}

    /// Done at once and not as work of the queue: the game asks it of a queue that carries
    /// nothing else, so there is no order inside the queue to keep. What lists recorded
    /// before still read is the book's to hold until they have run (`crate::memory`).
    fn show_pages(&self, _queue: GameQueue, pages: &[PagesShown]) {
        self.surroundings.show_pages(pages);
    }

    /// The queue objects stand as long as the process.
    fn release(&self, _queue: GameQueue) {}
}

impl<Q, S> ListCalls for GameQueues<Q, S>
where
    Q: MetalQueue + Send,
    Q::Work: Send,
    S: Surroundings<Work = Q::Work>,
{
    fn begun_anew(&self, list: ListObject) {
        self.lists.begun_anew(list);
    }

    fn closed(&self, list: ListObject) {
        self.surroundings.put_in_what_is_held_for(list);
        self.lists.closed(list);
    }

    fn order_is_asked(&self, list: ListObject) {
        self.surroundings.order_is_asked(list);
    }

    fn wait(&self, list: ListObject, wait: ValueWait) {
        self.surroundings.put_in_what_is_held_for(list);
        self.lists.record(list, |list| list.wait(wait));
    }

    /// A pass held meanwhile need not go in first: the value is due behind the whole part of
    /// the list, and the pass goes into that part or a later wait puts it there.
    fn write(&self, list: ListObject, write: ValueWrite) {
        self.lists.record(list, |list| list.write_behind_the_work(write));
    }

    fn copy_bytes(&self, list: ListObject, target: u64, source: u64, byte_count: u64) {
        self.surroundings.copy_bytes(list, target, source, byte_count);
    }

    fn queries(&self, list: ListObject, asked: AskedOfQueries) {
        self.surroundings.queries(list, asked);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use super::*;
    use crate::submission::order::GameState;
    use crate::submission::owed::Payment;
    use crate::submission::state_of_the_queues::WaitsFor;
    use crate::submission::value_wait::{Comparison, ValuePlace, ValueSize, WrittenValue};

    const FRAME: u32 = 1000;
    const GRAPHICS: GameQueue = GameQueue(0);
    const COMPUTE: GameQueue = GameQueue(1);
    const FENCE: Fence = Fence(0xfe);
    const PLACE: ValuePlace = ValuePlace {
        address: 0x40,
        size: ValueSize::EightBytes,
    };

    /// A GPU that runs a commit when it is told to.
    #[derive(Default)]
    struct Gpu {
        committed: Mutex<Vec<u32>>,
        finished: AtomicU64,
        has_an_error: AtomicBool,
    }

    struct Queue(Arc<Gpu>);

    impl MetalQueue for Queue {
        type Work = u32;
        fn commit(&mut self, work: Vec<u32>, _: std::time::Instant) -> Result<CommitNumber, Stopped> {
            let mut committed = self.0.committed.lock().expect("not poisoned");
            committed.extend(work);
            Ok(CommitNumber(committed.len() as u64))
        }
        fn finished(&self) -> CommitNumber {
            CommitNumber(self.0.finished.load(Ordering::Acquire))
        }
        fn gpu_error(&self) -> bool {
            self.0.has_an_error.load(Ordering::Acquire)
        }
    }

    struct World {
        gpu: Arc<Gpu>,
        memory: Mutex<HashMap<u64, u64>>,
        stops: AtomicU64,
        rounds_of_paying: AtomicU64,
        /// The commit the GPU had finished when results were last written, and that number
        /// as it stood at each payment of a fence.
        results_written_up_to: AtomicU64,
        results_written_at_the_fences: Mutex<Vec<u64>>,
        asked_for_what_is_held: Mutex<Vec<ListObject>>,
        pages_shown: Mutex<Vec<PagesShown>>,
    }

    impl World {
        fn at(&self, address: u64) -> u64 {
            self.memory.lock().expect("not poisoned").get(&address).copied().unwrap_or(0)
        }
    }

    impl GameState for World {
        fn value(&self, place: ValuePlace) -> Option<u64> {
            Some(self.at(place.address))
        }
        fn fence(&self, fence: Fence) -> u64 {
            self.at(fence.0)
        }
    }

    impl Game for World {
        fn pay(&self, payment: Payment) {
            let (address, value) = match payment {
                Payment::Value(ValueWrite {
                    place,
                    value: WrittenValue::Known(value),
                }) => (place.address, value),
                Payment::Value(_) => panic!("no time is written here"),
                Payment::Fence { fence, value } => {
                    self.results_written_at_the_fences
                        .lock()
                        .expect("not poisoned")
                        .push(self.results_written_up_to.load(Ordering::Acquire));
                    (fence.0, value)
                }
            };
            self.memory.lock().expect("not poisoned").insert(address, value);
        }
    }

    impl Surroundings for World {
        type Work = u32;
        fn frame(&self, plane_count: u32, _: *const c_void) -> Option<u32> {
            (plane_count > 0).then_some(FRAME)
        }
        fn wait_for(&self, commit: CommitNumber, _: Duration) -> bool {
            std::thread::sleep(Duration::from_micros(200));
            self.gpu.finished.load(Ordering::Acquire) >= commit.0
        }
        fn wait_for_the_frame_shown_last(&self, _: Duration) {}
        fn stopped(&self, _: Stopped) {
            self.stops.fetch_add(1, Ordering::Relaxed);
        }
        fn put_in_what_is_held_for(&self, list: ListObject) {
            self.asked_for_what_is_held.lock().unwrap().push(list);
        }
        fn copy_bytes(&self, _: ListObject, _: u64, _: u64, _: u64) {}
        fn order_is_asked(&self, _: ListObject) {}
        fn queries(&self, _: ListObject, _: AskedOfQueries) {}
        fn write_results_of_what_has_run(&self) {
            self.results_written_up_to
                .store(self.gpu.finished.load(Ordering::Acquire), Ordering::Release);
        }
        fn commits_may_have_run(&self) {
            self.rounds_of_paying.fetch_add(1, Ordering::Relaxed);
        }
        fn time_frequency(&self) -> u64 {
            1
        }
        fn show_pages(&self, pages: &[PagesShown]) {
            self.pages_shown.lock().unwrap().extend_from_slice(pages);
        }
    }

    fn queues() -> (GameQueues<Queue, World>, Arc<Gpu>) {
        let gpu = Arc::<Gpu>::default();
        let world = World {
            gpu: gpu.clone(),
            memory: Mutex::default(),
            stops: AtomicU64::new(0),
            rounds_of_paying: AtomicU64::new(0),
            results_written_up_to: AtomicU64::new(0),
            results_written_at_the_fences: Mutex::default(),
            asked_for_what_is_held: Mutex::default(),
            pages_shown: Mutex::default(),
        };
        (GameQueues::new(Queue(gpu.clone()), world), gpu)
    }

    fn soon(holds: impl Fn() -> bool) {
        for _ in 0..2_000 {
            if holds() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("not within two seconds");
    }

    #[test]
    fn a_frame_keeps_its_place_behind_a_list_that_waits_for_a_later_submission() {
        let (queues, gpu) = queues();
        let (graphics, compute) = (ListObject(1), ListObject(2));
        queues.lists.record(graphics, |list| {
            list.wait(ValueWait {
                place: PLACE,
                comparison: Comparison::GreaterOrEqual,
                mask: u64::MAX,
                reference: 1,
            });
            list.work(10);
        });
        queues.lists.record(compute, |list| {
            list.work(20);
            list.write_behind_the_work(ValueWrite {
                place: PLACE,
                value: WrittenValue::Known(1),
            });
        });
        queues.submit(GRAPHICS, &[graphics], 1);
        queues.present(GRAPHICS, 1, std::ptr::null(), std::ptr::null());
        assert!(gpu.committed.lock().expect("not poisoned").is_empty());
        queues.submit(COMPUTE, &[compute], 1);
        assert_eq!(*gpu.committed.lock().expect("not poisoned"), [20, 10, FRAME]);
    }

    #[test]
    fn a_fence_is_paid_without_a_further_call_of_the_game() {
        let (queues, gpu) = queues();
        std::thread::scope(|scope| {
            scope.spawn(|| queues.pay_until_stopped());
            for value in 1..=50 {
                queues.lists.record(ListObject(1), |list| list.work(value));
                queues.submit(GRAPHICS, &[ListObject(1)], 1);
                queues.signal(GRAPHICS, FENCE, u64::from(value));
                assert_eq!(queues.surroundings.at(FENCE.0), u64::from(value) - 1);
                gpu.finished.store(u64::from(value), Ordering::Release);
                soon(|| queues.surroundings.at(FENCE.0) == u64::from(value));
            }
            queues.lists.record(ListObject(1), |list| list.work(0));
            queues.submit(GRAPHICS, &[ListObject(1)], 1);
            gpu.has_an_error.store(true, Ordering::Release);
        });
        assert_eq!(queues.surroundings.stops.load(Ordering::Relaxed), 1);
        assert!(queues.surroundings.rounds_of_paying.load(Ordering::Relaxed) >= 50);
    }

    /// Runs `calls` beside the paying thread, and ends that with an error of the GPU.
    fn beside_the_paying_thread(queues: &GameQueues<Queue, World>, gpu: &Gpu, calls: impl FnOnce() + Send) {
        let went = std::thread::scope(|scope| {
            scope.spawn(|| queues.pay_until_stopped());
            let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(calls));
            gpu.has_an_error.store(true, Ordering::Release);
            queues.lists.record(ListObject(9), |list| list.work(0));
            queues.submit(GameQueue(9), &[ListObject(9)], 1);
            went
        });
        assert!(went.is_ok());
    }

    #[test]
    fn a_fence_signalled_after_everything_has_run_is_paid() {
        let (queues, gpu) = queues();
        beside_the_paying_thread(&queues, &gpu, || {
            queues.lists.record(ListObject(1), |list| list.work(1));
            queues.submit(GRAPHICS, &[ListObject(1)], 1);
            gpu.finished.store(1, Ordering::Release);
            soon(|| queues.surroundings.rounds_of_paying.load(Ordering::Relaxed) > 0);
            std::thread::sleep(Duration::from_millis(5));
            queues.signal(GRAPHICS, FENCE, 7);
            soon(|| queues.surroundings.at(FENCE.0) == 7);
        });
    }

    #[test]
    fn a_list_that_waits_for_the_processor_goes_once_the_game_has_written() {
        let (queues, gpu) = queues();
        beside_the_paying_thread(&queues, &gpu, || {
            queues.lists.record(ListObject(1), |list| {
                list.wait(ValueWait {
                    place: PLACE,
                    comparison: Comparison::GreaterOrEqual,
                    mask: u64::MAX,
                    reference: 1,
                });
                list.work(10);
            });
            queues.submit(GRAPHICS, &[ListObject(1)], 1);
            queues.surroundings.memory.lock().unwrap().insert(PLACE.address, 1);
            soon(|| *gpu.committed.lock().unwrap() == [10]);
        });
    }

    #[test]
    fn the_state_says_what_a_queue_waits_for_and_nothing_while_the_queues_are_held() {
        let (queues, gpu) = queues();
        queues.lists.record(ListObject(1), |list| {
            list.wait(ValueWait {
                place: PLACE,
                comparison: Comparison::GreaterOrEqual,
                mask: u64::MAX,
                reference: 1,
            });
            list.work(10);
        });
        queues.submit(GRAPHICS, &[ListObject(1)], 1);
        queues.lists.record(ListObject(2), |list| list.work(20));
        queues.submit(COMPUTE, &[ListObject(2)], 1);
        queues.signal(COMPUTE, FENCE, 5);
        let (state, stopped) = queues.state().expect("no call holds the queues");
        assert_eq!(stopped, None);
        let [graphics, compute] = &state.queues[..] else {
            panic!("two queues")
        };
        assert_eq!((graphics.lists_handed_in, graphics.taken, graphics.waiting), (1, 0, 1));
        assert!(matches!(
            graphics.first_waits,
            Some((
                WaitsFor::Value {
                    there_now: Some(0),
                    a_commit_writes_it: false,
                    ..
                },
                _
            ))
        ));
        assert_eq!(
            (compute.lists_handed_in, compute.signals_handed_in, compute.taken, compute.waiting),
            (1, 1, 2, 0)
        );
        let signal = compute.last_signal.expect("signalled");
        assert_eq!((signal.fence, signal.asked, signal.reached), (FENCE, 5, 0));
        assert_eq!(
            (state.owed, state.first_owed_for, state.last_commit),
            (1, Some(CommitNumber(1)), CommitNumber(1))
        );
        assert_eq!(gpu.committed.lock().expect("not poisoned").len(), 1);
        let held = queues.submitter();
        assert_eq!(queues.state(), None);
        drop(held);
    }

    /// The game reads its counted samples once the fence behind their list has moved, and may
    /// give the buffer they stand in away then.
    #[test]
    fn what_the_gpu_counted_is_written_before_a_fence_behind_it_moves() {
        let (queues, gpu) = queues();
        queues.lists.record(ListObject(1), |list| list.work(1));
        queues.submit(GRAPHICS, &[ListObject(1)], 1);
        queues.signal(GRAPHICS, FENCE, 1);
        gpu.finished.store(1, Ordering::Release);
        // Any call that looks at the queues pays the fence; here another queue's signal.
        queues.signal(COMPUTE, Fence(0xff), 1);
        assert_eq!(queues.surroundings.at(FENCE.0), 1);
        assert_eq!(*queues.surroundings.results_written_at_the_fences.lock().unwrap(), [1, 1]);
    }

    #[test]
    fn a_pass_a_thread_holds_goes_in_before_a_wait_and_before_the_close() {
        let (queues, _) = queues();
        let [waits, writes, closes] = [1, 2, 3].map(ListObject);
        queues.write(
            writes,
            ValueWrite {
                place: PLACE,
                value: WrittenValue::Known(1),
            },
        );
        queues.wait(
            waits,
            ValueWait {
                place: PLACE,
                comparison: Comparison::GreaterOrEqual,
                mask: u64::MAX,
                reference: 1,
            },
        );
        queues.closed(closes);
        assert_eq!(*queues.surroundings.asked_for_what_is_held.lock().unwrap(), [waits, closes]);
    }

    #[test]
    fn a_moment_has_run_once_every_list_recorded_by_then_is_committed_and_the_gpu_has_run_it() {
        let (queues, _) = queues();
        let (waiting, other) = (ListObject(1), ListObject(2));
        queues.lists.record(waiting, |list| {
            list.wait(ValueWait {
                place: PLACE,
                comparison: Comparison::GreaterOrEqual,
                mask: u64::MAX,
                reference: 1,
            });
            list.work(10);
        });
        queues.lists.record(other, |list| list.work(20));
        let moment = queues.lists.moment();
        let has_run_with = |finished: u64| queues.lists_run.run_up_to(CommitNumber(finished)) >= moment;
        // One of the two is not submitted yet, then submitted and waiting.
        queues.submit(COMPUTE, &[other], 1);
        assert!(!has_run_with(1));
        queues.submit(GRAPHICS, &[waiting], 1);
        assert!(!has_run_with(1));
        // A list recorded after the moment lets it go: it is the third commit.
        queues.lists.record(other, |list| {
            list.work(30);
            list.write_behind_the_work(ValueWrite {
                place: PLACE,
                value: WrittenValue::Known(1),
            });
        });
        queues.submit(COMPUTE, &[other], 1);
        assert!(!has_run_with(2));
        assert!(has_run_with(3));
    }

    #[test]
    fn pages_are_shown_at_once_whatever_the_queues_still_hold() {
        let (queues, gpu) = queues();
        let pages = [PagesShown {
            at: 0x9000_0000,
            byte_count: 0x1_0000,
            pages_at: None,
        }];
        queues.show_pages(GameQueue(5), &pages);
        assert_eq!(*queues.surroundings.pages_shown.lock().unwrap(), pages);
        assert_eq!(gpu.committed.lock().unwrap().len(), 0, "no work of a queue");
    }

    #[test]
    fn a_present_without_a_picture_commits_nothing() {
        let (queues, gpu) = queues();
        queues.present(GRAPHICS, 0, std::ptr::null(), std::ptr::null());
        assert!(gpu.committed.lock().expect("not poisoned").is_empty());
    }
}
