//! A resource of the game's as an object of ours: what the game said of it, and where its
//! bytes are. The object is the word a texture or a buffer of the game's keeps for what the
//! device made (`crate::pass::bound::ResourceObject`); the Metal texture that stands for one
//! is the affair of whoever of the layer makes textures, not of this object.
//!
//! The memory is the game's where the game placed the resource at an address, and taken from
//! the game's own allocator where the device was asked to bring memory along, as on the
//! console: the game hooks that allocator to place graphics memory itself. An address of the
//! GPU is the address of the bytes in the process.
//!
//! The methods: a reference more (+0x08) and less (+0x10), the bytes for the CPU (+0x40; seen
//! at two places of the function that opens a lock) and their giving back (+0x48), the
//! description (+0x50) and the address for the GPU (+0x58). Any other of the 18 methods the
//! console's resource has (+0x00 to +0x88, as the host's source counts them) ends the run
//! by name.
//!
//! What was read for that, in the game's image: every call through a table of methods in
//! the functions of the game's graphics layer the description locates and in what they call,
//! two calls deep, found these six on the word a texture or a buffer keeps for its resource
//! and no other; and the name of the resource's interface is used at the eight places that
//! ask the device for a resource and nowhere else, so nothing asks a resource for another
//! interface by that name. Not read: what the three makers outside those functions do with
//! their resource later.
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use super::resource_description::{ResourceDescription, WORD_COUNT};
use super::unknown_methods::{NamedObject, methods_that_end_the_run};
use crate::pass::bound::ResourceObject;

const SLOT_COUNT: usize = 18;
const SUCCESS: i32 = 0;

mod place {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    pub const BYTES_FOR_THE_CPU: usize = 0x40;
    pub const BYTES_GIVEN_BACK: usize = 0x48;
    pub const DESCRIPTION: usize = 0x50;
    pub const ADDRESS_FOR_THE_GPU: usize = 0x58;
}

/// The game's allocator, as the console's system calls it: bytes and a word of attributes.
#[derive(Clone, Copy, Debug)]
pub struct AllocatorOfTheGame {
    pub take: unsafe extern "system" fn(byte_count: usize, attributes: u64) -> *mut c_void,
    pub give_back: unsafe extern "system" fn(memory: *mut c_void, attributes: u64),
}

static ALLOCATOR: OnceLock<AllocatorOfTheGame> = OnceLock::new();

/// From now on memory the device brings along comes from `allocator`. False if one was given
/// before, which stays.
pub fn take_memory_from(allocator: AllocatorOfTheGame) -> bool {
    ALLOCATOR.set(allocator).is_ok()
}

/// Memory taken from the game's allocator for one resource.
pub struct MemoryTaken {
    address: *mut c_void,
    attributes: u64,
}

impl MemoryTaken {
    /// `byte_count` zeroed bytes; nothing where the allocator has none, or none was given.
    pub fn of(byte_count: u64, attributes: u64) -> Option<Self> {
        let byte_count = usize::try_from(byte_count).ok()?;
        // SAFETY: the game's allocator, called as the console's system calls it.
        let address = unsafe { (ALLOCATOR.get()?.take)(byte_count, attributes) };
        if address.is_null() {
            return None;
        }
        // SAFETY: the allocator gave that many bytes.
        unsafe { address.cast::<u8>().write_bytes(0, byte_count) };
        Some(Self { address, attributes })
    }
}

impl Drop for MemoryTaken {
    fn drop(&mut self) {
        if let Some(allocator) = ALLOCATOR.get() {
            // SAFETY: taken from this allocator with these attributes, given back once.
            unsafe { (allocator.give_back)(self.address, self.attributes) }
        }
    }
}

pub enum MemoryOfTheObject {
    /// The game placed the resource there.
    OfTheGame(u64),
    Taken(MemoryTaken),
}

#[repr(C)]
pub struct ResourceOfTheDevice {
    methods: &'static [*const c_void; SLOT_COUNT],
    references: AtomicU32,
    description: ResourceDescription,
    memory: MemoryOfTheObject,
}

impl NamedObject for ResourceOfTheDevice {
    const NAME: &'static str = "resource";
}

struct Methods([*const c_void; SLOT_COUNT]);
// The table holds functions only.
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

/// What the game said of a resource, and where its bytes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaidOfAResource {
    pub description: ResourceDescription,
    pub address: u64,
}

