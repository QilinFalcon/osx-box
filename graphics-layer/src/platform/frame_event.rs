//! The game's frame event: it sets an interval and waits, once a frame, for the next event,
//! which gives it the token its lists and its present of that frame carry (the device's
//! methods; the wait is +0x280).
//!
//! An event comes one interval after the one before, and at once when that time has passed:
//! a game that falls behind is not made to catch up, and none runs ahead of its interval.
//! The game asks for the events of frames to come before it has presented the one before, and
//! waits for each in front of its own present: every event still to come is kept until then.
//! A slower GPU holds a frame back further: the wait in front of a present also waits for the
//! frame shown before (`device_methods.rs`).
use std::collections::VecDeque;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameEvent {
    /// How long the game's thread sleeps before the event.
    pub wait: Duration,
    pub token: u64,
}

#[derive(Debug, Default)]
pub struct FrameEvents {
    interval: Duration,
    /// When the last event came, on the clock of the caller.
    last: Option<Duration>,
    /// Token and time of the events that may still be to come, in their order.
    to_come: VecDeque<(u64, Duration)>,
    events: u64,
    /// How often the game set another interval than stood, and how many events it had to
    /// wait for: together they say what pace the game holds itself to.
    intervals_set_anew: u64,
    events_waited_for: u64,
}

impl FrameEvents {
    pub fn set_interval(&mut self, interval: Duration) {
        if interval != self.interval {
            self.intervals_set_anew += 1;
        }
        self.interval = interval;
    }

    /// For the report: the pace the game asks its frame events at.
    pub fn rows(&self) -> Vec<(&'static str, u64)> {
        vec![
            (
                "the interval the game set last for its frame event, in microseconds (33,333 is 30 a second)",
                self.interval.as_micros() as u64,
            ),
            ("times the game set another interval than stood", self.intervals_set_anew),
            ("frame events handed out", self.events),
            (
                "of them, events the game was early for (it waits for these: the interval holds it)",
                self.events_waited_for,
            ),
        ]
    }

    /// The next event, asked at `now`. Tokens count from 1: 0 is the game's word for none.
    pub fn next(&mut self, now: Duration) -> FrameEvent {
        let at = self.last.map_or(now, |last| (last + self.interval).max(now));
        self.last = Some(at);
        self.events += 1;
        self.to_come.retain(|(_, at)| *at > now);
        if at > now {
            self.events_waited_for += 1;
            self.to_come.push_back((self.events, at));
        }
        FrameEvent {
            wait: at - now,
            token: self.events,
        }
    }

    /// How long after `now` the event of `token` comes.
    pub fn time_until(&self, token: u64, now: Duration) -> Duration {
        self.to_come
            .iter()
            .find(|(of, _)| *of == token)
            .map_or(Duration::ZERO, |(_, at)| at.saturating_sub(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn an_event_comes_one_interval_after_the_one_before_or_at_once_when_that_has_passed() {
        let mut events = FrameEvents::default();
        events.set_interval(MS(33));
        assert_eq!(events.next(MS(1000)), FrameEvent { wait: MS(0), token: 1 });
        assert_eq!(events.next(MS(1010)), FrameEvent { wait: MS(23), token: 2 });
        // The game was late: the event comes at once and the next one a whole interval later.
        assert_eq!(events.next(MS(1100)), FrameEvent { wait: MS(0), token: 3 });
        assert_eq!(events.next(MS(1101)), FrameEvent { wait: MS(32), token: 4 });
    }

    #[test]
    fn the_rows_say_the_interval_how_often_it_changed_and_how_many_events_held_the_game() {
        let mut events = FrameEvents::default();
        events.set_interval(MS(33));
        events.set_interval(MS(33));
        events.set_interval(MS(16));
        events.next(MS(1000));
        events.next(MS(1010));
        events.next(MS(1100));
        let counts: Vec<u64> = events.rows().into_iter().map(|(_, count)| count).collect();
        assert_eq!(counts, [16_000, 2, 3, 1]);
    }

    #[test]
    fn a_frame_waits_for_its_own_event_also_when_the_next_was_handed_out() {
        let mut events = FrameEvents::default();
        events.set_interval(MS(33));
        assert_eq!(events.time_until(1, MS(1000)), MS(0));
        let first = events.next(MS(1000)).token;
        let second = events.next(MS(1010)).token;
        let third = events.next(MS(1015)).token;
        assert_eq!(events.time_until(first, MS(1020)), MS(0));
        assert_eq!(events.time_until(second, MS(1020)), MS(13));
        assert_eq!(events.time_until(third, MS(1033)), MS(33));
        assert_eq!(events.time_until(third, MS(1070)), MS(0));
    }

    /// The game's order, one frame ahead, with work of no length: without the waits its events
    /// would run away from the clock.
    #[test]
    fn a_game_one_frame_ahead_is_held_to_its_interval() {
        let mut events = FrameEvents::default();
        events.set_interval(MS(33));
        let mut now = MS(1000);
        let mut to_present = events.next(now).token;
        for _ in 0..100 {
            let next = events.next(now).token;
            now += events.time_until(to_present, now);
            to_present = next;
        }
        assert_eq!(now, MS(1000 + 99 * 33));
        assert!(events.time_until(to_present, now) <= MS(33));
        assert!(events.to_come.len() <= 2);
    }
}
