//! The memory a list's commands are recorded into on the console, as an object of ours. The
//! game makes one beside its lists and hands it to the calls that make or begin a list; a list
//! of the layer's records into memory of its own, so the object holds nothing.
//!
//! Read in the image, at every place that makes one and at every place that reads what those
//! keep (one build; not watched in the running game). The game calls three methods:
//!
//! - +0x10, to let go of one: right after the lists of a context are made with it, and at
//!   the end of the run.
//! - +0x40, to begin its memory anew, on the ones start-up keeps for the threads that record
//!   (two holders, an entry of 0x30 bytes for each). The answer goes to the game's check of
//!   a status.
//! - +0x48, on the same ones, when a thread takes one: a function of the game's and the
//!   thread's context. By its code the function gives memory of that context (a size, a
//!   power of two to align to); the console calls it when the object needs memory. This
//!   object never needs any, so the function is never called and nothing is kept of it.
//!
//! Any other call ends the run by its slot.
use std::ffi::c_void;

use super::system;

const SLOT_COUNT: usize = 24;

mod place {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    pub const BEGIN_ANEW: usize = 0x40;
    pub const MEMORY_GIVER: usize = 0x48;
}

/// It lives as long as the process: the game's lists keep its address.
#[repr(C)]
pub struct CommandMemoryObject {
    methods: &'static [*const c_void; SLOT_COUNT],
}

// The table holds functions only.
unsafe impl Sync for CommandMemoryObject {}

struct Methods([*const c_void; SLOT_COUNT]);
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

impl CommandMemoryObject {
    pub fn standing() -> &'static Self {
        Box::leak(Box::new(Self { methods: &METHODS.0 }))
    }

    pub fn for_the_game(&'static self) -> *const c_void {
        std::ptr::from_ref(self).cast()
    }
}

type This = *const CommandMemoryObject;

/// The count the console would give is not kept: the object stays.
unsafe extern "system" fn reference(_: This) -> u32 {
    1
}

/// Nothing was recorded into it: there is nothing to begin anew.
unsafe extern "system" fn begin_anew(_: This) -> i32 {
    0
}

unsafe extern "system" fn memory_giver(_: This, _giver: *const c_void, _context: *const c_void) {}

unsafe extern "system" fn unknown<const SLOT: usize>(_: This) {
    system::unknown_method("command memory", SLOT * size_of::<*const c_void>())
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    let mut table = [std::ptr::null(); SLOT_COUNT];
    macro_rules! unknown_methods {
        ($($slot:literal)*) => { $(table[$slot] = unknown::<$slot> as *const c_void;)* };
    }
    unknown_methods!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23);
    table[place::ADD_REFERENCE / 8] = reference as *const c_void;
    table[place::RELEASE / 8] = reference as *const c_void;
    table[place::BEGIN_ANEW / 8] = begin_anew as *const c_void;
    table[place::MEMORY_GIVER / 8] = memory_giver as *const c_void;
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_may_hold_it_and_let_it_go_and_it_stays() {
        let memory = CommandMemoryObject::standing();
        type Reference = unsafe extern "system" fn(This) -> u32;
        for place in [place::ADD_REFERENCE, place::RELEASE] {
            // SAFETY: the slot holds a function of this type.
            let method: Reference = unsafe { std::mem::transmute(memory.methods[place / 8]) };
            assert_eq!(unsafe { method(memory) }, 1);
        }
        // SAFETY: the slots hold functions of these types.
        unsafe {
            let begin_anew: unsafe extern "system" fn(This) -> i32 = std::mem::transmute(memory.methods[place::BEGIN_ANEW / 8]);
            assert_eq!(begin_anew(memory), 0, "the game checks the status");
            type MemoryGiver = unsafe extern "system" fn(This, *const c_void, *const c_void);
            let memory_giver: MemoryGiver = std::mem::transmute(memory.methods[place::MEMORY_GIVER / 8]);
            memory_giver(memory, std::ptr::null(), std::ptr::null());
        }
        assert!(memory.methods.iter().all(|method| !method.is_null()));
    }
}
