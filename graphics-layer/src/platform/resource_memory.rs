//! The memory a resource takes on the console: its bytes and how they are aligned. The game
//! asks the device before it takes memory for a texture, and holds the answer against what
//! its own tables say, so the answer is the console's and not a Mac's.
//!
//! The rules are those of the address library the layouts of the layer state
//! (`crate::resources::tiled_levels` says where it is published); read in the host's source
//! and written here on top of those layouts, which were held against the host's:
//!
//! - A buffer takes its bytes rounded up to 64 KiB.
//! - A texture takes the bytes of its layout, rounded up to its alignment: the layout's own
//!   (256 bytes for rows, else the block) unless the game asks for more.
//! - The layout is the one the description numbers: 1 is rows, 0x100 and a mode of blocks is
//!   that mode (0x100 alone, the mode without blocks, is rows), 0 leaves it to the console, which takes rows for one row of texels, blocks of
//!   64 KiB for a target and blocks of 4 KiB for anything else.
//! - The modes whose addresses need the GPU's own configuration (from 16 on) differ from the
//!   plain ones in where a texel lies, not in how many blocks there are: sized as the plain
//!   mode of their block.
//! - A format with stencil has a second plane of one byte a texel, laid out the same way
//!   behind the first.
//! - The layers of a texture, and the slices of a volume whose blocks are flat, each hold a
//!   whole chain of levels.
//!
//! - Texels of several samples (2, 4 or 8; the game's street has two textures of 4) lie in
//!   blocks too, flat and of one level: a block holds as many texels as its bytes give with
//!   all their samples, as wide as high, or twice as high as wide where that does not come
//!   out even. WRITTEN DOWN, NOT HELD AGAINST THE HOST'S: read in its source alone.
//!
//! Not written, since nothing was seen to ask for it; such a description ends the run by its
//! reason (`NoMemoryKnown`): samples in rows, in a volume, with levels or more than 8 of
//! them, and depth of one or two bytes with more than one level in the mode for depth, whose
//! small levels the console places apart.
use super::resource_description::{Dimension, FLAG_COLOUR_TARGET, FLAG_DEPTH_TARGET, ResourceDescription};
use crate::resources::levels_in_rows::{LayoutInRows, RowsDescription};
use crate::resources::tiled_levels::{NotLaidOut, NotUntiled, TiledDescription, TiledLayout, TiledMode};
use crate::resources::tiled_volume::{VolumeDescription, VolumeLayout, VolumeMode};

const KIB_64: u64 = 64 << 10;
const ALIGNMENT_OF_ROWS: u64 = 256;
/// A layout number from here on names a mode of blocks in its lowest byte.
const LAYOUT_NAMES_A_MODE: u32 = 0x100;
const LAYOUT_LEFT_TO_THE_CONSOLE: u32 = 0;
const LAYOUT_ROWS: u32 = 1;
/// The mode numbered 0 has no blocks: rows too.
const LAYOUT_ROWS_AS_A_MODE: u32 = LAYOUT_NAMES_A_MODE;
/// The console's modes of blocks, by number.
const MODE_4_KIB_STANDARD: u8 = 5;
const MODE_64_KIB_STANDARD: u8 = 9;
const MODE_64_KIB_DEPTH: u8 = 24;
const MODE_64_KIB_TARGET: u8 = 27;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryOfAResource {
    pub byte_count: u64,
    pub alignment: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoMemoryKnown {
    NoSuchDimension,
    ABufferOfNoBytes,
    /// The console's number of a format the layer knows no element of.
    NoElementOfTheFormat(u32),
    NoSuchLayout(u32),
    Extent,
    AlignmentIsNoPowerOfTwo,
    /// Samples where the layer knows no layout of them (the head says which).
    SamplesNotLaidOut,
    SmallDepthWithLevels,
}

impl From<NotLaidOut> for NoMemoryKnown {
    fn from(_: NotLaidOut) -> Self {
        NoMemoryKnown::Extent
    }
}

/// What a format stores as one unit, by the console's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Element {
    pub byte_count: u32,
    /// 1 for a texel, 4 for a block of four by four.
    pub texels_along: u32,
    /// A second plane of one byte a texel.
    pub has_stencil: bool,
}

