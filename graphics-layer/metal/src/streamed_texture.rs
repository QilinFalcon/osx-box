//! A texture whose levels come and go while it lives, in Metal's terms.
//! `native/metal4_streamed_textures.m` makes the texture of a description, sparse or plain by
//! what the device says of its size; `words` is the form the description crosses to it in.
//! The memory of its levels is `crate::tile_heaps`.
use std::ops::Range;

/// A flat texture of one layer or of several, or a volume, with its levels. The format is
/// Metal's number: which format of sga's it stands for is the translation's to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StreamedTextureDescription {
    pub pixel_format_metal_number: u64,
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
    pub layer_count: u32,
    /// The slices of a volume; 1 for a flat texture. A volume has one layer.
    pub depth: u32,
}

/// How many words a description crosses to the native side in.
pub const STREAMED_TEXTURE_WORD_COUNT: usize = 6;

impl StreamedTextureDescription {
    /// The description as the native side reads it: pixel format, width, height, mips, layers,
    /// depth.
    pub fn words(&self) -> [u64; STREAMED_TEXTURE_WORD_COUNT] {
        [
            self.pixel_format_metal_number,
            u64::from(self.width),
            u64::from(self.height),
            u64::from(self.mip_count),
            u64::from(self.layer_count),
            u64::from(self.depth),
        ]
    }
}

/// The size of the pages a sparse texture and its heaps are made with, of those Metal has.
/// It crosses as its kibibytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SparsePageSize {
    Kibibytes16 = 16,
    Kibibytes64 = 64,
    Kibibytes256 = 256,
}

impl SparsePageSize {
    pub const fn kibibyte_count(self) -> u32 {
        self as u32
    }
}

/// The one page size the layer makes its streamed textures and their heaps with. Chosen by a
/// measurement on this Mac (`docs/textures/texture-loading.md` 7.9): against 64 KiB a tail costs a quarter,
/// and neither sampling nor a change of pages was found slower.
pub const STREAMED_TEXTURE_PAGE_SIZE: SparsePageSize = SparsePageSize::Kibibytes16;

/// The levels whose tiles are to be given when `brought` get their bytes. The small levels of
/// a sparse texture share a tail, and its tiles go with the first of them
/// (`first_level_in_the_tail`; the count of levels where there is no tail): the tail is given
/// with the first of its levels that is brought, whichever that is, and once.
pub fn levels_given_tiles(brought: &Range<u32>, first_level_in_the_tail: u32, the_tail_has_tiles: bool) -> Vec<u32> {
    let above_the_tail = brought.start..brought.end.min(first_level_in_the_tail);
    let the_tail = (brought.end > first_level_in_the_tail && !the_tail_has_tiles).then_some(first_level_in_the_tail);
    above_the_tail.chain(the_tail).collect()
}

/// The levels whose tiles may go when `leaving` have left. The levels a texture holds are the
/// last ones, so the tail goes only with the last level of all.
pub fn levels_losing_tiles(leaving: &Range<u32>, first_level_in_the_tail: u32, level_count: u32) -> Vec<u32> {
    let above_the_tail = leaving.start..leaving.end.min(first_level_in_the_tail);
    let the_tail = (leaving.end == level_count && level_count > first_level_in_the_tail).then_some(first_level_in_the_tail);
    above_the_tail.chain(the_tail).collect()
}

/// What a device has to give for the streamed textures of the layer, where it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceLacks {
    /// It gives no pages of a heap to a texture. A texture larger than a tile is then not
    /// made; what would stand in for it is not built.
    PagesOfAHeap,
    /// Its tile at the layer's page size is not of that size (0: it has no such pages).
    TilesOfThePageSize { tile_byte_count: u64 },
}

/// Holds what the device says of itself (`seamsTileMeasuresOf` at the layer's page size)
/// against what the layer is built on. Asked once, when there is a device and work for it.
pub fn what_the_device_lacks(gives_pages_of_a_heap: bool, tile_byte_count: u64) -> Option<DeviceLacks> {
    if !gives_pages_of_a_heap {
        return Some(DeviceLacks::PagesOfAHeap);
    }
    let of_the_page_size = u64::from(STREAMED_TEXTURE_PAGE_SIZE.kibibyte_count()) << 10;
    (tile_byte_count != of_the_page_size).then_some(DeviceLacks::TilesOfThePageSize { tile_byte_count })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_gets_its_tiles_with_the_first_of_its_levels_and_loses_them_with_the_last() {
        // Eleven levels, the tail from level 5.
        assert_eq!(levels_given_tiles(&(6..11), 5, false), vec![5]);
        assert_eq!(levels_given_tiles(&(2..6), 5, true), vec![2, 3, 4]);
        assert_eq!(levels_given_tiles(&(2..6), 5, false), vec![2, 3, 4, 5]);
        assert_eq!(levels_given_tiles(&(0..3), 5, true), vec![0, 1, 2]);
        assert_eq!(levels_losing_tiles(&(2..6), 5, 11), vec![2, 3, 4]);
        assert_eq!(levels_losing_tiles(&(6..11), 5, 11), vec![5]);
        assert_eq!(levels_losing_tiles(&(3..11), 5, 11), vec![3, 4, 5]);
        // No tail: every level has tiles of its own.
        assert_eq!(levels_given_tiles(&(8..11), 11, false), vec![8, 9, 10]);
        assert_eq!(levels_losing_tiles(&(8..11), 11, 11), vec![8, 9, 10]);
    }

    #[test]
    fn a_device_is_held_against_the_page_size_of_the_layer() {
        assert_eq!(what_the_device_lacks(true, 16 << 10), None);
        assert_eq!(what_the_device_lacks(false, 16 << 10), Some(DeviceLacks::PagesOfAHeap));
        assert_eq!(
            what_the_device_lacks(true, 64 << 10),
            Some(DeviceLacks::TilesOfThePageSize { tile_byte_count: 64 << 10 })
        );
        assert_eq!(what_the_device_lacks(true, 0), Some(DeviceLacks::TilesOfThePageSize { tile_byte_count: 0 }));
    }
}
