//! The line the layer prints when it shows nothing any more: once frames have been shown and
//! none has come for five seconds, and again after every five more, what the queues stand at
//! (`super::queues_of_the_layer`). The game's own watchdog ends a run that stands for about
//! thirty seconds (read in the one build that exists), so the line must come by itself. The
//! same thread says the first error of a commit as soon as Metal reports it.
use std::time::{Duration, Instant};

const A_STANDSTILL: Duration = Duration::from_secs(5);
#[cfg(windows)]
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// The frame count as it was seen last, and how often its standing was said.
pub struct Standstill {
    frames_shown: u64,
    since: Instant,
    times_said: u32,
}

impl Standstill {
    pub fn new(now: Instant) -> Self {
        Self {
            frames_shown: 0,
            since: now,
            times_said: 0,
        }
    }

    /// For how long nothing has been shown, when that is to be said now. Nothing before the
    /// first frame: the game starts without one for longer than a standstill.
    pub fn look(&mut self, frames_shown: u64, now: Instant) -> Option<Duration> {
        if frames_shown != self.frames_shown {
            *self = Self {
                frames_shown,
                since: now,
                times_said: 0,
            };
            return None;
        }
        let standing = now.duration_since(self.since);
        let due = frames_shown != 0 && standing >= A_STANDSTILL * (self.times_said + 1);
        due.then(|| {
            self.times_said += 1;
            standing
        })
    }
}

/// For a thread of its own, as long as the process lives.
#[cfg(windows)]
pub(super) fn watch_forever() -> ! {
    let mut standstill = Standstill::new(Instant::now());
    let mut error_is_said = false;
    loop {
        std::thread::sleep(LOOK_EVERY);
        // The queues read a commit's error only when something is handed in or owed.
        let error = if error_is_said {
            None
        } else {
            crate::platform::start::started().and_then(|started| started.queue.error_of_a_commit())
        };
        if let Some(error) = error {
            error_is_said = true;
            crate::platform::system::say(&format!("A COMMIT ENDED IN AN ERROR: {error}"));
        }
        let frames_shown = crate::frame_book::frames_shown();
        if let Some(standing) = standstill.look(frames_shown, Instant::now()) {
            let stand = super::queues_of_the_layer::stand_now()
                .map(|stand| stand.text())
                .unwrap_or_default();
            crate::platform::system::say(&format!(
                "no frame shown for {} s, the last was frame {frames_shown}: {stand}",
                standing.as_secs()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_said_before_the_first_frame_nor_while_frames_come() {
        let start = Instant::now();
        let mut standstill = Standstill::new(start);
        assert_eq!(standstill.look(0, start + Duration::from_secs(60)), None);
        for second in 61..80 {
            assert_eq!(standstill.look(second, start + Duration::from_secs(second)), None);
        }
    }

    #[test]
    fn a_standstill_is_said_after_five_seconds_and_after_every_five_more() {
        let start = Instant::now();
        let mut standstill = Standstill::new(start);
        assert_eq!(standstill.look(7, start), None);
        let said: Vec<u64> = (1..=16)
            .filter_map(|second| standstill.look(7, start + Duration::from_secs(second)))
            .map(|standing| standing.as_secs())
            .collect();
        assert_eq!(said, [5, 10, 15]);
        // A frame ends it; the next standstill counts from that frame.
        assert_eq!(standstill.look(8, start + Duration::from_secs(17)), None);
        assert_eq!(standstill.look(8, start + Duration::from_secs(21)), None);
        assert_eq!(
            standstill
                .look(8, start + Duration::from_secs(22))
                .map(|standing| standing.as_secs()),
            Some(5)
        );
    }
}