/// Whether the game itself asks for the texels in rows. The GPU is slower with them than with
/// the layout the console would choose: the one use is that the CPU finds each texel.
pub fn asks_for_rows(description: &ResourceDescription) -> bool {
    matches!(description.layout(), LAYOUT_ROWS | LAYOUT_ROWS_AS_A_MODE)
}

/// Nothing for the formats of three components of 32 bits, of one bit, and of video.
pub const fn element_of(format: u32) -> Option<Element> {
    let (byte_count, texels_along, has_stencil) = match format {
        1..=4 => (16, 1, false),
        9..=18 => (8, 1, false),
        19..=22 | 44..=47 => (4, 1, true),
        23..=43 | 67 | 87..=93 | 116 | 117 | 189 | 191 => (4, 1, false),
        48..=59 | 85 | 86 | 115 => (2, 1, false),
        118..=120 => (2, 1, true),
        60..=65 | 190 => (1, 1, false),
        70..=72 | 79..=81 => (8, 4, false),
        73..=78 | 82..=84 | 94..=99 => (16, 4, false),
        _ => return None,
    };
    Some(Element {
        byte_count,
        texels_along,
        has_stencil,
    })
}

/// How the texels of a texture lie in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Rows,
    Blocks(u8),
}

fn layout_of(description: &ResourceDescription, dimension: Dimension) -> Result<Layout, NoMemoryKnown> {
    Ok(match description.layout() {
        LAYOUT_LEFT_TO_THE_CONSOLE if dimension == Dimension::Line => Layout::Rows,
        LAYOUT_LEFT_TO_THE_CONSOLE if description.flags() & FLAG_DEPTH_TARGET != 0 => Layout::Blocks(MODE_64_KIB_DEPTH),
        LAYOUT_LEFT_TO_THE_CONSOLE if description.flags() & FLAG_COLOUR_TARGET != 0 => Layout::Blocks(MODE_64_KIB_TARGET),
        LAYOUT_LEFT_TO_THE_CONSOLE => Layout::Blocks(MODE_4_KIB_STANDARD),
        LAYOUT_ROWS | LAYOUT_ROWS_AS_A_MODE => Layout::Rows,
        mode if mode & !0xFF == LAYOUT_NAMES_A_MODE => Layout::Blocks(mode as u8),
        other => return Err(NoMemoryKnown::NoSuchLayout(other)),
    })
}

/// The plain mode with the blocks of `mode`: the modes from 16 on have blocks of 64 KiB
/// but for three of 4 KiB.
fn plain_mode_of(mode: u8) -> u8 {
    match mode {
        21..=23 => MODE_4_KIB_STANDARD,
        17 | 18 | 24..=27 => MODE_64_KIB_STANDARD,
        plain => plain,
    }
}

