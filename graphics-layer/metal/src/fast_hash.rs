//! The maps and sets the layer looks into while the game records: keyed by addresses, handles and
//! small numbers of its own, never by anything from outside. The standard hasher guards against
//! chosen keys and costs a recorder two to three percent of its time; this one multiplies and folds.
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

const MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Clone, Copy, Default)]
pub struct Folded(u64);

impl Folded {
    #[inline]
    fn take(&mut self, word: u64) {
        let wide = u128::from(self.0 ^ word).wrapping_mul(u128::from(MULTIPLIER));
        self.0 = (wide as u64) ^ ((wide >> 64) as u64);
    }
}

impl Hasher for Folded {
    #[inline]
    fn finish(&self) -> u64 {
        // The table takes its place from the low bits and its mark from the high ones.
        self.0.wrapping_mul(MULTIPLIER).rotate_left(26)
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            self.take(u64::from_le_bytes(chunk.try_into().unwrap()));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut last = [0u8; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.take(u64::from_le_bytes(last) ^ ((rest.len() as u64) << 56));
        }
    }

    #[inline]
    fn write_u8(&mut self, word: u8) {
        self.take(u64::from(word));
    }
    #[inline]
    fn write_u16(&mut self, word: u16) {
        self.take(u64::from(word));
    }
    #[inline]
    fn write_u32(&mut self, word: u32) {
        self.take(u64::from(word));
    }
    #[inline]
    fn write_u64(&mut self, word: u64) {
        self.take(word);
    }
    #[inline]
    fn write_usize(&mut self, word: usize) {
        self.take(word as u64);
    }
}

pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Folded>>;
pub type Set<K> = HashSet<K, BuildHasherDefault<Folded>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_addresses_spread_over_a_table() {
        let mut places = Set::default();
        for address in (0x7000_0000_0000u64..).step_by(0x40).take(4096) {
            let mut hasher = Folded::default();
            hasher.write_u64(address);
            places.insert(hasher.finish() & 0xfff);
        }
        assert!(places.len() > 2400, "{} of 4096 places taken", places.len());
    }

    #[test]
    fn bytes_of_different_lengths_differ() {
        let of = |bytes: &[u8]| {
            let mut hasher = Folded::default();
            hasher.write(bytes);
            hasher.finish()
        };
        assert_ne!(of(&[0; 3]), of(&[0; 4]));
        assert_ne!(of(&[1, 2, 3, 4, 5, 6, 7, 8, 9]), of(&[1, 2, 3, 4, 5, 6, 7, 8]));
    }

    #[test]
    fn a_map_finds_what_was_put_in() {
        let mut map: Map<(usize, usize, u64), u32> = Map::default();
        for at in 0..10_000usize {
            map.insert((at * 0x30, 7, at as u64), at as u32);
        }
        assert!((0..10_000usize).all(|at| map[&(at * 0x30, 7, at as u64)] == at as u32));
    }
}
