//! The game's device as an object of ours: a method table, and one byte the game reads.
//!
//! The game keeps the device in eleven globals (one for each level of the interface, all the
//! same object) and every caller loads one of them. Read at every place of the image that
//! loads one (one build; nothing watched in the running game), the game calls these methods
//! and no others. Each kind has a file of its own that gives its methods to the table
//! (`standing`); a method no file gives ends the run by name.
//!
//! | Method | What it is | Places |
//! |---|---|---|
//! | +0x0, +0x10 | another interface of the device: its display side (`display_objects.rs`); a reference given back | 1, 2 |
//! | +0x40, +0x48, +0x120, +0x180, +0x248, +0x270 to +0x288 | queues, command memory, fence, lists, frame events (`device_methods.rs`) | 21 |
//! | +0x70, +0x78 | a heap of records; the size of a record | 3, 10 |
//! | +0x88, +0x90, +0x98, +0xa0, +0xa8 | a record of constants, of a read view, a written view, a target view, a depth view | 1 each |
//! | +0xc0 | records copied | 5 |
//! | +0x1e8, +0x230, +0x238 | a sampler's record; a read and a written view of memory at an address | 1, 6, 2 |
//! | +0xc8, +0x360 | what memory a resource would take | 3, 2 |
//! | +0xd0 | the properties of a kind of heap | 3 |
//! | +0xd8, +0x3f8, +0x428 | a resource with memory of its own (two forms); a resource at an address | 1, 1, 5 |
//! | +0x80, +0x138, +0x148, +0x250 | a root signature, a heap of queries, a command signature, a pool of pages | 1, 1, 5, 1 |
//! | +0x1f0, +0x2b0 | a compute pipeline of the console's form; a pipeline from a stream | 1, 1 |
//! | +0x1b8, +0x1c8, +0x218 | a pipeline derived from another; a pipeline from a stored blob (graphics, compute) | 1 each |
//! | +0x188, +0x190, +0x328, +0x3b8, +0x420 | not known what they are; called where the game starts its device | 1 each |
//!
//! The last two rows are answered "not implemented" (`not_offered`), which is what the game
//! got from the host this layer replaces and went on after: it makes its pipelines from
//! streams then. Each such answer is counted by its place.
//!
//! The one thing the game reads from the object without a method is the byte at +0x18, at 11
//! places: where it is 0 the game writes a record of constants, a copy of records or a view of
//! memory at an address itself and calls no method. It is 1 here, so every record is written
//! by a method of ours.
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use super::display_objects::{DISPLAY_SIDE, NAME_OF_THE_DISPLAY_SIDE};
use super::system;

/// The table reaches as far as the last method the game calls, +0x428.
pub const SLOT_COUNT: usize = 0x428 / 8 + 1;

const SUCCESS: i32 = 0;
/// The answer where the game gave no place for the device.
const NOTHING_WRITTEN: i32 = 1;
const INVALID_ARGUMENT: i32 = 0x8007_0057_u32 as i32;
const NOT_IMPLEMENTED: i32 = 0x8000_4001_u32 as i32;
const NO_SUCH_INTERFACE: i32 = 0x8000_4002_u32 as i32;

/// An interface name, as the game hands it to a call: 16 bytes.
pub type InterfaceName = [u8; 16];

/// The names the device answers to: the first interface and its levels 1 to 8 and 11, in the
/// byte order they have in memory.
const NAMES_OF_THE_DEVICE: [InterfaceName; 10] = [
    name(0x189819f1, 0x1db6, 0x4b57, [0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7]),
    name(0x77acce80, 0x638e, 0x4e65, [0x88, 0x95, 0xc1, 0xf2, 0x33, 0x86, 0x86, 0x3e]),
    name(0x30baa41e, 0xb15b, 0x475c, [0xa0, 0xbb, 0x1a, 0xf5, 0xc5, 0xb6, 0x43, 0x28]),
    name(0x81dadc15, 0x2bad, 0x4392, [0x93, 0xc5, 0x10, 0x13, 0x45, 0xc4, 0xaa, 0x98]),
    name(0xe865df17, 0xa9ee, 0x46f9, [0xa4, 0x63, 0x30, 0x98, 0x31, 0x5a, 0xa2, 0xe5]),
    name(0x8b4f173b, 0x2fea, 0x4b80, [0x8f, 0x58, 0x43, 0x07, 0x19, 0x1a, 0xb9, 0x5d]),
    name(0xc70b221b, 0x40e4, 0x4a17, [0x89, 0xaf, 0x02, 0x5a, 0x07, 0x27, 0xa6, 0xdc]),
    name(0x5c014b53, 0x68a1, 0x4b9b, [0x8b, 0xd1, 0xdd, 0x60, 0x46, 0xb9, 0x35, 0x8b]),
    name(0x728f1fa2, 0xea11, 0x4a9f, [0x9b, 0x52, 0x9b, 0x42, 0xa4, 0x84, 0xd5, 0xc9]),
    name(0x5405c344, 0xd457, 0x444e, [0xb4, 0xdd, 0x23, 0x66, 0xe4, 0x5a, 0xee, 0x39]),
];

