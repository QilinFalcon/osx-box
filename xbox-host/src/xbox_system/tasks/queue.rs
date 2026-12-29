//! A task queue: a port for work and one for completions. How a port runs what it is given is
//! chosen when the queue is made; queues may share ports.
//!
//! A queue that is ended runs what it still has as cancelled, waits for the asynchronous calls
//! that use it, and then says that it is over, as the last item of its completion port.
use super::threads;
use crate::xbox_system::codes::{ABORTED, Code};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    /// Only when somebody calls `dispatch`.
    WhenAsked,
    OnThePool,
    OnThePoolOneAtATime,
    /// On the thread that submits, before it goes on.
    AtOnce,
}

impl Runs {
    pub fn from_number(number: u32) -> Option<Self> {
        [Self::WhenAsked, Self::OnThePool, Self::OnThePoolOneAtATime, Self::AtOnce].get(number as usize).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Work,
    Completion,
}

impl Side {
    pub fn from_number(number: u32) -> Option<Self> {
        [Self::Work, Self::Completion].get(number as usize).copied()
    }
}

/// Told whether it was cancelled.
pub type Task = Box<dyn FnOnce(bool) + Send>;

struct Item {
    task: Task,
    /// Released after the task has run.
    held: Option<Held>,
}

pub struct Port {
    runs: Runs,
    items: Mutex<VecDeque<Item>>,
    arrived: Condvar,
    /// For `OnThePoolOneAtATime`: a thread of the pool is emptying the port.
    is_emptied: Mutex<bool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Port {
    fn new(runs: Runs) -> Arc<Self> {
        Arc::new(Self { runs, items: Mutex::default(), arrived: Condvar::new(), is_emptied: Mutex::new(false) })
    }

    fn put(self: &Arc<Self>, item: Item) {
        if self.runs == Runs::AtOnce {
            return run(item);
        }
        lock(&self.items).push_back(item);
        self.arrived.notify_one();
        let port = Arc::clone(self);
        match self.runs {
            Runs::OnThePool => threads::start(Box::new(move || {
                port.run_one(Duration::ZERO);
            })),
            Runs::OnThePoolOneAtATime if !std::mem::replace(&mut *lock(&self.is_emptied), true) => {
                threads::start(Box::new(move || port.empty()));
            }
            _ => {}
        }
    }

    fn empty(&self) {
        loop {
            while self.run_one(Duration::ZERO) {}
            let mut is_emptied = lock(&self.is_emptied);
            // Who puts an item after this look finds the flag down.
            if lock(&self.items).is_empty() {
                *is_emptied = false;
                return;
            }
        }
    }

    /// Runs the next item, waiting for one at most this long; whether there was one.
    fn run_one(&self, at_most: Duration) -> bool {
        let items = lock(&self.items);
        let mut items = self.arrived.wait_timeout_while(items, at_most, |items| items.is_empty()).unwrap_or_else(PoisonError::into_inner).0;
        let next = items.pop_front();
        drop(items);
        next.map(run).is_some()
    }
}

fn run(item: Item) {
    let is_cancelled = item.held.as_ref().is_some_and(|held| held.0.is_ending());
    (item.task)(is_cancelled);
}

#[derive(Default)]
struct Life {
    /// Items not yet run and asynchronous calls not yet over.
    held: usize,
    /// Ended by the game; what is still held keeps it from being over.
    is_ending: bool,
    is_over: bool,
    /// Waits for `is_ending` and nothing held.
    when_over: Option<Box<dyn FnOnce() + Send>>,
    delayed: HashMap<u64, (Side, Item)>,
    next_delayed: u64,
}

pub struct Queue {
    pub work: Arc<Port>,
    pub completion: Arc<Port>,
    life: Mutex<Life>,
    over: Condvar,
}

/// Something the queue must not be over before.
pub struct Held(Arc<Queue>);

impl Drop for Held {
    fn drop(&mut self) {
        let mut life = lock(&self.0.life);
        life.held -= 1;
        self.0.finish_if_free(life);
    }
}

impl Queue {
    pub fn new(work: Runs, completion: Runs) -> Arc<Self> {
        Self::of_ports(Port::new(work), Port::new(completion))
    }

    pub fn of_ports(work: Arc<Port>, completion: Arc<Port>) -> Arc<Self> {
        Arc::new(Self { work, completion, life: Mutex::default(), over: Condvar::new() })
    }

    pub fn port(&self, side: Side) -> &Arc<Port> {
        match side {
            Side::Work => &self.work,
            Side::Completion => &self.completion,
        }
    }

    fn is_ending(&self) -> bool {
        lock(&self.life).is_ending
    }

    /// Keeps the queue from being over; none when it has been ended.
    pub fn hold(self: &Arc<Self>) -> Option<Held> {
        let mut life = lock(&self.life);
        (!life.is_ending).then(|| self.held(&mut life))
    }

    fn held(self: &Arc<Self>, life: &mut Life) -> Held {
        life.held += 1;
        Held(Arc::clone(self))
    }

    /// An ended queue takes no more work, and completions only while something is still held.
    pub fn submit(self: &Arc<Self>, side: Side, delay: Duration, task: Task) -> Result<(), Code> {
        let mut life = lock(&self.life);
        if life.is_ending && (side == Side::Work || life.held == 0) {
            return Err(ABORTED);
        }
        let item = Item { task, held: Some(self.held(&mut life)) };
        if delay.is_zero() || life.is_ending {
            drop(life);
            self.port(side).put(item);
            return Ok(());
        }
        let number = life.next_delayed;
        life.next_delayed += 1;
        life.delayed.insert(number, (side, item));
        drop(life);
        let queue = Arc::clone(self);
        let when_due = move || {
            let due = lock(&queue.life).delayed.remove(&number);
            if let Some((side, item)) = due {
                queue.port(side).put(item);
            }
        };
        threads::start_at(Instant::now() + delay, Box::new(when_due));
        Ok(())
    }

