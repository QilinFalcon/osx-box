//! How many calls stand inside the native library at this moment, by what they do there: a
//! pipeline in Metal's compiler, a commit being encoded, a frame waiting for its drawable.
//! Counted where every call enters (`NativeLibrary::enter`), for whoever must say why nothing
//! moves.
use super::Entry;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy)]
enum Doing {
    MakingAPipeline,
    Committing,
    ShowingAFrame,
    WaitingForTheGpu,
    Other,
}

const KIND_COUNT: usize = 5;

static INSIDE: [AtomicU64; KIND_COUNT] = [const { AtomicU64::new(0) }; KIND_COUNT];
static PIPELINES_MADE: AtomicU64 = AtomicU64::new(0);

const fn doing(entry: Entry) -> Doing {
    match entry {
        Entry::MakeComputePipeline | Entry::MakeRenderPipeline => Doing::MakingAPipeline,
        Entry::Commit => Doing::Committing,
        Entry::Show => Doing::ShowingAFrame,
        Entry::Wait => Doing::WaitingForTheGpu,
        _ => Doing::Other,
    }
}

/// One call, for as long as it is inside.
pub(super) struct Inside(Doing);

pub(super) fn entered(entry: Entry) -> Inside {
    let doing = doing(entry);
    INSIDE[doing as usize].fetch_add(1, Ordering::Relaxed);
    Inside(doing)
}

impl Drop for Inside {
    fn drop(&mut self) {
        INSIDE[self.0 as usize].fetch_sub(1, Ordering::Relaxed);
        if matches!(self.0, Doing::MakingAPipeline) {
            PIPELINES_MADE.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CallsInside {
    pub pipelines_being_made: u64,
    /// Calls to make a pipeline that have come back, made or refused.
    pub pipelines_come_back: u64,
    pub commits: u64,
    pub frames_being_shown: u64,
    /// Waits for a commit to have run; each ends by itself after the time it was given.
    pub waits_for_the_gpu: u64,
    pub others: u64,
}

pub fn calls_inside_now() -> CallsInside {
    let inside = |doing: Doing| INSIDE[doing as usize].load(Ordering::Relaxed);
    CallsInside {
        pipelines_being_made: inside(Doing::MakingAPipeline),
        pipelines_come_back: PIPELINES_MADE.load(Ordering::Relaxed),
        commits: inside(Doing::Committing),
        frames_being_shown: inside(Doing::ShowingAFrame),
        waits_for_the_gpu: inside(Doing::WaitingForTheGpu),
        others: inside(Doing::Other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counts are the process's, and other tests enter the library too: only what this
    /// test's own calls add is asked.
    #[test]
    fn a_call_is_counted_while_it_is_inside_and_a_pipeline_once_it_is_back() {
        let before = calls_inside_now();
        let (pipeline, frame) = (entered(Entry::MakeRenderPipeline), entered(Entry::Show));
        let during = calls_inside_now();
        assert!(during.pipelines_being_made >= 1 && during.frames_being_shown >= 1);
        drop((pipeline, frame));
        assert!(calls_inside_now().pipelines_come_back > before.pipelines_come_back);
    }
}
