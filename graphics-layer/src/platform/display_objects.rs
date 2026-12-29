//! The display as the game asks for it, once, where it starts: the device is asked for its
//! display side (+0x0 with that interface's name), that for its adapter (+0x38), the adapter
//! for its first output (+0x38), and the output twice for its list of modes (+0xa8: first
//! how many, then the modes). Each is then released (+0x10). One place of the image; the
//! three objects stand for the whole run and hold nothing.
//!
//! The list has the one mode the console shows this game in. The game looks in it for a
//! mode of 120 pictures a second before it allows itself such an interval; it finds none.
use std::ffi::c_void;

use super::device_object::{InterfaceName, name};
use super::unknown_methods::{NamedObject, methods_that_end_the_run};

const SLOT_COUNT: usize = 22;
const SUCCESS: i32 = 0;
const INVALID_ARGUMENT: i32 = 0x8007_0057_u32 as i32;
const NO_SUCH_ONE: i32 = 0x887A_0002_u32 as i32;
const MORE_THAN_THERE_IS_ROOM_FOR: i32 = 0x887A_0003_u32 as i32;

/// The name the device's display side is asked by.
pub const NAME_OF_THE_DISPLAY_SIDE: InterfaceName = name(0x54ec77fa, 0x1377, 0x44e6, [0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c]);

mod place {
    pub const ADD_REFERENCE: usize = 0x08;
    pub const RELEASE: usize = 0x10;
    /// Of the display side: its adapter. Of the adapter: an output by its number.
    pub const NEXT: usize = 0x38;
    pub const MODES: usize = 0xa8;
}

/// A mode as the console lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Mode {
    width: u32,
    height: u32,
    pictures_a_second: [u32; 2],
    format: u32,
    line_order: u32,
    scaling: u32,
    flags: u32,
}

const LINE_AFTER_LINE: u32 = 1;
const THE_MODE: Mode = Mode {
    width: 3840,
    height: 2160,
    pictures_a_second: [60, 1],
    format: 0,
    line_order: LINE_AFTER_LINE,
    scaling: 0,
    flags: 0,
};

#[repr(C)]
pub struct DisplayObject {
    methods: &'static [*const c_void; SLOT_COUNT],
}

// The table holds functions only.
unsafe impl Sync for DisplayObject {}

struct DisplaySide;
struct Adapter;
struct Output;

impl NamedObject for DisplaySide {
    const NAME: &'static str = "display side of the device";
}
impl NamedObject for Adapter {
    const NAME: &'static str = "display adapter";
}
impl NamedObject for Output {
    const NAME: &'static str = "display output";
}

struct Methods([*const c_void; SLOT_COUNT]);
unsafe impl Sync for Methods {}

static METHODS_OF_THE_DISPLAY_SIDE: Methods = Methods(with_references(
    methods_that_end_the_run!(DisplaySide; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21),
    place::NEXT,
    adapter as *const c_void,
));
static METHODS_OF_THE_ADAPTER: Methods = Methods(with_references(
    methods_that_end_the_run!(Adapter; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21),
    place::NEXT,
    output as *const c_void,
));
static METHODS_OF_THE_OUTPUT: Methods = Methods(with_references(
    methods_that_end_the_run!(Output; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21),
    place::MODES,
    modes as *const c_void,
));

pub static DISPLAY_SIDE: DisplayObject = DisplayObject {
    methods: &METHODS_OF_THE_DISPLAY_SIDE.0,
};
static ADAPTER: DisplayObject = DisplayObject {
    methods: &METHODS_OF_THE_ADAPTER.0,
};
static OUTPUT: DisplayObject = DisplayObject {
    methods: &METHODS_OF_THE_OUTPUT.0,
};

const fn with_references(
    mut table: [*const c_void; SLOT_COUNT],
    place_of_its_own: usize,
    its_own: *const c_void,
) -> [*const c_void; SLOT_COUNT] {
    table[place::ADD_REFERENCE / 8] = reference as *const c_void;
    table[place::RELEASE / 8] = reference as *const c_void;
    table[place_of_its_own / 8] = its_own;
    table
}

type This = *const DisplayObject;

/// A reference more or less: the three never go.
unsafe extern "system" fn reference(_: This) -> u32 {
    1
}

unsafe extern "system" fn adapter(_: This, out: *mut usize) -> i32 {
    // SAFETY: the game's call.
    unsafe { answer(&ADAPTER, out) }
}

/// The adapter has one output.
unsafe extern "system" fn output(_: This, number: u32, out: *mut usize) -> i32 {
    if number != 0 {
        return NO_SUCH_ONE;
    }
    // SAFETY: the game's call.
    unsafe { answer(&OUTPUT, out) }
}

/// # Safety
/// `out` is writable or null.
unsafe fn answer(object: &'static DisplayObject, out: *mut usize) -> i32 {
    if out.is_null() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: writable.
    unsafe { out.write(std::ptr::from_ref(object) as usize) };
    SUCCESS
}

/// Without room the count alone is answered.
unsafe extern "system" fn modes(_: This, _format: u32, _flags: u32, count: *mut u32, room: *mut Mode) -> i32 {
    // SAFETY: the game's call: its count, or null.
    let Some(count) = (unsafe { count.as_mut() }) else {
        return INVALID_ARGUMENT;
    };
    if !room.is_null() {
        if *count < 1 {
            return MORE_THAN_THERE_IS_ROOM_FOR;
        }
        // SAFETY: room for as many modes as the count said, at least one.
        unsafe { room.write_unaligned(THE_MODE) };
    }
    *count = 1;
    SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method<F: Copy>(object: usize, byte_offset: usize) -> F {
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
    fn the_game_walks_from_the_display_side_to_the_one_mode_of_the_one_output() {
        let display_side = std::ptr::from_ref(&DISPLAY_SIDE) as usize;
        let adapter_of: unsafe extern "system" fn(usize, *mut usize) -> i32 = method(display_side, 0x38);
        let mut adapter = 0usize;
        assert_eq!(unsafe { adapter_of(display_side, &mut adapter) }, SUCCESS);
        let output_of: unsafe extern "system" fn(usize, u32, *mut usize) -> i32 = method(adapter, 0x38);
        let mut output = 0usize;
        assert_eq!(unsafe { output_of(adapter, 1, &mut output) }, NO_SUCH_ONE);
        assert_eq!(unsafe { output_of(adapter, 0, &mut output) }, SUCCESS);
        let modes_of: unsafe extern "system" fn(usize, u32, u32, *mut u32, *mut Mode) -> i32 = method(output, 0xa8);
        let mut count = 0u32;
        assert_eq!(unsafe { modes_of(output, 0, 0, &mut count, std::ptr::null_mut()) }, SUCCESS);
        assert_eq!(count, 1);
        let mut mode = Mode {
            width: 0,
            height: 0,
            pictures_a_second: [0; 2],
            format: 0,
            line_order: 0,
            scaling: 0,
            flags: 0,
        };
        assert_eq!(unsafe { modes_of(output, 0, 0, &mut count, &mut mode) }, SUCCESS);
        assert_eq!((mode.width, mode.height, mode.pictures_a_second), (3840, 2160, [60, 1]));
        count = 0;
        assert_eq!(
            unsafe { modes_of(output, 0, 0, &mut count, &mut mode) },
            MORE_THAN_THERE_IS_ROOM_FOR
        );
        let release: unsafe extern "system" fn(usize) -> u32 = method(output, 0x10);
        assert_eq!(unsafe { release(output) }, 1);
    }
}
