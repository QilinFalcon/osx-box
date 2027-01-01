//! The table a translated program finds the game's memory by when it computes an address
//! itself, and the bitmap it marks the pages it wrote in.
//!
//! The form is the translation's (`ProgramsReadMemory`, asked once): the table is words of
//! four bytes. First one word for every region of the address space: the number of the
//! block that holds the region's pages, 0 for none. Then the blocks, block 0 first, two
//! words a page: the slot of the heap of views that shows the memory holding the page for
//! reading (the next slot shows it for writing), and the low word of the address that
//! memory begins at. Every page nobody named holds the pair of the null buffers: a read
//! there gives 0 and a write is dropped.
//!
//! A page is named whole for one range of memory. A range that covers a page whole takes
//! it; one that covers a part of it takes it only while nobody has it. When a range goes,
//! its pages name nothing again before its buffer does (`unname`).
//!
//! The bitmap is scratch: the game's memory is what the GPU reads and writes, so nothing
//! is copied back and nobody reads the marks.
use crate::GpuAddress;
use crate::view_heap::{HeapMemory, ViewHeapMaker};
use std::sync::{Mutex, PoisonError};

const WORD_BYTE_COUNT: usize = size_of::<u32>();
const WORDS_OF_A_PAGE: usize = 2;

/// What the translated programs do with the table: one answer for the whole translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramsReadMemory {
    /// A page is 2 to this power bytes.
    pub page_byte_count_log2: u32,
    /// A region is 2 to this power pages, and a block holds the pages of one region.
    pub pages_of_a_region_log2: u32,
    /// The table has a word for this many regions; an address past them is in no page.
    pub region_count: u32,
    /// How many regions can have a block of their own.
    pub blocks_beside_the_null_block: u32,
    /// The bitmap of written pages has at least this many bytes.
    pub written_pages_byte_count: usize,
    /// The buffer the locks lie in has at least this many bytes.
    pub locks_byte_count: usize,
}

impl ProgramsReadMemory {
    fn pages_of_a_region(&self) -> usize {
        1 << self.pages_of_a_region_log2
    }

    fn word_count(&self) -> usize {
        self.region_count as usize + (self.blocks_beside_the_null_block as usize + 1) * self.pages_of_a_region() * WORDS_OF_A_PAGE
    }

    fn is_sound(&self) -> bool {
        self.page_byte_count_log2 < 32
            && self.pages_of_a_region_log2 < 24
            && self.region_count != 0
            && self.pages_of_a_region_log2 + self.page_byte_count_log2 < 32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotMade {
    NoMemory,
    /// The numbers of the translation make no table.
    NumbersMakeNoTable,
}

/// What came of naming the pages of one range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub pages_named: u64,
    /// Pages another range has, of which this one covers only a part.
    pub pages_left_to_another_range: u64,
    /// Pages past the regions the table has, or in a region no block was left for.
    pub pages_without_a_place: u64,
}

pub struct MemoryByAddress {
    table: HeapMemory,
    written_pages: HeapMemory,
    /// Zeros: every lock is free, and a program frees each it took.
    locks: HeapMemory,
    programs: ProgramsReadMemory,
    /// The slot that shows a buffer of no bytes for reading; the next shows one for writing.
    pair_of_nothing: u32,
    /// How many blocks beside the null block regions have. Whoever names or unnames holds it.
    blocks_given: Mutex<u32>,
}

impl MemoryByAddress {
    /// The table with every page naming `pair_of_nothing`.
    pub fn new(maker: &dyn ViewHeapMaker, programs: ProgramsReadMemory, pair_of_nothing: u32) -> Result<Self, NotMade> {
        if !programs.is_sound() {
            return Err(NotMade::NumbersMakeNoTable);
        }
        let made = Self {
            table: maker.memory(programs.word_count() * WORD_BYTE_COUNT).ok_or(NotMade::NoMemory)?,
            written_pages: maker.memory(programs.written_pages_byte_count.max(1)).ok_or(NotMade::NoMemory)?,
            locks: maker.memory(programs.locks_byte_count.max(1)).ok_or(NotMade::NoMemory)?,
            programs,
            pair_of_nothing,
            blocks_given: Mutex::new(0),
        };
        for word in (programs.region_count as usize..programs.word_count()).step_by(WORDS_OF_A_PAGE) {
            made.put_page(word, [pair_of_nothing, 0]);
        }
        Ok(made)
    }

    pub fn table(&self) -> GpuAddress {
        self.table.gpu_address
    }

    pub fn written_pages(&self) -> GpuAddress {
        self.written_pages.gpu_address
    }

    /// Where programs lock a texel for a 64-bit atomic operation the GPU has not.
    pub fn locks(&self) -> GpuAddress {
        self.locks.gpu_address
    }

