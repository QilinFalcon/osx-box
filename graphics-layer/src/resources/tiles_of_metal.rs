//! Where Metal keeps the bytes of a sparse texture's levels, for textures whose bytes were put
//! so ahead of time (`asset-converter`): the game's own pages are then the texture's.
//!
//! The rule, in tiles of 16 KiB: a level with both sides as long as a tile's has tiles of its
//! own, one row of tiles after the other, inside each the elements in Morton order, x first.
//! From the first level with a shorter side on, the levels lie one behind the other at steps of
//! 128 bytes, the largest first (the tail), each in squares of its shorter side in Morton
//! order. Asahi's driver documents it for the M1 and M2 (Mesa, `src/asahi/layout`, MIT, Alyssa
//! Rosenzweig). Held against an M6 for each of the 668 shapes of the game's flat block
//! textures (`prototypes/metal-experiments/tiles-of-the-game.m`): every block was where the rule says. For sides that are no powers of two it does
//! not hold in the tail, so there is no such layout here. What the device says of the tail and
//! the tiles is held against this at every texture (`TilesOfMetal::tile_counts`).
//!
//! **Where the tiles lie in the game's memory.** The game brings the smallest levels first and
//! needs memory that holds the levels from some level on to be the front part of the whole, as
//! the console's layouts are. In small blocks the converter chooses the sizes the game goes by,
//! so the tail comes first and then the levels, the smallest first, with nothing between. In
//! large blocks the sizes are the console's library's: a level begins where its own blocks did,
//! and what shared one block lies in that block in the same order.
use super::tiled_levels::{TiledDescription, TiledLayout, TiledMode};
use std::ops::Range;

