//! Where the bytes of a streamed texture's levels lie in the game's memory, and their copy
//! into plain rows (the untile).
//!
//! The game keeps these textures as the console's GPU reads them: not row after row, but in
//! blocks of 4 KiB or 64 KiB inside which the bits of a position are woven into the address,
//! with the small levels sharing one block (the tail). The smallest levels come first in
//! memory and level 0 last, so memory that holds the levels from some level on is the front
//! part of the whole.
//!
//! The rules are those of AMD's address library for this GPU generation (in Mesa under
//! `src/amd/addrlib`: `gfx10addrlib.cpp`, `addrlib2.cpp` and the patterns of
//! `gfx10SwizzlePattern.h`), which is published under the MIT licence, Copyright (C)
//! 2007-2026 Advanced Micro Devices, Inc. They were taken as the host's source states them,
//! not from that library's own text. Before it was committed this module was held against the
//! host's implementation, outside the repository: 22,890 layouts of both modes, every size of
//! element, sizes from 1 to 2048 that are and are not powers of two, with one level, two, all
//! and all but two; the bytes of memory from each level on and the place of every element
//! (1.1 thousand million) were equal. The numbers of `tests::the_layouts_hold` are a few of
//! that comparison's. What it does not show: that the host's rules are the console's; for
//! that there are the host's own runs and the 3,838 textures untiled from disk by the same
//! rules (`docs/engine/render-pipeline.md` 21.1). Only what a streamed texture of this game is: flat,
//! one sample. The game's description names a mode by the console's number or leaves it to
//! the console's library; the six modes whose addresses need nothing of the GPU's own
//! configuration are here (the four the first comparison had not were held against the
//! host's the same way later: `tests::the_other_modes_hold`).
//!
//! **Layers** (read in the host's source, which states the address library's rule): each
//! layer holds its whole chain of levels as a flat texture does, and the layers follow one
//! another, the bytes of a whole flat texture apart. Held against the host's implementation
//! in the same way, outside the repository: 1,456 layouts of 2, 3, 8 and 64 layers in both
//! modes, every size of element; the whole size, the distance of the layers and the rows of
//! every level of the first, the second and the last layer were equal (1.06 thousand million
//! elements). `tests::layers_hold` keeps four of them.
//!
//! An element is what a format stores as one unit: a texel, or a block of four by four texels
//! of a block format.

use super::blocks_to_rows::SliceInBlocks;

/// The ways the console lays a flat texture out in blocks whose addresses need nothing of the
/// GPU's own configuration: blocks of three sizes, each with one of two patterns (which the
/// address library calls standard and display).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TiledMode {
    Blocks256Standard,
    Blocks256Display,
    Blocks4KibStandard,
    Blocks4KibDisplay,
    Blocks64KibStandard,
    Blocks64KibDisplay,
}

impl TiledMode {
    /// WRITTEN DOWN, NOT DERIVED: the console's numbers of these modes, from its published
    /// list. Listed in the README under what is written down.
    pub const fn of_the_consoles_number(number: u8) -> Option<Self> {
        Some(match number {
            1 => Self::Blocks256Standard,
            2 => Self::Blocks256Display,
            5 => Self::Blocks4KibStandard,
            6 => Self::Blocks4KibDisplay,
            9 => Self::Blocks64KibStandard,
            10 => Self::Blocks64KibDisplay,
            _ => return None,
        })
    }

    const fn block_byte_count_power(self) -> u32 {
        match self {
            Self::Blocks256Standard | Self::Blocks256Display => 8,
            Self::Blocks4KibStandard | Self::Blocks4KibDisplay => 12,
            Self::Blocks64KibStandard | Self::Blocks64KibDisplay => 16,
        }
    }

    const fn is_display(self) -> bool {
        matches!(self, Self::Blocks256Display | Self::Blocks4KibDisplay | Self::Blocks64KibDisplay)
    }

