//! The threads that make pipelines, each at one step, always the line's next.
use super::line::{Counts, Line, Pipeline, Step};
use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// What is done at a step. Answers the step that follows; nothing for a pipeline that is made,
/// refused, or no longer there.
pub trait Work: Send + Sync + 'static {
    fn run(&self, pipeline: Pipeline, step: Step) -> Option<Step>;
}

#[derive(Default)]
struct Shared {
    line: Mutex<Line>,
    changed: Condvar,
}

impl Shared {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn work_at(&self, step: Step, work: &dyn Work) -> ! {
        let mut line = self.line();
        loop {
            let Some(pipeline) = line.take(step) else {
                line = self.changed.wait(line).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            drop(line);
            let next = work.run(pipeline, step);
            line = self.line();
            line.passed(pipeline, next);
            self.changed.notify_all();
        }
    }
}

pub struct Workshop {
    shared: Arc<Shared>,
}

/// How many threads a step has. Those that convert wait for a process each; the rest leaves
/// cores to the game. What the compiler builds is built once and before the player plays.
fn thread_count(step: Step, converters: NonZeroUsize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    match step {
        Step::Convert => converters.get(),
        Step::Translate => (cores / 4).max(1),
        Step::Make => cores.saturating_sub(2).max(1),
    }
}

impl Workshop {
    /// Its threads run as long as the process.
    pub fn open(work: Arc<dyn Work>, converters: NonZeroUsize) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        for step in [Step::Translate, Step::Convert, Step::Make] {
            for _ in 0..thread_count(step, converters) {
                let (shared, work) = (shared.clone(), work.clone());
                // The translation recurses along a program's branches.
                let thread = std::thread::Builder::new().name(format!("pipelines: {step:?}")).stack_size(16 << 20);
                thread.spawn(move || shared.work_at(step, &*work))?;
            }
        }
        Ok(Self { shared })
    }

    pub fn ask(&self, pipeline: Pipeline, was_drawn_before: bool) {
        self.shared.line().ask(pipeline, was_drawn_before);
        self.shared.changed.notify_all();
    }

    pub fn miss(&self, pipeline: Pipeline) {
        self.shared.line().miss(pipeline);
    }

    pub fn forget(&self, pipeline: Pipeline) {
        self.shared.line().forget(pipeline);
    }

    pub fn counts(&self) -> Counts {
        self.shared.line().counts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;

    const CONVERTERS: NonZeroUsize = NonZeroUsize::new(3).unwrap();

    struct Steps {
        converting: AtomicU64,
        made: Mutex<Sender<(Pipeline, bool)>>,
    }

    impl Work for Steps {
        fn run(&self, pipeline: Pipeline, step: Step) -> Option<Step> {
            match step {
                Step::Translate => Some(if pipeline.is_multiple_of(3) { Step::Make } else { Step::Convert }),
                Step::Convert => {
                    let beside_it = self.converting.fetch_add(1, Ordering::SeqCst);
                    std::thread::yield_now();
                    self.converting.fetch_sub(1, Ordering::SeqCst);
                    assert!(beside_it < CONVERTERS.get() as u64);
                    Some(Step::Make)
                }
                Step::Make => {
                    self.made.lock().unwrap().send((pipeline, true)).unwrap();
                    None
                }
            }
        }
    }

    #[test]
    fn every_pipeline_is_made_once_and_no_more_are_converted_at_once_than_asked() {
        const COUNT: u64 = 300;
        let (made, made_ones) = channel();
        let workshop = Workshop::open(Arc::new(Steps { converting: AtomicU64::new(0), made: Mutex::new(made) }), CONVERTERS).unwrap();
        (0..COUNT).for_each(|pipeline| workshop.ask(pipeline, false));
        let mut seen: Vec<_> = (0..COUNT).map(|_| made_ones.recv_timeout(Duration::from_secs(20)).unwrap().0).collect();
        seen.sort_unstable();
        assert!(seen.into_iter().eq(0..COUNT));
    }
}
