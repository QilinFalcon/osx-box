//! Which bytes of the pool of triangles are whose.
//!
//! The pool is one buffer: a tracing program finds the triangles of the bottom level it hit by
//! an offset of 32 bits into it (`super::instances`), so every bottom level's triangles lie
//! in it. A range given back is taken again only when the GPU has run every commit that could
//! read it.

use super::base::Moment;
use std::collections::{BTreeMap, VecDeque};

/// What a program reads where an instance has no triangles to show.
pub const NO_TRIANGLES: u32 = u32::MAX;
/// A range is this many bytes or a multiple of them.
pub(super) const RANGE_ALIGNMENT_BYTE_COUNT: u64 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PoolRange {
    pub offset: u32,
    pub byte_count: u32,
}

#[derive(Debug)]
pub struct PoolRanges {
    /// Free ranges by offset, none touching the next.
    free: BTreeMap<u32, u32>,
    waiting: VecDeque<(Moment, PoolRange)>,
    /// The end of the range taken that lay highest, ever: how much of the pool was needed.
    highest_end: u32,
}

impl PoolRanges {
    /// A pool of this many bytes: below 4 GiB, so that no offset is `NO_TRIANGLES`.
    pub fn new(byte_count: u32) -> Self {
        let whole = byte_count - byte_count % RANGE_ALIGNMENT_BYTE_COUNT as u32;
        Self {
            free: BTreeMap::from([(0, whole)]),
            waiting: VecDeque::new(),
            highest_end: 0,
        }
    }

    /// The first free range that holds `byte_count` bytes, rounded up to sixteen.
    pub fn take(&mut self, byte_count: u64) -> Option<PoolRange> {
        let byte_count = u32::try_from(byte_count.max(1).checked_next_multiple_of(RANGE_ALIGNMENT_BYTE_COUNT)?).ok()?;
        let (offset, free_byte_count) = self
            .free
            .iter()
            .find(|(_, free)| **free >= byte_count)
            .map(|(offset, free)| (*offset, *free))?;
        self.free.remove(&offset);
        if free_byte_count > byte_count {
            self.free.insert(offset + byte_count, free_byte_count - byte_count);
        }
        self.highest_end = self.highest_end.max(offset + byte_count);
        Some(PoolRange { offset, byte_count })
    }

    /// How far into the pool a taken range ever reached.
    pub fn highest_end(&self) -> u32 {
        self.highest_end
    }

    /// The range is free again once the commit `after` has run.
    pub fn give_back_after(&mut self, range: PoolRange, after: Moment) {
        self.waiting.push_back((after, range));
    }

    pub fn commits_finished(&mut self, finished: Moment) {
        while let Some((_, range)) = self.waiting.pop_front_if(|(after, _)| *after <= finished) {
            let mut start = range.offset;
            let mut byte_count = range.byte_count;
            if let Some((before, before_byte_count)) = self.free.range(..start).next_back().map(|(offset, free)| (*offset, *free))
                && before + before_byte_count == start
            {
                self.free.remove(&before);
                start = before;
                byte_count += before_byte_count;
            }
            if let Some(behind_byte_count) = self.free.remove(&(start + byte_count)) {
                byte_count += behind_byte_count;
            }
            self.free.insert(start, byte_count);
        }
    }

    pub fn free_byte_count(&self) -> u64 {
        self.free.values().map(|free| u64::from(*free)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_given_back_is_taken_again_only_after_its_commit_has_run() {
        let mut ranges = PoolRanges::new(96);
        let first = ranges.take(40).unwrap();
        let second = ranges.take(48).unwrap();
        assert_eq!(
            (first, second),
            (
                PoolRange { offset: 0, byte_count: 48 },
                PoolRange {
                    offset: 48,
                    byte_count: 48
                }
            )
        );
        assert_eq!(ranges.take(1), None);
        ranges.give_back_after(first, Moment(7));
        ranges.commits_finished(Moment(6));
        assert_eq!(ranges.take(1), None);
        ranges.commits_finished(Moment(7));
        assert_eq!(ranges.take(16), Some(PoolRange { offset: 0, byte_count: 16 }));
    }

    #[test]
    fn free_neighbours_become_one_range() {
        let mut ranges = PoolRanges::new(160);
        let taken: Vec<PoolRange> = (0..3).map(|_| ranges.take(48).unwrap()).collect();
        for range in [taken[0], taken[2], taken[1]] {
            ranges.give_back_after(range, Moment(1));
        }
        ranges.commits_finished(Moment(1));
        assert_eq!(ranges.free_byte_count(), 160);
        assert_eq!(
            ranges.take(160),
            Some(PoolRange {
                offset: 0,
                byte_count: 160
            })
        );
    }
}
