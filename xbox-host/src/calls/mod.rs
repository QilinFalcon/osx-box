//! The game's last calls into the system and the host, each with what it was given, what it
//! got and who called: what a stop is explained from. Every watched function has a few
//! instructions of its own in front of it, which the game calls in its place (`stubs`).
#[cfg(windows)]
pub mod edge;
pub mod open;
pub mod stubs;

use std::fmt::Write;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub const CALL_COUNT: usize = 1 << 13;

/// One call. The instructions write it (`stubs`), so its order is theirs.
#[repr(C, align(128))]
#[derive(Default)]
pub struct Call {
    /// Counts all calls from 1; 0 where none was yet.
    pub number: AtomicU64,
    pub function: AtomicU32,
    pub thread: AtomicU32,
    pub given: [AtomicU64; 4],
    pub from: AtomicU64,
    pub answer: AtomicU64,
    pub error: AtomicU32,
    pub is_back: AtomicU32,
    /// In units of 100 ns, by the clock every process sees.
    pub at: AtomicU64,
}

#[repr(C, align(128))]
pub struct Calls {
    /// The number of the last call.
    pub count: AtomicU64,
    pub calls: [Call; CALL_COUNT],
}

const _: () = {
    assert!(size_of::<Call>() == stubs::CALL_BYTE_COUNT);
    assert!(std::mem::offset_of!(Calls, calls) == stubs::CALL_BYTE_COUNT);
};

impl Calls {
    /// The last `count` calls, of `thread` alone where one is named, the oldest first.
    pub fn told(&self, names: &[String], count: usize, thread: Option<u32>) -> String {
        let read = |word: &AtomicU64| word.load(Ordering::Relaxed);
        let is_asked = |call: &&Call| read(&call.number) != 0 && thread.is_none_or(|thread| call.thread.load(Ordering::Relaxed) == thread);
        let mut calls: Vec<&Call> = self.calls.iter().filter(is_asked).collect();
        // The game goes on calling: a number read twice may differ, which a sort does not take.
        calls.sort_by_cached_key(|call| read(&call.number));
        let last = &calls[calls.len().saturating_sub(count)..];
        let begin = last.first().map_or(0, |call| read(&call.at));
        let mut text = String::new();
        for call in last {
            let name = names.get(call.function.load(Ordering::Relaxed) as usize).map_or("?", String::as_str);
            let given = call.given.each_ref().map(|word| format!("{:x}", read(word))).join(", ");
            let milliseconds = read(&call.at).wrapping_sub(begin) / 10_000;
            let _ = write!(
                text,
                "{:>9} {milliseconds:>6} ms  thread {:04x}  from {:x}  {name}({given})",
                read(&call.number),
                call.thread.load(Ordering::Relaxed),
                read(&call.from)
            );
            let _ = match (call.is_back.load(Ordering::Relaxed), call.error.load(Ordering::Relaxed)) {
                (0, _) => writeln!(text, "  not back"),
                (_, error) => writeln!(text, " = {:x}  last error {error}", read(&call.answer)),
            };
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_calls_are_told_in_their_order() {
        let calls = Calls { count: AtomicU64::new(0), calls: std::array::from_fn(|_| Call::default()) };
        for (place, number, thread, is_back) in [(1, 9_u64, 7, 1), (0, 8192, 7, 0), (5, 3, 8, 1)] {
            let call: &Call = &calls.calls[place];
            call.number.store(number, Ordering::Relaxed);
            call.thread.store(thread, Ordering::Relaxed);
            call.is_back.store(is_back, Ordering::Relaxed);
            call.answer.store(0x8000_4005, Ordering::Relaxed);
        }
        let names = ["a!b".to_string()];
        let told = calls.told(&names, 2, None);
        let lines: Vec<&str> = told.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("a!b(0, 0, 0, 0) = 80004005") && lines[1].ends_with("not back"), "{told}");
        assert_eq!(calls.told(&names, 9, Some(8)).lines().count(), 1);
    }
}