/// One plane of a texture: its bytes and the alignment of its layout.
fn plane(
    description: &ResourceDescription,
    dimension: Dimension,
    layout: Layout,
    element_byte_count: u32,
    texels_along_an_element: u32,
) -> Result<MemoryOfAResource, NoMemoryKnown> {
    let width = u32::try_from(description.width()).map_err(|_| NoMemoryKnown::Extent)?;
    let (height, level_count) = (description.height(), description.level_count());
    let (depth, layer_count) = match dimension {
        Dimension::Volume => (description.depth_or_layer_count(), 1),
        _ => (1, description.depth_or_layer_count()),
    };
    if dimension == Dimension::Line && height != 1 {
        return Err(NoMemoryKnown::Extent);
    }
    let sample_count = description.sample_count();
    match layout {
        Layout::Rows if sample_count > 1 => Err(NoMemoryKnown::SamplesNotLaidOut),
        Layout::Blocks(mode) if sample_count > 1 => {
            if dimension != Dimension::Flat || level_count != 1 || texels_along_an_element != 1 {
                return Err(NoMemoryKnown::SamplesNotLaidOut);
            }
            let block_byte_count = block_byte_count_of(plain_mode_of(mode));
            let (block_width, block_height) =
                texels_of_a_block_of_samples(block_byte_count, element_byte_count, sample_count).ok_or(NoMemoryKnown::SamplesNotLaidOut)?;
            let texels = u64::from(width.next_multiple_of(block_width)) * u64::from(height.next_multiple_of(block_height));
            Ok(MemoryOfAResource {
                byte_count: texels * u64::from(element_byte_count) * u64::from(sample_count) * u64::from(layer_count),
                alignment: block_byte_count,
            })
        }
        Layout::Rows => {
            let rows = LayoutInRows::new(RowsDescription {
                width,
                height,
                depth,
                level_count,
                element_byte_count,
                texels_along_an_element,
            })?;
            // Every layer, and every slice of a volume, holds a chain.
            let chain_count = u64::from(depth.max(layer_count));
            Ok(MemoryOfAResource {
                byte_count: rows.chain_byte_count() * chain_count,
                alignment: ALIGNMENT_OF_ROWS,
            })
        }
        Layout::Blocks(mode) => {
            if mode == MODE_64_KIB_DEPTH && element_byte_count <= 2 && level_count > 1 {
                return Err(NoMemoryKnown::SmallDepthWithLevels);
            }
            let plain = plain_mode_of(mode);
            // A volume in a plain standard mode has blocks with depth; in the modes from 16
            // on its blocks are flat and every slice holds a chain, as a layer does.
            if dimension == Dimension::Volume && plain == mode {
                let mode = VolumeMode::of_the_consoles_number(mode).ok_or(NoMemoryKnown::NoSuchLayout(description.layout()))?;
                let volume = VolumeLayout::new(VolumeDescription {
                    width,
                    height,
                    depth,
                    level_count,
                    element_byte_count,
                    texels_along_an_element,
                    mode,
                })?;
                let alignment = match mode {
                    VolumeMode::Blocks4Kib => 4 << 10,
                    VolumeMode::Blocks64Kib => KIB_64,
                };
                return Ok(MemoryOfAResource {
                    byte_count: volume.byte_count(),
                    alignment,
                });
            }
            let mode = TiledMode::of_the_consoles_number(plain).ok_or(NoMemoryKnown::NoSuchLayout(description.layout()))?;
            let tiled = TiledLayout::new(TiledDescription {
                width,
                height,
                level_count,
                element_byte_count,
                texels_along_an_element,
                mode,
            })?;
            let chain_count = u64::from(depth.max(layer_count));
            Ok(MemoryOfAResource {
                byte_count: tiled.byte_count() * chain_count,
                alignment: block_byte_count_of(plain),
            })
        }
    }
}

/// How the bytes of a texture lie, where the layer can put texels back into them.
#[derive(Clone, Debug)]
pub enum LayoutOfATexture {
    /// Every layer, and every slice of a volume, a chain of its own.
    Rows(LayoutInRows),
    /// Every layer a chain of its own.
    Blocks(TiledLayout),
}

impl LayoutOfATexture {
    /// Nothing for lines, blocks of a volume, several samples, a mode whose addresses need the
    /// GPU's own configuration, and a format of blocks or with stencil.
    pub fn of(description: &ResourceDescription) -> Option<Self> {
        let dimension = description.dimension()?;
        if !matches!(dimension, Dimension::Flat | Dimension::Volume) || description.sample_count() != 1 {
            return None;
        }
        let element = element_of(description.format()).filter(|element| element.texels_along == 1 && !element.has_stencil)?;
        let (width, height) = (u32::try_from(description.width()).ok()?, description.height());
        let (level_count, element_byte_count) = (description.level_count(), element.byte_count);
        let is_a_volume = dimension == Dimension::Volume;
        match layout_of(description, dimension).ok()? {
            Layout::Rows => LayoutInRows::new(RowsDescription {
                width,
                height,
                depth: if is_a_volume { description.depth_or_layer_count() } else { 1 },
                level_count,
                element_byte_count,
                texels_along_an_element: 1,
            })
            .ok()
            .map(Self::Rows),
            Layout::Blocks(mode) if !is_a_volume => TiledLayout::new(TiledDescription {
                width,
                height,
                level_count,
                element_byte_count,
                texels_along_an_element: 1,
                mode: TiledMode::of_the_consoles_number(mode)?,
            })
            .ok()
            .map(Self::Blocks),
            Layout::Blocks(_) => None,
        }
    }

    /// The distance of two layers, and of two slices of a volume in rows.
    pub fn chain_byte_count(&self) -> u64 {
        match self {
            Self::Rows(rows) => rows.chain_byte_count(),
            Self::Blocks(blocks) => blocks.byte_count(),
        }
    }

