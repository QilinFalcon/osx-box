//! Calls that have not come back: a thread that hangs in one says nothing itself.
//!
//! The list of the last calls holds a few seconds of them, less than a call may hang. So the
//! calls under way are followed here, also when their place has gone to another.
use super::{Call, Calls};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

const TOO_LONG: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    pub number: u64,
    pub thread: u32,
    pub function: u32,
    pub from: u64,
    pub given: [u64; 4],
}

struct Followed {
    call: Open,
    since: Instant,
    is_told: bool,
}

#[derive(Default)]
pub struct OpenCalls(Vec<Followed>);

fn is_open(call: &Call) -> bool {
    call.number.load(Relaxed) != 0 && call.is_back.load(Relaxed) == 0
}

/// Whether nothing says that the call came back: its own place, or, where another call has that
/// now, a later call of its thread.
fn may_be_open(call: &Open, calls: &Calls) -> bool {
    let place = &calls.calls[call.number as usize % calls.calls.len()];
    if place.number.load(Relaxed) == call.number {
        return is_open(place);
    }
    !calls.calls.iter().any(|other| other.thread.load(Relaxed) == call.thread && other.number.load(Relaxed) > call.number)
}

impl OpenCalls {
    /// The calls that were not seen to come back for `TOO_LONG`, each once.
    pub fn look(&mut self, calls: &Calls, now: Instant) -> Vec<Open> {
        self.0.retain(|followed| may_be_open(&followed.call, calls));
        for call in calls.calls.iter().filter(|call| is_open(call)) {
            let number = call.number.load(Relaxed);
            if self.0.iter().all(|followed| followed.call.number != number) {
                let call = Open {
                    number,
                    thread: call.thread.load(Relaxed),
                    function: call.function.load(Relaxed),
                    from: call.from.load(Relaxed),
                    given: call.given.each_ref().map(|word| word.load(Relaxed)),
                };
                self.0.push(Followed { call, since: now, is_told: false });
            }
        }
        let late = self.0.iter_mut().filter(|followed| !followed.is_told && now.duration_since(followed.since) >= TOO_LONG);
        late.map(|followed| {
            followed.is_told = true;
            followed.call
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::CALL_COUNT;
    use std::sync::atomic::AtomicU64;

    fn put(calls: &Calls, number: u64, thread: u32, is_back: u32) {
        let call = &calls.calls[number as usize % CALL_COUNT];
        call.number.store(number, Relaxed);
        call.thread.store(thread, Relaxed);
        call.is_back.store(is_back, Relaxed);
    }

    #[test]
    fn a_call_that_hangs_is_told_once_also_when_its_place_is_gone() {
        let calls = Calls { count: AtomicU64::new(0), calls: std::array::from_fn(|_| Call::default()) };
        let (mut open, begin) = (OpenCalls::default(), Instant::now());
        put(&calls, 1, 7, 0);
        put(&calls, 2, 8, 0);
        assert_eq!(open.look(&calls, begin), []);
        put(&calls, 1 + CALL_COUNT as u64, 9, 1);
        put(&calls, 2 + CALL_COUNT as u64, 9, 1);
        put(&calls, 3 + CALL_COUNT as u64, 8, 1);
        let numbers = |calls: Vec<Open>| calls.iter().map(|call| (call.number, call.thread)).collect::<Vec<_>>();
        assert_eq!(numbers(open.look(&calls, begin + TOO_LONG)), [(1, 7)], "thread 8 went on, thread 7 did not");
        assert_eq!(open.look(&calls, begin + 2 * TOO_LONG), []);
    }
}
