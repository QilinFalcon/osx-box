//! How often each of a fixed set of verdicts came. Counted from any thread.
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub struct Tally<const VERDICT_COUNT: usize> {
    counts: [AtomicU64; VERDICT_COUNT],
}

impl<const VERDICT_COUNT: usize> Default for Tally<VERDICT_COUNT> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const VERDICT_COUNT: usize> Tally<VERDICT_COUNT> {
    pub const fn new() -> Self {
        Self {
            counts: [const { AtomicU64::new(0) }; VERDICT_COUNT],
        }
    }

    /// Counts the verdict that stands at `verdict_index` in its set.
    pub fn record(&self, verdict_index: usize) {
        self.counts[verdict_index].fetch_add(1, Ordering::Relaxed);
    }

    /// Counts `count` more of the verdict that stands at `verdict_index`.
    pub fn record_many(&self, verdict_index: usize, count: u64) {
        self.counts[verdict_index].fetch_add(count, Ordering::Relaxed);
    }

    pub fn count_of(&self, verdict_index: usize) -> u64 {
        self.counts[verdict_index].load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::Tally;

    #[test]
    fn verdicts_are_counted_each_on_its_own() {
        let tally = Tally::<3>::new();
        tally.record(0);
        tally.record(0);
        tally.record(2);
        tally.record_many(1, 5);
        assert_eq!([tally.count_of(0), tally.count_of(1), tally.count_of(2)], [2, 5, 1]);
    }
}