    /// Puts `rows`, the elements of `level` row after row, into the chain `chain` of the
    /// texture whose memory begins where `memory` does.
    pub fn put(&self, level: u32, chain: u32, rows: &[u8], memory: &mut [u8]) -> Result<(), NotUntiled> {
        match self {
            Self::Rows(layout) => layout.put_level_of_a_chain(level, chain, rows, memory),
            Self::Blocks(layout) => {
                let first_byte = (u64::from(chain) * layout.byte_count()) as usize;
                let of_the_chain = memory.get_mut(first_byte..).ok_or(NotUntiled::MemoryTooShort)?;
                layout.tile_level(level, rows, of_the_chain)
            }
        }
    }
}

const fn block_byte_count_of(plain_mode: u8) -> u64 {
    match plain_mode {
        1 | 2 => 256,
        5 | 6 => 4 << 10,
        _ => KIB_64,
    }
}

/// How many texels of `sample_count` samples a block holds across and down. Nothing for a
/// count that is not 2, 4 or 8 and for a block too small for one texel.
fn texels_of_a_block_of_samples(block_byte_count: u64, element_byte_count: u32, sample_count: u32) -> Option<(u32, u32)> {
    if !matches!(sample_count, 2 | 4 | 8) || !element_byte_count.is_power_of_two() {
        return None;
    }
    let samples_power = sample_count.trailing_zeros();
    let texels_power = block_byte_count
        .trailing_zeros()
        .checked_sub(element_byte_count.trailing_zeros() + samples_power)?;
    // The blocks here are of an even power of two bytes: an even power of samples leaves the
    // odd texel bit to the width as with one sample, an odd one gives it to the height.
    let width_power = (texels_power + u32::from(samples_power % 2 == 0)) / 2;
    Some((1 << width_power, 1 << (texels_power - width_power)))
}

pub fn memory_of(description: &ResourceDescription) -> Result<MemoryOfAResource, NoMemoryKnown> {
    let dimension = description.dimension().ok_or(NoMemoryKnown::NoSuchDimension)?;
    let asked = description.alignment();
    let aligned = |byte_count: u64, own_alignment: u64| {
        let alignment = asked.max(own_alignment);
        if !alignment.is_power_of_two() {
            return Err(NoMemoryKnown::AlignmentIsNoPowerOfTwo);
        }
        Ok(MemoryOfAResource {
            byte_count: byte_count.checked_next_multiple_of(alignment).ok_or(NoMemoryKnown::Extent)?,
            alignment,
        })
    };
    if dimension == Dimension::Buffer {
        if description.width() == 0 {
            return Err(NoMemoryKnown::ABufferOfNoBytes);
        }
        let byte_count = description.width().checked_next_multiple_of(KIB_64).ok_or(NoMemoryKnown::Extent)?;
        return Ok(MemoryOfAResource {
            byte_count,
            alignment: aligned(0, KIB_64)?.alignment,
        });
    }
    let element = element_of(description.format()).ok_or(NoMemoryKnown::NoElementOfTheFormat(description.format()))?;
    let layout = layout_of(description, dimension)?;
    let first = plane(description, dimension, layout, element.byte_count, element.texels_along)?;
    if !element.has_stencil {
        return aligned(first.byte_count, first.alignment);
    }
    let stencil = plane(description, dimension, layout, 1, 1)?;
    let stencil_begins = first.byte_count.next_multiple_of(stencil.alignment);
    aligned(stencil_begins + stencil.byte_count, first.alignment.max(stencil.alignment))
}

#[cfg(test)]
mod tests {
    use super::super::resource_description::tests::described;
    use super::*;

    fn memory(description: ResourceDescription) -> Result<(u64, u64), NoMemoryKnown> {
        memory_of(&description).map(|memory| (memory.byte_count, memory.alignment))
    }

    #[test]
    fn a_buffer_takes_its_bytes_in_whole_steps_of_64_kib() {
        assert_eq!(memory(described(1, 1, 1, 1, 1, 0, 1, 0)), Ok((KIB_64, KIB_64)));
        assert_eq!(memory(described(1, KIB_64 + 1, 1, 1, 1, 0, 1, 0)), Ok((2 * KIB_64, KIB_64)));
        assert_eq!(memory(described(1, 0, 1, 1, 1, 0, 1, 0)), Err(NoMemoryKnown::ABufferOfNoBytes));
    }

