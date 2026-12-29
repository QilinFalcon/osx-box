//! Where the bytes of a volume lie in the game's memory, and their copy into plain rows.
//!
//! A volume is laid out otherwise than a flat texture (`tiled_levels`): its blocks are deep.
//! The bits of x, y and z are woven into the address inside a block, and the levels are kept
//! slab by slab: a slab is as many slices as a block is deep, and each slab holds the part of
//! every level that falls into it, the smallest levels first. The console has this layout
//! with blocks of two sizes and one pattern (the one its address library calls standard); a
//! volume kept row after row is `levels_in_rows`'s. Its other layouts of a volume need the
//! GPU's own configuration for an address and are those of targets: not built.
//!
//! The rules are those of AMD's address library, as `tiled_levels` says of its own (there:
//! where they are published, their licence, and that they were taken as the host's source
//! states them). Here: the thick patterns of `gfx10SwizzlePattern.h` and the thick block and
//! the tail of `gfx10addrlib.cpp`. Held against the host's implementation outside the
//! repository; `tests::the_layouts_hold` says how much and keeps a few of its numbers.
use super::blocks_to_rows::SliceInBlocks;
use super::tiled_levels::{NotLaidOut, NotUntiled};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VolumeMode {
    Blocks4Kib,
    Blocks64Kib,
}

impl VolumeMode {
    /// WRITTEN DOWN, NOT DERIVED: the console's numbers of these modes, as
    /// `TiledMode::of_the_consoles_number` has them.
    pub const fn of_the_consoles_number(number: u8) -> Option<Self> {
        Some(match number {
            5 => Self::Blocks4Kib,
            9 => Self::Blocks64Kib,
            _ => return None,
        })
    }
}

/// A volume as its bytes are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VolumeDescription {
    /// In texels.
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub level_count: u32,
    /// 1, 2, 4, 8 or 16.
    pub element_byte_count: u32,
    /// Texels along a side of an element across a slice: 1, or 4 for a block format. An
    /// element is one slice deep.
    pub texels_along_an_element: u32,
    pub mode: VolumeMode,
}

