//! A heap of records of the game's as an object of ours: a run of memory with a record's
//! bytes for each slot, in memory of the game's where it gives some and in ours where not.
//! The game asks a heap only where it starts (+0x48 for the CPU, +0x50 for the GPU: the same
//! address here, since nothing of the GPU reads the game's records in place).
//!
//! Made by the device's method +0x70 at three places of the image: two heaps of 3,128 views
//! nothing of the GPU reads, and one whose kind, count and memory the caller says. The
//! device's +0x78 says how many bytes a record of a kind has.
//!
//! The heaps a program reads are kept in a list (`visible_heap_of`, `start_of_the_visible_heap_holding`):
//! the layer's own heap of views has a slot for each record of the game's.
use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};

use super::device_object::InterfaceName;
use super::system;
use super::unknown_methods::{NamedObject, methods_that_end_the_run};

const SLOT_COUNT: usize = 11;
const SUCCESS: i32 = 0;
const OUT_OF_MEMORY: i32 = 0x8007_000E_u32 as i32;
/// The flag of a description: programs read the heap.
const READ_BY_PROGRAMS: u32 = 1;
const ALIGNMENT_OF_OUR_MEMORY: usize = 64;

/// Where the device has the two methods of this file.
pub mod place {
    pub const HEAP: usize = 0x70;
    pub const RECORD_BYTE_COUNT: usize = 0x78;
}

mod place_in_a_heap {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    pub const START_FOR_THE_CPU: usize = 0x48;
    pub const START_FOR_THE_GPU: usize = 0x50;
}

/// What the records of a heap are, as a description numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindOfRecords {
    Views = 0,
    Samplers = 1,
    ColourTargetViews = 2,
    DepthTargetViews = 3,
}

impl KindOfRecords {
    pub fn of(number: u32) -> Option<Self> {
        [Self::Views, Self::Samplers, Self::ColourTargetViews, Self::DepthTargetViews]
            .get(number as usize)
            .copied()
    }

    /// The bytes the console gives a record of this kind: the game steps through a heap by it.
    pub const fn record_byte_count(self) -> u32 {
        match self {
            Self::Views => 32,
            Self::Samplers => 16,
            Self::ColourTargetViews | Self::DepthTargetViews => 128,
        }
    }
}

/// What the game says of a heap it wants.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Description {
    kind: u32,
    record_count: u32,
    flags: u32,
    node_mask: u32,
}

/// Memory of the game's for the records, where the caller has some: it follows the description.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct MemoryGiven {
    address: u64,
    byte_count: u64,
}

/// A heap a program reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibleHeap {
    pub kind: KindOfRecords,
    pub start: u64,
    pub record_count: u32,
}

impl VisibleHeap {
    fn holds(&self, record: u64) -> bool {
        let byte_count = u64::from(self.record_count) * u64::from(self.kind.record_byte_count());
        (self.start..self.start + byte_count).contains(&record)
    }
}

/// Read for every table a draw takes, written when a heap is made or goes.
static VISIBLE_HEAPS: RwLock<Vec<VisibleHeap>> = RwLock::new(Vec::new());

fn visible_heaps() -> RwLockReadGuard<'static, Vec<VisibleHeap>> {
    VISIBLE_HEAPS.read().unwrap_or_else(PoisonError::into_inner)
}

/// The one heap of `kind` that programs read; nothing while the game has made none, or more
/// than one.
pub fn visible_heap_of(kind: KindOfRecords) -> Option<VisibleHeap> {
    let heaps = visible_heaps();
    let mut of_the_kind = heaps.iter().filter(|heap| heap.kind == kind);
    let only = of_the_kind.next().copied()?;
    of_the_kind.next().is_none().then_some(only)
}

/// Where the heap programs read starts that the record at `record` lies in.
pub fn start_of_the_visible_heap_holding(record: u64) -> Option<u64> {
    visible_heaps().iter().find(|heap| heap.holds(record)).map(|heap| heap.start)
}

struct OwnMemory {
    start: *mut u8,
    layout: Layout,
}

impl Drop for OwnMemory {
    fn drop(&mut self) {
        // SAFETY: allocated with this layout in `RecordHeapObject::made`, freed once.
        unsafe { dealloc(self.start, self.layout) }
    }
}

#[repr(C)]
pub struct RecordHeapObject {
    methods: &'static [*const c_void; SLOT_COUNT],
    references: AtomicU32,
    start: u64,
    /// What the list of visible heaps holds for it.
    visible: Option<VisibleHeap>,
    own_memory: Option<OwnMemory>,
}

