//! What a bottom level is built of, as one number: the key under which a run finds again what it built
//! before (`repeats`).
//!
//! The triangles of a bottom level are made on the GPU, from what the kernel is told of each geometry
//! (`graphics_layer_metal::ray_triangles::TriangleSource`: counts, forms, stride, transform) and from the
//! indices and positions it reads in the game's memory. The structure is built from those triangles, by a
//! usage, with each geometry opaque or not. The key folds exactly these together, and no address: a mesh the
//! game streams out and in again lies somewhere else and is the same mesh.
//!
//! **What the key cannot know.** It reads the game's memory on the processor when the game calls the builder;
//! the kernel reads it on the GPU when the list runs. Where a dispatch earlier in the same list writes the
//! vertices (everything that moves), the processor finds what stood there before, and the key is of that.
//! Such bottom levels are the ones the game may update, so whoever acts on a key takes only those that are
//! never refitted; the count names the two apart. For a mesh that only lies there, read from a file, the two
//! reads are of the same bytes.
//!
//! The number has 128 bits, of two folds that go their own ways. It is no proof that two inputs are the same:
//! with a hundred thousand meshes in a run, two different ones under one key are not to be expected (about one
//! in 10^28 for a fold that spreads well).

use super::memory::{GameMemory, GameRange};
use std::time::Instant;

/// The key of the inputs of one bottom level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InputsKey(pub u64, pub u64);

/// One geometry of a bottom level, as its triangles are made.
#[derive(Clone, Copy, Debug)]
pub struct GeometryInputs<'a> {
    pub is_opaque: bool,
    /// What the kernel is told of it.
    pub told: &'a [u8],
    /// The game's memory the kernel reads for it: indices and positions, as far as it has them.
    pub read: [Option<GameRange>; 2],
}

/// The game's memory is read this many bytes at a time: a multiple of eight, so that the words of a range
/// are the same however it is cut.
const CHUNK_BYTE_COUNT: usize = 64 << 10;

/// Two odd numbers to multiply by, one for each fold, and what each starts from.
const MULTIPLIERS: [u64; 2] = [0x9E37_79B9_7F4A_7C15, 0xD6E8_FEB8_6659_FD93];
const STARTS: [u64; 2] = [0xA076_1D64_78BD_642F, 0xE703_7ED1_A0B4_28DB];

fn folded(sum: u64, multiplier: u64) -> u64 {
    let wide = u128::from(sum).wrapping_mul(u128::from(multiplier));
    (wide as u64) ^ ((wide >> 64) as u64)
}

struct Folds([u64; 2]);

impl Folds {
    fn word(&mut self, word: u64) {
        self.0[0] = folded(self.0[0] ^ word, MULTIPLIERS[0]);
        // The halves the other way round: the second fold does not follow the first.
        self.0[1] = folded(self.0[1] ^ word.rotate_left(32), MULTIPLIERS[1]);
    }

    /// The bytes as words, the last one filled up with zeros. Whoever calls says the count of bytes first,
    /// so the zeros stand for nothing else.
    fn bytes(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.word(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            let mut last = [0; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.word(u64::from_le_bytes(last));
        }
    }
}

/// The key of a bottom level built by `usage_bits` of `geometries`, and how many bytes of the game's memory
/// were read for it. Nothing where any of them cannot be read.
pub fn key_of(
    memory: &(impl GameMemory + ?Sized),
    usage_bits: u64,
    geometries: &[GeometryInputs],
    chunk: &mut Vec<u8>,
) -> Option<(InputsKey, u64)> {
    chunk.resize(CHUNK_BYTE_COUNT, 0);
    let mut folds = Folds(STARTS);
    let mut byte_count_read = 0;
    folds.word(usage_bits);
    folds.word(geometries.len() as u64);
    for geometry in geometries {
        folds.word(u64::from(geometry.is_opaque));
        folds.word(geometry.told.len() as u64);
        folds.bytes(geometry.told);
        for range in geometry.read {
            let Some(range) = range else {
                // No such buffer: said apart from a buffer of no bytes.
                folds.word(u64::MAX);
                continue;
            };
            folds.word(range.byte_count);
            let mut read = 0;
            while read < range.byte_count {
                let count = (range.byte_count - read).min(CHUNK_BYTE_COUNT as u64) as usize;
                if !memory.read(range.address.checked_add(read)?, &mut chunk[..count]) {
                    return None;
                }
                folds.bytes(&chunk[..count]);
                read += count as u64;
            }
            byte_count_read += range.byte_count;
        }
    }
    Some((
        InputsKey(folded(folds.0[0], MULTIPLIERS[1]), folded(folds.0[1], MULTIPLIERS[0])),
        byte_count_read,
    ))
}

/// Who makes the keys of a run, and what that cost: the reads are of the thread that records the game's
/// list.
#[derive(Debug, Default)]
pub struct InputsKeys {
    /// The bytes of the last read: kept, so that a key asks for no memory.
    chunk: Vec<u8>,
    pub made: u64,
    pub not_readable: u64,
    pub byte_count_read: u64,
    pub nanoseconds: u64,
}

impl InputsKeys {
    pub fn key_of(&mut self, memory: &(impl GameMemory + ?Sized), usage_bits: u64, geometries: &[GeometryInputs]) -> Option<InputsKey> {
        let began = Instant::now();
        let key = key_of(memory, usage_bits, geometries, &mut self.chunk);
        self.nanoseconds += began.elapsed().as_nanos() as u64;
        match key {
            Some((key, byte_count_read)) => {
                self.made += 1;
                self.byte_count_read += byte_count_read;
                Some(key)
            }
            None => {
                self.not_readable += 1;
                None
            }
        }
    }

