//! The game's memory through the layer's heap of views. A translated program reads a root
//! buffer as a raw view of the heap: its bytes carry the slot of a view of the memory that
//! holds the buffer (the next slot for writing) and the buffer's offset in that memory. A
//! program that computes addresses itself finds the same pair of slots through the table of
//! pages (`graphics_layer_metal::memory_by_address`).
//!
//! The game binds an address and no size: a buffer runs on over as many mappings as its bytes
//! need. Where the game maps views, the memory is therefore a window of the range the GPU has
//! the game's reservation in (`crate::memory::ranges`). An offset and a size in a program are
//! words of 32 bits, so a window has at most 4 GiB; windows begin close enough together that
//! nearly all of that lies behind every address. A window shows what is mapped, and stays.
//!
//! Everywhere else the memory is a piece of a commit (`crate::memory::pieces`). The layer keeps
//! a pair for every window and piece a root buffer was bound in, handed out upward from above
//! the slots the game's heap has. A piece's pair shows it as it stood when a root buffer was
//! last bound in it, also after the game took bytes of it away: a list recorded before
//! reads it when it runs. When the buffer the piece lay in is hidden
//! (`super::heap_of_views::hide`), the pair shows a buffer of no bytes and its pages name
//! nothing. The pair stays the range's: memory that comes to stand at the same address
//! gets it again.
use super::memory_of_the_game::{piece_for_the_gpu, range_at};
use super::words_by_key::WordsByKey;
use crate::memory::book::Due;
use crate::memory::ranges::Range;
use crate::pass::argument_bytes::RootBufferInTheHeap;
use graphics_layer_metal::memory_by_address::MemoryByAddress;
use graphics_layer_metal::view_heap::{InASlot, ViewHeap, WORDS_READ_AS_NUMBERS};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// A choice: how many commits and mappings can have a pair. "No room" is counted.
const ROOM_FOR_PAIRS: usize = 1 << 16;
/// A raw view is read in words of 4 bytes.
const STRIDE_WORD_OF_A_RAW_VIEW: u32 = 4;
pub(super) const SLOTS_OF_A_PAIR: u32 = 2;

/// The memory a pair shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub byte_count: u64,
    pub gpu_address: u64,
}

/// The pairs handed out: by the address the memory begins at in the game, the pair's lower
/// slot and what it shows now (no bytes: the memory is gone).
pub(super) struct Pairs<const ROOM: usize> {
    by_address: WordsByKey<ROOM, 3>,
    /// How many pairs were handed out.
    handed_out: AtomicU32,
    handing_out: Mutex<()>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoPair {
    /// The pairs have come up to `end`.
    NoSlotsLeft,
    NoRoomInTheTable,
}

/// What `Pairs::of` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    Standing,
    Made,
    WrittenAgain,
}

impl<const ROOM: usize> Pairs<ROOM> {
    pub(super) const fn new() -> Self {
        Self {
            by_address: WordsByKey::new(),
            handed_out: AtomicU32::new(0),
            handing_out: Mutex::new(()),
        }
    }

    fn standing(&self, address: u64, shown: Shown) -> Option<u32> {
        match self.by_address.get(address) {
            Some([slot, byte_count, gpu_address]) if slot != 0 && byte_count == shown.byte_count && gpu_address == shown.gpu_address => {
                Some(slot as u32)
            }
            _ => None,
        }
    }

    /// The lower slot of the pair of the memory that begins at `address` and is `shown`.
    /// The pairs lie from `first` upward and end below `end`; `write` is called with the
    /// pair's lower slot when its entries have to be written.
    pub(super) fn of(&self, address: u64, shown: Shown, first: u32, end: u32, write: impl Fn(u32)) -> Result<(u32, Found), NoPair> {
        if let Some(slot) = self.standing(address, shown) {
            return Ok((slot, Found::Standing));
        }
        let _handing_out = self.handing_out.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = self.standing(address, shown) {
            return Ok((slot, Found::Standing));
        }
        let words = |slot: u32| [u64::from(slot), shown.byte_count, shown.gpu_address];
        match self.by_address.get(address) {
            Some([slot, ..]) if slot != 0 => {
                write(slot as u32);
                self.by_address.set(address, words(slot as u32));
                Ok((slot as u32, Found::WrittenAgain))
            }
            _ => {
                let handed_out = self.handed_out.load(Ordering::Acquire);
                let slot = handed_out
                    .checked_mul(SLOTS_OF_A_PAIR)
                    .and_then(|slots| first.checked_add(slots))
                    .filter(|slot| slot.checked_add(SLOTS_OF_A_PAIR).is_some_and(|after| after <= end))
                    .ok_or(NoPair::NoSlotsLeft)?;
                write(slot);
                if !self.by_address.set(address, words(slot)) {
                    return Err(NoPair::NoRoomInTheTable);
                }
                self.handed_out.store(handed_out + 1, Ordering::Release);
                Ok((slot, Found::Made))
            }
        }
    }