    #[test]
    fn the_console_chooses_blocks_by_what_the_texture_is_for() {
        // 256 by 256 texels of four bytes are 64 blocks of 4 KiB, or four of 64 KiB.
        assert_eq!(memory(described(3, 256, 256, 1, 1, 28, 0, 0)), Ok((256 * 256 * 4, 4 << 10)));
        assert_eq!(
            memory(described(3, 256, 256, 1, 1, 28, 0, FLAG_COLOUR_TARGET)),
            Ok((256 * 256 * 4, KIB_64))
        );
        // 100 by 100: blocks of 4 KiB are 32 by 32 texels, blocks of 64 KiB 128 by 128.
        assert_eq!(memory(described(3, 100, 100, 1, 1, 28, 0, 0)), Ok((16 * 4096, 4 << 10)));
        assert_eq!(
            memory(described(3, 100, 100, 1, 1, 28, 0, FLAG_COLOUR_TARGET)),
            Ok((KIB_64, KIB_64))
        );
        // One row of texels lies in rows.
        assert_eq!(memory(described(2, 100, 1, 1, 1, 28, 0, 0)), Ok((512, 256)));
    }

    #[test]
    fn the_alignment_is_the_layouts_unless_the_game_asks_for_more() {
        // The game asks with 4 KiB and reads from the answer whether the blocks are of 4 KiB.
        let mut asked_with_4_kib = described(3, 100, 100, 1, 1, 28, 0, FLAG_COLOUR_TARGET);
        asked_with_4_kib.words[2] = 4 << 10;
        assert_eq!(memory(asked_with_4_kib), Ok((KIB_64, KIB_64)));
        let mut asked_with_1_mib = described(3, 100, 100, 1, 1, 28, 0, 0);
        asked_with_1_mib.words[2] = 1 << 20;
        assert_eq!(memory(asked_with_1_mib), Ok((1 << 20, 1 << 20)));
        asked_with_1_mib.words[2] = 3 << 20;
        assert_eq!(memory(asked_with_1_mib), Err(NoMemoryKnown::AlignmentIsNoPowerOfTwo));
    }

    #[test]
    fn a_mode_named_is_taken_and_one_from_16_on_is_sized_as_the_plain_mode_of_its_block() {
        let plain = memory(described(3, 300, 200, 1, 4, 28, 0x100 | 9, 0));
        assert_eq!(memory(described(3, 300, 200, 1, 4, 28, 0x100 | 27, 0)), plain);
        assert_eq!(memory(described(3, 300, 200, 1, 4, 28, 0x100 | 25, 0)), plain);
        assert_eq!(
            memory(described(3, 300, 200, 1, 4, 28, 0x200, 0)),
            Err(NoMemoryKnown::NoSuchLayout(0x200))
        );
        assert_eq!(
            memory(described(3, 300, 200, 1, 4, 28, 0x100 | 3, 0)),
            Err(NoMemoryKnown::NoSuchLayout(0x103))
        );
    }

    #[test]
    fn the_mode_without_blocks_is_rows() {
        // The first texture the game asks for: one row of 256 texels of four bytes.
        let as_a_mode = memory(described(2, 256, 1, 1, 1, 29, 0x100, 0));
        assert_eq!(as_a_mode, Ok((1 << 10, ALIGNMENT_OF_ROWS)));
        assert_eq!(as_a_mode, memory(described(2, 256, 1, 1, 1, 29, 1, 0)));
    }

    #[test]
    fn layers_each_hold_a_chain_and_stencil_is_a_second_plane_of_bytes() {
        let one = memory(described(3, 256, 256, 1, 1, 28, 0x100 | 9, 0)).expect("one layer").0;
        assert_eq!(memory(described(3, 256, 256, 6, 1, 28, 0x100 | 9, 0)), Ok((6 * one, KIB_64)));
        // Depth of four bytes with stencil, 256 by 256: four blocks of 64 KiB, and one for the bytes of stencil.
        assert_eq!(
            memory(described(3, 256, 256, 1, 1, 20, 0, FLAG_DEPTH_TARGET)),
            Ok((5 * KIB_64, KIB_64))
        );
    }

