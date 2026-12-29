//! The page mappings the game asks of a queue (method +0xf8): which of its addresses show
//! which pages of its pool from now on, read from the game's records into runs or refused.
//!
//! Read in the image, at the one place that calls the method (the queue for copies, made
//! where the game tells the device of its page pool): the game first has the system map
//! physical pages into the pool, then calls with a count of batches, the batches, the pool's
//! address, a count of the pool's pages and flags 0, and does not read the answer. A batch
//! is 24 bytes: the first address, a count of ranges, the ranges. A range is three words:
//! a kind, a first page of the pool, a count of pages. The game writes two kinds: 1 with
//! one page, and 2, pages that show nothing, with a count. The addresses lie in the block
//! the textures the game streams have their bytes in. One build; not watched in the game.
//!
//! The pages are 64 KiB each: read from the game's own arithmetic at that place (a page of
//! the block is its number shifted by 16). Kind 1 with more than one page and every other
//! kind are refused: the game does not write them, and what they mean was not read.
//!
//! Nothing here maps: the game's address space is its loader's. See `ShowPages`.
use std::ffi::c_void;

pub const PAGE_BYTE_COUNT: u64 = 64 << 10;

/// Who maps the game's memory shows the pages that are shown at `pages_at` at `at` as well,
/// in place of what `at` showed; `pages_at` 0: `at` shows nothing from now on. False where
/// it could not. It is also the one that tells the book of the game's memory
/// (`crate::memory`) what stands at `at` now and what went, as for every mapping of the
/// game's own.
pub type ShowPages = fn(at: u64, byte_count: u64, pages_at: u64) -> bool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagesShown {
    pub at: u64,
    pub byte_count: u64,
    /// Where the pages are shown already (in the pool); nothing: `at` shows nothing.
    pub pages_at: Option<u64>,
}

/// The pool the game told the device of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pool {
    pub address: u64,
    pub page_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRead {
    KindNotKnown(u32),
    /// Kind 1 with this count of pages; the game writes one.
    MoreThanOnePageOfAKind(u32),
    PageOutsideThePool(u32),
    /// A batch that counts ranges and has none.
    NoRanges,
}

impl NotRead {
    /// The number the run ends with (`system::unknown_argument`).
    pub fn number(self) -> u64 {
        match self {
            Self::KindNotKnown(number) | Self::MoreThanOnePageOfAKind(number) | Self::PageOutsideThePool(number) => number.into(),
            Self::NoRanges => 0,
        }
    }
}

const ONE_PAGE_OF_THE_POOL: u32 = 1;
const NOTHING: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    kind: u32,
    first_page: u32,
    page_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Batch {
    at: u64,
    range_count: u32,
    ranges: *const Range,
}

fn run_of(range: Range, at: u64, pool: Pool) -> Result<PagesShown, NotRead> {
    match range.kind {
        ONE_PAGE_OF_THE_POOL if range.page_count != 1 => Err(NotRead::MoreThanOnePageOfAKind(range.page_count)),
        ONE_PAGE_OF_THE_POOL if range.first_page >= pool.page_count => Err(NotRead::PageOutsideThePool(range.first_page)),
        ONE_PAGE_OF_THE_POOL => Ok(PagesShown {
            at,
            byte_count: PAGE_BYTE_COUNT,
            pages_at: Some(pool.address + u64::from(range.first_page) * PAGE_BYTE_COUNT),
        }),
        NOTHING => Ok(PagesShown {
            at,
            byte_count: u64::from(range.page_count) * PAGE_BYTE_COUNT,
            pages_at: None,
        }),
        kind => Err(NotRead::KindNotKnown(kind)),
    }
}