    /// What the pair of the memory that begins at `address` shows is gone, if `goes` says so
    /// of what it shows now: a pair written again meanwhile shows other memory and stays.
    /// `unwrite` is called with the pair's lower slot before the pair is noted as showing
    /// nothing.
    pub(super) fn gone(&self, address: u64, goes: impl Fn(Shown) -> bool, unwrite: impl Fn(u32, Shown)) -> bool {
        let _handing_out = self.handing_out.lock().unwrap_or_else(PoisonError::into_inner);
        match self.by_address.get(address) {
            Some([slot, byte_count, gpu_address]) if slot != 0 && byte_count != 0 && goes(Shown { byte_count, gpu_address }) => {
                unwrite(slot as u32, Shown { byte_count, gpu_address });
                self.by_address.set(address, [slot, 0, 0]);
                true
            }
            _ => false,
        }
    }

    pub(super) fn handed_out(&self) -> u32 {
        self.handed_out.load(Ordering::Acquire)
    }
}

static PAIRS: Pairs<ROOM_FOR_PAIRS> = Pairs::new();
static IN_NO_MEMORY: AtomicU64 = AtomicU64::new(0);
static OFFSET_TOO_FAR: AtomicU64 = AtomicU64::new(0);
static NO_SLOTS_LEFT: AtomicU64 = AtomicU64::new(0);
static NO_ROOM_IN_THE_TABLE: AtomicU64 = AtomicU64::new(0);
static PAGES_WITHOUT_A_PLACE: AtomicU64 = AtomicU64::new(0);
static RANGES_GONE: AtomicU64 = AtomicU64::new(0);

/// The size of a view is a word of 32 bits (`ViewHeap::entry_of_a_buffer`).
const MOST_BYTES_OF_A_VIEW: u64 = 1 << 32;
/// A choice: the fewer bytes, the more windows and the more behind every address. As many as a
/// region of the table of pages has.
const WINDOWS_APART: u64 = 1 << 28;

fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// The heap and what lies above the game's slots in it.
pub(super) struct MemoryInTheHeap<'heap> {
    pub heap: &'heap ViewHeap,
    pub by_address: &'heap MemoryByAddress,
    /// The first slot of the pairs: above the slots the game's heap has and the pair of
    /// nothing.
    pub first_pair: u32,
}

/// Memory a pair shows: a piece, or a window of a range.
struct Memory {
    address: u64,
    byte_count: u64,
    /// The bytes, from the first on, whose pages name the pair.
    byte_count_named: u64,
    gpu_address: graphics_layer_metal::GpuAddress,
}

impl Memory {
    /// The window of `range` for `address`: it begins at the multiple of the windows' distance
    /// and goes on as far as an offset of a program can say, or to the end of the range.
    fn window_of(range: &Range, address: u64) -> Self {
        let begins = (address / WINDOWS_APART * WINDOWS_APART).max(range.bytes.address);
        let into_the_range = begins - range.bytes.address;
        let byte_count = (range.bytes.byte_count - into_the_range).min(MOST_BYTES_OF_A_VIEW);
        let next = (address / WINDOWS_APART + 1) * WINDOWS_APART;
        Self {
            address: begins,
            byte_count,
            byte_count_named: byte_count.min(next - begins),
            gpu_address: range.gpu_address.offset_by(into_the_range),
        }
    }
}

