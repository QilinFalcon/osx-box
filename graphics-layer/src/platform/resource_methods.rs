//! The device's methods for resources: what memory one would take (+0xc8, and +0x360 for
//! the longer description, which also says where each of several goes), what a kind of heap
//! is (+0xd0), a resource that brings its memory along (+0xd8, and +0x3f8, its later form)
//! and a resource at an address of the game's (+0x428).
//!
//! A description the layer knows no memory for, and memory the game's allocator does not
//! give, end the run by name: the game cannot go on without the resource.
use std::ffi::c_void;

use super::device_object::{InterfaceName, end_the_run};
use super::resource_description::{BYTE_COUNT_OF_THE_LONGER_FORM, ResourceDescription, WORD_COUNT};
use super::resource_memory::{MemoryOfAResource, NoMemoryKnown, memory_of};
use super::resource_object::{MemoryOfTheObject, MemoryTaken, ResourceOfTheDevice};
use crate::live::streamed_textures_of_the_layer::{PlacedByTheDevice, the_device_placed};

const SUCCESS: i32 = 0;
const KIB_64: u64 = 64 << 10;
const MIB_2: u64 = 2 << 20;

pub mod place {
    pub const MEMORY_OF_RESOURCES: usize = 0xc8;
    pub const KIND_OF_HEAP: usize = 0xd0;
    pub const WITH_MEMORY: usize = 0xd8;
    pub const MEMORY_OF_LONGER_DESCRIPTIONS: usize = 0x360;
    pub const WITH_MEMORY_LATER_FORM: usize = 0x3f8;
    pub const AT_AN_ADDRESS: usize = 0x428;
}

/// The kinds of heap the console's interface numbers.
const HEAP_OF_THE_GPU: u32 = 1;
const HEAP_THE_CPU_WRITES: u32 = 2;
const HEAP_THE_CPU_READS: u32 = 3;
const HEAP_DESCRIBED: u32 = 4;

/// What a kind of heap is: its kind, how the CPU sees its pages, its pool, and two masks of
/// nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct HeapProperties {
    kind: u32,
    pages_for_the_cpu: u32,
    pool: u32,
    nodes_it_is_made_on: u32,
    nodes_that_see_it: u32,
}

/// The whole memory of resources placed one after another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct MemoryOfAll {
    byte_count: u64,
    alignment: u64,
}

/// Where one of them goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct PlaceOfOne {
    byte_offset: u64,
    alignment: u64,
    byte_count: u64,
}

/// What the game is told a texture takes that only the GPU writes and reads. The layer makes such a texture in
/// memory of the GPU's own (Metal's arrangement of the texels is not the console's), so the room the game would
/// set aside for it in its own memory would lie unused and still be paid for. The game sizes that room by this
/// answer (its function at 0x140ABFAE0 asks the device), so it is told the least: one step of 64 KiB. A texture
/// the game's own code reads or writes is asked for in rows and keeps its true size, and so does everything that
/// is no target. `GRAPHICS_LAYER_TARGETS_TOKEN_MEMORY=0` gives every texture its true size again.
const TOKEN_OF_A_TARGET: MemoryOfAResource = MemoryOfAResource { byte_count: 1 << 16, alignment: 1 << 16 };

fn is_told_a_token(description: &ResourceDescription) -> bool {
    use super::resource_description::{Dimension, FLAG_COLOUR_TARGET, FLAG_DEPTH_TARGET, FLAG_WRITTEN_BY_PROGRAMS};
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let is_a_target = description.flags() & (FLAG_COLOUR_TARGET | FLAG_DEPTH_TARGET | FLAG_WRITTEN_BY_PROGRAMS) != 0;
    let is_a_texture = description.dimension().is_some_and(|dimension| dimension != Dimension::Buffer);
    is_a_target
        && is_a_texture
        && !super::resource_memory::asks_for_rows(description)
        && description.alignment() <= TOKEN_OF_A_TARGET.alignment
        && *ON.get_or_init(|| std::env::var("GRAPHICS_LAYER_TARGETS_TOKEN_MEMORY").map_or(true, |value| value != "0"))
}

fn memory_or_the_end_of_the_run(description: &ResourceDescription) -> MemoryOfAResource {
    if is_told_a_token(description) && memory_of(description).is_ok() {
        return TOKEN_OF_A_TARGET;
    }
    memory_of(description).unwrap_or_else(|reason: NoMemoryKnown| {
        end_the_run(&format!(
            "the game asked the device for a resource the layer knows no memory of ({reason:?}): {:x?}",
            description.words
        ))
    })
}

