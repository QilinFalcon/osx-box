//! A controller that a script of the trainer holds, for a benchmark scene that plays by itself: the script writes the
//! buttons, triggers and sticks into memory of the name below, with the time of the writing, and while that time is
//! young the game is shown them in place of the player's own. Nobody writing: nothing changes.
use host_native::Controller;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};
use windows_sys::Win32::System::Memory::{FILE_MAP_READ, MapViewOfFile, OpenFileMappingA};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

/// As the script lays it out (`local/trainer/menu/scripts/rush.cpp`).
#[repr(C)]
#[derive(Clone, Copy)]
struct Held {
    /// Milliseconds of `GetTickCount64` at the last writing; 0 when the script has let go.
    written: u64,
    buttons: u32,
    triggers: [f32; 2],
    left_stick: [f32; 2],
    right_stick: [f32; 2],
}

const NAME: &[u8] = b"host_scripted_controller\0";
/// A script that has stopped writing holds nothing any more.
const STAYS: u64 = 300;
/// While there is no such memory it is looked for this often, in milliseconds.
const LOOKED_FOR_EACH: u64 = 1000;

static SHARED: AtomicPtr<Held> = AtomicPtr::new(null_mut());
static LOOKED_FOR: AtomicU64 = AtomicU64::new(0);

fn shared(now: u64) -> *const Held {
    let known = SHARED.load(Ordering::Relaxed);
    if !known.is_null() {
        return known;
    }
    if now.wrapping_sub(LOOKED_FOR.load(Ordering::Relaxed)) < LOOKED_FOR_EACH {
        return null_mut();
    }
    LOOKED_FOR.store(now, Ordering::Relaxed);
    // SAFETY: a name that ends in 0; the view is as large as the script made the memory, and it stays.
    let view = unsafe {
        let memory = OpenFileMappingA(FILE_MAP_READ, 0, NAME.as_ptr());
        if memory.is_null() {
            return null_mut();
        }
        MapViewOfFile(memory, FILE_MAP_READ, 0, 0, size_of::<Held>()).Value.cast::<Held>()
    };
    SHARED.store(view, Ordering::Relaxed);
    view
}

/// `own` with what the script holds, where one holds something now.
pub fn over(own: Controller) -> Controller {
    // SAFETY: no arguments.
    let now = unsafe { GetTickCount64() };
    let shared = shared(now);
    if shared.is_null() {
        return own;
    }
    // SAFETY: the view of `shared`, which the script writes while this reads: plain numbers, the time last.
    let Held { written, buttons, triggers, left_stick, right_stick } = unsafe { shared.read_volatile() };
    if written == 0 || now.wrapping_sub(written) > STAYS {
        return own;
    }
    Controller { buttons, triggers, left_stick, right_stick, ..own }
}