/// One level in the volume's memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolumeLevel {
    /// In elements across a slice, and in slices.
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    /// Where its first block begins inside a slab; 0 for a level of the tail.
    byte_offset_in_a_slab: u64,
    /// How many blocks lie side by side in a row of blocks.
    blocks_across: u32,
    /// For a level of the tail: where in the tail's block it begins, in elements.
    first_element: (u32, u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeLayout {
    description: VolumeDescription,
    block_byte_count_power: u32,
    /// For each x, y and z inside a block, the bits it gives the address.
    address_bits_of_x: Vec<u32>,
    address_bits_of_y: Vec<u32>,
    address_bits_of_z: Vec<u32>,
    levels: Vec<VolumeLevel>,
    slab_byte_count: u64,
    slab_count: u32,
}

const MOST_TEXELS_ALONG_A_SIDE: u32 = 1 << 14;
const MOST_LEVELS: u32 = 15;

/// Which address bit of the lowest eight each bit of x, y and z takes, for an element of 1, 2,
/// 4, 8 and 16 bytes, lowest position bit first.
const LOWEST_BITS: [(&[u32], &[u32], &[u32]); 5] = [
    (&[0, 1, 6], &[3, 5], &[2, 4, 7]),
    (&[1, 6], &[3, 5], &[2, 4, 7]),
    (&[2, 6], &[3, 5], &[4, 7]),
    (&[3, 6], &[5], &[4, 7]),
    (&[6], &[5], &[4, 7]),
];
/// The elements of a block of 1 KiB and of one of 256 bytes, by the same sizes of element:
/// across, down, deep.
const ELEMENTS_OF_1_KIB: [[u32; 3]; 5] = [[16, 8, 8], [8, 8, 8], [8, 8, 4], [8, 4, 4], [4, 4, 4]];
const ELEMENTS_OF_256_BYTES: [[u32; 2]; 5] = [[8, 4], [4, 4], [4, 4], [4, 2], [2, 2]];

/// The address bits of every position along one side of a block.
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

/// The elements a level's side is placed by: the first level's, halved and rounded up.
fn placed(elements_of_the_first_level: u32, level: u32) -> u32 {
    elements_of_the_first_level.div_ceil(1 << level)
}

impl VolumeLayout {
    pub fn new(description: VolumeDescription) -> Result<Self, NotLaidOut> {
        let VolumeDescription {
            width,
            height,
            depth,
            level_count,
            element_byte_count,
            texels_along_an_element: texels,
            mode,
        } = description;
        let sides = [width, height, depth];
        let longest = sides.into_iter().max().unwrap_or(0);
        if sides.contains(&0)
            || longest > MOST_TEXELS_ALONG_A_SIDE
            || !(1..=MOST_LEVELS).contains(&level_count)
            || longest >> (level_count - 1) == 0
        {
            return Err(NotLaidOut::Extent);
        }
        if !element_byte_count.is_power_of_two() || element_byte_count > 16 || !matches!(texels, 1 | 4) {
            return Err(NotLaidOut::Element);
        }
        let element_power = element_byte_count.trailing_zeros() as usize;
        let block_power = match mode {
            VolumeMode::Blocks4Kib => 12u32,
            VolumeMode::Blocks64Kib => 16,
        };
        // A block of 1 KiB grows by turns down, across and deep with each bit more.
        let (grown, left) = ((block_power - 10) / 3, (block_power - 10) % 3);
        let of_1_kib = ELEMENTS_OF_1_KIB[element_power];
        let block = [
            of_1_kib[0] << grown,
            of_1_kib[1] << (grown + left / 2),
            of_1_kib[2] << (grown + u32::from(left != 0)),
        ];
        let (lowest_x, lowest_y, lowest_z) = LOWEST_BITS[element_power];
        let mut bits = [lowest_x.to_vec(), lowest_y.to_vec(), lowest_z.to_vec()];
        for (address_bit, side) in (8..block_power).zip([1, 0, 2].into_iter().cycle()) {
            bits[side].push(address_bit);
        }
        debug_assert_eq!([bits[0].len(), bits[1].len(), bits[2].len()].map(|count| 1u32 << count), block);

        let elements = |texels_of_a_side: u32, level: u32| (texels_of_a_side >> level).max(1);
        let (first_width, first_height) = (width.div_ceil(texels), height.div_ceil(texels));
        let in_a_level = |level: u32| {
            (
                elements(width, level).div_ceil(texels),
                elements(height, level).div_ceil(texels),
                elements(depth, level),
            )
        };
        let element = u64::from(element_byte_count);
        let block_byte_count = 1u64 << block_power;
        let mut levels = Vec::with_capacity(level_count as usize);
        // The bytes one slice of a slab takes, summed over the levels.
        let mut slice_byte_count = 0u64;
        if level_count == 1 {
            let blocks_across = first_width.div_ceil(block[0]);
            slice_byte_count = u64::from(blocks_across * block[0]) * u64::from(first_height.next_multiple_of(block[1])) * element;
            levels.push(VolumeLevel {
                width: first_width,
                height: first_height,
                depth,
                byte_offset_in_a_slab: 0,
                blocks_across,
                first_element: (0, 0),
            });
        } else {
            // The largest level the tail takes: half a block, cut along the side the block
            // grew along last.
            let mut most_in_the_tail = block;
            most_in_the_tail[[1, 0, 2][(block_power % 3) as usize]] >>= 1;
            let counted_power = block_power - (block_power - 8) / 3;
            let most_levels_in_the_tail = match counted_power {
                8 => 0,
                9..=11 => 1 + (1 << (counted_power - 9)),
                _ => counted_power - 4,
            };
            let mut first_of_the_tail = level_count;
            let mut byte_counts_in_a_slab = Vec::new();
            for level in 0..level_count {
                let (placed_width, placed_height) = (placed(first_width, level), placed(first_height, level));
                if placed_width <= most_in_the_tail[0]
                    && placed_height <= most_in_the_tail[1]
                    && level_count - level <= most_levels_in_the_tail
                {
                    first_of_the_tail = level;
                    slice_byte_count += block_byte_count / u64::from(block[2]);
                    break;
                }
                let blocks_across = placed_width.div_ceil(block[0]);
                let of_a_slice = u64::from(blocks_across * block[0]) * u64::from(placed_height.next_multiple_of(block[1])) * element;
                slice_byte_count += of_a_slice;
                byte_counts_in_a_slab.push(of_a_slice * u64::from(block[2]));
                let (width, height, depth) = in_a_level(level);
                levels.push(VolumeLevel {
                    width,
                    height,
                    depth,
                    byte_offset_in_a_slab: 0,
                    blocks_across,
                    first_element: (0, 0),
                });
            }
            // The smallest level lies first, behind the tail's block.
            let mut byte_offset = if first_of_the_tail < level_count { block_byte_count } else { 0 };
            for (level, byte_count) in levels.iter_mut().zip(byte_counts_in_a_slab).rev() {
                level.byte_offset_in_a_slab = byte_offset;
                byte_offset += byte_count;
            }
            let of_256_bytes = ELEMENTS_OF_256_BYTES[element_power];
            for level in first_of_the_tail..level_count {
                // Each level of the tail has a fixed place in the block, given as an offset
                // whose bits from the eighth on are y and x by turns.
                let place = most_levels_in_the_tail - 1 - (level - first_of_the_tail);
                let offset: u32 = if place > 6 { 16 << place } else { place << 8 };
                let every_second_bit = |from: u32| -> u32 { (0..6).map(|bit| ((offset >> (from + 2 * bit)) & 1) << bit).sum() };
                let (width, height, depth) = in_a_level(level);
                levels.push(VolumeLevel {
                    width,
                    height,
                    depth,
                    byte_offset_in_a_slab: 0,
                    blocks_across: 0,
                    first_element: (every_second_bit(9) * of_256_bytes[0], every_second_bit(8) * of_256_bytes[1]),
                });
            }
        }
        Ok(Self {
            description,
            block_byte_count_power: block_power,
            address_bits_of_x: spread(&bits[0]),
            address_bits_of_y: spread(&bits[1]),
            address_bits_of_z: spread(&bits[2]),
            levels,
            slab_byte_count: slice_byte_count * u64::from(block[2]),
            slab_count: depth.div_ceil(block[2]),
        })
    }

    pub fn level(&self, level: u32) -> Option<&VolumeLevel> {
        self.levels.get(level as usize)
    }

    /// The bytes of the whole volume in memory. The game keeps a volume whole.
    pub fn byte_count(&self) -> u64 {
        self.slab_byte_count * u64::from(self.slab_count)
    }

    /// Where an element of `level`, a level of this volume, lies in the volume's memory.
    pub fn byte_offset_of(&self, level: &VolumeLevel, x: u32, y: u32, z: u32) -> u64 {
        let (x, y) = (x + level.first_element.0, y + level.first_element.1);
        let block_sides = [&self.address_bits_of_x, &self.address_bits_of_y, &self.address_bits_of_z].map(|bits| bits.len() as u32);
        let slab = u64::from(z / block_sides[2]) * self.slab_byte_count;
        let block = u64::from(y / block_sides[1]) * u64::from(level.blocks_across) + u64::from(x / block_sides[0]);
        let inside = self.address_bits_of_x[(x % block_sides[0]) as usize]
            | self.address_bits_of_y[(y % block_sides[1]) as usize]
            | self.address_bits_of_z[(z % block_sides[2]) as usize];
        slab + level.byte_offset_in_a_slab + (block << self.block_byte_count_power) + u64::from(inside)
    }

    /// Copies one level out of the volume's memory into rows: its elements row after row and
    /// slice after slice with nothing between, `width * height * depth * element_byte_count`
    /// bytes. `memory` holds the whole volume.
    pub fn untile_level(&self, level: u32, memory: &[u8], rows: &mut [u8]) -> Result<(), NotUntiled> {
        let of = self.level(level).ok_or(NotUntiled::NoSuchLevel)?;
        let element = self.description.element_byte_count as usize;
        if rows.len() != of.width as usize * of.height as usize * of.depth as usize * element {
            return Err(NotUntiled::RowsOfAnotherSize);
        }
        if (memory.len() as u64) < self.byte_count() {
            return Err(NotUntiled::MemoryTooShort);
        }
        let byte_count_of_a_slice = of.width as usize * of.height as usize * element;
        for (z, rows) in (0..of.depth).zip(rows.chunks_exact_mut(byte_count_of_a_slice)) {
            let block_depth = self.address_bits_of_z.len() as u32;
            let slab = u64::from(z / block_depth) * self.slab_byte_count + of.byte_offset_in_a_slab;
            let slice = SliceInBlocks {
                byte_offset: slab as usize + self.address_bits_of_z[(z % block_depth) as usize] as usize,
                blocks_across: of.blocks_across as usize,
                block_byte_count_power: self.block_byte_count_power,
                address_bits_of_x: &self.address_bits_of_x,
                address_bits_of_y: &self.address_bits_of_y,
                first_element: of.first_element,
                width: of.width as usize,
                height: of.height as usize,
                element_byte_count: element,
            };
            slice.each_run(|from, into, count| rows[into..into + count].copy_from_slice(&memory[from..from + count]));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Memory whose every byte says something of where it lies.
    pub(crate) fn made_up_memory(byte_count: u64) -> Vec<u8> {
        (0..byte_count as u32)
            .map(|place| (place.wrapping_mul(2_654_435_761) >> 11) as u8)
            .collect()
    }

    /// Mode, width, height, depth, levels, bytes of an element, texels along one; then the
    /// bytes of the whole volume and a sum (FNV-1a) over the rows of every level, largest
    /// first, untiled from `made_up_memory`: what the host's implementation of the address
    /// library's rules gives for the same.
    ///
    /// Six of a comparison outside the repository: 94,276 volumes of both modes, every size
    /// of element, sides from 1 to 256 and depths from 1 to 64 that are and are not powers of
    /// two, with one level, two, all and all but two; the whole size and the rows of every
    /// level (4.3 thousand million elements) were equal. What it does not show: that the
    /// host's rules are the console's. No volume of the game was untiled by either.
    #[rustfmt::skip]
    const HELD_AGAINST_THE_HOSTS: [(VolumeMode, u32, u32, u32, u32, u32, u32, u64, u64); 6] = [
        (VolumeMode::Blocks4Kib, 256, 256, 64, 9, 4, 1, 22380544, 0x545a6e75720f52c7),
        (VolumeMode::Blocks64Kib, 256, 256, 64, 9, 4, 1, 22544384, 0xc3780a8a4c50d93f),
        (VolumeMode::Blocks4Kib, 100, 33, 17, 7, 1, 1, 262144, 0xd0bb51ee8b0ffa23),
        (VolumeMode::Blocks64Kib, 128, 64, 32, 8, 8, 4, 262144, 0x64d73fed11f6f581),
        (VolumeMode::Blocks4Kib, 32, 32, 32, 1, 16, 1, 524288, 0x501b41e83564725),
        (VolumeMode::Blocks64Kib, 17, 255, 9, 2, 2, 1, 786432, 0x97bd4ad3c3ae7239),
    ];

    #[test]
    fn the_layouts_hold() {
        for (mode, width, height, depth, level_count, element, texels, byte_count, sum_of_the_rows) in HELD_AGAINST_THE_HOSTS {
            let layout = VolumeLayout::new(VolumeDescription {
                width,
                height,
                depth,
                level_count,
                element_byte_count: element,
                texels_along_an_element: texels,
                mode,
            })
            .unwrap();
            assert_eq!(layout.byte_count(), byte_count, "{mode:?} {width} by {height} by {depth}");
            let memory = made_up_memory(byte_count);
            let mut sum = 0xcbf2_9ce4_8422_2325_u64;
            for level in 0..level_count {
                let of = *layout.level(level).unwrap();
                let mut rows = vec![0u8; (of.width * of.height * of.depth * element) as usize];
                layout.untile_level(level, &memory, &mut rows).unwrap();
                for byte in rows {
                    sum = (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            assert_eq!(sum, sum_of_the_rows, "{mode:?} {width} by {height} by {depth}");
        }
    }

    #[test]
    fn what_cannot_be_laid_out_or_untiled_is_said() {
        let description = VolumeDescription {
            width: 16,
            height: 16,
            depth: 16,
            level_count: 5,
            element_byte_count: 4,
            texels_along_an_element: 1,
            mode: VolumeMode::Blocks4Kib,
        };
        assert_eq!(
            VolumeLayout::new(VolumeDescription { depth: 0, ..description }),
            Err(NotLaidOut::Extent)
        );
        assert_eq!(
            VolumeLayout::new(VolumeDescription {
                level_count: 6,
                ..description
            }),
            Err(NotLaidOut::Extent)
        );
        assert_eq!(
            VolumeLayout::new(VolumeDescription {
                element_byte_count: 3,
                ..description
            }),
            Err(NotLaidOut::Element)
        );
        let layout = VolumeLayout::new(description).unwrap();
        let memory = vec![0u8; layout.byte_count() as usize];
        let mut rows = vec![0u8; 16 * 16 * 16 * 4];
        assert_eq!(layout.untile_level(5, &memory, &mut rows), Err(NotUntiled::NoSuchLevel));
        assert_eq!(layout.untile_level(1, &memory, &mut rows), Err(NotUntiled::RowsOfAnotherSize));
        assert_eq!(layout.untile_level(0, &memory[1..], &mut rows), Err(NotUntiled::MemoryTooShort));
        assert_eq!(layout.untile_level(0, &memory, &mut rows), Ok(()));
    }
}