/// Resources one after another, each at the next place its alignment allows.
fn placed_one_after_another(
    descriptions: impl Iterator<Item = ResourceDescription>,
    mut each: impl FnMut(usize, PlaceOfOne),
) -> MemoryOfAll {
    let mut all = MemoryOfAll {
        byte_count: 0,
        alignment: KIB_64,
    };
    for (index, description) in descriptions.enumerate() {
        let one = memory_or_the_end_of_the_run(&description);
        let byte_offset = all.byte_count.next_multiple_of(one.alignment);
        each(
            index,
            PlaceOfOne {
                byte_offset,
                alignment: one.alignment,
                byte_count: one.byte_count,
            },
        );
        all = MemoryOfAll {
            byte_count: byte_offset + one.byte_count,
            alignment: all.alignment.max(one.alignment),
        };
    }
    all
}

/// +0xc8. The answer is written where the first argument says, which is also returned.
///
/// # Safety
/// The game's call: `count` descriptions of 56 bytes each, and room for the answer.
unsafe extern "system" fn memory_of_resources(
    out: *mut MemoryOfAll,
    _device: *const c_void,
    _nodes: u32,
    count: u32,
    descriptions: *const [u32; WORD_COUNT],
) -> *mut MemoryOfAll {
    // SAFETY: as the caller says.
    let descriptions = (0..count as usize).map(|index| unsafe { ResourceDescription::read(descriptions.add(index).cast()) });
    let all = placed_one_after_another(descriptions, |_, _| ());
    // SAFETY: as the caller says.
    unsafe { out.write_unaligned(all) };
    out
}

/// +0x360: as +0xc8 for descriptions of 64 bytes each, telling where each goes if asked.
///
/// # Safety
/// The game's call: `count` descriptions, room for the answer, and room for `count` places or null.
unsafe extern "system" fn memory_of_longer_descriptions(
    out: *mut MemoryOfAll,
    _device: *const c_void,
    _nodes: u32,
    count: u32,
    descriptions: *const u8,
    places: *mut PlaceOfOne,
) -> *mut MemoryOfAll {
    // SAFETY: as the caller says.
    let descriptions = (0..count as usize)
        .map(|index| unsafe { ResourceDescription::read(descriptions.add(index * BYTE_COUNT_OF_THE_LONGER_FORM).cast()) });
    let all = placed_one_after_another(descriptions, |index, place| {
        if !places.is_null() {
            // SAFETY: room for `count` places.
            unsafe { places.add(index).write_unaligned(place) };
        }
    });
    // SAFETY: as the caller says.
    unsafe { out.write_unaligned(all) };
    out
}

/// +0xd0: what a numbered kind of heap is when described. The GPU's memory is the CPU's
/// here: one pool, the GPU's own heaps without pages for the CPU and the others with pages
/// the CPU reads back what it wrote from.
///
/// # Safety
/// The game's call: room for the answer.
unsafe extern "system" fn kind_of_heap(out: *mut HeapProperties, _device: *const c_void, nodes: u32, kind: u32) -> *mut HeapProperties {
    const NOT_FOR_THE_CPU: u32 = 1;
    const READ_BACK_AS_WRITTEN: u32 = 3;
    const THE_ONE_POOL: u32 = 1;
    let pages_for_the_cpu = match kind {
        HEAP_OF_THE_GPU => NOT_FOR_THE_CPU,
        HEAP_THE_CPU_WRITES | HEAP_THE_CPU_READS => READ_BACK_AS_WRITTEN,
        other => super::system::unknown_argument("device", "kind of heap asked about", u64::from(other)),
    };
    let nodes = nodes.max(1);
    let properties = HeapProperties {
        kind: HEAP_DESCRIBED,
        pages_for_the_cpu,
        pool: THE_ONE_POOL,
        nodes_it_is_made_on: nodes,
        nodes_that_see_it: nodes,
    };
    // SAFETY: as the caller says.
    unsafe { out.write_unaligned(properties) };
    out
}

/// The word the game's allocator is told what the memory is for: the allocator of graphics,
/// pages of 2 MiB from that size on and of 64 KiB below, the alignment as a power of two,
/// and memory the CPU writes through for the GPU's own heaps, memory it reads back for the others.
///
/// WRITTEN DOWN, NOT DERIVED: read in the host's source, which says the console's own choice
/// of pages and of the kind of memory is not known and that this is the likely one.
fn attributes_for(memory: MemoryOfAResource, kind_of_heap: u32) -> u64 {
    const ALLOCATOR_OF_GRAPHICS: u64 = 128 << 16;
    let pages: u64 = if memory.byte_count >= MIB_2 { 2 } else { 1 };
    let kind_of_memory: u64 = if kind_of_heap == HEAP_OF_THE_GPU { 1 } else { 3 };
    ALLOCATOR_OF_GRAPHICS | pages << 14 | u64::from(memory.alignment.trailing_zeros()) << 24 | kind_of_memory << 29
}