    fn with_samples(mut description: ResourceDescription, sample_count: u32) -> ResourceDescription {
        description.words[9] = sample_count;
        description
    }

    #[test]
    fn a_block_holds_fewer_texels_the_more_samples_each_has() {
        assert_eq!(texels_of_a_block_of_samples(KIB_64, 4, 2), Some((64, 128)));
        assert_eq!(texels_of_a_block_of_samples(KIB_64, 4, 4), Some((64, 64)));
        assert_eq!(texels_of_a_block_of_samples(KIB_64, 4, 8), Some((32, 64)));
        assert_eq!(texels_of_a_block_of_samples(KIB_64, 2, 4), Some((128, 64)));
        assert_eq!(texels_of_a_block_of_samples(4 << 10, 16, 4), Some((8, 8)));
        assert_eq!(texels_of_a_block_of_samples(256, 16, 8), Some((1, 2)));
        assert_eq!(texels_of_a_block_of_samples(256, 16, 16), None);
        assert_eq!(texels_of_a_block_of_samples(KIB_64, 4, 3), None);
    }

    #[test]
    fn texels_of_several_samples_take_whole_blocks_of_their_own_size() {
        // 256 by 256 texels of four bytes and four samples: four times the bytes of one sample.
        let target = described(3, 256, 256, 1, 1, 28, 0, FLAG_COLOUR_TARGET);
        assert_eq!(memory(with_samples(target, 4)), Ok((4 * 256 * 256 * 4, KIB_64)));
        // 100 by 100: two blocks of 64 by 128 texels of two samples, eight of 32 by 64 of eight.
        let small = described(3, 100, 100, 1, 1, 28, 0, FLAG_COLOUR_TARGET);
        assert_eq!(memory(with_samples(small, 2)), Ok((2 * KIB_64, KIB_64)));
        assert_eq!(memory(with_samples(small, 8)), Ok((8 * KIB_64, KIB_64)));
        // Each layer holds its own, and stencil is a second plane of bytes with the samples.
        let layers = described(3, 100, 100, 3, 1, 28, 0, FLAG_COLOUR_TARGET);
        assert_eq!(memory(with_samples(layers, 2)), Ok((6 * KIB_64, KIB_64)));
        let depth = described(3, 256, 256, 1, 1, 20, 0, FLAG_DEPTH_TARGET);
        assert_eq!(memory(with_samples(depth, 4)), Ok(((16 + 4) * KIB_64, KIB_64)));
    }

    #[test]
    fn what_is_not_written_is_refused_by_its_reason() {
        let samples_with_levels = with_samples(described(3, 256, 256, 1, 2, 28, 0, 0), 4);
        assert_eq!(memory(samples_with_levels), Err(NoMemoryKnown::SamplesNotLaidOut));
        let samples_in_rows = with_samples(described(3, 256, 256, 1, 1, 28, 1, 0), 4);
        assert_eq!(memory(samples_in_rows), Err(NoMemoryKnown::SamplesNotLaidOut));
        let samples_in_a_volume = with_samples(described(4, 256, 256, 4, 1, 28, 0, 0), 4);
        assert_eq!(memory(samples_in_a_volume), Err(NoMemoryKnown::SamplesNotLaidOut));
        let sixteen_samples = with_samples(described(3, 256, 256, 1, 1, 28, 0, 0), 16);
        assert_eq!(memory(sixteen_samples), Err(NoMemoryKnown::SamplesNotLaidOut));
        assert_eq!(
            memory(described(3, 256, 256, 1, 2, 55, 0, FLAG_DEPTH_TARGET)),
            Err(NoMemoryKnown::SmallDepthWithLevels)
        );
        assert_eq!(
            memory(described(3, 256, 256, 1, 1, 6, 0, 0)),
            Err(NoMemoryKnown::NoElementOfTheFormat(6))
        );
        assert_eq!(memory(described(7, 256, 256, 1, 1, 28, 0, 0)), Err(NoMemoryKnown::NoSuchDimension));
        assert_eq!(memory(described(3, 0, 256, 1, 1, 28, 0, 0)), Err(NoMemoryKnown::Extent));
    }
}