    /// Which address bit of the lowest eight each bit of x and y takes, for an element of 1,
    /// 2, 4, 8 and 16 bytes: `(x bits, y bits)`, lowest position bit first.
    const fn lowest_bits(self, element_byte_count_power: u32) -> (&'static [u32], &'static [u32]) {
        match (self.is_display(), element_byte_count_power) {
            (false, 0) => (&[0, 1, 2, 3], &[4, 5, 6, 7]),
            (false, 1) => (&[1, 2, 3, 7], &[4, 5, 6]),
            (false, 2) => (&[2, 3, 7], &[4, 5, 6]),
            (false, 3) => (&[3, 6, 7], &[4, 5]),
            (false, _) => (&[6, 7], &[4, 5]),
            (true, 0) => (&[0, 1, 2, 6], &[4, 3, 5, 7]),
            (true, 1) => (&[1, 2, 3, 7], &[4, 5, 6]),
            (true, 2) => (&[2, 3, 6], &[4, 5, 7]),
            (true, 3) => (&[3, 5, 6], &[4, 7]),
            (true, _) => (&[4, 6], &[5, 7]),
        }
    }
}

/// A streamed texture as its bytes are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TiledDescription {
    /// In texels.
    pub width: u32,
    pub height: u32,
    pub level_count: u32,
    /// 1, 2, 4, 8 or 16.
    pub element_byte_count: u32,
    /// Texels along a side of an element: 1, or 4 for a block format.
    pub texels_along_an_element: u32,
    pub mode: TiledMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotLaidOut {
    /// No texel, no level, more texels than a texture of the console has, or more levels than
    /// the extent has.
    Extent,
    /// An element of a size, or of a count of texels, that no format has.
    Element,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotUntiled {
    NoSuchLevel,
    /// The rows given are not the level's: its elements, row after row, nothing between.
    RowsOfAnotherSize,
    /// The memory given ends before the level's last byte.
    MemoryTooShort,
}

/// One level in the texture's memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TiledLevel {
    /// In elements.
    pub width: u32,
    pub height: u32,
    /// Where its first block begins; 0 for a level of the tail.
    byte_offset: u64,
    /// How many blocks lie side by side in a row of blocks.
    blocks_across: u32,
    /// For a level of the tail: where in the tail's block it begins, in elements.
    first_element: (u32, u32),
    /// The bytes of memory from its beginning that hold this level and every smaller one.
    byte_count_with_the_smaller_levels: u64,
}

impl TiledLevel {
    /// Where its first block begins; 0 for a level of the tail.
    pub fn byte_offset(&self) -> u64 {
        self.byte_offset
    }