impl MemoryInTheHeap<'_> {
    /// Where a program finds the root buffer the game bound at `address` (0: bound nothing):
    /// the slots of its memory's pair and its offset there. Where no memory of the layer's
    /// holds the address, or no pair can be had, the program finds the two null buffers, as
    /// for nothing bound, and reads nothing; counted by the reason.
    pub(super) fn root_buffer(&self, address: u64) -> RootBufferInTheHeap {
        let programs = self.heap.programs();
        let nothing = RootBufferInTheHeap {
            slot_for_reading: programs.null_buffer_for_reading,
            slot_for_writing: programs.null_buffer_for_writing,
            offset: 0,
        };
        if address == 0 {
            return nothing;
        }
        if let Some(range) = range_at(address) {
            return self.in_the_memory(address, &Memory::window_of(&range, address), nothing);
        }
        let Some(piece) = piece_for_the_gpu(address) else {
            count(&IN_NO_MEMORY);
            return nothing;
        };
        let memory = Memory {
            address: piece.bytes.address,
            byte_count: piece.bytes.byte_count,
            byte_count_named: piece.bytes.byte_count,
            gpu_address: piece.gpu_address,
        };
        self.in_the_memory(address, &memory, nothing)
    }

    /// The pair of `memory`, which holds `address`, and the offset in it; `otherwise` where
    /// it can have none, counted by the reason.
    fn in_the_memory(&self, address: u64, memory: &Memory, otherwise: RootBufferInTheHeap) -> RootBufferInTheHeap {
        let programs = self.heap.programs();
        let Ok(offset) = u32::try_from(address - memory.address) else {
            count(&OFFSET_TOO_FAR);
            return otherwise;
        };
        let shown = Shown {
            byte_count: memory.byte_count,
            gpu_address: memory.gpu_address.0,
        };
        let end = programs.null_buffer_for_reading.min(programs.null_buffer_for_writing);
        let write = |slot: u32| {
            let held = InASlot {
                entry: self.heap.entry_of_a_buffer(memory.gpu_address, memory.byte_count),
                stride_word: STRIDE_WORD_OF_A_RAW_VIEW,
                read_as_numbers: [memory.address as u32, (memory.address >> 32) as u32, 0, 0],
            };
            for slot in slot..slot + SLOTS_OF_A_PAIR {
                // Below the null buffers and inside the heap, with the heap's own texture.
                let _ = self.heap.write(slot, held);
            }
            let named = self.by_address.name(memory.address, memory.byte_count_named, slot);
            PAGES_WITHOUT_A_PLACE.fetch_add(named.pages_without_a_place, Ordering::Relaxed);
        };
        match PAIRS.of(memory.address, shown, self.first_pair, end, write) {
            Ok((slot, _)) => RootBufferInTheHeap {
                slot_for_reading: slot,
                slot_for_writing: slot + 1,
                offset,
            },
            Err(NoPair::NoSlotsLeft) => {
                count(&NO_SLOTS_LEFT);
                otherwise
            }
            Err(NoPair::NoRoomInTheTable) => {
                count(&NO_ROOM_IN_THE_TABLE);
                otherwise
            }
        }
    }

    /// The buffers of `due` are hidden: from now on no program finds a piece that lay in
    /// one, by its pair or by an address in its pages. A pair is found by what its slot
    /// shows, and its piece by the address the slot carries.
    pub(super) fn buffers_are_hidden(&self, due: &Due) {
        for pair in 0..PAIRS.handed_out() {
            let slot = self.first_pair + pair * SLOTS_OF_A_PAIR;
            let Some(held) = self.heap.at(slot) else { return };
            if !due.hides_the_byte_at(held.entry.address) {
                continue;
            }
            let address = u64::from(held.read_as_numbers[0]) | u64::from(held.read_as_numbers[1]) << 32;
            let gone = PAIRS.gone(
                address,
                |shown| due.hides_the_byte_at(shown.gpu_address),
                |slot, shown| {
                    self.by_address.unname(address, shown.byte_count, slot);
                    for slot in slot..slot + SLOTS_OF_A_PAIR {
                        let _ = self.heap.write(slot, self.heap.no_buffer());
                    }
                },
            );
            if gone {
                count(&RANGES_GONE);
            }
        }
    }
}

const _: () = assert!(WORDS_READ_AS_NUMBERS == 4);