    fn word(&self, index: usize) -> *mut u32 {
        debug_assert!(index < self.programs.word_count());
        // SAFETY: inside the table's memory, which stands for ever.
        unsafe { self.table.bytes.cast::<u32>().add(index).as_ptr() }
    }

    fn page_at(&self, word: usize) -> [u32; 2] {
        // SAFETY: two words of the table. The GPU may read while the CPU writes: a page
        // changes only where memory came or went, which no list in flight reads.
        unsafe { [self.word(word).read_volatile(), self.word(word + 1).read_volatile()] }
    }

    fn put_page(&self, word: usize, page: [u32; 2]) {
        // SAFETY: as in `page_at`.
        unsafe {
            self.word(word + 1).write_volatile(page[1]);
            self.word(word).write_volatile(page[0]);
        }
    }

    /// The word of the table where the page with number `page` stands; a new block for its
    /// region where `may_give_a_block` and one is left.
    fn word_of_page(&self, page: u64, blocks_given: &mut u32, may_give_a_block: bool) -> Option<usize> {
        let region = usize::try_from(page >> self.programs.pages_of_a_region_log2)
            .ok()
            .filter(|region| *region < self.programs.region_count as usize)?;
        // SAFETY: a word of the first part of the table.
        let mut block = unsafe { self.word(region).read_volatile() };
        if block == 0 {
            if !may_give_a_block || *blocks_given >= self.programs.blocks_beside_the_null_block {
                return None;
            }
            *blocks_given += 1;
            block = *blocks_given;
            // SAFETY: as above. The block's pages name nothing since the table was made.
            unsafe { self.word(region).write_volatile(block) };
        }
        let page_in_region = (page as usize) & (self.programs.pages_of_a_region() - 1);
        Some(self.programs.region_count as usize + (block as usize * self.programs.pages_of_a_region() + page_in_region) * WORDS_OF_A_PAGE)
    }

    fn pages_of(&self, start: u64, byte_count: u64) -> Option<(u64, u64)> {
        let last = start.checked_add(byte_count.checked_sub(1)?)?;
        Some((start >> self.programs.page_byte_count_log2, last >> self.programs.page_byte_count_log2))
    }

    /// The pages of the `byte_count` bytes at `start` name the pair at `pair` from now on.
    pub fn name(&self, start: u64, byte_count: u64, pair: u32) -> Named {
        let mut named = Named::default();
        let Some((first, last)) = self.pages_of(start, byte_count) else {
            return named;
        };
        let page_byte_count = 1u64 << self.programs.page_byte_count_log2;
        let mut blocks_given = self.blocks_given.lock().unwrap_or_else(PoisonError::into_inner);
        for page in first..=last {
            let Some(word) = self.word_of_page(page, &mut blocks_given, true) else {
                named.pages_without_a_place += 1;
                continue;
            };
            let page_start = page << self.programs.page_byte_count_log2;
            let covered_whole = start <= page_start && page_start + (page_byte_count - 1) <= start + (byte_count - 1);
            let ours = [pair, start as u32];
            let held = self.page_at(word);
            if held == ours || held[0] == self.pair_of_nothing || covered_whole {
                self.put_page(word, ours);
                named.pages_named += 1;
            } else {
                named.pages_left_to_another_range += 1;
            }
        }
        named
    }

    /// The pages of the `byte_count` bytes at `start` that name the pair at `pair` name
    /// nothing from now on. How many did.
    pub fn unname(&self, start: u64, byte_count: u64, pair: u32) -> u64 {
        let Some((first, last)) = self.pages_of(start, byte_count) else {
            return 0;
        };
        let mut blocks_given = self.blocks_given.lock().unwrap_or_else(PoisonError::into_inner);
        let mut unnamed = 0;
        for page in first..=last {
            if let Some(word) = self.word_of_page(page, &mut blocks_given, false)
                && self.page_at(word) == [pair, start as u32]
            {
                self.put_page(word, [self.pair_of_nothing, 0]);
                unnamed += 1;
            }
        }
        unnamed
    }

