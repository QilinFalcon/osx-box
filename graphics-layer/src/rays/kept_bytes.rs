//! Things kept under keys within a bound of bytes: when a new one finds no room, those used longest ago go.
//!
//! Nothing here knows what is kept or where its bytes lie. Whoever keeps says how many bytes each thing
//! takes, is handed what had to go, and gives those bytes back itself.

use graphics_layer_metal::fast_hash::Map as HashMap;
use std::collections::BTreeMap;
use std::hash::Hash;

#[derive(Debug)]
struct Held<V> {
    value: V,
    byte_count: u64,
    /// The number of its last use: its place in `by_use`.
    used_as: u64,
}

#[derive(Debug)]
pub struct KeptBytes<K, V> {
    most_byte_count: u64,
    byte_count: u64,
    held: HashMap<K, Held<V>>,
    /// The keys by the number of their last use: the first is the one used longest ago.
    by_use: BTreeMap<u64, K>,
    last_use: u64,
}

impl<K: Copy + Eq + Hash, V> KeptBytes<K, V> {
    /// Keeps `most_byte_count` bytes at most.
    pub fn new(most_byte_count: u64) -> Self {
        Self {
            most_byte_count,
            byte_count: 0,
            held: HashMap::default(),
            by_use: BTreeMap::new(),
            last_use: 0,
        }
    }

    pub fn byte_count(&self) -> u64 {
        self.byte_count
    }

    pub fn count(&self) -> usize {
        self.held.len()
    }

    /// What is kept under `key`, which does not count as a use.
    pub fn held(&self, key: &K) -> Option<&V> {
        self.held.get(key).map(|held| &held.value)
    }

    /// What is kept under `key`, to be changed, which does not count as a use.
    pub fn held_mut(&mut self, key: &K) -> Option<&mut V> {
        self.held.get_mut(key).map(|held| &mut held.value)
    }

    /// What is kept under `key`, used now: it goes last of all that are kept.
    pub fn used(&mut self, key: &K) -> Option<&mut V> {
        let held = self.held.get_mut(key)?;
        self.by_use.remove(&held.used_as);
        self.last_use += 1;
        held.used_as = self.last_use;
        self.by_use.insert(held.used_as, *key);
        Some(&mut held.value)
    }

    /// Takes out what is kept under `key`.
    pub fn take_out(&mut self, key: &K) -> Option<V> {
        let held = self.held.remove(key)?;
        self.by_use.remove(&held.used_as);
        self.byte_count -= held.byte_count;
        Some(held.value)
    }

    /// Room for `byte_count` more bytes: what had to go for it, the one used longest ago first. Nothing,
    /// and nothing gone, where that many bytes are more than the whole bound.
    pub fn make_room_for(&mut self, byte_count: u64) -> Option<Vec<(K, V)>> {
        if byte_count > self.most_byte_count {
            return None;
        }
        let mut gone = Vec::new();
        while self.byte_count + byte_count > self.most_byte_count {
            let (_, key) = self.by_use.pop_first()?;
            let held = self.held.remove(&key)?;
            self.byte_count -= held.byte_count;
            gone.push((key, held.value));
        }
        Some(gone)
    }

    /// Keeps `value` of `byte_count` bytes under `key`, used now. Handed back: what stood under the key and
    /// what had to go for the room. `Err` with the value, and nothing changed, where it is larger than the
    /// whole bound.
    pub fn keep(&mut self, key: K, value: V, byte_count: u64) -> Result<Vec<(K, V)>, V> {
        if byte_count > self.most_byte_count {
            return Err(value);
        }
        let mut gone: Vec<(K, V)> = self.take_out(&key).map(|stood| (key, stood)).into_iter().collect();
        gone.extend(self.make_room_for(byte_count).unwrap_or_default());
        self.last_use += 1;
        self.by_use.insert(self.last_use, key);
        self.held.insert(
            key,
            Held {
                value,
                byte_count,
                used_as: self.last_use,
            },
        );
        self.byte_count += byte_count;
        Ok(gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys_of(gone: Vec<(u32, &'static str)>) -> Vec<u32> {
        gone.into_iter().map(|(key, _)| key).collect()
    }

    #[test]
    fn what_was_used_longest_ago_goes_first_and_only_as_much_as_the_room_needs() {
        let mut kept = KeptBytes::new(100);
        for key in 1..=4u32 {
            assert_eq!(kept.keep(key, "mesh", 25).map(keys_of), Ok(vec![]));
        }
        assert_eq!((kept.byte_count(), kept.count()), (100, 4));
        // 1 is used: 2 is now the oldest.
        assert_eq!(kept.used(&1).copied(), Some("mesh"));
        assert_eq!(kept.keep(5, "mesh", 30).map(keys_of), Ok(vec![2, 3]));
        assert_eq!((kept.byte_count(), kept.count()), (80, 3));
        assert!(kept.held(&2).is_none() && kept.held(&3).is_none() && kept.held(&4).is_some());
        // Looking and changing without using change no order: 4 goes before 1.
        assert!(kept.held(&4).is_some());
        *kept.held_mut(&4).unwrap() = "mesh";
        assert_eq!(kept.keep(6, "mesh", 40).map(keys_of), Ok(vec![4]));
        assert_eq!(kept.keep(7, "mesh", 20).map(keys_of), Ok(vec![1]));
        assert_eq!(kept.byte_count(), 90);
    }

    #[test]
    fn something_larger_than_the_whole_bound_is_not_kept_and_lets_nothing_go() {
        let mut kept = KeptBytes::new(100);
        kept.keep(1u32, "small", 60).unwrap();
        assert_eq!(kept.keep(2, "large", 101), Err("large"));
        assert!(kept.make_room_for(101).is_none());
        assert_eq!((kept.byte_count(), kept.count()), (60, 1));
        // Exactly the bound fits, alone.
        assert_eq!(kept.keep(3, "whole", 100).map(keys_of), Ok(vec![1]));
        assert_eq!((kept.byte_count(), kept.count()), (100, 1));
    }

    #[test]
    fn a_key_kept_again_stands_once_with_its_new_bytes() {
        let mut kept = KeptBytes::new(100);
        kept.keep(1u32, "first", 60).unwrap();
        kept.keep(2, "other", 30).unwrap();
        let gone = kept.keep(1, "second", 70).unwrap();
        assert_eq!(gone, vec![(1, "first")]);
        assert_eq!((kept.byte_count(), kept.count()), (100, 2));
        assert_eq!(kept.held(&1), Some(&"second"));
        assert_eq!(kept.take_out(&1), Some("second"));
        assert_eq!(kept.take_out(&1), None);
        assert_eq!((kept.byte_count(), kept.count()), (30, 1));
        // Room is asked for without keeping anything.
        assert_eq!(kept.make_room_for(80).map(keys_of), Some(vec![2]));
        assert_eq!((kept.byte_count(), kept.count()), (0, 0));
    }
}