impl ResourceOfTheDevice {
    /// The object for the game, with the one reference the game is given.
    pub fn made(description: ResourceDescription, memory: MemoryOfTheObject) -> ResourceObject {
        let object = Box::new(Self {
            methods: &METHODS.0,
            references: AtomicU32::new(1),
            description,
            memory,
        });
        ResourceObject(Box::into_raw(object) as usize)
    }

    fn address(&self) -> u64 {
        match &self.memory {
            MemoryOfTheObject::OfTheGame(address) => *address,
            MemoryOfTheObject::Taken(taken) => taken.address as u64,
        }
    }
}

/// # Safety
/// `object` is a resource the device made that the game has not given back: the game names
/// no other where it names a resource.
pub unsafe fn said_of(object: ResourceObject) -> SaidOfAResource {
    // SAFETY: as the caller says.
    let resource = unsafe { &*(object.0 as *const ResourceOfTheDevice) };
    SaidOfAResource {
        description: resource.description,
        address: resource.address(),
    }
}

/// A reference of the layer's own to a resource the device made: the object and its bytes
/// stay until this is dropped, whatever the game gives back meanwhile.
pub struct HeldResource(ResourceObject);

// SAFETY: the object counts its references with an atomic and is not changed after it is made.
unsafe impl Send for HeldResource {}

impl HeldResource {
    /// # Safety
    /// As `said_of`.
    pub unsafe fn of(object: ResourceObject) -> Self {
        // SAFETY: as the caller says.
        unsafe { add_reference(object.0 as This) };
        Self(object)
    }

    pub fn said(&self) -> SaidOfAResource {
        // SAFETY: the reference held keeps the object.
        unsafe { said_of(self.0) }
    }
}

impl Drop for HeldResource {
    fn drop(&mut self) {
        // SAFETY: the reference taken in `of`.
        unsafe { release(self.0.0 as This) };
    }
}

type This = *const ResourceOfTheDevice;

unsafe extern "system" fn add_reference(this: This) -> u32 {
    // SAFETY: the game calls it on a resource it holds.
    unsafe { &*this }.references.fetch_add(1, Ordering::AcqRel) + 1
}

/// The object goes with the last reference, and memory taken for it goes back.
unsafe extern "system" fn release(this: This) -> u32 {
    // SAFETY: as `add_reference`.
    let left = unsafe { &*this }.references.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: made by `Box::into_raw` in `made`, and nobody holds it any more.
        drop(unsafe { Box::from_raw(this.cast_mut()) });
    }
    left
}

/// The bytes are always there for the CPU, whatever part is asked for; without a place for
/// the answer the game only asks that they be.
unsafe extern "system" fn bytes_for_the_cpu(this: This, _part: u32, _read: *const c_void, out: *mut u64) -> i32 {
    if !out.is_null() {
        // SAFETY: as `add_reference`; `out` is the game's place for an address.
        unsafe { out.write((*this).address()) };
    }
    SUCCESS
}

unsafe extern "system" fn bytes_given_back(_: This, _part: u32, _written: *const c_void) {}

unsafe extern "system" fn description(this: This, out: *mut [u32; WORD_COUNT]) {
    if !out.is_null() {
        // SAFETY: as `add_reference`; `out` is the game's room for a description.
        unsafe { out.write_unaligned((*this).description.words) };
    }
}

