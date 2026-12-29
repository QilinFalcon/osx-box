//! A fence of the game's as an object of ours: a value that a queue moves once its work has
//! run, and the events that wait for it. The game also reads the value from memory, at the
//! address the fence names.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use super::system::{self, Event};
use crate::submission::owed::Fence;

const SLOT_COUNT: usize = 24;
const SUCCESS: i32 = 0;

mod place {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    pub const VALUE: usize = 0x40;
    pub const SET_EVENT_AT: usize = 0x48;
    pub const SIGNAL: usize = 0x50;
    pub const FLAGS: usize = 0x58;
    pub const ADDRESS: usize = 0x60;
}

struct Waiting {
    value: u64,
    event: Event,
}

/// It lives as long as the process: a value may be due to it after the game let it go.
#[repr(C)]
pub struct FenceObject {
    methods: &'static [*const c_void; SLOT_COUNT],
    value: AtomicU64,
    flags: u32,
    waiting: Mutex<Vec<Waiting>>,
    moved: Condvar,
}

// The table holds functions only.
unsafe impl Sync for FenceObject {}
unsafe impl Send for FenceObject {}

struct Methods([*const c_void; SLOT_COUNT]);
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods(method_table());

impl FenceObject {
    pub fn standing(value: u64, flags: u32) -> &'static Self {
        Box::leak(Box::new(Self {
            methods: &METHODS.0,
            value: AtomicU64::new(value),
            flags,
            waiting: Mutex::default(),
            moved: Condvar::new(),
        }))
    }

    /// # Safety
    /// `fence` is the address of an object `standing` made: the game names no other as a fence.
    pub unsafe fn of(fence: Fence) -> &'static Self {
        unsafe { &*(fence.0 as *const Self) }
    }

    pub fn for_the_game(&'static self) -> Fence {
        Fence(std::ptr::from_ref(self) as u64)
    }

    pub fn value(&self) -> u64 {
        self.value.load(Ordering::Acquire)
    }

    pub fn signal(&self, value: u64) {
        let mut waiting = self.waiting();
        self.value.store(value, Ordering::Release);
        waiting.retain(|waiting| {
            let reached = waiting.value <= value;
            if reached {
                waiting.event.set();
            }
            !reached
        });
        self.moved.notify_all();
    }

    fn set_event_at(&self, value: u64, event: Event) {
        let mut waiting = self.waiting();
        if self.value() >= value {
            event.set();
        } else {
            waiting.push(Waiting { value, event });
        }
    }

    fn wait_for(&self, value: u64) {
        let waiting = self.waiting();
        drop(self.moved.wait_while(waiting, |_| self.value() < value));
    }

    fn waiting(&self) -> MutexGuard<'_, Vec<Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

type This = *const FenceObject;

unsafe extern "system" fn add_reference(_: This) -> u32 {
    1
}

unsafe extern "system" fn value(this: This) -> u64 {
    unsafe { &*this }.value()
}

/// Without an event the game waits in the call.
unsafe extern "system" fn set_event_at(this: This, value: u64, event: usize) -> i32 {
    let fence = unsafe { &*this };
    if event == 0 {
        fence.wait_for(value);
    } else {
        fence.set_event_at(value, Event(event));
    }
    SUCCESS
}

unsafe extern "system" fn signal(this: This, value: u64) -> i32 {
    unsafe { &*this }.signal(value);
    SUCCESS
}

unsafe extern "system" fn flags(this: This) -> u32 {
    unsafe { &*this }.flags
}

unsafe extern "system" fn address(this: This) -> u64 {
    unsafe { &(*this).value }.as_ptr() as u64
}

unsafe extern "system" fn unknown<const SLOT: usize>(_: This) {
    system::unknown_method("fence", SLOT * size_of::<*const c_void>())
}

const fn method_table() -> [*const c_void; SLOT_COUNT] {
    macro_rules! unknown_methods {
        ($($slot:literal)*) => { [$(unknown::<$slot> as *const c_void),*] };
    }
    let mut table: [*const c_void; SLOT_COUNT] = unknown_methods!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23);
    table[place::ADD_REFERENCE / 8] = add_reference as *const c_void;
    table[place::RELEASE / 8] = add_reference as *const c_void;
    table[place::VALUE / 8] = value as *const c_void;
    table[place::SET_EVENT_AT / 8] = set_event_at as *const c_void;
    table[place::SIGNAL / 8] = signal as *const c_void;
    table[place::FLAGS / 8] = flags as *const c_void;
    table[place::ADDRESS / 8] = address as *const c_void;
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method<F: Copy>(fence: &'static FenceObject, byte_offset: usize) -> F {
        unsafe { std::ptr::from_ref(&fence.methods[byte_offset / 8]).cast::<F>().read() }
    }

    /// Where events are only noted: on Windows they are the system's.
    #[cfg(not(windows))]
    #[test]
    fn events_are_set_once_when_their_value_is_reached() {
        let fence = FenceObject::standing(3, 0);
        let set_event_at: unsafe extern "system" fn(This, u64, usize) -> i32 = method(fence, 0x48);
        let own_events = || {
            let events = system::EVENTS_SET.lock().expect("not poisoned");
            events
                .iter()
                .copied()
                .filter(|event| (0xE0..0xE8).contains(event))
                .collect::<Vec<_>>()
        };
        unsafe {
            set_event_at(fence, 3, 0xE0);
            set_event_at(fence, 5, 0xE1);
            set_event_at(fence, 4, 0xE2);
        }
        assert_eq!(own_events(), [0xE0]);
        fence.signal(4);
        assert_eq!(own_events(), [0xE0, 0xE2]);
        fence.signal(9);
        assert_eq!(own_events(), [0xE0, 0xE2, 0xE1]);
    }

    #[test]
    fn the_value_stands_at_the_address_the_fence_names() {
        let fence = FenceObject::standing(1, 0);
        let address: unsafe extern "system" fn(This) -> u64 = method(fence, 0x60);
        fence.signal(8);
        assert_eq!(unsafe { (address(fence) as *const u64).read() }, 8);
        assert_eq!(unsafe { FenceObject::of(fence.for_the_game()) }.value(), 8);
    }

    #[test]
    fn a_wait_without_an_event_ends_when_the_value_is_reached() {
        let fence = FenceObject::standing(0, 0);
        std::thread::scope(|scope| {
            let waits = scope.spawn(|| {
                let wait: unsafe extern "system" fn(This, u64, usize) -> i32 = method(fence, 0x48);
                unsafe { wait(fence, 2, 0) };
                fence.value()
            });
            fence.signal(1);
            fence.signal(2);
            assert_eq!(waits.join().expect("no panic"), 2);
        });
    }
}
