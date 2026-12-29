//! What was taken away and goes once every list that may name it has run. A recorded list has
//! no commit until it is submitted, so the wait is counted in moments of the recording
//! (`crate::submission::lists_of_the_game`).
use crate::submission::lists_of_the_game::Moment;
use std::collections::VecDeque;

#[derive(Debug)]
pub struct Waiting<T> {
    /// In the order they were taken away: moments rising.
    waiting: VecDeque<(Moment, T)>,
}

impl<T> Default for Waiting<T> {
    fn default() -> Self {
        Self { waiting: VecDeque::new() }
    }
}

impl<T> Waiting<T> {
    pub fn count(&self) -> usize {
        self.waiting.len()
    }

    /// `taken` was taken away at `at`: a list that had something recorded by then may name it.
    pub fn wait(&mut self, at: Moment, taken: T) {
        self.waiting.push_back((at, taken));
    }

    /// What may go, everything recorded up to `run` having run: the oldest first.
    pub fn free(&mut self, run: Moment) -> impl Iterator<Item = T> + '_ {
        std::iter::from_fn(move || self.waiting.pop_front_if(|(at, _)| *at <= run).map(|(_, taken)| taken))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_taken_away_goes_when_the_lists_of_its_moment_have_run_and_not_before() {
        let mut waiting = Waiting::default();
        waiting.wait(Moment(3), 'a');
        waiting.wait(Moment(3), 'b');
        waiting.wait(Moment(5), 'c');
        assert_eq!(waiting.free(Moment(2)).collect::<String>(), "");
        assert_eq!(waiting.free(Moment(4)).collect::<String>(), "ab");
        assert_eq!(waiting.free(Moment(4)).collect::<String>(), "");
        assert_eq!(waiting.count(), 1);
        assert_eq!(waiting.free(Moment(5)).collect::<String>(), "c");
    }
}
