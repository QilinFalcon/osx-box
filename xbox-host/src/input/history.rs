//! What the controller was seen to do, in order. The game walks back from the newest reading
//! to find out what changed.
use host_native::Controller;
use std::collections::VecDeque;

/// Half a second of a controller that moves at every look.
const KEPT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub number: u64,
    pub microseconds: u64,
    pub state: Controller,
}

/// A reading is made only when something changed.
#[derive(Debug, Default)]
pub struct History {
    readings: VecDeque<Reading>,
    /// How often the game was given each of them.
    given: VecDeque<u32>,
    /// The number of the last one it was given as the newest.
    last_given: u64,
}

/// The buttons, and the triggers as two more.
fn pressed(state: &Controller) -> u32 {
    let is_pulled = |trigger: f32| u32::from(trigger >= 0.5);
    state.buttons | is_pulled(state.triggers[0]) << 30 | is_pulled(state.triggers[1]) << 31
}

impl History {
    pub fn see(&mut self, microseconds: u64, state: Controller) {
        let newest = self.readings.back();
        if newest.is_some_and(|newest| newest.state == state) {
            return;
        }
        let number = newest.map_or(1, |newest| newest.number + 1);
        if self.readings.len() == KEPT {
            self.readings.pop_front();
            self.given.pop_front();
        }
        self.readings.push_back(Reading { number, microseconds, state });
        self.given.push_back(0);
    }

    /// The newest reading; but the game looks once in a frame, and a press may be over by then.
    /// So a press it has not seen and would miss comes first, and what is newer the next time.
    pub fn newest(&mut self) -> Option<Reading> {
        let last = self.readings.len().checked_sub(1)?;
        let not_given = self.readings.partition_point(|reading| reading.number <= self.last_given);
        let before = not_given.checked_sub(1).map_or(0, |place| pressed(&self.readings[place].state));
        let missed = |place: &usize| pressed(&self.readings[*place].state) & !before & !pressed(&self.readings[last].state) != 0;
        let place = (not_given..last).find(missed).unwrap_or(last);
        self.last_given = self.readings[place].number;
        self.give(place)
    }

    pub fn numbered(&mut self, number: u64) -> Option<Reading> {
        let first = self.readings.front()?.number;
        self.give(number.checked_sub(first)? as usize)
    }

    fn give(&mut self, place: usize) -> Option<Reading> {
        *self.given.get_mut(place)? += 1;
        self.readings.get(place).copied()
    }

    /// For the record of a run.
    pub fn told(&self) -> String {
        let line = |(reading, given): (&Reading, &u32)| {
            let Reading { number, microseconds, state: Controller { buttons, triggers, left_stick, right_stick, .. } } = reading;
            format!(
                "{number:>6} {:>8} ms  buttons {buttons:04x}  triggers {triggers:.2?}  sticks {left_stick:.2?} {right_stick:.2?}  given {given} times\n",
                microseconds / 1000
            )
        };
        self.readings.iter().zip(&self.given).map(line).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_made_by_changes_and_found_by_number() {
        let mut history = History::default();
        let pressed = |buttons| Controller { buttons, ..Default::default() };
        for (microseconds, buttons) in [(10, 0), (20, 0), (30, 4), (40, 0)] {
            history.see(microseconds, pressed(buttons));
        }
        assert_eq!(history.newest().unwrap().number, 2, "the press comes first");
        let newest = history.newest().unwrap();
        assert_eq!((newest.number, newest.microseconds), (3, 40));
        assert_eq!(history.numbered(2).unwrap().state.buttons, 4);
        assert_eq!(history.numbered(0), None);
        let told = history.told();
        assert!(told.lines().nth(1).unwrap().contains("buttons 0004") && told.contains("given 2 times"), "{told}");
        for turn in 0..KEPT as u64 + 1 {
            history.see(50 + turn, pressed(turn as u32 % 2 + 1));
        }
        assert_eq!(history.numbered(3), None);
        while history.newest().unwrap().number != history.readings.back().unwrap().number {}
        let newest = history.newest();
        assert_eq!(history.numbered(newest.unwrap().number), newest);
    }
}