/// What must be 0, and how much of the room is used.
pub(super) fn rows(counts: &mut Vec<(&'static str, u64)>) {
    let of = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    counts.extend([
        (
            "pairs of slots handed out for memory root buffers lie in",
            u64::from(PAIRS.handed_out()),
        ),
        (
            "ranges that went and were taken out of their pair and the table of pages",
            of(&RANGES_GONE),
        ),
        ("root buffers that read nothing: in no memory of the layer's", of(&IN_NO_MEMORY)),
        (
            "ERROR: root buffers further into their memory than a word says",
            of(&OFFSET_TOO_FAR),
        ),
        ("ERROR: no slots left for a pair", of(&NO_SLOTS_LEFT)),
        ("ERROR: no room in the table of pairs", of(&NO_ROOM_IN_THE_TABLE)),
        (
            "ERROR: pages of memory with a pair that the table of pages has no place for",
            of(&PAGES_WITHOUT_A_PLACE),
        ),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SHOWN: Shown = Shown {
        byte_count: 0x100,
        gpu_address: 0x9000,
    };

    #[test]
    fn a_window_reaches_as_far_as_a_program_can_say_and_the_windows_name_every_page_once() {
        let range = Range {
            bytes: crate::pass::host::BytesOfTheGame {
                address: 0xb1_0000,
                byte_count: 5 << 32,
            },
            buffer: graphics_layer_metal::list::BufferHandle(1),
            gpu_address: graphics_layer_metal::GpuAddress(1 << 40),
        };
        let first = Memory::window_of(&range, 0xb1_0004);
        assert_eq!((first.address, first.byte_count), (0xb1_0000, 1 << 32));
        assert_eq!(first.address + first.byte_count_named, WINDOWS_APART);
        let second = Memory::window_of(&range, 2 * WINDOWS_APART - 1);
        assert_eq!((second.address, second.byte_count_named), (WINDOWS_APART, WINDOWS_APART));
        assert_eq!(second.gpu_address.0, (1 << 40) + WINDOWS_APART - 0xb1_0000);
        let end = range.bytes.address + range.bytes.byte_count;
        let last = Memory::window_of(&range, end - 1);
        assert_eq!((last.address + last.byte_count, last.byte_count_named), (end, last.byte_count));
    }

    #[test]
    fn pairs_go_upward_from_the_first_and_a_pair_that_stands_is_not_written_again() {
        let pairs: Pairs<16> = Pairs::new();
        let written = RefCell::new(Vec::new());
        let write = |slot: u32| written.borrow_mut().push(slot);
        assert_eq!(pairs.of(0x1000, SHOWN, 40, 60, write), Ok((40, Found::Made)));
        assert_eq!(pairs.of(0x2000, SHOWN, 40, 60, write), Ok((42, Found::Made)));
        assert_eq!(pairs.of(0x1000, SHOWN, 40, 60, write), Ok((40, Found::Standing)));
        assert_eq!(*written.borrow(), [40, 42]);
        assert_eq!(pairs.handed_out(), 2);
    }

    #[test]
    fn memory_that_changed_at_the_same_address_keeps_its_pair_and_is_written_again() {
        let pairs: Pairs<16> = Pairs::new();
        let written = RefCell::new(Vec::new());
        let write = |slot: u32| written.borrow_mut().push(slot);
        pairs.of(0x1000, SHOWN, 40, 60, write).unwrap();
        let longer = Shown {
            byte_count: 0x200,
            ..SHOWN
        };
        assert_eq!(pairs.of(0x1000, longer, 40, 60, write), Ok((40, Found::WrittenAgain)));
        let elsewhere = Shown {
            gpu_address: 0xa000,
            ..longer
        };
        assert_eq!(pairs.of(0x1000, elsewhere, 40, 60, write), Ok((40, Found::WrittenAgain)));
        assert_eq!(*written.borrow(), [40, 40, 40]);
    }

    #[test]
    fn memory_that_goes_is_unwritten_once_and_gets_its_pair_again_when_it_comes_back() {
        let pairs: Pairs<16> = Pairs::new();
        pairs.of(0x1000, SHOWN, 40, 60, |_| {}).unwrap();
        let unwritten = RefCell::new(Vec::new());
        let unwrite = |slot: u32, shown: Shown| unwritten.borrow_mut().push((slot, shown));
        assert!(!pairs.gone(0x1000, |shown| shown != SHOWN, unwrite), "it shows other memory by now");
        assert!(pairs.gone(0x1000, |shown| shown == SHOWN, unwrite));
        assert!(!pairs.gone(0x1000, |_| true, unwrite), "gone already");
        assert!(!pairs.gone(0x7000, |_| true, unwrite), "never had a pair");
        assert_eq!(*unwritten.borrow(), [(40, SHOWN)]);
        assert_eq!(pairs.of(0x1000, SHOWN, 40, 60, |_| {}), Ok((40, Found::WrittenAgain)));
    }

    #[test]
    fn no_pair_reaches_the_end_or_goes_past_the_room() {
        let pairs: Pairs<16> = Pairs::new();
        assert_eq!(pairs.of(0x1000, SHOWN, 40, 43, |_| {}), Ok((40, Found::Made)));
        assert_eq!(pairs.of(0x2000, SHOWN, 40, 43, |_| panic!("not written")), Err(NoPair::NoSlotsLeft));
        assert_eq!(
            pairs.of(0x2000, SHOWN, u32::MAX - 1, u32::MAX, |_| panic!("not written")),
            Err(NoPair::NoSlotsLeft)
        );
        let small: Pairs<2> = Pairs::new();
        let mut refused = 0;
        for address in 1..=8u64 {
            refused += u32::from(small.of(address << 12, SHOWN, 40, 400, |_| {}) == Err(NoPair::NoRoomInTheTable));
        }
        assert!(refused > 0);
    }
}