    pub fn dispatch(&self, side: Side, at_most: Duration) -> bool {
        self.port(side).run_one(at_most)
    }

    /// Refused when it was ended before.
    pub fn end(self: &Arc<Self>, when_over: Box<dyn FnOnce() + Send>) -> Result<(), Code> {
        let mut life = lock(&self.life);
        if life.is_ending {
            return Err(ABORTED);
        }
        life.is_ending = true;
        life.when_over = Some(when_over);
        let delayed = std::mem::take(&mut life.delayed);
        // Held until the delayed items are in their ports.
        let held = self.held(&mut life);
        drop(life);
        delayed.into_values().for_each(|(side, item)| self.port(side).put(item));
        drop(held);
        Ok(())
    }

    fn finish_if_free(self: &Arc<Self>, mut life: MutexGuard<'_, Life>) {
        if !life.is_ending || life.held > 0 {
            return;
        }
        let Some(when_over) = life.when_over.take() else { return };
        drop(life);
        let queue = Arc::clone(self);
        let last = move |_| {
            when_over();
            lock(&queue.life).is_over = true;
            queue.over.notify_all();
        };
        self.completion.put(Item { task: Box::new(last), held: None });
    }

    pub fn wait_until_over(&self) {
        let life = lock(&self.life);
        drop(self.over.wait_while(life, |life| !life.is_over).unwrap_or_else(PoisonError::into_inner));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, Sender, channel};

    const SOON: Duration = Duration::from_secs(5);

    fn say<T: Send + 'static>(to: &Sender<(T, bool)>, what: T) -> Task {
        let to = to.clone();
        Box::new(move |is_cancelled| to.send((what, is_cancelled)).unwrap())
    }

    fn heard<T>(from: &Receiver<T>) -> Vec<T> {
        from.try_iter().collect()
    }

    #[test]
    fn a_port_runs_its_items_the_way_it_was_made() {
        let (to, from) = channel();
        let asked = Queue::new(Runs::WhenAsked, Runs::AtOnce);
        asked.submit(Side::Work, Duration::ZERO, say(&to, 1)).unwrap();
        asked.submit(Side::Work, Duration::ZERO, say(&to, 2)).unwrap();
        assert_eq!(heard(&from), []);
        assert!(asked.dispatch(Side::Work, Duration::ZERO));
        assert_eq!(heard(&from), [(1, false)]);
        assert!(asked.dispatch(Side::Work, Duration::ZERO) && !asked.dispatch(Side::Work, Duration::ZERO));
        asked.submit(Side::Completion, Duration::ZERO, say(&to, 3)).unwrap();
        assert_eq!(heard(&from), [(2, false), (3, false)]);

        let pool = Queue::new(Runs::OnThePool, Runs::OnThePoolOneAtATime);
        pool.submit(Side::Work, Duration::ZERO, say(&to, 4)).unwrap();
        assert_eq!(from.recv_timeout(SOON), Ok((4, false)));
        (0..200).for_each(|number| pool.submit(Side::Completion, Duration::ZERO, say(&to, number)).unwrap());
        let in_order: Vec<_> = (0..200).map(|_| from.recv_timeout(SOON).unwrap().0).collect();
        assert!(in_order.is_sorted());
    }

    #[test]
    fn a_delayed_item_comes_after_its_time_and_a_later_one_later() {
        let (to, from) = channel();
        let queue = Queue::new(Runs::OnThePool, Runs::OnThePool);
        let begun = Instant::now();
        queue.submit(Side::Work, Duration::from_millis(60), say(&to, "late")).unwrap();
        queue.submit(Side::Work, Duration::from_millis(20), say(&to, "soon")).unwrap();
        assert_eq!(from.recv_timeout(SOON), Ok(("soon", false)));
        assert_eq!(from.recv_timeout(SOON), Ok(("late", false)));
        assert!(begun.elapsed() >= Duration::from_millis(60));
    }

    #[test]
    fn an_ended_queue_cancels_what_it_has_and_is_over_when_nothing_is_held() {
        let (to, from) = channel();
        let queue = Queue::new(Runs::WhenAsked, Runs::WhenAsked);
        let call = queue.hold().unwrap();
        queue.submit(Side::Work, Duration::from_secs(3600), say(&to, "delayed")).unwrap();
        let over = to.clone();
        queue.end(Box::new(move || over.send(("over", false)).unwrap())).unwrap();
        assert_eq!(queue.submit(Side::Work, Duration::ZERO, say(&to, "work")), Err(ABORTED));
        assert!(queue.hold().is_none());
        assert!(queue.dispatch(Side::Work, Duration::ZERO));
        // The call that still runs may complete.
        queue.submit(Side::Completion, Duration::ZERO, say(&to, "completion")).unwrap();
        drop(call);
        while queue.dispatch(Side::Completion, Duration::ZERO) {}
        assert_eq!(heard(&from), [("delayed", true), ("completion", true), ("over", false)]);
        queue.wait_until_over();
        assert_eq!(queue.submit(Side::Completion, Duration::ZERO, say(&to, "too late")), Err(ABORTED));
    }
}