/// # Safety
/// `heap` and `description` are the game's, readable; `out` is its place for the object.
unsafe fn with_memory(heap: *const HeapProperties, description: *const u32, out: *mut usize) -> i32 {
    if heap.is_null() || description.is_null() || out.is_null() {
        end_the_run("the game asked the device for a resource with memory without a heap, a description or a place for the answer");
    }
    // SAFETY: as the caller says.
    let (heap, description) = unsafe { (heap.read_unaligned(), ResourceDescription::read(description)) };
    let memory = memory_or_the_end_of_the_run(&description);
    let Some(taken) = MemoryTaken::of(memory.byte_count, attributes_for(memory, heap.kind)) else {
        end_the_run(&format!(
            "the game's allocator gave no {} bytes for a resource of the device: {:x?}",
            memory.byte_count, description.words
        ))
    };
    let object = ResourceOfTheDevice::made(description, MemoryOfTheObject::Taken(taken));
    // SAFETY: as the caller says.
    unsafe { out.write(object.0) };
    SUCCESS
}

/// +0xd8. The state it starts in and the value it is cleared to are for whoever makes a
/// texture of it; the layer reads both from the game's own texture.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn resource_with_memory(
    _device: *const c_void,
    heap: *const HeapProperties,
    _heap_flags: u32,
    description: *const u32,
    _state: u32,
    _clear_value: *const c_void,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    // SAFETY: the game's call.
    unsafe { with_memory(heap, description, out) }
}

/// +0x3f8: as +0xd8, with the longer description and three more things the layer does not read.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn resource_with_memory_later_form(
    _device: *const c_void,
    heap: *const HeapProperties,
    _heap_flags: u32,
    description: *const u32,
    _layout: u32,
    _clear_value: *const c_void,
    _protected: *const c_void,
    _format_count: u32,
    _formats: *const u32,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    // SAFETY: the game's call.
    unsafe { with_memory(heap, description, out) }
}

/// +0x428: a resource whose bytes are memory of the game's at `address`. Who makes the
/// streamed textures hears of it (`the_device_placed`), on this thread, once the object stands.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn resource_at_an_address(
    _device: *const c_void,
    address: u64,
    description: *const u32,
    _layout: u32,
    _clear_value: *const c_void,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    if address == 0 || description.is_null() || out.is_null() {
        end_the_run("the game asked the device for a resource at an address without an address, a description or a place for the answer");
    }
    // SAFETY: the game's call.
    let description = unsafe { ResourceDescription::read(description) };
    let object = ResourceOfTheDevice::made(description, MemoryOfTheObject::OfTheGame(address));
    // SAFETY: the game's call.
    unsafe { out.write(object.0) };
    the_device_placed(PlacedByTheDevice {
        object: object.0,
        address: address as usize,
    });
    SUCCESS
}