    /// How many blocks lie side by side in a row of blocks.
    pub fn blocks_across(&self) -> u32 {
        self.blocks_across
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiledLayout {
    description: TiledDescription,
    block_byte_count_power: u32,
    /// For each x and each y inside a block, the bits it gives the address.
    address_bits_of_x: Vec<u32>,
    address_bits_of_y: Vec<u32>,
    levels: Vec<TiledLevel>,
    /// The first of the small levels that share one block, the tail; the count of levels
    /// where there is none.
    first_level_of_the_tail: u32,
}

const MOST_TEXELS_ALONG_A_SIDE: u32 = 1 << 14;
/// The smallest blocks of the hardware, of 256 bytes, in elements by the element's size: the
/// steps levels of the tail are placed in.
const ELEMENTS_OF_256_BYTES: [(u32, u32); 5] = [(16, 16), (16, 8), (8, 8), (8, 4), (4, 4)];

/// The address bits every position along one axis gives, from the bit each position bit takes.
fn spread(position_bits: &[u32]) -> Vec<u32> {
    (0..1u32 << position_bits.len())
        .map(|position| {
            position_bits
                .iter()
                .enumerate()
                .map(|(bit, address_bit)| ((position >> bit) & 1) << address_bit)
                .sum()
        })
        .collect()
}

impl TiledLayout {
    pub fn new(description: TiledDescription) -> Result<Self, NotLaidOut> {
        let TiledDescription {
            width,
            height,
            level_count,
            element_byte_count,
            texels_along_an_element: texels,
            mode,
        } = description;
        let sides = 1..=MOST_TEXELS_ALONG_A_SIDE;
        let levels_of_the_extent = u32::BITS - width.max(height).leading_zeros();
        if !sides.contains(&width) || !sides.contains(&height) || !(1..=levels_of_the_extent).contains(&level_count) {
            return Err(NotLaidOut::Extent);
        }
        if !matches!(element_byte_count, 1 | 2 | 4 | 8 | 16) || !matches!(texels, 1 | 4) {
            return Err(NotLaidOut::Element);
        }
        let element_power = element_byte_count.trailing_zeros();
        let block_power = mode.block_byte_count_power();

        // Above the lowest eight, the address bits go to y and x in turn.
        let (lowest_of_x, lowest_of_y) = mode.lowest_bits(element_power);
        let (mut bits_of_x, mut bits_of_y) = (lowest_of_x.to_vec(), lowest_of_y.to_vec());
        for address_bit in 8..block_power {
            if address_bit % 2 == 0 { &mut bits_of_y } else { &mut bits_of_x }.push(address_bit);
        }
        let (block_width, block_height) = (1u32 << bits_of_x.len(), 1u32 << bits_of_y.len());

        // What a level is given room for: the elements of level 0 halved, rounding up.
        let room = |texels_of_level_0: u32, level: u32| texels_of_level_0.div_ceil(texels).div_ceil(1 << level);
        // What a level holds: the texels halved, rounding down, in whole elements.
        let held = |texels_of_level_0: u32, level: u32| (texels_of_level_0 >> level).max(1).div_ceil(texels);

        // The tail: the first level that fits half a block's width and whose rest is few enough.
        // Blocks of 256 bytes have no tail.
        let most_levels_in_the_tail = if block_power == 8 { 0 } else { block_power - 4 };
        let first_of_the_tail = if level_count == 1 {
            level_count
        } else {
            (0..level_count)
                .find(|&level| {
                    room(width, level) <= block_width / 2
                        && room(height, level) <= block_height
                        && level_count - level <= most_levels_in_the_tail
                })
                .unwrap_or(level_count)
        };

        let mut levels = vec![
            TiledLevel {
                width: 0,
                height: 0,
                byte_offset: 0,
                blocks_across: 1,
                first_element: (0, 0),
                byte_count_with_the_smaller_levels: 0,
            };
            level_count as usize
        ];
        let block_byte_count = 1u64 << block_power;
        let (step_width, step_height) = ELEMENTS_OF_256_BYTES[element_power as usize];
        for level in first_of_the_tail..level_count {
            // The levels of the tail stand at fixed places of its block, the largest furthest in.
            let place = most_levels_in_the_tail - 1 - (level - first_of_the_tail);
            let place_bytes: u32 = if place > 6 { 16 << place } else { place << 8 };
            // Of the place's address bits from the eighth on, the even ones are y and the odd x.
            let steps = |from: u32| -> u32 { (0..6).map(|bit| ((place_bytes >> (from + 2 * bit)) & 1) << bit).sum() };
            levels[level as usize] = TiledLevel {
                width: held(width, level),
                height: held(height, level),
                byte_offset: 0,
                blocks_across: 1,
                first_element: (steps(9) * step_width, steps(8) * step_height),
                byte_count_with_the_smaller_levels: block_byte_count,
            };
        }
        // The larger levels follow the tail's block, the smallest of them first.
        let mut byte_offset = if first_of_the_tail < level_count { block_byte_count } else { 0 };
        for level in (0..first_of_the_tail).rev() {
            let blocks_across = room(width, level).div_ceil(block_width);
            let blocks_down = room(height, level).div_ceil(block_height);
            let byte_count = u64::from(blocks_across) * u64::from(blocks_down) * block_byte_count;
            levels[level as usize] = TiledLevel {
                width: held(width, level),
                height: held(height, level),
                byte_offset,
                blocks_across,
                first_element: (0, 0),
                byte_count_with_the_smaller_levels: byte_offset + byte_count,
            };
            byte_offset += byte_count;
        }
        Ok(Self {
            description,
            block_byte_count_power: block_power,
            address_bits_of_x: spread(&bits_of_x),
            address_bits_of_y: spread(&bits_of_y),
            levels,
            first_level_of_the_tail: first_of_the_tail,
        })
    }

    pub fn description(&self) -> &TiledDescription {
        &self.description
    }

    /// The first of the smallest levels, which share one block at the beginning of the memory;
    /// the count of levels where none do.
    pub fn first_level_of_the_tail(&self) -> u32 {
        self.first_level_of_the_tail
    }

    /// Whether the smallest levels share one block at the beginning of the memory.
    pub fn has_a_tail(&self) -> bool {
        (self.first_level_of_the_tail as usize) < self.levels.len()
    }

    /// In elements.
    pub fn block_width(&self) -> u32 {
        self.address_bits_of_x.len() as u32
    }

    /// In elements.
    pub fn block_height(&self) -> u32 {
        self.address_bits_of_y.len() as u32
    }

    pub fn block_byte_count(&self) -> u64 {
        1 << self.block_byte_count_power
    }

    pub fn level(&self, level: u32) -> Option<&TiledLevel> {
        self.levels.get(level as usize)
    }

    /// The bytes of the whole texture's memory.
    pub fn byte_count(&self) -> u64 {
        self.levels[0].byte_count_with_the_smaller_levels
    }

    /// The bytes memory has to have to hold the levels from `level` on.
    pub fn byte_count_from(&self, level: u32) -> Option<u64> {
        Some(self.level(level)?.byte_count_with_the_smaller_levels)
    }

    /// The bytes memory has to have to hold the levels from `level` on of the layers up to
    /// `layer`: the layers before it whole.
    pub fn byte_count_from_in_a_layer(&self, level: u32, layer: u32) -> Option<u64> {
        Some(u64::from(layer) * self.byte_count() + self.byte_count_from(level)?)
    }

    /// Where a level begins in a layer whose levels were put into rows ahead of time
    /// (`asset-converter`): a level with blocks of its own where they begin, the levels of the
    /// tail one behind the other in its block, the largest first. So every level stays inside
    /// the bytes it had, what the game reads for it is the same, and where a level of the tail
    /// begins does not hang on how many smaller ones there are.
    pub fn byte_offset_in_rows(&self, level: u32) -> Option<u64> {
        let of = self.level(level)?;
        let larger_in_the_tail = self.levels.get(self.first_level_of_the_tail as usize..level as usize);
        Some(larger_in_the_tail.map_or(of.byte_offset, |larger| larger.iter().map(|of| self.byte_count_in_rows(of)).sum()))
    }

    /// The same from the first byte of the texture's memory on, for a level of `layer`.
    pub fn byte_offset_in_rows_of_a_layer(&self, level: u32, layer: u32) -> Option<u64> {
        Some(u64::from(layer) * self.byte_count() + self.byte_offset_in_rows(level)?)
    }

    pub fn byte_count_in_rows(&self, of: &TiledLevel) -> u64 {
        u64::from(of.width) * u64::from(of.height) * u64::from(self.description.element_byte_count)
    }

    /// Copies one level of one layer out of memory whose levels were put into rows
    /// (`byte_offset_in_rows`), as `untile_level_of_a_layer` does out of blocks.
    pub fn copy_level_in_rows(&self, level: u32, layer: u32, memory: &[u8], rows: &mut [u8]) -> Result<(), NotUntiled> {
        let of = self.level(level).ok_or(NotUntiled::NoSuchLevel)?;
        if rows.len() as u64 != self.byte_count_in_rows(of) {
            return Err(NotUntiled::RowsOfAnotherSize);
        }
        let begins = self.byte_offset_in_rows_of_a_layer(level, layer).ok_or(NotUntiled::NoSuchLevel)?;
        let there = memory.get(begins as usize..begins as usize + rows.len()).ok_or(NotUntiled::MemoryTooShort)?;
        rows.copy_from_slice(there);
        Ok(())
    }

    /// Where element (`x`, `y`) of a level begins in the texture's memory.
    pub fn byte_offset_of(&self, level: &TiledLevel, x: u32, y: u32) -> u64 {
        let (x, y) = (x + level.first_element.0, y + level.first_element.1);
        let (block_width, block_height) = (self.address_bits_of_x.len() as u32, self.address_bits_of_y.len() as u32);
        let block = u64::from(y / block_height) * u64::from(level.blocks_across) + u64::from(x / block_width);
        let inside = self.address_bits_of_x[(x % block_width) as usize] | self.address_bits_of_y[(y % block_height) as usize];
        level.byte_offset + (block << self.block_byte_count_power) + u64::from(inside)
    }

    /// Copies one level of one layer out of the memory of a texture of layers. Each layer
    /// holds its whole chain of levels as a flat texture does, and the layers follow one
    /// another, `byte_count` apart. `memory` begins where the texture's memory begins.
    pub fn untile_level_of_a_layer(&self, level: u32, layer: u32, memory: &[u8], rows: &mut [u8]) -> Result<(), NotUntiled> {
        let first_byte = u64::from(layer) * self.byte_count();
        let of_the_layer = memory.get(first_byte as usize..).ok_or(NotUntiled::MemoryTooShort)?;
        self.untile_level(level, of_the_layer, rows)
    }

    /// Copies one level out of the texture's memory into rows: its elements row after row with
    /// nothing between, `width * height * element_byte_count` bytes. `memory` begins where the
    /// texture's memory begins and may end with the level (`byte_count_from`).
    pub fn untile_level(&self, level: u32, memory: &[u8], rows: &mut [u8]) -> Result<(), NotUntiled> {
        let of = self.level_to_copy(level, rows.len(), memory.len())?;
        self.each_run(of, |from, into, count| {
            rows[into..into + count].copy_from_slice(&memory[from..from + count])
        });
        Ok(())
    }

    /// The way back of `untile_level`: puts the rows of one level where its elements lie in
    /// the texture's memory. What lies between them stays.
    pub fn tile_level(&self, level: u32, rows: &[u8], memory: &mut [u8]) -> Result<(), NotUntiled> {
        let of = self.level_to_copy(level, rows.len(), memory.len())?;
        self.each_run(of, |to, from, count| {
            memory[to..to + count].copy_from_slice(&rows[from..from + count])
        });
        Ok(())
    }

    /// The level, held against the lengths of the rows and the memory given.
    fn level_to_copy(&self, level: u32, byte_count_of_the_rows: usize, byte_count_of_the_memory: usize) -> Result<&TiledLevel, NotUntiled> {
        let of = self.level(level).ok_or(NotUntiled::NoSuchLevel)?;
        if byte_count_of_the_rows != of.width as usize * of.height as usize * self.description.element_byte_count as usize {
            return Err(NotUntiled::RowsOfAnotherSize);
        }
        if (byte_count_of_the_memory as u64) < of.byte_count_with_the_smaller_levels {
            return Err(NotUntiled::MemoryTooShort);
        }
        Ok(of)
    }

    fn each_run(&self, of: &TiledLevel, each: impl FnMut(usize, usize, usize)) {
        let slice = SliceInBlocks {
            byte_offset: of.byte_offset as usize,
            blocks_across: of.blocks_across as usize,
            block_byte_count_power: self.block_byte_count_power,
            address_bits_of_x: &self.address_bits_of_x,
            address_bits_of_y: &self.address_bits_of_y,
            first_element: of.first_element,
            width: of.width as usize,
            height: of.height as usize,
            element_byte_count: self.description.element_byte_count as usize,
        };
        slice.each_run(each);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(mode: TiledMode, width: u32, height: u32, level_count: u32, element_byte_count: u32, texels: u32) -> TiledLayout {
        TiledLayout::new(TiledDescription {
            width,
            height,
            level_count,
            element_byte_count,
            texels_along_an_element: texels,
            mode,
        })
        .unwrap()
    }

    /// Memory whose every byte says something of where it lies.
    fn made_up_memory(byte_count: u64) -> Vec<u8> {
        (0..byte_count as u32)
            .map(|place| (place.wrapping_mul(2_654_435_761) >> 11) as u8)
            .collect()
    }

    /// Mode, width, height, levels, bytes of an element, texels along one, layers; then the
    /// bytes between two layers and a sum (FNV-1a) over the rows of every level of every
    /// layer, untiled from `made_up_memory`: what the host's implementation gives for the same.
    #[rustfmt::skip]
    const LAYERS_HELD_AGAINST_THE_HOSTS: [(TiledMode, u32, u32, u32, u32, u32, u32, u64, u64); 4] = [
        (TiledMode::Blocks4KibStandard, 257, 130, 9, 4, 1, 3, 286720, 0x2af884d60061c2ff),
        (TiledMode::Blocks4KibStandard, 512, 256, 10, 16, 1, 3, 2801664, 0xb22ee7acf680ea69),
        (TiledMode::Blocks4KibStandard, 512, 256, 10, 16, 4, 3, 180224, 0xde70cfb375637fe),
        (TiledMode::Blocks64KibDisplay, 257, 130, 9, 4, 1, 3, 655360, 0x179530038073e8b1),
    ];

    #[test]
    fn layers_hold() {
        for (mode, width, height, level_count, element, texels, layer_count, between_layers, sum_held) in LAYERS_HELD_AGAINST_THE_HOSTS {
            let layout = layout(mode, width, height, level_count, element, texels);
            assert_eq!(layout.byte_count(), between_layers);
            let memory = made_up_memory(between_layers * u64::from(layer_count));
            let mut sum = 0xcbf2_9ce4_8422_2325_u64;
            for layer in 0..layer_count {
                for level in 0..level_count {
                    let of = layout.level(level).unwrap();
                    let mut rows = vec![0; (of.width * of.height * element) as usize];
                    layout.untile_level_of_a_layer(level, layer, &memory, &mut rows).unwrap();
                    for byte in rows {
                        sum = (sum ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
                    }
                }
            }
            assert_eq!(sum, sum_held, "{mode:?} {width} by {height}");
            // A layer past the memory is refused, not read.
            let mut rows = vec![0; (layout.level(0).unwrap().width * layout.level(0).unwrap().height * element) as usize];
            assert_eq!(
                layout.untile_level_of_a_layer(0, layer_count, &memory, &mut rows),
                Err(NotUntiled::MemoryTooShort)
            );
        }
    }

    /// Mode, width, height, levels, bytes of an element, texels along one; then, for each
    /// level, the bytes memory needs to hold it and the smaller ones, and a sum (FNV-1a) over
    /// the rows of every level, largest first, untiled from `made_up_memory`. Both are what
    /// the host's implementation of the address library's rules gives for the same.
    type Held = (TiledMode, u32, u32, u32, u32, u32, &'static [u64], u64);
    #[rustfmt::skip]
    const HELD_AGAINST_THE_HOSTS: [Held; 8] = [
        (TiledMode::Blocks4KibStandard, 1024, 1024, 9, 8, 4, &[700416, 176128, 45056, 12288, 4096, 4096, 4096, 4096, 4096], 0x4725077a5a9f766b),
        (TiledMode::Blocks64KibDisplay, 2048, 2048, 10, 16, 4, &[5636096, 1441792, 393216, 131072, 65536, 65536, 65536, 65536, 65536, 65536], 0x1f237c08b037af90),
        (TiledMode::Blocks4KibStandard, 512, 256, 8, 16, 4, &[180224, 49152, 16384, 8192, 4096, 4096, 4096, 4096], 0x61bafbcdb8e8e2f9),
        (TiledMode::Blocks64KibDisplay, 100, 60, 7, 4, 1, &[131072, 65536, 65536, 65536, 65536, 65536, 65536], 0x9caffc65241457f1),
        (TiledMode::Blocks4KibStandard, 37, 21, 1, 1, 1, &[4096], 0x9b9cfcba9f485a09),
        (TiledMode::Blocks64KibDisplay, 256, 256, 7, 8, 4, &[65536, 65536, 65536, 65536, 65536, 65536, 65536], 0xfe1f6a2512654ec2),
        (TiledMode::Blocks4KibStandard, 300, 200, 9, 2, 1, &[217088, 73728, 24576, 8192, 4096, 4096, 4096, 4096, 4096], 0xf0dbf41aca32bc60),
        (TiledMode::Blocks64KibDisplay, 64, 512, 5, 8, 1, &[983040, 458752, 196608, 65536, 65536], 0x339eb154a38a66ed),
    ];

    /// The four modes no streamed texture of the game was met in, one layout each: mode,
    /// width, height, levels, bytes of an element, texels along one, the whole size and the
    /// sum as above. Of a comparison outside the repository with all six modes: 1,876
    /// layouts a mode, the size, the bytes from each level on and the rows of every level
    /// equal.
    #[rustfmt::skip]
    const OTHER_MODES_HELD_AGAINST_THE_HOSTS: [(TiledMode, u32, u32, u32, u32, u32, u64, u64); 4] = [
        (TiledMode::Blocks256Standard, 100, 60, 7, 4, 1, 37120, 0x69955b46c0372cfb),
        (TiledMode::Blocks256Display, 64, 512, 5, 8, 1, 350208, 0x6185373ec4e72a7f),
        (TiledMode::Blocks4KibDisplay, 300, 200, 9, 2, 1, 217088, 0xf0dbf41aca32bc60),
        (TiledMode::Blocks64KibStandard, 512, 256, 8, 16, 4, 262144, 0x6c0db5d8020d80b2),
    ];

    #[test]
    fn the_other_modes_hold() {
        for (mode, width, height, level_count, element, texels, byte_count, sum_of_the_rows) in OTHER_MODES_HELD_AGAINST_THE_HOSTS {
            let layout = layout(mode, width, height, level_count, element, texels);
            assert_eq!(layout.byte_count(), byte_count);
            let memory = made_up_memory(byte_count);
            let mut sum = 0xcbf2_9ce4_8422_2325_u64;
            for level in 0..level_count {
                let of = *layout.level(level).unwrap();
                let mut rows = vec![0u8; (of.width * of.height * element) as usize];
                layout.untile_level(level, &memory, &mut rows).unwrap();
                for byte in rows {
                    sum = (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            assert_eq!(sum, sum_of_the_rows, "{mode:?}");
        }
    }

    #[test]
    fn the_layouts_hold() {
        for (mode, width, height, level_count, element, texels, byte_counts, sum_of_the_rows) in HELD_AGAINST_THE_HOSTS {
            let layout = layout(mode, width, height, level_count, element, texels);
            let from_each_level: Vec<u64> = (0..level_count).map(|level| layout.byte_count_from(level).unwrap()).collect();
            assert_eq!(from_each_level, byte_counts, "{:?}", layout.description());
            assert_eq!(layout.byte_count(), byte_counts[0]);
            let memory = made_up_memory(layout.byte_count());
            let mut sum = 0xcbf2_9ce4_8422_2325_u64;
            for level in 0..level_count {
                let of = *layout.level(level).unwrap();
                let mut rows = vec![0u8; (of.width * of.height * element) as usize];
                layout.untile_level(level, &memory, &mut rows).unwrap();
                for byte in rows {
                    sum = (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            assert_eq!(sum, sum_of_the_rows, "{:?}", layout.description());
        }
    }

    #[test]
    fn every_element_of_every_level_has_bytes_of_its_own_inside_the_memory() {
        for (mode, width, height, level_count, element, texels, _, _) in HELD_AGAINST_THE_HOSTS {
            let layout = layout(mode, width, height, level_count, element, texels);
            let mut taken = vec![false; (layout.byte_count() / u64::from(element)) as usize];
            for level in 0..level_count {
                let of = *layout.level(level).unwrap();
                for (x, y) in (0..of.height).flat_map(|y| (0..of.width).map(move |x| (x, y))) {
                    let at = layout.byte_offset_of(&of, x, y);
                    assert_eq!(at % u64::from(element), 0);
                    assert!(at + u64::from(element) <= layout.byte_count_from(level).unwrap());
                    assert!(
                        !std::mem::replace(&mut taken[(at / u64::from(element)) as usize], true),
                        "two elements at {at}"
                    );
                }
            }
        }
    }

    #[test]
    fn levels_in_rows_lie_apart_inside_the_bytes_the_blocks_had() {
        for (mode, width, height, level_count, element, texels, _, _) in HELD_AGAINST_THE_HOSTS {
            let layout = layout(mode, width, height, level_count, element, texels);
            let bytes = |level| {
                let begins = layout.byte_offset_in_rows(level).unwrap();
                begins..begins + layout.byte_count_in_rows(layout.level(level).unwrap())
            };
            let mut all: Vec<_> = (0..level_count).map(bytes).collect();
            for (level, bytes) in all.iter().enumerate() {
                assert!(bytes.end <= layout.byte_count_from(level as u32).unwrap(), "{:?} {level}", layout.description());
            }
            all.sort_by_key(|bytes| bytes.start);
            assert!(all.windows(2).all(|two| two[0].end <= two[1].start), "{:?}", layout.description());
        }
    }

    #[test]
    fn a_level_put_back_is_the_level_and_nothing_beside_it_changes() {
        let layout = layout(TiledMode::Blocks256Display, 256, 256, 2, 8, 1);
        let before = made_up_memory(layout.byte_count());
        for level in 0..2 {
            let of = *layout.level(level).unwrap();
            let mut rows = vec![0u8; (of.width * of.height * 8) as usize];
            layout.untile_level(level, &before, &mut rows).unwrap();
            let mut memory = before.clone();
            layout.tile_level(level, &rows, &mut memory).unwrap();
            assert!(memory == before);
            let other: Vec<u8> = rows.iter().map(|byte| !byte).collect();
            layout.tile_level(level, &other, &mut memory).unwrap();
            assert_eq!(memory.iter().zip(&before).filter(|(now, then)| now != then).count(), rows.len());
            layout.untile_level(level, &memory, &mut rows).unwrap();
            assert!(rows == other);
        }
    }

    #[test]
    fn a_level_is_untiled_from_memory_that_ends_with_it() {
        let layout = layout(TiledMode::Blocks4KibStandard, 1024, 1024, 9, 8, 4);
        let whole = made_up_memory(layout.byte_count());
        let of = *layout.level(3).unwrap();
        let mut from_the_whole = vec![0u8; (of.width * of.height * 8) as usize];
        layout.untile_level(3, &whole, &mut from_the_whole).unwrap();
        let front = &whole[..layout.byte_count_from(3).unwrap() as usize];
        let mut from_the_front = vec![0u8; from_the_whole.len()];
        layout.untile_level(3, front, &mut from_the_front).unwrap();
        assert_eq!(from_the_front, from_the_whole);
        // The level's size is in elements: 1024 texels halved three times, in blocks of four.
        assert_eq!((of.width, of.height), (32, 32));
    }

    #[test]
    fn what_cannot_be_untiled_is_said_and_nothing_is_written() {
        let layout = layout(TiledMode::Blocks64KibDisplay, 256, 256, 7, 16, 4);
        let memory = made_up_memory(layout.byte_count());
        let mut rows = vec![7u8; 64 * 64 * 16];
        assert_eq!(layout.untile_level(7, &memory, &mut rows), Err(NotUntiled::NoSuchLevel));
        assert_eq!(layout.untile_level(1, &memory, &mut rows), Err(NotUntiled::RowsOfAnotherSize));
        let short = &memory[..memory.len() - 1];
        assert_eq!(layout.untile_level(0, short, &mut rows), Err(NotUntiled::MemoryTooShort));
        assert!(rows.iter().all(|byte| *byte == 7));
    }

    #[test]
    fn a_description_no_texture_has_is_not_laid_out() {
        let good = TiledDescription {
            width: 64,
            height: 64,
            level_count: 7,
            element_byte_count: 8,
            texels_along_an_element: 4,
            mode: TiledMode::Blocks4KibStandard,
        };
        assert!(TiledLayout::new(good).is_ok());
        for bad in [
            TiledDescription { width: 0, ..good },
            TiledDescription {
                height: (1 << 14) + 1,
                ..good
            },
            TiledDescription { level_count: 0, ..good },
            TiledDescription { level_count: 8, ..good },
        ] {
            assert_eq!(TiledLayout::new(bad), Err(NotLaidOut::Extent));
        }
        for bad in [
            TiledDescription {
                element_byte_count: 3,
                ..good
            },
            TiledDescription {
                element_byte_count: 32,
                ..good
            },
            TiledDescription {
                texels_along_an_element: 2,
                ..good
            },
        ] {
            assert_eq!(TiledLayout::new(bad), Err(NotLaidOut::Element));
        }
    }
}
