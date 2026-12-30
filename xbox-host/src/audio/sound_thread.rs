//! The threads that make the sound. macOS learns that they have a time to keep, and they sleep
//! without giving their turn away: Wine's `Sleep` yields first, and with all cores busy macOS
//! takes 10 ms before it comes back to a thread that yields. The game's mixer sleeps 2 ms
//! between two blocks of 5.3 ms.
use super::callers::Callers;
use crate::native::enter;
use host_native::Entry;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, Sleep, WaitForSingleObject};

thread_local! {
    static MAKES_SOUND: Cell<bool> = const { Cell::new(false) };
    /// Since when, and until when, it has asked for no time at all, again and again.
    static ASKS_AGAIN: Cell<Option<(Instant, Instant)>> = const { Cell::new(None) };
}

/// The calling thread is one of them.
pub fn is_this_one() {
    if !MAKES_SOUND.replace(true) {
        // SAFETY: the entry has no words.
        if !unsafe { enter(Entry::KeepTime, &mut ()) } {
            crate::refusals::refuse("a thread of the sound", "macOS gives it no time to keep");
        }
    }
}

/// Whether a thread that sleeps for no time has done so without a pause for longer than it may:
/// it waits for something, and would take a core for itself.
fn waits_for_something(now: Instant) -> bool {
    const NO_PAUSE: Duration = Duration::from_micros(100);
    const AT_MOST: Duration = Duration::from_millis(1);
    let since = ASKS_AGAIN.get().filter(|(_, last)| now - *last < NO_PAUSE).map_or(now, |(since, _)| since);
    let is_long = now - since > AT_MOST;
    ASKS_AGAIN.set((!is_long).then_some((since, now)));
    is_long
}

/// Those that sleep for no time: each is a wait for something, and which is to be found out.
static ASKS_FOR_NO_TIME: Callers = Callers::none();

/// The game's `Sleep`, and where the call goes back to, which `detours::with_its_caller` adds.
pub extern "system" fn sleep(milliseconds: u32, back_to: u64) {
    /// An event nobody sets.
    static NEVER: OnceLock<usize> = OnceLock::new();
    if MAKES_SOUND.get() && milliseconds == 0 {
        ASKS_FOR_NO_TIME.count(back_to);
    }
    match (MAKES_SOUND.get(), milliseconds) {
        (true, 0) if !waits_for_something(Instant::now()) => std::hint::spin_loop(),
        // SAFETY: the game's call.
        (false, _) | (true, INFINITE) => unsafe { Sleep(milliseconds) },
        (true, _) => {
            // SAFETY: an event without a name, kept as long as the process.
            let never = *NEVER.get_or_init(|| unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) } as usize);
            // SAFETY: a handle of ours; the wait ends with the time.
            unsafe { WaitForSingleObject(never as *mut c_void, milliseconds.max(1)) };
        }
    }
}

pub fn report() -> String {
    format!("Sleep(0) on the threads of the sound, by where it was called:\n{}", ASKS_FOR_NO_TIME.told())
}