    /// What a program finds for `address`: the pair and the offset in its memory.
    #[cfg(test)]
    fn found_for(&self, address: u64) -> (u32, u32) {
        let mut none_given = u32::MAX;
        let page = address >> self.programs.page_byte_count_log2;
        match self.word_of_page(page, &mut none_given, false) {
            Some(word) => {
                let [pair, low_word_of_start] = self.page_at(word);
                (pair, (address as u32).wrapping_sub(low_word_of_start))
            }
            None => (self.pair_of_nothing, address as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_heap::{HeapTextureStatus, KindOfNumbers, TextureShape};
    use std::ptr::NonNull;

    #[derive(Debug)]
    struct Maker;

    impl ViewHeapMaker for Maker {
        fn memory(&self, byte_count: usize) -> Option<HeapMemory> {
            let words = vec![0u64; byte_count.div_ceil(8)].leak();
            Some(HeapMemory {
                bytes: NonNull::new(words.as_mut_ptr().cast())?,
                gpu_address: GpuAddress(byte_count as u64),
                buffer: 0,
            })
        }
        fn texture_of_nothing(&self, _: TextureShape, _: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
            Ok(1)
        }
        fn texture_buffer_over(&self, _: &HeapMemory, _: usize, _: KindOfNumbers) -> Result<u64, HeapTextureStatus> {
            Ok(1)
        }
    }

    /// Pages of 16 bytes, regions of 4 pages, 8 regions, 2 blocks beside the null block.
    const PROGRAMS: ProgramsReadMemory = ProgramsReadMemory {
        page_byte_count_log2: 4,
        pages_of_a_region_log2: 2,
        region_count: 8,
        blocks_beside_the_null_block: 2,
        written_pages_byte_count: 2,
        locks_byte_count: 4,
    };
    const NOTHING: u32 = 90;

    fn table() -> MemoryByAddress {
        MemoryByAddress::new(&Maker, PROGRAMS, NOTHING).unwrap()
    }

    #[test]
    fn a_new_table_names_nothing_anywhere() {
        let table = table();
        assert_eq!(table.table(), GpuAddress(((8 + 3 * 4 * 2) * 4) as u64));
        for address in [0, 0x40, 0x1ff, 0x200, u64::MAX] {
            assert_eq!(table.found_for(address).0, NOTHING);
        }
    }

    #[test]
    fn a_range_is_found_by_every_address_in_its_pages_with_the_offset_in_it() {
        let table = table();
        // From the middle of page 5 to the middle of page 7: region 1.
        let named = table.name(0x58, 0x20, 10);
        assert_eq!(named, Named { pages_named: 3, ..Named::default() });
        assert_eq!(table.found_for(0x58), (10, 0));
        assert_eq!(table.found_for(0x77), (10, 0x1f));
        // Before the range in its first page: an offset past any length, which the entry's
        // byte count refuses.
        assert_eq!(table.found_for(0x50), (10, 0u32.wrapping_sub(8)));
        assert_eq!(table.found_for(0x40).0, NOTHING);
        assert_eq!(table.found_for(0x80).0, NOTHING);
    }

    #[test]
    fn a_page_two_ranges_share_goes_to_the_one_that_covers_it_whole_or_came_first() {
        let table = table();
        assert_eq!(table.name(0x08, 0x10, 10).pages_named, 2);
        // Part of page 1 only: the first keeps it.
        let second = table.name(0x18, 0x04, 12);
        assert_eq!((second.pages_named, second.pages_left_to_another_range), (0, 1));
        assert_eq!(table.found_for(0x18).0, 10);
        // Pages 0 to 2 whole: taken.
        assert_eq!(table.name(0x00, 0x30, 14).pages_named, 3);
        assert_eq!(table.found_for(0x08), (14, 8));
    }

    #[test]
    fn a_range_that_goes_names_nothing_and_leaves_the_pages_of_others() {
        let table = table();
        table.name(0x00, 0x20, 10);
        table.name(0x20, 0x20, 12);
        assert_eq!(table.unname(0x00, 0x40, 11), 0, "another pair: not its pages");
        assert_eq!(table.unname(0x00, 0x20, 10), 2);
        assert_eq!(table.found_for(0x10).0, NOTHING);
        assert_eq!(table.found_for(0x20), (12, 0));
        assert_eq!(table.unname(0x00, 0x20, 10), 0);
    }

    #[test]
    fn pages_past_the_regions_or_past_the_blocks_have_no_place() {
        let table = table();
        assert_eq!(table.name(0x00, 0x10, 10).pages_named, 1);
        assert_eq!(table.name(0x40, 0x10, 12).pages_named, 1);
        // A third region: no block left.
        assert_eq!(table.name(0x80, 0x10, 14).pages_without_a_place, 1);
        assert_eq!(table.found_for(0x80).0, NOTHING);
        // Past the 8 regions.
        assert_eq!(table.name(0x200, 0x10, 16).pages_without_a_place, 1);
        // Unnaming gives no block.
        assert_eq!(table.unname(0xc0, 0x10, 10), 0);
        assert_eq!(table.name(0, 0, 10), Named::default());
        assert_eq!(table.name(u64::MAX, 2, 10), Named::default());
    }

    #[test]
    fn numbers_that_make_no_table_are_refused() {
        let no_regions = ProgramsReadMemory {
            region_count: 0,
            ..PROGRAMS
        };
        assert_eq!(MemoryByAddress::new(&Maker, no_regions, NOTHING).err(), Some(NotMade::NumbersMakeNoTable));
    }
}
