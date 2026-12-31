//! What was last done to the game's addresses, kept for the record of a fault: which pages were shown there
//! or taken away, and which bytes of a file were brought there, when and on which thread. A fault of the game
//! in its own data says where it read; this says what stood there and since when.
//!
//! The last `KEPT` events of the run, the oldest going first. An event is a few words under a lock of its own,
//! which nothing else is called under.
use super::Bytes;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

/// A choice: about a megabyte, and some minutes of the busiest streaming seen (a few hundred events a second).
const KEPT: usize = 32 << 10;
/// As many lines as a record of a fault can be read through.
const MOST_SAID: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// Pages of the section at `section`, from `offset` on, are shown there.
    Shown { section: u64, offset: u64 },
    /// Nothing is shown there from now on: zeros.
    Hidden,
    /// Bytes of a file, or unpacked from memory, begin to come: from where.
    ReadBegins(String),
    /// They are all there, and the game hears of it next.
    ReadEnded,
}

struct Event {
    microseconds: u64,
    thread: u32,
    bytes: Bytes,
    done: Done,
}

static EVENTS: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

fn microseconds() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64
}

#[cfg(windows)]
fn this_thread() -> u32 {
    // SAFETY: asks for a number.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

#[cfg(not(windows))]
fn this_thread() -> u32 {
    0
}

pub fn note(bytes: Bytes, done: Done) {
    let event = Event { microseconds: microseconds(), thread: this_thread(), bytes, done };
    let mut events = EVENTS.lock().unwrap_or_else(PoisonError::into_inner);
    if events.len() == KEPT {
        events.pop_front();
    }
    events.push_back(event);
}

fn line(event: &Event, now: u64) -> String {
    let what = match &event.done {
        Done::Shown { section, offset } => format!("shows the section {section:x} from {offset:x}"),
        Done::Hidden => "shows nothing".to_string(),
        Done::ReadBegins(source) => format!("read begins, {source}"),
        Done::ReadEnded => "read ended".to_string(),
    };
    let ago = (now - event.microseconds) as f64 / 1e3;
    format!("    {ago:>10.1} ms before, thread {:04x}: {:x} bytes at {:x}: {what}\n", event.thread, event.bytes.count, event.bytes.at)
}

/// The last events that touched `bytes`, the oldest first; empty where none is kept. A thread that faulted
/// inside `note` does not wait for itself: nothing then.
pub fn of(bytes: Bytes) -> String {
    let Ok(events) = EVENTS.try_lock() else { return String::new() };
    let touches = |event: &&Event| event.bytes.at < bytes.at + bytes.count && bytes.at < event.bytes.at + event.bytes.count;
    let mut last: Vec<&Event> = events.iter().rev().filter(touches).take(MOST_SAID).collect();
    last.reverse();
    let now = microseconds();
    last.into_iter().fold(String::new(), |mut text, event| {
        let _ = write!(text, "{}", line(event, now));
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_events_of_an_address_are_told_in_their_order_and_others_are_not() {
        let here = Bytes { at: 0x7f00_0001_0000, count: 0x1_0000 };
        let beside = Bytes { at: here.at + here.count, count: 0x1_0000 };
        note(here, Done::Shown { section: 0xead0_0000, offset: 0x2_0000 });
        note(beside, Done::Hidden);
        note(Bytes { at: here.at + 0x6000, count: 0x6940 }, Done::ReadBegins("packs.rpf at 0x10".into()));
        note(here, Done::Hidden);
        let told = of(Bytes { at: here.at + 0x6000, count: 8 });
        let lines: Vec<&str> = told.lines().collect();
        assert_eq!(lines.len(), 3, "{told}");
        assert!(lines[0].ends_with("shows the section ead00000 from 20000"), "{told}");
        assert!(lines[1].ends_with("read begins, packs.rpf at 0x10"), "{told}");
        assert!(lines[2].ends_with("shows nothing"), "{told}");
    }
}