/// An interface name from the four parts it is written in.
pub const fn name(first: u32, second: u16, third: u16, rest: [u8; 8]) -> InterfaceName {
    let (first, second, third) = (first.to_le_bytes(), second.to_le_bytes(), third.to_le_bytes());
    [
        first[0], first[1], first[2], first[3], second[0], second[1], third[0], third[1], rest[0], rest[1], rest[2], rest[3], rest[4],
        rest[5], rest[6], rest[7],
    ]
}

pub mod place {
    pub const ANOTHER_INTERFACE: usize = 0x00;
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    /// Answered "not implemented": see the head of this file.
    pub const NOT_OFFERED: [usize; 8] = [0x188, 0x190, 0x1b8, 0x1c8, 0x218, 0x328, 0x3b8, 0x420];
}

/// The device. It lives as long as the process, and the game is given no second one.
#[repr(C)]
pub struct DeviceObject {
    methods: &'static [*const c_void; SLOT_COUNT],
    /// Two words the game does not read.
    not_read: [u64; 2],
    /// The byte at +0x18: not 0, so the game calls a method for every record.
    records_are_written_by_methods: u8,
}

const _: () = assert!(std::mem::offset_of!(DeviceObject, records_are_written_by_methods) == 0x18);

// The table holds functions only, and nothing of the object changes.
unsafe impl Sync for DeviceObject {}
unsafe impl Send for DeviceObject {}

static STANDING: OnceLock<&'static DeviceObject> = OnceLock::new();
static NOT_OFFERED_COUNTS: [AtomicU64; place::NOT_OFFERED.len()] = [const { AtomicU64::new(0) }; place::NOT_OFFERED.len()];

#[derive(Debug, PartialEq, Eq)]
pub enum NotStanding {
    /// A method was given for a place the table does not have, or that is not a slot.
    NoSuchPlace(usize),
    /// Two files gave a method for one place.
    GivenTwice(usize),
    AlreadyStanding,
}

