//! The few things of the console's system the platform's objects need: an event set, the
//! processor's clock, and the end of the run.
/// A line for whoever reads what the run printed.
pub fn say(what: &str) {
    eprintln!("graphics layer: {what}");
}

/// Ends the run: the game called something the layer does not have. Any answer would be found
/// out much later, or by the GPU.
pub fn unknown_method(object: &str, byte_offset: usize) -> ! {
    say(&format!(
        "the game called method {byte_offset:#x} of a {object}, which the layer does not have"
    ));
    std::process::abort()
}

/// As `unknown_method`, for an argument that has no meaning known here.
pub fn unknown_argument(object: &str, argument: &str, value: u64) -> ! {
    say(&format!(
        "the game gave a {object} the {argument} {value:#x}, which the layer does not know"
    ));
    std::process::abort()
}

/// An event of the game's, by its handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event(pub usize);

#[cfg(windows)]
mod windows {
    use super::Event;
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetEvent(event: *mut c_void) -> i32;
        fn QueryPerformanceCounter(ticks: *mut u64) -> i32;
        fn QueryPerformanceFrequency(ticks_a_second: *mut u64) -> i32;
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentThreadId() -> u32;
    }

    type Visit = unsafe extern "system" fn(window: usize, found: *mut u64) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(visit: Visit, found: *mut u64) -> i32;
        fn GetWindowThreadProcessId(window: usize, process: *mut u32) -> u32;
        fn IsWindowVisible(window: usize) -> i32;
    }

    unsafe extern "system" fn visit(window: usize, found: *mut u64) -> i32 {
        const GO_ON: i32 = 1;
        const ENOUGH: i32 = 0;
        let mut process = 0;
        // SAFETY: a window of the enumeration; both words are written during the calls.
        unsafe {
            GetWindowThreadProcessId(window, &mut process);
            if process != GetCurrentProcessId() || IsWindowVisible(window) == 0 {
                return GO_ON;
            }
            *found = window as u64;
        }
        ENOUGH
    }

    /// The first visible window of this process: the game makes one.
    pub fn window_of_the_game() -> Option<u64> {
        let mut found = 0;
        // SAFETY: the word outlives the call, which alone writes it.
        unsafe { EnumWindows(visit, &mut found) };
        (found != 0).then_some(found)
    }

    impl Event {
        pub fn set(self) {
            // SAFETY: a handle that is none is answered with an error, which changes nothing.
            unsafe { SetEvent(self.0 as *mut c_void) };
        }
    }

    fn told(ask: unsafe extern "system" fn(*mut u64) -> i32) -> u64 {
        let mut ticks = 0;
        // SAFETY: the word is written during the call.
        unsafe { ask(&mut ticks) };
        ticks
    }

    /// The processor's clock, as the game itself reads it.
    pub fn ticks() -> u64 {
        told(QueryPerformanceCounter)
    }

    pub fn ticks_a_second() -> u64 {
        told(QueryPerformanceFrequency)
    }

    pub fn number_of_this_thread() -> u32 {
        // SAFETY: asks for a number.
        unsafe { GetCurrentThreadId() }
    }
}
#[cfg(windows)]
pub use windows::{number_of_this_thread, ticks, ticks_a_second, window_of_the_game};

#[cfg(not(windows))]
mod in_tests {
    use super::Event;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    pub static EVENTS_SET: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    impl Event {
        pub fn set(self) {
            EVENTS_SET.lock().expect("not poisoned").push(self.0);
        }
    }

    pub fn window_of_the_game() -> Option<u64> {
        None
    }

    pub fn ticks() -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1
    }

    pub fn ticks_a_second() -> u64 {
        1_000_000_000
    }

    pub fn number_of_this_thread() -> u32 {
        0
    }
}
#[cfg(not(windows))]
pub use in_tests::*;
