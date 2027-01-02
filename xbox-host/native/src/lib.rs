//! The macOS half of the host. Wine calls an entry by its number with the address of its
//! words; both halves read the words from this one definition.
#[cfg(target_os = "macos")]
mod building;
#[cfg(target_os = "macos")]
mod controllers;
pub mod conversion;
#[cfg(target_os = "macos")]
mod converters;
#[cfg(target_os = "macos")]
mod headroom;
#[cfg(target_os = "macos")]
mod icon;
#[cfg(target_os = "macos")]
mod keep_time;
#[cfg(target_os = "macos")]
mod mouse;
#[cfg(target_os = "macos")]
mod name;
#[cfg(target_os = "macos")]
mod pages;
#[cfg(target_os = "macos")]
mod unpacking;
#[cfg(target_os = "macos")]
pub mod with_the_converter;

use std::ffi::c_void;

// `conversion.m`.
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn converted_for(words: *mut c_void) -> i32;
}

/// The numbers of the entries, in the order of the table below.
#[repr(u32)]
#[derive(Clone, Copy, Debug)]
pub enum Entry {
    ShowPages = 0,
    ShowNothing = 1,
    ReadControllers = 2,
    ConvertProgram = 3,
    TakeAnswer = 4,
    ConvertedFor = 5,
    CountUsed = 6,
    /// The calling thread makes the sound. No words.
    KeepTime = 7,
    HoldPointer = 8,
    TakeMovement = 9,
    ReadMemory = 10,
    /// The process has the game's name in the Dock, and the picture `HOST_ICON` names. No words.
    ShowIcon = 11,
    ShowBuilding = 12,
    /// Before the first window: the Dock takes the name as it takes the process. No words.
    GiveName = 13,
    ReadHeadroom = 14,
    UnpackLzBitmap = 15,
}

/// `packed` is unpacked by Apple's LZBITMAP into `out`, all of it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct UnpackLzBitmap {
    pub packed: *const u8,
    pub packed_byte_count: u64,
    pub out: *mut u8,
    pub out_byte_count: u64,
}

/// The pages at `source` are shown at `at` as well, in place of what `at` showed.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ShowPages {
    pub at: u64,
    pub source: u64,
    pub byte_count: u64,
}

/// No pages are shown at `at`: the addresses stay taken and are zeros.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ShowNothing {
    pub at: u64,
    pub byte_count: u64,
}

/// Answered: how many of the bytes at `at` lie in memory somebody has read or written.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CountUsed {
    pub at: u64,
    pub byte_count: u64,
    pub used: u64,
}

/// Bytes of this process are copied to `out`; where not all of them are memory that can be
/// read, the entry says that it did not go well.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ReadMemory {
    pub at: u64,
    pub byte_count: u64,
    pub out: u64,
}

/// The pointer is the game's and stands still unseen, or the player's again (0).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct HoldPointer {
    pub is_held: u64,
}

/// Answered: how far the mouse moved since the last time, to the right and down.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TakeMovement {
    pub points: [f64; 2],
}

/// How many pipelines are built, shown over the game until it is all of them.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ShowBuilding {
    pub built: u64,
    pub all: u64,
}

/// Answered: how many times brighter than the desktop's white the screen of the game's window
/// shows light, now and at most. 1 on a screen without such light.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Headroom {
    pub now: f64,
    pub most: f64,
}

pub const MOST_CONTROLLERS: usize = 4;

/// A controller as it is now. The state is `GameInputGamepadState` of Microsoft's public
/// `GameInput.h`, its first bit the menu button.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controller {
    /// The same for as long as it stays connected; 0 for no controller.
    pub name: u64,
    pub buttons: u32,
    pub triggers: [f32; 2],
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
}

/// The connected controllers are written to `out`, a `[Controller; MOST_CONTROLLERS]`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ReadControllers {
    pub out: u64,
}

/// A `conversion::Program` in postcard's form for one of the processes with Apple's converter;
/// the call waits for its answer, a `conversion::Answer` in the same form. Where the entry says
/// that it did not go well, the answer is the reason as text.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ConvertProgram {
    pub request: *const u8,
    pub request_byte_count: u64,
    /// Answered: for `TakeAnswer`, once.
    pub answer: u64,
    pub answer_byte_count: u64,
}

/// The answer is written to `out`, which has room for it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TakeAnswer {
    pub answer: u64,
    pub out: *mut u8,
}

/// Answered: which converter it is, other for another version, and the newest family of
/// Apple's GPUs this Mac's belongs to (`MTLGPUFamily`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ConvertedFor {
    pub converter: u64,
    pub gpu_family: u32,
}

pub type RunEntry = unsafe extern "C" fn(*mut c_void) -> i32;

/// The table Wine finds the entries of a module's native half in (its `unixlib.h`).
#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub static __wine_unix_call_funcs: [RunEntry; 16] = [
    pages::show_pages,
    pages::show_nothing,
    controllers::read_controllers,
    converters::convert_program,
    converters::take_answer,
    converted_for,
    pages::count_used,
    keep_time::keep_time,
    mouse::hold_pointer,
    mouse::take_movement,
    pages::read_memory,
    icon::show_icon,
    building::show_building,
    name::give_name,
    headroom::read_headroom,
    unpacking::unpack_lzbitmap,
];