pub fn methods_of_the_device() -> [(usize, *const c_void); 6] {
    [
        (place::MEMORY_OF_RESOURCES, memory_of_resources as *const c_void),
        (place::KIND_OF_HEAP, kind_of_heap as *const c_void),
        (place::WITH_MEMORY, resource_with_memory as *const c_void),
        (place::MEMORY_OF_LONGER_DESCRIPTIONS, memory_of_longer_descriptions as *const c_void),
        (place::WITH_MEMORY_LATER_FORM, resource_with_memory_later_form as *const c_void),
        (place::AT_AN_ADDRESS, resource_at_an_address as *const c_void),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::resource_description::tests::described;
    use super::super::resource_object::said_of;
    use super::super::resource_object::tests::{method, with_the_allocator_of_the_tests};
    use super::*;
    use crate::pass::bound::ResourceObject;

    #[test]
    fn resources_asked_about_together_are_placed_one_after_another() {
        // A buffer of one byte, then a texture of blocks of 64 KiB, as longer descriptions.
        let mut longer = [0u32; 32];
        longer[..14].copy_from_slice(&described(1, 1, 1, 1, 1, 0, 1, 0).words);
        longer[16..30].copy_from_slice(&described(3, 256, 256, 1, 1, 28, 0x100 | 9, 0).words);
        let (mut all, mut places) = (
            MemoryOfAll {
                byte_count: 0,
                alignment: 0,
            },
            [PlaceOfOne {
                byte_offset: 0,
                alignment: 0,
                byte_count: 0,
            }; 2],
        );
        let answered =
            unsafe { memory_of_longer_descriptions(&mut all, std::ptr::null(), 1, 2, longer.as_ptr().cast(), places.as_mut_ptr()) };
        assert!(std::ptr::eq(answered, &all));
        assert_eq!(
            all,
            MemoryOfAll {
                byte_count: 5 * KIB_64,
                alignment: KIB_64
            }
        );
        assert_eq!(
            places[1],
            PlaceOfOne {
                byte_offset: KIB_64,
                alignment: KIB_64,
                byte_count: 4 * KIB_64
            }
        );
        // The shorter form, one description: the same texture.
        let shorter = described(3, 256, 256, 1, 1, 28, 0x100 | 9, 0).words;
        unsafe { memory_of_resources(&mut all, std::ptr::null(), 1, 1, &shorter) };
        assert_eq!(
            all,
            MemoryOfAll {
                byte_count: 4 * KIB_64,
                alignment: KIB_64
            }
        );
    }

    #[test]
    fn a_kind_of_heap_is_described_with_its_pages_for_the_cpu() {
        let mut properties = HeapProperties {
            kind: 0,
            pages_for_the_cpu: 0,
            pool: 0,
            nodes_it_is_made_on: 0,
            nodes_that_see_it: 0,
        };
        unsafe { kind_of_heap(&mut properties, std::ptr::null(), 0, HEAP_OF_THE_GPU) };
        assert_eq!(
            properties,
            HeapProperties {
                kind: HEAP_DESCRIBED,
                pages_for_the_cpu: 1,
                pool: 1,
                nodes_it_is_made_on: 1,
                nodes_that_see_it: 1
            }
        );
        unsafe { kind_of_heap(&mut properties, std::ptr::null(), 1, HEAP_THE_CPU_READS) };
        assert_eq!(properties.pages_for_the_cpu, 3);
    }

    #[test]
    fn the_allocator_is_told_pages_alignment_and_the_kind_of_memory() {
        let small = MemoryOfAResource {
            byte_count: KIB_64,
            alignment: KIB_64,
        };
        assert_eq!(attributes_for(small, HEAP_OF_THE_GPU), 128 << 16 | 1 << 14 | 16 << 24 | 1 << 29);
        let large = MemoryOfAResource {
            byte_count: MIB_2,
            alignment: 1 << 20,
        };
        assert_eq!(attributes_for(large, HEAP_THE_CPU_READS), 128 << 16 | 2 << 14 | 20 << 24 | 3 << 29);
    }

    #[test]
    fn a_resource_with_memory_has_zeroed_bytes_of_the_games_allocator() {
        with_the_allocator_of_the_tests();
        let heap = HeapProperties {
            kind: HEAP_THE_CPU_READS,
            pages_for_the_cpu: 0,
            pool: 0,
            nodes_it_is_made_on: 1,
            nodes_that_see_it: 1,
        };
        let description = described(1, 100, 1, 1, 1, 0, 1, 0);
        let mut object = 0usize;
        assert_eq!(
            unsafe {
                resource_with_memory(
                    std::ptr::null(),
                    &heap,
                    0,
                    description.words.as_ptr(),
                    0x400,
                    std::ptr::null(),
                    std::ptr::null(),
                    &mut object,
                )
            },
            SUCCESS
        );
        let said = unsafe { said_of(ResourceObject(object)) };
        assert_eq!(said.description, description);
        assert!(
            unsafe { std::slice::from_raw_parts(said.address as *const u8, KIB_64 as usize) }
                .iter()
                .all(|byte| *byte == 0)
        );
        let release: unsafe extern "system" fn(usize) -> u32 = method(object, 0x10);
        assert_eq!(unsafe { release(object) }, 0);
    }

    #[test]
    fn a_resource_at_an_address_stands_on_the_games_memory() {
        let description = described(3, 64, 64, 1, 1, 28, 0, 0);
        let mut object = 0usize;
        assert_eq!(
            unsafe {
                resource_at_an_address(
                    std::ptr::null(),
                    0x9_0000,
                    description.words.as_ptr(),
                    0,
                    std::ptr::null(),
                    std::ptr::null(),
                    &mut object,
                )
            },
            SUCCESS
        );
        assert_eq!(unsafe { said_of(ResourceObject(object)) }.address, 0x9_0000);
        let release: unsafe extern "system" fn(usize) -> u32 = method(object, 0x10);
        assert_eq!(unsafe { release(object) }, 0);
    }
}
