//! The order pipelines are made in.
//!
//! First what a draw or dispatch has already been left out for, in the order they were first
//! missed. Then what an earlier run drew with: during loading these come to the front of the
//! thousands the game asks for, most of which it never draws with. Then the rest as asked.
//! A pipeline moves up in the middle of its steps too.
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    Translate,
    Convert,
    Make,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Missed,
    DrawnBefore,
    Asked,
}

/// The game's object of the pipeline, by its address.
pub type Pipeline = u64;

#[derive(Clone, Copy, Debug)]
struct Job {
    rank: Rank,
    /// Among those of its rank.
    place: u64,
    step: Step,
    is_worked_on: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Since the line was last empty: what a loading screen shows.
    pub asked: u64,
    pub made: u64,
    /// Draws and dispatches left out, and how many pipelines they were left out for.
    pub left_out: u64,
    pub missed: u64,
}

#[derive(Debug, Default)]
pub struct Line {
    jobs: HashMap<Pipeline, Job>,
    waiting: BTreeSet<(Step, Rank, u64, Pipeline)>,
    next_place: u64,
    counts: Counts,
}

impl Line {
    fn place(&mut self) -> u64 {
        self.next_place += 1;
        self.next_place
    }

    fn put(&mut self, pipeline: Pipeline, job: Job) {
        if let Some(before) = self.jobs.insert(pipeline, job) {
            self.waiting.remove(&(before.step, before.rank, before.place, pipeline));
        }
        if !job.is_worked_on {
            self.waiting.insert((job.step, job.rank, job.place, pipeline));
        }
    }

    pub fn ask(&mut self, pipeline: Pipeline, was_drawn_before: bool) {
        if self.jobs.is_empty() {
            (self.counts.asked, self.counts.made) = (0, 0);
        }
        self.counts.asked += 1;
        let rank = if was_drawn_before { Rank::DrawnBefore } else { Rank::Asked };
        let place = self.place();
        self.put(pipeline, Job { rank, place, step: Step::Translate, is_worked_on: false });
    }

    /// A draw or dispatch is left out because the pipeline is not made. One that was refused
    /// is in the line no more and only counted.
    pub fn miss(&mut self, pipeline: Pipeline) {
        self.counts.left_out += 1;
        if let Some(job) = self.jobs.get(&pipeline).copied().filter(|job| job.rank != Rank::Missed) {
            self.counts.missed += 1;
            let place = self.place();
            self.put(pipeline, Job { rank: Rank::Missed, place, ..job });
        }
    }

    /// The next pipeline for `step`: whoever takes it says with `passed` what became of it.
    pub fn take(&mut self, step: Step) -> Option<Pipeline> {
        let next = self.waiting.range((step, Rank::Missed, 0, 0)..).next().copied().filter(|next| next.0 == step)?;
        self.waiting.remove(&next);
        self.jobs.get_mut(&next.3)?.is_worked_on = true;
        Some(next.3)
    }

    /// A step is done, and `next` follows; nothing follows a pipeline that is made or refused.
    pub fn passed(&mut self, pipeline: Pipeline, next: Option<Step>) {
        let Some(job) = self.jobs.get(&pipeline).copied() else { return };
        match next {
            Some(step) => self.put(pipeline, Job { step, is_worked_on: false, ..job }),
            None => {
                self.jobs.remove(&pipeline);
                self.counts.made += 1;
            }
        }
    }

    /// The game has released the pipeline: nobody needs it.
    pub fn forget(&mut self, pipeline: Pipeline) {
        if let Some(job) = self.jobs.remove(&pipeline) {
            self.waiting.remove(&(job.step, job.rank, job.place, pipeline));
            self.counts.asked -= 1;
        }
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taken(line: &mut Line, step: Step) -> Vec<Pipeline> {
        std::iter::from_fn(|| line.take(step)).collect()
    }

    #[test]
    fn missed_ones_come_first_then_those_drawn_before_then_the_rest() {
        let mut line = Line::default();
        for pipeline in 1..=6 {
            line.ask(pipeline, pipeline == 3 || pipeline == 5);
        }
        for pipeline in [6, 2, 6] {
            line.miss(pipeline);
        }
        assert_eq!(taken(&mut line, Step::Translate), [6, 2, 3, 5, 1, 4]);
        assert_eq!(line.counts(), Counts { asked: 6, made: 0, left_out: 3, missed: 2 });
    }

    #[test]
    fn one_missed_while_it_is_worked_on_is_first_in_its_next_step() {
        let mut line = Line::default();
        line.ask(1, true);
        line.ask(2, false);
        assert_eq!(taken(&mut line, Step::Translate), [1, 2]);
        line.miss(2);
        assert_eq!(line.take(Step::Translate), None, "it is not handed out twice");
        line.passed(1, Some(Step::Convert));
        line.passed(2, Some(Step::Convert));
        assert_eq!(line.take(Step::Make), None);
        assert_eq!(taken(&mut line, Step::Convert), [2, 1]);
    }

    #[test]
    fn a_released_pipeline_is_not_worked_on_further() {
        let mut line = Line::default();
        line.ask(1, false);
        line.ask(2, false);
        assert_eq!(line.take(Step::Translate), Some(1));
        line.forget(1);
        line.forget(2);
        line.passed(1, Some(Step::Convert));
        assert_eq!([Step::Translate, Step::Convert].map(|step| line.take(step)), [None, None]);
        assert_eq!(line.counts().asked, 0);
    }

    #[test]
    fn progress_begins_again_when_the_line_was_empty() {
        let mut line = Line::default();
        line.ask(1, false);
        line.take(Step::Translate);
        line.passed(1, None);
        assert_eq!((line.counts().asked, line.counts().made), (1, 1));
        line.miss(1);
        assert_eq!((line.counts().left_out, line.counts().missed), (1, 0), "a refused one is only counted");
        line.ask(2, false);
        assert_eq!((line.counts().asked, line.counts().made), (1, 0));
    }
}
