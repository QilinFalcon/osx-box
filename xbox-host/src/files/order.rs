//! When a status is told: once every request put into the queue before it has ended, whatever
//! order they end in.
use std::collections::VecDeque;

/// The requests between two statuses, and the statuses right behind them.
struct Stretch<Status> {
    not_ended: usize,
    statuses: Vec<Status>,
}

impl<Status> Default for Stretch<Status> {
    fn default() -> Self {
        Self { not_ended: 0, statuses: Vec::new() }
    }
}

/// Where a request stands in its queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn(u64);

pub struct Order<Status> {
    stretches: VecDeque<Stretch<Status>>,
    /// The turn of the first stretch.
    first: u64,
}

impl<Status> Default for Order<Status> {
    fn default() -> Self {
        Self { stretches: VecDeque::from([Stretch::default()]), first: 0 }
    }
}

impl<Status> Order<Status> {
    fn last(&mut self) -> &mut Stretch<Status> {
        if self.stretches.back().is_none_or(|last| !last.statuses.is_empty()) {
            self.stretches.push_back(Stretch::default());
        }
        let last = self.stretches.len() - 1;
        &mut self.stretches[last]
    }

    pub fn request(&mut self) -> Turn {
        self.last().not_ended += 1;
        Turn(self.first + self.stretches.len() as u64 - 1)
    }

    /// Answers the statuses to tell now.
    pub fn status(&mut self, status: Status) -> Vec<Status> {
        self.last_with_requests().statuses.push(status);
        self.told()
    }

    /// Statuses in a row belong to the same requests.
    fn last_with_requests(&mut self) -> &mut Stretch<Status> {
        if self.stretches.is_empty() { self.last() } else { self.stretches.back_mut().expect("it is not empty") }
    }

    /// Answers the statuses to tell now.
    pub fn ended(&mut self, turn: Turn) -> Vec<Status> {
        self.stretches[(turn.0 - self.first) as usize].not_ended -= 1;
        self.told()
    }

    fn told(&mut self) -> Vec<Status> {
        let mut told = Vec::new();
        while let Some(first) = self.stretches.pop_front_if(|first| first.not_ended == 0 && !first.statuses.is_empty()) {
            self.first += 1;
            told.extend(first.statuses);
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_waits_for_all_before_it_and_for_nothing_behind_it() {
        let mut order = Order::default();
        let (first, second) = (order.request(), order.request());
        assert_eq!(order.status("a"), [""; 0]);
        let third = order.request();
        assert_eq!(order.status("b"), [""; 0]);
        let fourth = order.request();
        assert_eq!(order.ended(third), [""; 0]);
        assert_eq!(order.ended(second), [""; 0]);
        assert_eq!(order.ended(first), ["a", "b"]);
        assert_eq!(order.status("c"), [""; 0]);
        assert_eq!(order.ended(fourth), ["c"]);
        assert_eq!(order.status("nothing before it"), ["nothing before it"]);
    }
}