    pub fn in_words(&self) -> [(&'static str, u64); 4] {
        [
            ("keys of inputs made", self.made),
            ("keys of inputs not made: the game's memory could not be read", self.not_readable),
            ("KiB of the game's memory read for the keys", self.byte_count_read >> 10),
            ("microseconds the keys took on the threads that record", self.nanoseconds / 1000),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::memory::PiecesOfMemory;

    const TOLD: [u8; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

    fn range(address: u64, byte_count: u64) -> Option<GameRange> {
        Some(GameRange { address, byte_count })
    }

    fn one(indices: Option<GameRange>, positions: Option<GameRange>) -> [GeometryInputs<'static>; 1] {
        [GeometryInputs {
            is_opaque: true,
            told: &TOLD,
            read: [indices, positions],
        }]
    }

    fn mesh() -> PiecesOfMemory {
        let mut memory = PiecesOfMemory::default();
        memory.put(0x1000, (0..200u32).map(|byte| byte as u8).collect());
        memory.put(0x9000, (0..200u32).map(|byte| byte as u8).collect());
        memory
    }

    fn key(memory: &PiecesOfMemory, usage_bits: u64, geometries: &[GeometryInputs]) -> Option<InputsKey> {
        key_of(memory, usage_bits, geometries, &mut Vec::new()).map(|(key, _)| key)
    }

    #[test]
    fn the_same_bytes_at_another_address_have_the_same_key() {
        let memory = mesh();
        let here = key(&memory, 0, &one(range(0x1000, 24), range(0x1020, 99)));
        let there = key(&memory, 0, &one(range(0x9000, 24), range(0x9020, 99)));
        assert!(here.is_some());
        assert_eq!(here, there);
        let read = key_of(&memory, 0, &one(range(0x1000, 24), range(0x1020, 99)), &mut Vec::new())
            .unwrap()
            .1;
        assert_eq!(read, 24 + 99);
    }

    #[test]
    fn everything_the_triangles_and_the_build_come_from_changes_the_key() {
        let memory = mesh();
        let whole = one(range(0x1000, 24), range(0x1020, 99));
        let known = key(&memory, 0, &whole).unwrap();
        let mut others = vec![
            key(&memory, 1, &whole),
            key(&memory, 0, &one(range(0x1000, 24), range(0x1021, 99))),
            key(&memory, 0, &one(range(0x1000, 24), range(0x1020, 98))),
            key(&memory, 0, &one(range(0x1001, 24), range(0x1020, 99))),
            key(&memory, 0, &one(None, range(0x1020, 99))),
            key(&memory, 0, &one(range(0x1000, 0), range(0x1020, 99))),
            key(&memory, 0, &[whole[0], whole[0]]),
            key(
                &memory,
                0,
                &[GeometryInputs {
                    is_opaque: false,
                    ..whole[0]
                }],
            ),
            key(
                &memory,
                0,
                &[GeometryInputs {
                    told: &TOLD[..11],
                    ..whole[0]
                }],
            ),
        ];
        // The two buffers the other way round are another mesh.
        others.push(key(&memory, 0, &one(range(0x1020, 99), range(0x1000, 24))));
        others.push(Some(known));
        let count = others.len();
        let mut different: Vec<InputsKey> = others.into_iter().map(|key| key.expect("readable")).collect();
        different.sort();
        different.dedup();
        assert_eq!(different.len(), count, "each of them has a key of its own");
    }

    #[test]
    fn one_byte_of_a_large_buffer_changes_both_halves_and_the_cut_into_chunks_changes_nothing() {
        let byte_count = 3 * CHUNK_BYTE_COUNT + 5;
        let bytes: Vec<u8> = (0..byte_count).map(|at| (at * 7 + at / 251) as u8).collect();
        let mut memory = PiecesOfMemory::default();
        memory.put(0x10_0000, bytes.clone());
        let whole = one(None, range(0x10_0000, byte_count as u64));
        let known = key(&memory, 0, &whole).unwrap();
        // The same bytes folded in one go.
        let mut folds = Folds(STARTS);
        for word in [0, 1, 1, TOLD.len() as u64] {
            folds.word(word);
        }
        folds.bytes(&TOLD);
        folds.word(u64::MAX);
        folds.word(byte_count as u64);
        folds.bytes(&bytes);
        assert_eq!(
            known,
            InputsKey(folded(folds.0[0], MULTIPLIERS[1]), folded(folds.0[1], MULTIPLIERS[0]))
        );
        for at in [0, CHUNK_BYTE_COUNT - 1, CHUNK_BYTE_COUNT, byte_count - 1] {
            let mut changed = bytes.clone();
            changed[at] ^= 0x10;
            let mut memory = PiecesOfMemory::default();
            memory.put(0x10_0000, changed);
            let other = key(&memory, 0, &whole).unwrap();
            assert!(other.0 != known.0 && other.1 != known.1, "byte {at}");
        }
    }

    #[test]
    fn memory_that_cannot_be_read_gives_no_key_and_is_counted() {
        let memory = mesh();
        let mut keys = InputsKeys::default();
        assert_eq!(keys.key_of(&memory, 0, &one(range(0x1000, 24), range(0x1020, 999))), None);
        assert_eq!(keys.key_of(&memory, 0, &one(range(u64::MAX - 3, 24), None)), None);
        assert!(keys.key_of(&memory, 0, &one(range(0x1000, 24), None)).is_some());
        assert_eq!((keys.made, keys.not_readable, keys.byte_count_read), (1, 2, 24));
    }
}
