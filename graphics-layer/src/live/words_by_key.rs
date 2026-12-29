//! A few words kept under a key, set and read from any thread without a lock and without
//! memory being taken: for what is noted where the game makes a record for nearly every
//! draw. A key is never taken out; the table has room for a fixed number.
use std::sync::atomic::{AtomicU64, Ordering};

pub struct WordsByKey<const ROOM: usize, const WORD_COUNT: usize> {
    /// 0: nobody has the place.
    keys: [AtomicU64; ROOM],
    words: [[AtomicU64; WORD_COUNT]; ROOM],
}

impl<const ROOM: usize, const WORD_COUNT: usize> WordsByKey<ROOM, WORD_COUNT> {
    pub const fn new() -> Self {
        Self {
            keys: [const { AtomicU64::new(0) }; ROOM],
            words: [const { [const { AtomicU64::new(0) }; WORD_COUNT] }; ROOM],
        }
    }

    /// The place of `key`, taken for it if `take` and nobody has it. Nothing for the key 0,
    /// for a key not there, and where the table is full.
    fn place(&self, key: u64, take: bool) -> Option<usize> {
        if key == 0 {
            return None;
        }
        let first = (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize % ROOM;
        for step in 0..ROOM {
            let place = (first + step) % ROOM;
            match self.keys[place].load(Ordering::Acquire) {
                found if found == key => return Some(place),
                0 if !take => return None,
                0 => match self.keys[place].compare_exchange(0, key, Ordering::AcqRel, Ordering::Acquire) {
                    Ok(_) => return Some(place),
                    Err(taken_by) if taken_by == key => return Some(place),
                    Err(_) => {}
                },
                _ => {}
            }
        }
        None
    }

    /// False where there is no room for a new key.
    pub fn set(&self, key: u64, words: [u64; WORD_COUNT]) -> bool {
        let Some(place) = self.place(key, true) else { return false };
        for (kept, word) in self.words[place].iter().zip(words) {
            kept.store(word, Ordering::Release);
        }
        true
    }

    pub fn get(&self, key: u64) -> Option<[u64; WORD_COUNT]> {
        let place = self.place(key, false)?;
        Some(std::array::from_fn(|index| self.words[place][index].load(Ordering::Acquire)))
    }

    /// The words under every key.
    pub fn all(&self) -> impl Iterator<Item = [u64; WORD_COUNT]> + '_ {
        let taken = (0..ROOM).filter(|place| self.keys[*place].load(Ordering::Acquire) != 0);
        taken.map(|place| std::array::from_fn(|index| self.words[place][index].load(Ordering::Acquire)))
    }
}

#[cfg(test)]
mod tests {
    use super::WordsByKey;

    #[test]
    fn words_come_back_under_their_key() {
        let kept = WordsByKey::<8, 2>::new();
        assert!(kept.set(0x1000, [1, 2]));
        assert!(kept.set(0x1000, [3, 4]));
        assert!(kept.set(0x2000, [0, 10]));
        assert_eq!(kept.get(0x1000), Some([3, 4]));
        assert_eq!(kept.get(0x2000), Some([0, 10]));
        assert_eq!(kept.get(0x3000), None);
    }

    #[test]
    fn a_full_table_says_so_and_the_key_zero_has_no_place() {
        let kept = WordsByKey::<4, 1>::new();
        for key in 1..=4 {
            assert!(kept.set(key, [key]));
        }
        assert!(!kept.set(5, [5]));
        assert!(!kept.set(0, [1]));
        assert_eq!(kept.get(5), None);
        for key in 1..=4 {
            assert_eq!(kept.get(key), Some([key]));
        }
    }
}
