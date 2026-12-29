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
use std::sync::atomic::{AtomicU64, Ordering};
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

/// Sleeps of one or two milliseconds on the other threads, by where they were called, and how long
/// they took in all: a thread of the game that looks again for something (a recorder for a block).
static SHORT_SLEEPS: Callers = Callers::none();
static SHORT_SLEEP_MICROSECONDS: AtomicU64 = AtomicU64::new(0);
static LONGEST_SHORT_SLEEP_MICROSECONDS: AtomicU64 = AtomicU64::new(0);

/// `HOST_SHORT_SLEEPS_KEEP_TIME=1`: such a sleep waits its time out without yielding first, as the
/// threads of the sound do.
fn short_sleeps_keep_time() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    let always = *ASKED.get_or_init(|| std::env::var("HOST_SHORT_SLEEPS_KEEP_TIME").is_ok_and(|value| value == "1"));
    always
}

static SHORT_SLEEPS_CUT: AtomicU64 = AtomicU64::new(0);

fn sleeps_once_a_frame_are_cut() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    let always = *ASKED.get_or_init(|| std::env::var("HOST_CUT_SLEEPS_ONCE_A_FRAME").is_ok_and(|value| value == "1"));
    always
}

/// The game's `Sleep`, and where the call goes back to, which `detours::with_its_caller` adds.
pub extern "system" fn sleep(milliseconds: u32, back_to: u64) {
    /// An event nobody sets.
    static NEVER: OnceLock<usize> = OnceLock::new();
    if MAKES_SOUND.get() && milliseconds == 0 {
        ASKS_FOR_NO_TIME.count(back_to);
    }
    // Two places of the game that sleep one or two milliseconds about once a frame (0x1443ae2a8 in a method of a
    // graphics object, 0x143a1a20f): with `HOST_CUT_SLEEPS_ONCE_A_FRAME=1` (no gain measured on 29 Dec) they give their turn away and come back at once.
    const ONCE_A_FRAME: [u64; 2] = [0x1_443a_e2ad, 0x1_43a1_a214];
    if !MAKES_SOUND.get() && ONCE_A_FRAME.contains(&back_to) && sleeps_once_a_frame_are_cut() {
        SHORT_SLEEPS_CUT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the game's call, for no time.
        unsafe { Sleep(0) };
        return;
    }
    let is_short = !MAKES_SOUND.get() && (1..=2).contains(&milliseconds);
    let began = is_short.then(Instant::now);
    if is_short {
        SHORT_SLEEPS.count(back_to);
    }
    match (MAKES_SOUND.get() || (is_short && short_sleeps_keep_time()), milliseconds) {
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
    if let Some(began) = began {
        let took = began.elapsed().as_micros() as u64;
        SHORT_SLEEP_MICROSECONDS.fetch_add(took, Ordering::Relaxed);
        LONGEST_SHORT_SLEEP_MICROSECONDS.fetch_max(took, Ordering::Relaxed);
    }
}

pub fn report() -> String {
    format!(
        "Sleep(0) on the threads of the sound, by where it was called:\n{}Sleeps once a frame cut: {}\nSleep(1 or 2) on other threads: {} ms in all, the longest {} microseconds, by where it was called:\n{}",
        ASKS_FOR_NO_TIME.told(),
        SHORT_SLEEPS_CUT.load(Ordering::Relaxed),
        SHORT_SLEEP_MICROSECONDS.load(Ordering::Relaxed) / 1000,
        LONGEST_SHORT_SLEEP_MICROSECONDS.load(Ordering::Relaxed),
        SHORT_SLEEPS.told()
    )
}