impl NamedObject for RecordHeapObject {
    const NAME: &'static str = "heap of records";
}

struct Methods([*const c_void; SLOT_COUNT]);
// The table holds functions only.
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

#[derive(Debug, PartialEq, Eq)]
enum NotMade {
    NoMemory,
}

impl RecordHeapObject {
    /// # Safety
    /// `memory_given`, where it names an address, is memory of the game's for that many bytes,
    /// until the heap goes.
    unsafe fn made(
        kind: KindOfRecords,
        record_count: u32,
        read_by_programs: bool,
        memory_given: Option<MemoryGiven>,
    ) -> Result<Box<Self>, NotMade> {
        let (start, own_memory) = match memory_given {
            Some(given) => (given.address, None),
            None => {
                let byte_count = record_count.max(1) as usize * kind.record_byte_count() as usize;
                let layout = Layout::from_size_align(byte_count, ALIGNMENT_OF_OUR_MEMORY).map_err(|_| NotMade::NoMemory)?;
                // SAFETY: the layout has bytes.
                let memory = unsafe { alloc_zeroed(layout) };
                if memory.is_null() {
                    return Err(NotMade::NoMemory);
                }
                (memory as u64, Some(OwnMemory { start: memory, layout }))
            }
        };
        let visible = read_by_programs.then_some(VisibleHeap { kind, start, record_count });
        VISIBLE_HEAPS.write().unwrap_or_else(PoisonError::into_inner).extend(visible);
        Ok(Box::new(Self {
            methods: &METHODS.0,
            references: AtomicU32::new(1),
            start,
            visible,
            own_memory,
        }))
    }
}

impl Drop for RecordHeapObject {
    fn drop(&mut self) {
        if let Some(visible) = self.visible {
            let mut heaps = VISIBLE_HEAPS.write().unwrap_or_else(PoisonError::into_inner);
            if let Some(index) = heaps.iter().position(|heap| *heap == visible) {
                heaps.swap_remove(index);
            }
        }
    }
}

type This = *const RecordHeapObject;

/// The device's +0x70.
///
/// WRITTEN DOWN, NOT DERIVED: nothing in a description says whether memory follows it. One
/// of the three callers writes an address and a count of bytes behind the description and
/// two write nothing there, so what lies behind is taken as memory given only where its
/// count of bytes is exactly that of the records asked for and its address is not 0.
///
/// # Safety
/// The game's call: a description with 16 readable bytes behind it, and a place for the answer.
pub unsafe extern "system" fn heap(
    _device: *const c_void,
    description: *const u32,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    if description.is_null() || out.is_null() {
        system::unknown_argument("device", "description of a heap of records, or place for the answer,", 0)
    }
    // SAFETY: readable, as the caller says.
    let (said, behind) = unsafe {
        (
            description.cast::<Description>().read_unaligned(),
            description.cast::<Description>().add(1).cast::<MemoryGiven>().read_unaligned(),
        )
    };
    let Some(kind) = KindOfRecords::of(said.kind) else {
        system::unknown_argument("device", "kind of a heap of records", u64::from(said.kind))
    };
    let byte_count = u64::from(said.record_count) * u64::from(kind.record_byte_count());
    let memory_given = (behind.address != 0 && behind.byte_count == byte_count).then_some(behind);
    // SAFETY: memory the game gives for its heap is the game's while the heap lives.
    match unsafe { RecordHeapObject::made(kind, said.record_count, said.flags & READ_BY_PROGRAMS != 0, memory_given) } {
        Ok(heap) => {
            // SAFETY: writable, as the caller says.
            unsafe { out.write(Box::into_raw(heap) as usize) };
            SUCCESS
        }
        Err(NotMade::NoMemory) => {
            // SAFETY: as above.
            unsafe { out.write(0) };
            OUT_OF_MEMORY
        }
    }
}

/// The device's +0x78.
pub unsafe extern "system" fn record_byte_count(_device: *const c_void, kind: u32) -> u32 {
    match KindOfRecords::of(kind) {
        Some(kind) => kind.record_byte_count(),
        // The game's start asks one past the last kind too, and drops the answer.
        None => 0,
    }
}

pub fn methods_of_the_device() -> [(usize, *const c_void); 2] {
    [
        (place::HEAP, heap as *const c_void),
        (place::RECORD_BYTE_COUNT, record_byte_count as *const c_void),
    ]
}

unsafe extern "system" fn add_reference(this: This) -> u32 {
    // SAFETY: the game calls it on a heap it holds.
    unsafe { &*this }.references.fetch_add(1, Ordering::AcqRel) + 1
}

