//! What the lists that have run were the last to use and that is soon made again just alike: the
//! game makes some small textures anew several times in each frame, and every texture that
//! arrives needs a staging. Making one, its residency and its letting go cost the CPU more than
//! the rows it carries. How much is kept has a bound, and what was kept longest goes first.
use std::collections::VecDeque;

/// Things of the same kind side by side: a thing is asked for by its `Kind`.
#[derive(Debug)]
pub struct KeptForReuse<Kind, Thing> {
    /// Each with its bytes, the one kept longest first.
    kept: VecDeque<(Kind, u64, Thing)>,
    byte_count: u64,
    most_bytes: u64,
}

impl<Kind: PartialEq, Thing> KeptForReuse<Kind, Thing> {
    pub fn new(most_bytes: u64) -> Self {
        Self {
            kept: VecDeque::new(),
            byte_count: 0,
            most_bytes,
        }
    }

    /// Nothing may use `thing` any more. Gives back what has to go for it.
    #[must_use]
    pub fn keep(&mut self, kind: Kind, byte_count: u64, thing: Thing) -> Vec<Thing> {
        self.kept.push_back((kind, byte_count, thing));
        self.byte_count += byte_count;
        let mut gone = Vec::new();
        while self.byte_count > self.most_bytes
            && let Some((_, byte_count, thing)) = self.kept.pop_front()
        {
            self.byte_count -= byte_count;
            gone.push(thing);
        }
        gone
    }

    /// The one kept last, which the caches still know best.
    pub fn take(&mut self, kind: &Kind) -> Option<Thing> {
        let place = self.kept.iter().rposition(|(of, ..)| of == kind)?;
        let (_, byte_count, thing) = self.kept.remove(place)?;
        self.byte_count -= byte_count;
        Some(thing)
    }

    pub fn count(&self) -> u64 {
        self.kept.len() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_is_found_by_its_kind_and_once() {
        let mut kept = KeptForReuse::new(100);
        assert!(kept.keep("small", 10, 1).is_empty());
        assert!(kept.keep("large", 40, 2).is_empty());
        assert!(kept.keep("small", 10, 3).is_empty());
        assert_eq!(
            [kept.take(&"small"), kept.take(&"small"), kept.take(&"small")],
            [Some(3), Some(1), None]
        );
        assert_eq!(kept.count(), 1);
    }

    #[test]
    fn past_the_bound_what_was_kept_longest_goes() {
        let mut kept = KeptForReuse::new(100);
        assert!(kept.keep('a', 60, 1).is_empty());
        assert!(kept.keep('b', 40, 2).is_empty());
        assert_eq!(kept.keep('c', 50, 3), vec![1]);
        assert_eq!(kept.keep('d', 200, 4), vec![2, 3, 4]);
        assert_eq!((kept.count(), kept.byte_count), (0, 0));
    }
}
