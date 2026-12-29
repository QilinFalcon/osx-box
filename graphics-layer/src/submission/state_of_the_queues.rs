//! What the game's queues stand at, for whoever reads the report: per queue what was handed
//! in and taken, the fence it signalled last, and what its first waiting entry waits for and
//! since when. Read off the order (`SubmissionOrder::state`); here are its words and its text.
use std::fmt::Write as _;
use std::time::Duration;

use super::order::GameQueue;
use super::owed::{CommitNumber, Fence};
use super::value_wait::ValueWait;

/// What holds the first waiting entry of a queue back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitsFor {
    /// A value in the game's memory. `there_now` is nothing where it cannot be read;
    /// `a_commit_writes_it` says a commit still running writes there and does not meet the wait
    /// by what is known of it.
    Value {
        wait: ValueWait,
        there_now: Option<u64>,
        a_commit_writes_it: bool,
    },
    Fence {
        fence: Fence,
        value: u64,
        reached: u64,
    },
    /// Nothing: it goes with the next look at the queues.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastSignal {
    pub fence: Fence,
    /// The value the game asked the fence to be brought to.
    pub asked: u64,
    /// The fence's value now.
    pub reached: u64,
    pub asked_before: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateOfAQueue {
    pub name: GameQueue,
    /// Lists and the parts of lists between their waits.
    pub lists_handed_in: u64,
    pub signals_handed_in: u64,
    /// Entries committed, or owed behind a commit.
    pub taken: u64,
    pub waiting: usize,
    pub first_waits: Option<(WaitsFor, Duration)>,
    pub last_signal: Option<LastSignal>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateOfTheQueues {
    pub queues: Vec<StateOfAQueue>,
    /// Values and fences due once commits have run.
    pub owed: usize,
    pub first_owed_for: Option<CommitNumber>,
    /// The last commit the queues' own lists went into.
    pub last_commit: CommitNumber,
}

fn seconds(time: Duration) -> String {
    format!("{:.1} s", time.as_secs_f64())
}

impl StateOfTheQueues {
    /// The longest time a first entry has waited, and a fence has stood below its last signal.
    pub fn longest_wait(&self) -> Duration {
        let waits = self.queues.iter().filter_map(|queue| queue.first_waits.map(|(_, since)| since));
        let fences = self.queues.iter().filter_map(|queue| {
            queue
                .last_signal
                .filter(|signal| signal.reached < signal.asked)
                .map(|signal| signal.asked_before)
        });
        waits.chain(fences).max().unwrap_or_default()
    }

    /// One line.
    pub fn text(&self) -> String {
        let mut text = format!("last commit of the queues {}, owed {}", self.last_commit.0, self.owed);
        if let Some(commit) = self.first_owed_for {
            let _ = write!(text, " (first for commit {})", commit.0);
        }
        for queue in &self.queues {
            let _ = write!(
                text,
                "; queue {}: lists {}, signals {}, taken {}, waiting {}",
                queue.name.0, queue.lists_handed_in, queue.signals_handed_in, queue.taken, queue.waiting
            );
            match queue.first_waits {
                Some((
                    WaitsFor::Value {
                        wait,
                        there_now,
                        a_commit_writes_it,
                    },
                    since,
                )) => {
                    let there = there_now.map_or("not readable".to_string(), |value| format!("{value:#x}"));
                    let writer = if a_commit_writes_it {
                        ", a commit still running writes there"
                    } else {
                        ""
                    };
                    let _ = write!(
                        text,
                        ", THE FIRST WAITS {} for the value at {:#x} ({:?} {:#x} under mask {:#x}; there now {there}{writer})",
                        seconds(since),
                        wait.place.address,
                        wait.comparison,
                        wait.reference,
                        wait.mask
                    );
                }
                Some((WaitsFor::Fence { fence, value, reached }, since)) => {
                    let _ = write!(
                        text,
                        ", THE FIRST WAITS {} for fence {:#x} to reach {value}, it stands at {reached}",
                        seconds(since),
                        fence.0
                    );
                }
                Some((WaitsFor::Nothing, since)) => {
                    let _ = write!(text, ", the first was handed in {} ago and waits for nothing", seconds(since));
                }
                None => {}
            }
            match queue.last_signal {
                Some(signal) if signal.reached < signal.asked => {
                    let _ = write!(
                        text,
                        ", FENCE {:#x} ASKED TO {} {} AGO STANDS AT {}",
                        signal.fence.0,
                        signal.asked,
                        seconds(signal.asked_before),
                        signal.reached
                    );
                }
                Some(signal) => {
                    let _ = write!(
                        text,
                        ", fence {:#x} asked to {} and at {}",
                        signal.fence.0, signal.asked, signal.reached
                    );
                }
                None => {}
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submission::value_wait::{Comparison, ValuePlace, ValueSize};

    fn queue(name: u64) -> StateOfAQueue {
        StateOfAQueue {
            name: GameQueue(name),
            lists_handed_in: 3,
            signals_handed_in: 2,
            taken: 4,
            waiting: 0,
            first_waits: None,
            last_signal: None,
        }
    }

    #[test]
    fn the_line_names_what_a_queue_waits_for_and_the_fence_that_was_not_reached() {
        let wait = ValueWait {
            place: ValuePlace {
                address: 0x40,
                size: ValueSize::EightBytes,
            },
            comparison: Comparison::GreaterOrEqual,
            mask: u64::MAX,
            reference: 9,
        };
        let waiting = StateOfAQueue {
            waiting: 1,
            first_waits: Some((
                WaitsFor::Value {
                    wait,
                    there_now: Some(8),
                    a_commit_writes_it: false,
                },
                Duration::from_millis(2500),
            )),
            ..queue(0)
        };
        let unpaid = StateOfAQueue {
            last_signal: Some(LastSignal {
                fence: Fence(0xfe),
                asked: 7974,
                reached: 7973,
                asked_before: Duration::from_secs(6),
            }),
            ..queue(1)
        };
        let state = StateOfTheQueues {
            queues: vec![waiting, unpaid],
            owed: 1,
            first_owed_for: Some(CommitNumber(12)),
            last_commit: CommitNumber(12),
        };
        let text = state.text();
        assert!(text.starts_with("last commit of the queues 12, owed 1 (first for commit 12); queue 0: lists 3, signals 2, taken 4, waiting 1, THE FIRST WAITS 2.5 s for the value at 0x40 (GreaterOrEqual 0x9"), "{text}");
        assert!(text.contains("there now 0x8)"), "{text}");
        assert!(
            text.ends_with("queue 1: lists 3, signals 2, taken 4, waiting 0, FENCE 0xfe ASKED TO 7974 6.0 s AGO STANDS AT 7973"),
            "{text}"
        );
        assert_eq!(state.longest_wait(), Duration::from_secs(6));
        assert!(!text.contains('\n'));
    }

    #[test]
    fn a_fence_that_was_reached_is_no_wait() {
        let paid = StateOfAQueue {
            last_signal: Some(LastSignal {
                fence: Fence(1),
                asked: 5,
                reached: 5,
                asked_before: Duration::from_secs(60),
            }),
            ..queue(0)
        };
        let state = StateOfTheQueues {
            queues: vec![paid],
            ..StateOfTheQueues::default()
        };
        assert_eq!(state.longest_wait(), Duration::ZERO);
        assert!(state.text().ends_with("fence 0x1 asked to 5 and at 5"));
    }
}