impl DeviceObject {
    /// The device with `methods_of_the_kinds` in its table, each at its place in bytes; the
    /// device's own methods are added here.
    pub fn standing(methods_of_the_kinds: &[(usize, *const c_void)]) -> Result<&'static Self, NotStanding> {
        let device: &'static Self = Box::leak(Box::new(Self {
            methods: Box::leak(Box::new(table_with(methods_of_the_kinds)?)),
            not_read: [0; 2],
            records_are_written_by_methods: 1,
        }));
        STANDING.set(device).map_err(|_| NotStanding::AlreadyStanding)?;
        Ok(device)
    }

    pub fn address(&'static self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

/// The table: every slot ends the run by name unless a method was given for it.
pub(super) fn table_with(methods_of_the_kinds: &[(usize, *const c_void)]) -> Result<[*const c_void; SLOT_COUNT], NotStanding> {
    let mut table = unknown_methods();
    let mut given = [false; SLOT_COUNT];
    let own = [
        (place::ANOTHER_INTERFACE, another_interface as *const c_void),
        (place::ADD_REFERENCE, reference as *const c_void),
        (place::RELEASE, reference as *const c_void),
    ];
    let not_offered = not_offered_methods();
    for (place, method) in own.iter().chain(&not_offered).chain(methods_of_the_kinds).copied() {
        let slot = place / 8;
        if place % 8 != 0 || slot >= SLOT_COUNT {
            return Err(NotStanding::NoSuchPlace(place));
        }
        if std::mem::replace(&mut given[slot], true) {
            return Err(NotStanding::GivenTwice(place));
        }
        table[slot] = method;
    }
    Ok(table)
}

/// How often the game got "not implemented", by place.
pub fn not_offered_counts() -> [(usize, u64); place::NOT_OFFERED.len()] {
    std::array::from_fn(|index| (place::NOT_OFFERED[index], NOT_OFFERED_COUNTS[index].load(Ordering::Relaxed)))
}

/// What the import that creates the device answers: the one device, where `out` says, for
/// a name the device has. The parameters size things of the console's that are not here.
///
/// # Safety
/// The game's call: `interface_name` is readable or null and `out` writable or null. The
/// device stands (`DeviceObject::standing`).
pub unsafe extern "system" fn create(
    _adapter: *const c_void,
    parameters: *const u32,
    interface_name: *const InterfaceName,
    out: *mut *mut c_void,
) -> i32 {
    let device = STANDING.get().expect("the device stands before the game creates it");
    // SAFETY: readable or null.
    let (false, Some(asked)) = (parameters.is_null(), unsafe { interface_name.as_ref() }) else {
        return INVALID_ARGUMENT;
    };
    if !NAMES_OF_THE_DEVICE.contains(asked) {
        return NO_SUCH_INTERFACE;
    }
    if out.is_null() {
        return NOTHING_WRITTEN;
    }
    // SAFETY: writable.
    unsafe { out.write(device.address() as *mut c_void) };
    SUCCESS
}

/// # Safety
/// `interface_name` is readable or null and `out` writable or null.
unsafe fn answer(device: &'static DeviceObject, interface_name: *const InterfaceName, out: *mut usize) -> i32 {
    // SAFETY: readable or null.
    let asked = unsafe { interface_name.as_ref() };
    let (Some(asked), false) = (asked, out.is_null()) else {
        system::unknown_argument("device", "interface name or place for the answer", 0)
    };
    let answer = if NAMES_OF_THE_DEVICE.contains(asked) {
        device.address()
    } else if *asked == NAME_OF_THE_DISPLAY_SIDE {
        std::ptr::from_ref(&DISPLAY_SIDE) as usize
    } else {
        // SAFETY: writable.
        unsafe { out.write(0) };
        return NO_SUCH_INTERFACE;
    };
    // SAFETY: writable.
    unsafe { out.write(answer) };
    SUCCESS
}

/// Ends the run: the game asked the device for something it cannot go on without, and the
/// layer cannot give it. `why` names what and the reason.
pub fn end_the_run(why: &str) -> ! {
    system::say(why);
    std::process::abort()
}

type This = *const DeviceObject;

/// The game asks the device for its display side, once; a level of the device is answered
/// too, and for any other interface the game is told there is none.
unsafe extern "system" fn another_interface(this: This, interface_name: *const InterfaceName, out: *mut usize) -> i32 {
    // SAFETY: the game calls it on the device, which is never freed.
    unsafe { answer(&*this, interface_name, out) }
}

/// A reference more or less: the device never goes.
unsafe extern "system" fn reference(_: This) -> u32 {
    1
}

unsafe extern "system" fn not_offered<const INDEX: usize>(_: This) -> i32 {
    if NOT_OFFERED_COUNTS[INDEX].fetch_add(1, Ordering::Relaxed) == 0 {
        system::say(&format!(
            "the game called method {:#x} of the device, which answers \"not implemented\"",
            place::NOT_OFFERED[INDEX]
        ));
    }
    NOT_IMPLEMENTED
}

fn not_offered_methods() -> [(usize, *const c_void); place::NOT_OFFERED.len()] {
    macro_rules! methods {
        ($($index:literal)*) => { [$((place::NOT_OFFERED[$index], not_offered::<$index> as *const c_void)),*] };
    }
    methods!(0 1 2 3 4 5 6 7)
}

unsafe extern "system" fn unknown<const SLOT: usize>(_: This) {
    system::unknown_method("device", SLOT * size_of::<*const c_void>())
}

fn unknown_methods() -> [*const c_void; SLOT_COUNT] {
    macro_rules! tens {
        ($($ten:literal)*) => { [$(
            unknown::<{ $ten * 10 }> as *const c_void, unknown::<{ $ten * 10 + 1 }> as *const c_void,
            unknown::<{ $ten * 10 + 2 }> as *const c_void, unknown::<{ $ten * 10 + 3 }> as *const c_void,
            unknown::<{ $ten * 10 + 4 }> as *const c_void, unknown::<{ $ten * 10 + 5 }> as *const c_void,
            unknown::<{ $ten * 10 + 6 }> as *const c_void, unknown::<{ $ten * 10 + 7 }> as *const c_void,
            unknown::<{ $ten * 10 + 8 }> as *const c_void, unknown::<{ $ten * 10 + 9 }> as *const c_void
        ),*] };
    }
    let all: [*const c_void; 140] = tens!(0 1 2 3 4 5 6 7 8 9 10 11 12 13);
    std::array::from_fn(|slot| all[slot])
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn of_a_kind(_: This) -> i32 {
        7
    }

    fn method<F: Copy>(table: &[*const c_void; SLOT_COUNT], place: usize) -> F {
        // SAFETY: a slot of the table holds a function of the type the test names.
        unsafe { std::ptr::from_ref(&table[place / 8]).cast::<F>().read() }
    }

    #[test]
    fn a_method_of_a_kind_stands_at_its_place_and_no_place_takes_two() {
        let given = [(0x70, of_a_kind as *const c_void)];
        let table = table_with(&given).expect("a table");
        let made: unsafe extern "system" fn(This) -> i32 = method(&table, 0x70);
        assert_eq!(unsafe { made(std::ptr::null()) }, 7);
        assert_eq!(table_with(&[given[0], given[0]]).err(), Some(NotStanding::GivenTwice(0x70)));
        assert_eq!(table_with(&[(0x10, given[0].1)]).err(), Some(NotStanding::GivenTwice(0x10)));
        assert_eq!(table_with(&[(0x430, given[0].1)]).err(), Some(NotStanding::NoSuchPlace(0x430)));
        assert_eq!(table_with(&[(0x74, given[0].1)]).err(), Some(NotStanding::NoSuchPlace(0x74)));
    }

    #[test]
    fn the_methods_nobody_knows_answer_not_implemented_and_are_counted() {
        let table = table_with(&[]).expect("a table");
        let before = not_offered_counts();
        for place in place::NOT_OFFERED {
            let asked: unsafe extern "system" fn(This) -> i32 = method(&table, place);
            assert_eq!(unsafe { asked(std::ptr::null()) }, NOT_IMPLEMENTED);
        }
        let after = not_offered_counts();
        assert!(
            before
                .iter()
                .zip(&after)
                .all(|(before, after)| after.0 == before.0 && after.1 == before.1 + 1)
        );
    }

    #[test]
    fn the_device_answers_to_its_own_names_and_to_no_other() {
        let device: &'static DeviceObject = Box::leak(Box::new(DeviceObject {
            methods: Box::leak(Box::new(table_with(&[]).expect("a table"))),
            not_read: [0; 2],
            records_are_written_by_methods: 1,
        }));
        let another: unsafe extern "system" fn(This, *const InterfaceName, *mut usize) -> i32 = method(device.methods, 0x0);
        let mut out = 0usize;
        for name in &NAMES_OF_THE_DEVICE {
            assert_eq!(unsafe { another(device, name, &mut out) }, SUCCESS);
            assert_eq!(out, device.address());
        }
        let of_another_object = name(0x696442be, 0xa72e, 0x4059, [0xbc, 0x79, 0x5b, 0x5c, 0x98, 0x04, 0x0f, 0xad]);
        assert_eq!(unsafe { another(device, &of_another_object, &mut out) }, NO_SUCH_INTERFACE);
        assert_eq!(out, 0);
        assert_eq!(unsafe { another(device, &NAME_OF_THE_DISPLAY_SIDE, &mut out) }, SUCCESS);
        assert_eq!(out, std::ptr::from_ref(&DISPLAY_SIDE) as usize);
        // The import that creates the device answers to the device's names alone.
        let mut made = std::ptr::null_mut();
        let parameters = [0x0002_0004u32];
        if STANDING.set(device).is_ok() {
            assert_eq!(
                unsafe { create(std::ptr::null(), parameters.as_ptr(), &NAMES_OF_THE_DEVICE[9], &mut made) },
                SUCCESS
            );
            assert_eq!(made as usize, device.address());
        }
        assert_eq!(
            unsafe { create(std::ptr::null(), parameters.as_ptr(), &NAME_OF_THE_DISPLAY_SIDE, &mut made) },
            NO_SUCH_INTERFACE
        );
        assert_eq!(
            unsafe { create(std::ptr::null(), std::ptr::null(), &NAMES_OF_THE_DEVICE[0], &mut made) },
            INVALID_ARGUMENT
        );
        assert_eq!(
            unsafe { create(std::ptr::null(), parameters.as_ptr(), &NAMES_OF_THE_DEVICE[0], std::ptr::null_mut()) },
            NOTHING_WRITTEN
        );
        // The byte the game reads, where it reads it.
        assert_eq!(unsafe { (device.address() as *const u8).add(0x18).read() }, 1);
    }
}