pub const TILE_BYTE_COUNT: u64 = 16 << 10;
const STEP_IN_THE_TAIL: u64 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Level {
    /// In elements.
    size: [u32; 2],
    first_byte: u64,
    /// The squares or tiles its elements are woven in.
    woven: [u32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TilesOfMetal {
    levels: Vec<Level>,
    first_level_of_the_tail: u32,
    tail_tile_count: u32,
    element_byte_count: u32,
    byte_counts: Vec<u64>,
}

fn morton(x: u32, y: u32, [width, height]: [u32; 2]) -> u64 {
    let (mut place, mut bit_of_the_place) = (0, 0);
    let mut bit = 1;
    while bit < width.max(height) {
        for (position, side) in [(x, width), (y, height)] {
            if bit < side {
                place |= u64::from(position & bit != 0) << bit_of_the_place;
                bit_of_the_place += 1;
            }
        }
        bit <<= 1;
    }
    place
}

impl TilesOfMetal {
    /// Nothing for a texture that is not of blocks of four by four texels, or whose sides are no
    /// powers of two; and in large blocks where the tiles do not fit where the console's were.
    pub fn new(of: TiledDescription) -> Option<Self> {
        let tile = match of.element_byte_count {
            8 => [64, 32],
            16 => [32, 32],
            _ => return None,
        };
        if of.texels_along_an_element != 4 || !of.width.is_power_of_two() || !of.height.is_power_of_two() {
            return None;
        }
        let console = TiledLayout::new(of).ok()?;
        let in_large_blocks = match of.mode {
            TiledMode::Blocks4KibStandard => false,
            TiledMode::Blocks64KibDisplay => true,
            _ => return None,
        };
        let size = |level: u32| [of.width, of.height].map(|side| (side >> level).max(1).div_ceil(4));
        let has_tiles = |level: &u32| size(*level)[0] >= tile[0] && size(*level)[1] >= tile[1];
        let byte_count = |level: u32| u64::from(size(level)[0] * size(level)[1] * of.element_byte_count);
        let first_level_of_the_tail = (0..of.level_count).take_while(has_tiles).count() as u32;

        let mut levels = vec![Level { size: [0; 2], first_byte: 0, woven: tile }; of.level_count as usize];
        let mut end = 0;
        for level in first_level_of_the_tail..of.level_count {
            let size = size(level);
            levels[level as usize] = Level { size, first_byte: end, woven: [size[0].min(size[1]); 2] };
            end += byte_count(level).next_multiple_of(STEP_IN_THE_TAIL);
        }
        let tail_tile_count = end.div_ceil(TILE_BYTE_COUNT) as u32;
        end = end.next_multiple_of(TILE_BYTE_COUNT);
        if in_large_blocks && end > console.byte_count_from(of.level_count - 1)? {
            return None;
        }
        let mut byte_counts = vec![end; of.level_count as usize];
        for level in (0..first_level_of_the_tail).rev() {
            let first_byte = if in_large_blocks && level < console.first_level_of_the_tail() { console.level(level)?.byte_offset() } else { end };
            let ends = first_byte + byte_count(level);
            if first_byte < end || in_large_blocks && ends > console.byte_count_from(level)? {
                return None;
            }
            end = ends;
            levels[level as usize] = Level { size: size(level), first_byte, woven: tile };
            byte_counts[level as usize] = end;
        }
        Some(Self { levels, first_level_of_the_tail, tail_tile_count, element_byte_count: of.element_byte_count, byte_counts })
    }

    /// The levels from this one on share the tail; the count of levels where there is none.
    pub fn first_level_of_the_tail(&self) -> u32 {
        self.first_level_of_the_tail
    }

    fn own_byte_count(&self, of: &Level) -> u64 {
        u64::from(of.size[0] * of.size[1] * self.element_byte_count)
    }

    /// The tiles of each level: of the tail's first level the tail's, none for the others in it.
    pub fn tile_counts(&self) -> Vec<u32> {
        let of = |(number, level): (u32, &Level)| match number.cmp(&self.first_level_of_the_tail) {
            std::cmp::Ordering::Less => (self.own_byte_count(level) / TILE_BYTE_COUNT) as u32,
            std::cmp::Ordering::Equal => self.tail_tile_count,
            std::cmp::Ordering::Greater => 0,
        };
        (0..).zip(&self.levels).map(of).collect()
    }

    /// How many tiles lie side by side in the level; of the tail all.
    pub fn tiles_across(&self, level: u32) -> Option<u32> {
        let of = self.levels.get(level as usize)?;
        Some(if level < self.first_level_of_the_tail { of.size[0] / of.woven[0] } else { self.tail_tile_count })
    }

    /// The bytes of the texture's memory that are the level's tiles; for a level of the tail the
    /// whole tail's.
    pub fn bytes_of_the_tiles(&self, level: u32) -> Option<Range<u64>> {
        let of = self.levels.get(level as usize)?;
        Some(match level < self.first_level_of_the_tail {
            true => of.first_byte..of.first_byte + self.own_byte_count(of),
            false => 0..u64::from(self.tail_tile_count) * TILE_BYTE_COUNT,
        })
    }

    /// The bytes memory has to have to hold the levels from `level` on.
    pub fn byte_count_from(&self, level: u32) -> Option<u64> {
        self.byte_counts.get(level as usize).copied()
    }

    pub fn row_byte_count(&self, level: u32) -> Option<u64> {
        Some(self.own_byte_count(self.levels.get(level as usize)?))
    }

    /// Says where each element of the level begins in memory, row after row.
    fn each_place(&self, level: u32, mut each: impl FnMut(usize)) -> Option<()> {
        let of = self.levels.get(level as usize)?;
        let ([width, height], woven, element) = (of.size, of.woven, u64::from(self.element_byte_count));
        let (across, in_one) = (u64::from(width / woven[0]), u64::from(woven[0] * woven[1]));
        // The two halves of a place are woven once for each column and row, not for each element.
        let of_x: Vec<u64> = (0..width).map(|x| u64::from(x / woven[0]) * in_one + morton(x % woven[0], 0, woven)).collect();
        for y in 0..height {
            let of_y = u64::from(y / woven[1]) * across * in_one + morton(0, y % woven[1], woven);
            of_x.iter().for_each(|of_x| each((of.first_byte + (of_x + of_y) * element) as usize));
        }
        Some(())
    }

    /// Puts the rows of one level where its elements lie in the texture's memory. Nothing where
    /// the rows or the memory are not the level's.
    pub fn put(&self, level: u32, rows: &[u8], memory: &mut [u8]) -> Option<()> {
        self.fits(level, rows.len(), memory.len())?;
        let element = self.element_byte_count as usize;
        let mut rows = rows.chunks_exact(element);
        self.each_place(level, |place| memory[place..place + element].copy_from_slice(rows.next().expect("as many as places")))
    }

    /// The way back of `put`.
    pub fn take(&self, level: u32, memory: &[u8], rows: &mut [u8]) -> Option<()> {
        self.fits(level, rows.len(), memory.len())?;
        let element = self.element_byte_count as usize;
        let mut rows = rows.chunks_exact_mut(element);
        self.each_place(level, |place| rows.next().expect("as many as places").copy_from_slice(&memory[place..place + element]))
    }

    fn fits(&self, level: u32, row_byte_count: usize, memory_byte_count: usize) -> Option<()> {
        (self.row_byte_count(level)? == row_byte_count as u64 && self.byte_count_from(level)? <= memory_byte_count as u64).then_some(())
    }
}

/// The boxes (x, y, width, height), in tiles, that `count` tiles from the `first` on make of a
/// level with `across` of them side by side.
pub fn boxes_of_tiles(first: u32, count: u32, across: u32) -> Vec<[u32; 4]> {
    let (mut first, end) = (first, first + count);
    let mut boxes = Vec::new();
    while first < end {
        let (x, y) = (first % across, first / across);
        let whole_rows = (end - first) / across;
        let of = if x == 0 && whole_rows != 0 { [0, y, across, whole_rows] } else { [x, y, (across - x).min(end - first), 1] };
        first += of[2] * of[3];
        boxes.push(of);
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles(width: u32, height: u32, level_count: u32, element_byte_count: u32, mode: TiledMode) -> Option<TilesOfMetal> {
        TilesOfMetal::new(TiledDescription { width, height, level_count, element_byte_count, texels_along_an_element: 4, mode })
    }

    #[test]
    fn in_small_blocks_the_tail_comes_first_and_nothing_lies_between() {
        let of = tiles(1024, 1024, 9, 8, TiledMode::Blocks4KibStandard).unwrap();
        assert_eq!((of.first_level_of_the_tail(), of.tile_counts()), (3, vec![32, 8, 2, 1, 0, 0, 0, 0, 0]));
        assert_eq!((0..5).map(|level| of.byte_count_from(level).unwrap() >> 14).collect::<Vec<_>>(), [43, 11, 3, 1, 1]);
        assert_eq!(of.bytes_of_the_tiles(2), Some(1 << 14..3 << 14));
        assert_eq!((of.tiles_across(0), of.tiles_across(3)), (Some(4), Some(1)));
    }

    #[test]
    fn in_large_blocks_a_level_begins_where_the_consoles_did() {
        // 1024 x 1024 of BC7: the tail and 128 x 128 in the console's one block, then 1, 4, 16.
        let of = tiles(1024, 1024, 9, 16, TiledMode::Blocks64KibDisplay).unwrap();
        let begins = [0, 1, 2, 3, 4].map(|level| of.bytes_of_the_tiles(level).unwrap().start);
        assert_eq!(begins, [6 << 16, 2 << 16, 1 << 16, 1 << 14, 0]);
        assert_eq!(of.byte_count_from(0), Some(22 << 16));
    }

    #[test]
    fn what_was_not_held_against_a_device_has_no_layout() {
        assert!(tiles(576, 512, 1, 16, TiledMode::Blocks4KibStandard).is_none());
        assert!(tiles(512, 512, 1, 4, TiledMode::Blocks4KibStandard).is_none());
        assert!(tiles(512, 512, 1, 16, TiledMode::Blocks64KibStandard).is_none());
    }

    #[test]
    fn every_element_has_a_place_of_its_own_and_comes_back() {
        for (width, height, level_count) in [(256, 256, 7), (1024, 128, 9), (32, 512, 8), (4, 4, 1), (8, 64, 4)] {
            for element in [8, 16] {
                let of = tiles(width, height, level_count, element, TiledMode::Blocks4KibStandard).unwrap();
                let mut memory = vec![0; of.byte_count_from(0).unwrap() as usize];
                let rows = |level: u32| vec![level as u8 + 1; of.row_byte_count(level).unwrap() as usize];
                (0..level_count).for_each(|level| of.put(level, &rows(level), &mut memory).unwrap());
                for level in 0..level_count {
                    let mut back = vec![0; rows(level).len()];
                    of.take(level, &memory, &mut back).unwrap();
                    assert!(back == rows(level), "{width}x{height} level {level}: another level lies there");
                    let mut places = Vec::new();
                    of.each_place(level, |place| places.push(place)).unwrap();
                    places.sort_unstable();
                    places.dedup();
                    assert_eq!(places.len() * element as usize, back.len());
                }
            }
        }
    }

    #[test]
    fn places_are_those_an_m6_has() {
        // Of 256 x 256 of BC1 the second level is the tail, a square of 32 x 32 blocks.
        let of = tiles(256, 256, 2, 8, TiledMode::Blocks4KibStandard).unwrap();
        let mut places = Vec::new();
        of.each_place(1, |place| places.push(place)).unwrap();
        assert_eq!(of.first_level_of_the_tail(), 1);
        assert_eq!([[1, 0], [0, 1], [2, 3], [31, 31]].map(|[x, y]| places[y * 32 + x]), [8, 16, 14 * 8, 1023 * 8]);
    }

    #[test]
    fn tiles_in_a_row_make_as_few_boxes_as_they_can() {
        assert_eq!(boxes_of_tiles(0, 8, 4), [[0, 0, 4, 2]]);
        assert_eq!(boxes_of_tiles(6, 7, 4), [[2, 1, 2, 1], [0, 2, 4, 1], [0, 3, 1, 1]]);
        assert_eq!(boxes_of_tiles(1, 2, 8), [[1, 0, 2, 1]]);
    }
}