unsafe extern "system" fn address_for_the_gpu(this: This) -> u64 {
    // SAFETY: as `add_reference`.
    unsafe { &*this }.address()
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    let mut table: [*const c_void; SLOT_COUNT] =
        methods_that_end_the_run!(ResourceOfTheDevice; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17);
    table[place::ADD_REFERENCE / 8] = add_reference as *const c_void;
    table[place::RELEASE / 8] = release as *const c_void;
    table[place::BYTES_FOR_THE_CPU / 8] = bytes_for_the_cpu as *const c_void;
    table[place::BYTES_GIVEN_BACK / 8] = bytes_given_back as *const c_void;
    table[place::DESCRIPTION / 8] = description as *const c_void;
    table[place::ADDRESS_FOR_THE_GPU / 8] = address_for_the_gpu as *const c_void;
    table
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::resource_description::tests::described;
    use super::*;
    use std::alloc::{Layout, alloc, dealloc};
    use std::sync::atomic::AtomicU64;

    pub(crate) static BYTES_OUT: AtomicU64 = AtomicU64::new(0);
    /// The attributes of every take of the tests, so that a give-back knows the layout: the
    /// count of bytes stands in the word, which the console's word has no room for.
    unsafe extern "system" fn take(byte_count: usize, _attributes: u64) -> *mut c_void {
        BYTES_OUT.fetch_add(1, Ordering::AcqRel);
        // SAFETY: a layout with bytes; the count is kept in front of them.
        unsafe {
            let memory = alloc(Layout::from_size_align(byte_count + 64, 64).expect("a layout")).cast::<usize>();
            memory.write(byte_count);
            // Not zero, so that the zeroing is seen.
            memory.cast::<u8>().add(64).write_bytes(0xAB, byte_count);
            memory.cast::<u8>().add(64).cast()
        }
    }
    unsafe extern "system" fn give_back(memory: *mut c_void, _attributes: u64) {
        BYTES_OUT.fetch_sub(1, Ordering::AcqRel);
        // SAFETY: as taken above.
        unsafe {
            let start = memory.cast::<u8>().sub(64);
            dealloc(
                start,
                Layout::from_size_align(start.cast::<usize>().read() + 64, 64).expect("a layout"),
            );
        }
    }

    /// The allocator every test of the platform's resources shares.
    pub(crate) fn with_the_allocator_of_the_tests() {
        take_memory_from(AllocatorOfTheGame { take, give_back });
    }

    pub(crate) fn method<F: Copy>(object: usize, byte_offset: usize) -> F {
        // SAFETY: the object starts with its table, and the slot holds a function of the type the test names.
        unsafe {
            (object as *const *const *const c_void)
                .read()
                .add(byte_offset / 8)
                .cast::<F>()
                .read()
        }
    }

    #[test]
    fn a_resource_answers_with_what_the_game_said_and_where_its_bytes_are() {
        let said = described(3, 64, 64, 1, 1, 28, 0, 0);
        let object = ResourceOfTheDevice::made(said, MemoryOfTheObject::OfTheGame(0x7_0000));
        assert_eq!(
            unsafe { said_of(object) },
            SaidOfAResource {
                description: said,
                address: 0x7_0000
            }
        );
        let address: unsafe extern "system" fn(This) -> u64 = method(object.0, 0x58);
        assert_eq!(unsafe { address(object.0 as This) }, 0x7_0000);
        let bytes: unsafe extern "system" fn(This, u32, *const c_void, *mut u64) -> i32 = method(object.0, 0x40);
        let mut for_the_cpu = 0;
        assert_eq!(unsafe { bytes(object.0 as This, 0, std::ptr::null(), &mut for_the_cpu) }, SUCCESS);
        assert_eq!(
            unsafe { bytes(object.0 as This, 0, std::ptr::null(), std::ptr::null_mut()) },
            SUCCESS
        );
        assert_eq!(for_the_cpu, 0x7_0000);
        let description: unsafe extern "system" fn(This, *mut [u32; WORD_COUNT]) = method(object.0, 0x50);
        let mut words = [0; WORD_COUNT];
        unsafe { description(object.0 as This, &mut words) };
        assert_eq!(words, said.words);
        let release: unsafe extern "system" fn(This) -> u32 = method(object.0, 0x10);
        assert_eq!(unsafe { release(object.0 as This) }, 0);
    }

    #[test]
    fn memory_taken_is_zeroed_and_goes_back_with_the_last_reference() {
        with_the_allocator_of_the_tests();
        let taken = MemoryTaken::of(4096, 7).expect("memory");
        let address = taken.address as *const u8;
        assert!(unsafe { std::slice::from_raw_parts(address, 4096) }.iter().all(|byte| *byte == 0));
        let object = ResourceOfTheDevice::made(described(1, 4096, 1, 1, 1, 0, 1, 0), MemoryOfTheObject::Taken(taken));
        assert_eq!(unsafe { said_of(object) }.address, address as u64);
        let add_reference: unsafe extern "system" fn(This) -> u32 = method(object.0, 0x08);
        let release: unsafe extern "system" fn(This) -> u32 = method(object.0, 0x10);
        assert_eq!(unsafe { add_reference(object.0 as This) }, 2);
        assert_eq!(unsafe { release(object.0 as This) }, 1);
        assert_eq!(unsafe { release(object.0 as This) }, 0);
    }
}