/// The runs of all batches, in the game's order; nothing of a call is kept if any of it is
/// refused.
///
/// # Safety
/// `batches` is what the game gave the queue: `batch_count` batches, each with its ranges,
/// readable during the call.
pub unsafe fn read(batch_count: u32, batches: *const c_void, pool: Pool) -> Result<Vec<PagesShown>, NotRead> {
    let mut runs = Vec::new();
    for index in 0..batch_count as usize {
        // SAFETY: as the caller says; the game's records are read where they stand.
        let batch = unsafe { batches.cast::<Batch>().add(index).read_unaligned() };
        if batch.range_count != 0 && batch.ranges.is_null() {
            return Err(NotRead::NoRanges);
        }
        let mut at = batch.at;
        for range in 0..batch.range_count as usize {
            // SAFETY: as above.
            let range = unsafe { batch.ranges.add(range).read_unaligned() };
            let run = run_of(range, at, pool)?;
            at += run.byte_count;
            runs.push(run);
        }
    }
    Ok(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const POOL: Pool = Pool {
        address: 0x4000_0000,
        page_count: 8,
    };

    fn read_ranges(at: u64, ranges: &[Range]) -> Result<Vec<PagesShown>, NotRead> {
        let batch = Batch {
            at,
            range_count: ranges.len() as u32,
            ranges: ranges.as_ptr(),
        };
        unsafe { read(1, std::ptr::from_ref(&batch).cast(), POOL) }
    }

    fn range(kind: u32, first_page: u32, page_count: u32) -> Range {
        Range {
            kind,
            first_page,
            page_count,
        }
    }

    #[test]
    fn the_ranges_of_a_batch_follow_one_another_from_its_address() {
        let runs = read_ranges(0x9000_0000, &[range(1, 5, 1), range(2, 0, 3), range(1, 0, 1)]).unwrap();
        assert_eq!(
            runs,
            [
                PagesShown {
                    at: 0x9000_0000,
                    byte_count: 0x1_0000,
                    pages_at: Some(0x4005_0000)
                },
                PagesShown {
                    at: 0x9001_0000,
                    byte_count: 0x3_0000,
                    pages_at: None
                },
                PagesShown {
                    at: 0x9004_0000,
                    byte_count: 0x1_0000,
                    pages_at: Some(0x4000_0000)
                },
            ]
        );
    }

    #[test]
    fn every_batch_starts_at_its_own_address() {
        let first = [range(2, 0, 1)];
        let second = [range(1, 7, 1)];
        let batches = [
            Batch {
                at: 0x9000_0000,
                range_count: 1,
                ranges: first.as_ptr(),
            },
            Batch {
                at: 0xa000_0000,
                range_count: 1,
                ranges: second.as_ptr(),
            },
        ];
        let runs = unsafe { read(2, batches.as_ptr().cast(), POOL) }.unwrap();
        assert_eq!(runs.iter().map(|run| run.at).collect::<Vec<_>>(), [0x9000_0000, 0xa000_0000]);
        assert_eq!(unsafe { read(0, std::ptr::null(), POOL) }, Ok(Vec::new()));
    }

    #[test]
    fn what_the_game_does_not_write_is_refused_whole() {
        assert_eq!(read_ranges(0, &[range(2, 0, 1), range(0, 0, 1)]), Err(NotRead::KindNotKnown(0)));
        assert_eq!(read_ranges(0, &[range(3, 0, 1)]), Err(NotRead::KindNotKnown(3)));
        assert_eq!(read_ranges(0, &[range(1, 0, 2)]), Err(NotRead::MoreThanOnePageOfAKind(2)));
        assert_eq!(read_ranges(0, &[range(1, 8, 1)]), Err(NotRead::PageOutsideThePool(8)));
        let no_ranges = Batch {
            at: 0,
            range_count: 1,
            ranges: std::ptr::null(),
        };
        assert_eq!(
            unsafe { read(1, std::ptr::from_ref(&no_ranges).cast(), POOL) },
            Err(NotRead::NoRanges)
        );
    }

    #[test]
    fn a_batch_is_the_24_bytes_and_a_range_the_12_the_game_writes() {
        assert_eq!((size_of::<Batch>(), size_of::<Range>()), (24, 12));
        assert_eq!(
            (std::mem::offset_of!(Batch, range_count), std::mem::offset_of!(Batch, ranges)),
            (8, 16)
        );
    }
}
