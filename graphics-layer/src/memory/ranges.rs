//! The game's reservations of blocks as the GPU has them: for each a range of addresses laid
//! out as the game's own, in which every block shows the pages the game mapped there. The
//! console's GPU reads by the game's address and goes on as far as the program says; so does a
//! program here, whatever pages follow each other.
//!
//! A range stands as long as the process: it is addresses and no memory, and a reservation made
//! again at the same place finds it. What the game maps and takes away is noted, and given to
//! the queue at the next commit as it stands then (`GamesMemory::map_what_changed`).
use crate::pass::host::BytesOfTheGame;
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::library_memory::{MadeBuffer, TILE_BYTE_COUNT};
use graphics_layer_metal::list::BufferHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub bytes: BytesOfTheGame,
    pub buffer: BufferHandle,
    pub gpu_address: GpuAddress,
}

fn end_of(bytes: BytesOfTheGame) -> u64 {
    bytes.address.saturating_add(bytes.byte_count)
}

fn between(from: u64, to: u64) -> Option<BytesOfTheGame> {
    (from < to).then(|| BytesOfTheGame {
        address: from,
        byte_count: to - from,
    })
}

fn in_both(one: BytesOfTheGame, other: BytesOfTheGame) -> Option<BytesOfTheGame> {
    between(one.address.max(other.address), end_of(one).min(end_of(other)))
}

#[derive(Debug, Default)]
pub struct Ranges {
    /// By address, rising; no two hold the same byte.
    standing: Vec<Range>,
    /// Where mappings came or went since they were last given to the queue.
    changed: Vec<BytesOfTheGame>,
}

impl Ranges {
    /// The range that holds the byte at `address`.
    pub fn holding(&self, address: u64) -> Option<Range> {
        let after = self.standing.partition_point(|range| range.bytes.address <= address);
        let range = self.standing[after.checked_sub(1)?];
        (address < end_of(range.bytes)).then_some(range)
    }

    /// The parts of the reservation `bytes` that no range holds yet, each in as few parts as
    /// ranges of `longest` bytes allow. Only whole tiles are in a range.
    pub fn to_be_made(&self, bytes: BytesOfTheGame, longest: u64) -> Vec<BytesOfTheGame> {
        let end = end_of(bytes) / TILE_BYTE_COUNT * TILE_BYTE_COUNT;
        let mut from = bytes.address.next_multiple_of(TILE_BYTE_COUNT);
        let mut parts = Vec::new();
        while from < end && longest != 0 {
            if let Some(range) = self.holding(from) {
                from = end_of(range.bytes);
                continue;
            }
            let next = self.standing.iter().map(|range| range.bytes.address).find(|begins| *begins > from);
            let to = end.min(next.unwrap_or(u64::MAX)).min(from.saturating_add(longest));
            parts.extend(between(from, to));
            from = to;
        }
        parts
    }

    /// `made` is over the addresses `bytes`, which no range held.
    pub fn stand(&mut self, bytes: BytesOfTheGame, made: MadeBuffer) {
        let place = self.standing.partition_point(|range| range.bytes.address < bytes.address);
        self.standing.insert(
            place,
            Range {
                bytes,
                buffer: made.buffer,
                gpu_address: made.gpu_address,
            },
        );
    }

    /// Mappings came or went at `bytes`.
    pub fn change(&mut self, bytes: BytesOfTheGame) {
        let here = self.standing.iter().filter_map(|range| in_both(range.bytes, bytes));
        self.changed.extend(here);
    }

    /// Every tile of every range is to be given to the queue once more.
    pub fn change_everywhere(&mut self) {
        self.changed = self.standing.iter().map(|range| range.bytes).collect();
    }

    pub fn have_changed(&self) -> bool {
        !self.changed.is_empty()
    }

    /// Every byte noted by `change` since the last call, once, each run with its range.
    pub fn take_changed(&mut self) -> Vec<(Range, BytesOfTheGame)> {
        let mut changed = std::mem::take(&mut self.changed);
        changed.sort_unstable_by_key(|bytes| bytes.address);
        let mut runs: Vec<BytesOfTheGame> = Vec::new();
        for bytes in changed {
            match runs.last_mut() {
                Some(run) if bytes.address <= end_of(*run) => run.byte_count = end_of(*run).max(end_of(bytes)) - run.address,
                _ => runs.push(bytes),
            }
        }
        let in_ranges = |run: BytesOfTheGame| self.standing.iter().filter_map(move |range| Some((*range, in_both(range.bytes, run)?)));
        runs.into_iter().flat_map(in_ranges).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: u64 = TILE_BYTE_COUNT;

    const fn tiles(first: u64, count: u64) -> BytesOfTheGame {
        BytesOfTheGame {
            address: first * TILE,
            byte_count: count * TILE,
        }
    }

    fn made(number: u64) -> MadeBuffer {
        MadeBuffer {
            buffer: BufferHandle(number),
            gpu_address: GpuAddress(number << 40),
        }
    }

    #[test]
    fn a_reservation_is_one_range_or_as_few_as_the_longest_allows_and_only_where_none_stands() {
        let mut ranges = Ranges::default();
        assert_eq!(ranges.to_be_made(tiles(4, 10), 100 * TILE), [tiles(4, 10)]);
        assert_eq!(ranges.to_be_made(tiles(4, 10), 6 * TILE), [tiles(4, 6), tiles(10, 4)]);
        assert_eq!(ranges.to_be_made(tiles(4, 10), 0), []);
        ranges.stand(tiles(6, 2), made(1));
        assert_eq!(ranges.to_be_made(tiles(4, 10), 100 * TILE), [tiles(4, 2), tiles(8, 6)]);
        assert_eq!(ranges.to_be_made(tiles(6, 2), 100 * TILE), []);
        assert_eq!(ranges.holding(7 * TILE + 5).map(|range| range.buffer), Some(BufferHandle(1)));
        assert_eq!((ranges.holding(8 * TILE), ranges.holding(6 * TILE - 1)), (None, None));
    }

    #[test]
    fn what_changed_is_told_once_each_byte_and_cut_to_the_ranges() {
        let mut ranges = Ranges::default();
        ranges.stand(tiles(10, 10), made(2));
        ranges.stand(tiles(4, 6), made(1));
        ranges.change(tiles(30, 1));
        assert!(!ranges.have_changed(), "in no range");
        ranges.change(tiles(12, 2));
        ranges.change(tiles(12, 1));
        ranges.change(tiles(8, 3));
        assert!(ranges.have_changed());
        let told: Vec<_> = ranges.take_changed().into_iter().map(|(range, bytes)| (range.buffer.0, bytes)).collect();
        assert_eq!(told, [(1, tiles(8, 2)), (2, tiles(10, 1)), (2, tiles(12, 2))]);
        assert!(!ranges.have_changed());
    }
}
