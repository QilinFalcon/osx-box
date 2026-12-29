//! From where a function is called, and how often: for a record of the run, so it takes no lock.
use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};

const MOST: usize = 32;

/// The address a call goes back to, 0 for a free place, and its count.
pub struct Callers {
    places: [[AtomicU64; 2]; MOST],
    /// Calls from more places than there is room for.
    others: AtomicU64,
}

impl Callers {
    pub const fn none() -> Self {
        Self { places: [const { [const { AtomicU64::new(0) }; 2] }; MOST], others: AtomicU64::new(0) }
    }

    pub fn count(&self, from: u64) {
        let is_its_place = |place: &AtomicU64| {
            place.load(Ordering::Relaxed) == from
                || place.compare_exchange(0, from, Ordering::Relaxed, Ordering::Relaxed).is_ok()
                || place.load(Ordering::Relaxed) == from
        };
        let count = self.places.iter().find(|[place, _]| is_its_place(place)).map_or(&self.others, |[_, count]| count);
        count.fetch_add(1, Ordering::Relaxed);
    }

    /// A line for each, the most frequent first.
    pub fn told(&self) -> String {
        let read = |[from, count]: &[AtomicU64; 2]| (count.load(Ordering::Relaxed), from.load(Ordering::Relaxed));
        let mut all: Vec<_> = self.places.iter().map(read).filter(|(count, _)| *count > 0).collect();
        all.sort_unstable_by(|one, other| other.cmp(one));
        let mut text = String::new();
        for (count, from) in all {
            let _ = writeln!(text, "{count:>12}  back to {from:x}");
        }
        match self.others.load(Ordering::Relaxed) {
            0 => text,
            others => text + &format!("{others:>12}  back to other places\n"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_are_counted_by_where_they_go_back_to() {
        let callers = Callers::none();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| (0..3000).for_each(|call| callers.count(0x1400_0000 + call % 3 / 2)));
            }
        });
        assert_eq!(callers.told(), "        8000  back to 14000000\n        4000  back to 14000001\n");
        (1..=MOST as u64).for_each(|from| callers.count(from));
        assert!(callers.told().ends_with("           2  back to other places\n"));
    }
}
