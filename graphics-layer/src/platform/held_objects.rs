//! The objects the game has the device make and then only holds and hands back: a root
//! signature (+0x80, one place of the image), a heap of queries (+0x138, one) and a command
//! signature (+0x148, five). Nothing of the layer asks one of them anything: what a draw
//! binds, counts and reads from a record the layer reads from the game's own descriptions,
//! and the translation of the programs is handed the game's description of a pipeline, not
//! the object. So each is an object that counts its references and holds nothing; any other
//! method ends the run by name.
//!
//! The pool of pages the game tells the device of (+0x250, one place) is not an object: the
//! game gets a number for it. The pool's address and size come again with every call that
//! shows pages (`page_mappings.rs`), so nothing is kept.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use super::device_object::{InterfaceName, end_the_run};
use super::unknown_methods::{NamedObject, methods_that_end_the_run};

const SLOT_COUNT: usize = 3;
const SUCCESS: i32 = 0;

pub mod place {
    pub const ROOT_SIGNATURE: usize = 0x80;
    pub const HEAP_OF_QUERIES: usize = 0x138;
    pub const COMMAND_SIGNATURE: usize = 0x148;
    pub const POOL_OF_PAGES: usize = 0x250;
}

mod place_in_an_object {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
}

#[repr(C)]
struct HeldObject {
    methods: &'static [*const c_void; SLOT_COUNT],
    references: AtomicU32,
}

impl NamedObject for HeldObject {
    const NAME: &'static str = "root signature, heap of queries or command signature";
}

struct Methods([*const c_void; SLOT_COUNT]);
// The table holds functions only.
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

type This = *const HeldObject;

unsafe extern "system" fn add_reference(this: This) -> u32 {
    // SAFETY: the game calls it on an object it holds.
    unsafe { &*this }.references.fetch_add(1, Ordering::AcqRel) + 1
}

unsafe extern "system" fn release(this: This) -> u32 {
    // SAFETY: as `add_reference`.
    let left = unsafe { &*this }.references.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: made by `Box::into_raw` in `made`, and nobody holds it any more.
        drop(unsafe { Box::from_raw(this.cast_mut()) });
    }
    left
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    let mut table: [*const c_void; SLOT_COUNT] = methods_that_end_the_run!(HeldObject; 0 1 2);
    table[place_in_an_object::ADD_REFERENCE / 8] = add_reference as *const c_void;
    table[place_in_an_object::RELEASE / 8] = release as *const c_void;
    table
}

/// # Safety
/// `out` is the game's place for the object, or null.
unsafe fn made(what: &str, out: *mut usize) -> i32 {
    if out.is_null() {
        end_the_run(&format!("the game asked the device for a {what} without a place for the answer"));
    }
    let object = Box::new(HeldObject {
        methods: &METHODS.0,
        references: AtomicU32::new(1),
    });
    // SAFETY: as the caller says.
    unsafe { out.write(Box::into_raw(object) as usize) };
    SUCCESS
}

/// +0x80: from the bytes of a root signature.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn root_signature(
    _device: *const c_void,
    _nodes: u32,
    _bytes: *const u8,
    _byte_count: usize,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    // SAFETY: the game's call.
    unsafe { made("root signature", out) }
}

/// +0x138.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn heap_of_queries(
    _device: *const c_void,
    _description: *const c_void,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    // SAFETY: the game's call.
    unsafe { made("heap of queries", out) }
}

/// +0x148.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn command_signature(
    _device: *const c_void,
    _description: *const c_void,
    _root_signature: *const c_void,
    _interface_name: *const InterfaceName,
    out: *mut usize,
) -> i32 {
    // SAFETY: the game's call.
    unsafe { made("command signature", out) }
}

static POOLS_TOLD: AtomicUsize = AtomicUsize::new(0);

/// +0x250: the game's number for the pool, never 0.
///
/// # Safety
/// The game's call.
unsafe extern "system" fn pool_of_pages(_device: *const c_void, _address: u64, _page_count: u32, out: *mut usize) -> i32 {
    if out.is_null() {
        end_the_run("the game told the device of a pool of pages without a place for its number");
    }
    // SAFETY: the game's place for the number.
    unsafe { out.write(POOLS_TOLD.fetch_add(1, Ordering::Relaxed) + 1) };
    SUCCESS
}

pub fn methods_of_the_device() -> [(usize, *const c_void); 4] {
    [
        (place::ROOT_SIGNATURE, root_signature as *const c_void),
        (place::HEAP_OF_QUERIES, heap_of_queries as *const c_void),
        (place::COMMAND_SIGNATURE, command_signature as *const c_void),
        (place::POOL_OF_PAGES, pool_of_pages as *const c_void),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_object_counts_its_references_and_a_pool_gets_a_number() {
        let mut object = 0usize;
        assert_eq!(
            unsafe { heap_of_queries(std::ptr::null(), std::ptr::null(), std::ptr::null(), &mut object) },
            SUCCESS
        );
        let methods = unsafe { (object as *const *const unsafe extern "system" fn(This) -> u32).read() };
        let (add_reference, release) = unsafe { (methods.add(1).read(), methods.add(2).read()) };
        assert_eq!(unsafe { add_reference(object as This) }, 2);
        assert_eq!(unsafe { release(object as This) }, 1);
        assert_eq!(unsafe { release(object as This) }, 0);
        let mut number = 0usize;
        assert_eq!(unsafe { pool_of_pages(std::ptr::null(), 0x1_0000, 4, &mut number) }, SUCCESS);
        assert_ne!(number, 0);
    }
}
