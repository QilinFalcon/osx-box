//! Where the bytes of a texture lie that the game keeps row after row (the console's layout
//! without blocks), and their copy into rows with nothing between.
//!
//! A row is as long as its level's elements, rounded up to 256 bytes. The levels follow one
//! another, the smallest first. Every layer, and every slice of a volume, holds such a chain
//! of all levels, and they follow one another; a smaller level of a volume has its slices in
//! the first of them.
//!
//! The rule is the address library's, taken as the host's source states it (`tiled_levels`
//! says where it is published and under which licence), and held against the host's
//! implementation with the layouts of blocks (`tests::the_layouts_hold`).
use super::tiled_levels::{NotLaidOut, NotUntiled};

/// A texture kept in rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RowsDescription {
    /// In texels.
    pub width: u32,
    pub height: u32,
    /// The slices of a volume; 1 for a flat texture.
    pub depth: u32,
    pub level_count: u32,
    /// 1, 2, 4, 8 or 16.
    pub element_byte_count: u32,
    /// Texels along a side of an element: 1, or 4 for a block format.
    pub texels_along_an_element: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelInRows {
    /// In elements, and in slices.
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    /// Where it begins inside a chain.
    byte_offset_in_a_chain: u64,
    elements_in_a_row: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutInRows {
    description: RowsDescription,
    levels: Vec<LevelInRows>,
    chain_byte_count: u64,
}

const MOST_TEXELS_ALONG_A_SIDE: u32 = 1 << 14;
const ROW_BYTE_COUNT_MULTIPLE: u32 = 256;

impl LayoutInRows {
    pub fn new(description: RowsDescription) -> Result<Self, NotLaidOut> {
        let RowsDescription {
            width,
            height,
            depth,
            level_count,
            element_byte_count,
            texels_along_an_element: texels,
        } = description;
        let sides = [width, height, depth];
        let longest = sides.into_iter().max().unwrap_or(0);
        let levels_of_the_extent = u32::BITS - longest.leading_zeros();
        if sides.contains(&0) || longest > MOST_TEXELS_ALONG_A_SIDE || !(1..=levels_of_the_extent).contains(&level_count) {
            return Err(NotLaidOut::Extent);
        }
        if !matches!(element_byte_count, 1 | 2 | 4 | 8 | 16) || !matches!(texels, 1 | 4) {
            return Err(NotLaidOut::Element);
        }
        // What a level is given room for: the elements of level 0 halved, rounding up.
        let room = |texels_of_level_0: u32, level: u32| texels_of_level_0.div_ceil(texels).div_ceil(1 << level);
        // What a level holds: the texels halved, rounding down, in whole elements.
        let held = |texels_of_level_0: u32, level: u32| (texels_of_level_0 >> level).max(1).div_ceil(texels);
        let mut levels = Vec::with_capacity(level_count as usize);
        let mut byte_offset = 0;
        for level in (0..level_count).rev() {
            let elements_in_a_row = room(width, level).next_multiple_of(ROW_BYTE_COUNT_MULTIPLE / element_byte_count);
            levels.push(LevelInRows {
                width: held(width, level),
                height: held(height, level),
                depth: (depth >> level).max(1),
                byte_offset_in_a_chain: byte_offset,
                elements_in_a_row,
            });
            byte_offset += u64::from(elements_in_a_row) * u64::from(room(height, level)) * u64::from(element_byte_count);
        }
        levels.reverse();
        Ok(Self {
            description,
            levels,
            chain_byte_count: byte_offset,
        })
    }

    pub fn level(&self, level: u32) -> Option<&LevelInRows> {
        self.levels.get(level as usize)
    }

    /// The bytes of one chain of all levels: the distance of two layers, and of two slices.
    pub fn chain_byte_count(&self) -> u64 {
        self.chain_byte_count
    }

    /// The bytes from one row of `level` to the next.
    pub fn row_byte_count(&self, level: u32) -> Option<u64> {
        Some(u64::from(self.level(level)?.elements_in_a_row) * u64::from(self.description.element_byte_count))
    }

    /// The bytes of a chain from its beginning that hold `level` and every smaller one.
    pub fn byte_count_from(&self, level: u32) -> Option<u64> {
        let element = u64::from(self.description.element_byte_count);
        let of = self.level(level)?;
        Some(of.byte_offset_in_a_chain + (u64::from(of.height - 1) * u64::from(of.elements_in_a_row) + u64::from(of.width)) * element)
    }

    /// Copies one level out of the chain that begins at `chain` (a layer's, or a slice's of a
    /// volume): `width * height` elements, row after row. `memory` begins where the texture's
    /// memory begins.
    pub fn copy_level_of_a_chain(&self, level: u32, chain: u32, memory: &[u8], rows: &mut [u8]) -> Result<(), NotUntiled> {
        let (row_byte_count, places) = self.places_of_the_rows(level, chain, rows.len(), memory.len())?;
        for (from, into) in places.zip(rows.chunks_exact_mut(row_byte_count)) {
            into.copy_from_slice(&memory[from..from + row_byte_count]);
        }
        Ok(())
    }

    /// The way back of `copy_level_of_a_chain`: puts the rows where the level keeps them.
    /// What lies between them stays.
    pub fn put_level_of_a_chain(&self, level: u32, chain: u32, rows: &[u8], memory: &mut [u8]) -> Result<(), NotUntiled> {
        let (row_byte_count, places) = self.places_of_the_rows(level, chain, rows.len(), memory.len())?;
        for (to, from) in places.zip(rows.chunks_exact(row_byte_count)) {
            memory[to..to + row_byte_count].copy_from_slice(from);
        }
        Ok(())
    }

    /// The bytes of a row, and where in the texture's memory each row of a level begins; held
    /// against the lengths of the rows and the memory given.
    fn places_of_the_rows(
        &self,
        level: u32,
        chain: u32,
        byte_count_of_the_rows: usize,
        byte_count_of_the_memory: usize,
    ) -> Result<(usize, impl Iterator<Item = usize> + use<>), NotUntiled> {
        let of = self.level(level).ok_or(NotUntiled::NoSuchLevel)?;
        let element = self.description.element_byte_count as usize;
        let row_byte_count = of.width as usize * element;
        if byte_count_of_the_rows != row_byte_count * of.height as usize {
            return Err(NotUntiled::RowsOfAnotherSize);
        }
        let first_byte = u64::from(chain) * self.chain_byte_count + of.byte_offset_in_a_chain;
        let last_byte = u64::from(chain) * self.chain_byte_count + self.byte_count_from(level).ok_or(NotUntiled::NoSuchLevel)?;
        if (byte_count_of_the_memory as u64) < last_byte {
            return Err(NotUntiled::MemoryTooShort);
        }
        let distance_of_rows = of.elements_in_a_row as usize * element;
        Ok((
            row_byte_count,
            (0..of.height as usize).map(move |row| first_byte as usize + row * distance_of_rows),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tiled_volume::tests::made_up_memory;
    use super::*;

    /// Width, height, the slices of a volume, layers, levels, bytes of an element, texels
    /// along one; then the bytes of the whole texture and a sum (FNV-1a) over the rows of
    /// every level of every layer, untiled from `made_up_memory`: what the host's
    /// implementation gives for the same.
    ///
    /// Four of a comparison outside the repository: 23,478 layouts, volumes and textures of
    /// 1 to 17 layers, every size of element, sides from 1 to 256; the whole size and the rows
    /// of every level (of the first, the middle and the last layer; 182 million elements)
    /// were equal. No texture of the game in rows was copied by either.
    #[rustfmt::skip]
    const HELD_AGAINST_THE_HOSTS: [(u32, u32, u32, u32, u32, u32, u32, u64, u64); 4] = [
        (100, 33, 17, 1, 7, 4, 1, 448256, 0x792462dec29e53f9),
        (64, 64, 16, 1, 7, 8, 4, 135168, 0xe1cab0de1e5c8a2e),
        (257, 130, 1, 3, 9, 4, 1, 728064, 0x3bc93d9a98db3316),
        (64, 64, 1, 1, 7, 16, 4, 8448, 0xa2c48c88b1cfd19e),
    ];

    #[test]
    fn a_slice_put_back_is_the_slice_and_nothing_beside_it_changes() {
        let layout = LayoutInRows::new(RowsDescription {
            width: 33,
            height: 32,
            depth: 3,
            level_count: 1,
            element_byte_count: 4,
            texels_along_an_element: 1,
        })
        .unwrap();
        let before = made_up_memory(layout.chain_byte_count() * 3);
        let mut rows = vec![0u8; 33 * 32 * 4];
        layout.copy_level_of_a_chain(0, 1, &before, &mut rows).unwrap();
        let other: Vec<u8> = rows.iter().map(|byte| !byte).collect();
        let mut memory = before.clone();
        layout.put_level_of_a_chain(0, 1, &other, &mut memory).unwrap();
        assert_eq!(memory.iter().zip(&before).filter(|(now, then)| now != then).count(), rows.len());
        layout.copy_level_of_a_chain(0, 1, &memory, &mut rows).unwrap();
        assert!(rows == other);
    }

    #[test]
    fn the_layouts_hold() {
        for (width, height, depth, layer_count, level_count, element, texels, byte_count, sum_of_the_rows) in HELD_AGAINST_THE_HOSTS {
            let layout = LayoutInRows::new(RowsDescription {
                width,
                height,
                depth,
                level_count,
                element_byte_count: element,
                texels_along_an_element: texels,
            })
            .unwrap();
            assert_eq!(layout.chain_byte_count() * u64::from(depth * layer_count), byte_count);
            let memory = made_up_memory(byte_count);
            let mut sum = 0xcbf2_9ce4_8422_2325_u64;
            for layer in 0..layer_count {
                for level in 0..level_count {
                    let of = *layout.level(level).unwrap();
                    for slice in 0..of.depth {
                        let mut rows = vec![0u8; (of.width * of.height * element) as usize];
                        layout.copy_level_of_a_chain(level, layer + slice, &memory, &mut rows).unwrap();
                        for byte in rows {
                            sum = (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                        }
                    }
                }
            }
            assert_eq!(sum, sum_of_the_rows, "{width} by {height} by {depth}, {layer_count} layers");
        }
    }

    #[test]
    fn a_level_is_copied_from_memory_that_ends_with_it_and_from_no_less() {
        let layout = LayoutInRows::new(RowsDescription {
            width: 64,
            height: 64,
            depth: 1,
            level_count: 7,
            element_byte_count: 4,
            texels_along_an_element: 1,
        })
        .unwrap();
        let needed = layout.byte_count_from(2).unwrap() as usize;
        let memory = made_up_memory(needed as u64);
        let mut rows = vec![0u8; 16 * 16 * 4];
        assert_eq!(layout.copy_level_of_a_chain(2, 0, &memory, &mut rows), Ok(()));
        assert_eq!(
            layout.copy_level_of_a_chain(2, 0, &memory[..needed - 1], &mut rows),
            Err(NotUntiled::MemoryTooShort)
        );
        assert_eq!(
            layout.copy_level_of_a_chain(1, 0, &memory, &mut rows),
            Err(NotUntiled::RowsOfAnotherSize)
        );
        assert_eq!(layout.copy_level_of_a_chain(7, 0, &memory, &mut rows), Err(NotUntiled::NoSuchLevel));
    }
}