/// The heap goes with the last reference.
unsafe extern "system" fn release(this: This) -> u32 {
    // SAFETY: as `add_reference`.
    let left = unsafe { &*this }.references.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: made by `Box::into_raw` in `heap`, and nobody holds it any more.
        drop(unsafe { Box::from_raw(this.cast_mut()) });
    }
    left
}

unsafe extern "system" fn start(this: This) -> u64 {
    // SAFETY: as `add_reference`.
    unsafe { &*this }.start
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    let mut table: [*const c_void; SLOT_COUNT] = methods_that_end_the_run!(RecordHeapObject; 0 1 2 3 4 5 6 7 8 9 10);
    table[place_in_a_heap::ADD_REFERENCE / 8] = add_reference as *const c_void;
    table[place_in_a_heap::RELEASE / 8] = release as *const c_void;
    table[place_in_a_heap::START_FOR_THE_CPU / 8] = start as *const c_void;
    table[place_in_a_heap::START_FOR_THE_GPU / 8] = start as *const c_void;
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method<F: Copy>(heap: usize, byte_offset: usize) -> F {
        // SAFETY: the object starts with its table, and the slot holds a function of the type the test names.
        unsafe { (heap as *const *const *const c_void).read().add(byte_offset / 8).cast::<F>().read() }
    }

    /// A description as a caller writes it, with what lies behind it.
    fn asked(kind: u32, record_count: u32, flags: u32, behind: [u64; 2]) -> usize {
        let mut words = [0u32; 8];
        words[..4].copy_from_slice(&[kind, record_count, flags, 1]);
        words[4..6].copy_from_slice(&[behind[0] as u32, (behind[0] >> 32) as u32]);
        words[6..8].copy_from_slice(&[behind[1] as u32, (behind[1] >> 32) as u32]);
        let mut out = 0usize;
        assert_eq!(
            unsafe { heap(std::ptr::null(), words.as_ptr(), std::ptr::null(), &mut out) },
            SUCCESS
        );
        out
    }

    fn start_of(heap: usize, byte_offset: usize) -> u64 {
        let start: unsafe extern "system" fn(This) -> u64 = method(heap, byte_offset);
        unsafe { start(heap as This) }
    }

    fn release_of(heap: usize) -> u32 {
        let release: unsafe extern "system" fn(This) -> u32 = method(heap, 0x10);
        unsafe { release(heap as This) }
    }

    #[test]
    fn a_heap_without_memory_given_has_zeroed_memory_of_ours_for_every_record() {
        // What lies behind is not memory given: its count of bytes is not the records'.
        let heap = asked(0, 3128, 0, [0x7000, 99]);
        let start = start_of(heap, 0x48);
        assert_eq!(start_of(heap, 0x50), start);
        let bytes = unsafe { std::slice::from_raw_parts(start as *const u8, 3128 * 32) };
        assert!(bytes.iter().all(|byte| *byte == 0));
        assert_eq!(start_of_the_visible_heap_holding(start), None);
        assert_eq!(release_of(heap), 0);
    }

    #[test]
    fn a_heap_programs_read_in_memory_given_is_found_by_its_records_until_it_goes() {
        let mut memory = vec![0u8; 5 * 16];
        let given = memory.as_mut_ptr() as u64;
        let heap = asked(1, 5, READ_BY_PROGRAMS, [given, 5 * 16]);
        assert_eq!(start_of(heap, 0x48), given);
        assert_eq!(start_of_the_visible_heap_holding(given + 4 * 16), Some(given));
        assert_eq!(start_of_the_visible_heap_holding(given + 5 * 16), None);
        assert_eq!(
            visible_heap_of(KindOfRecords::Samplers),
            Some(VisibleHeap {
                kind: KindOfRecords::Samplers,
                start: given,
                record_count: 5
            })
        );
        let add_reference: unsafe extern "system" fn(This) -> u32 = method(heap, 0x08);
        assert_eq!(unsafe { add_reference(heap as This) }, 2);
        assert_eq!(release_of(heap), 1);
        assert_eq!(visible_heap_of(KindOfRecords::Samplers).map(|heap| heap.start), Some(given));
        assert_eq!(release_of(heap), 0);
        assert_eq!(visible_heap_of(KindOfRecords::Samplers), None);
    }

    #[test]
    fn the_size_of_a_record_is_the_consoles_for_its_kind() {
        let sizes: Vec<u32> = (0..4).map(|kind| unsafe { record_byte_count(std::ptr::null(), kind) }).collect();
        assert_eq!(sizes, [32, 16, 128, 128]);
    }
}
