//! The start of the layer's own side: one Metal queue over the native library, the game's
//! queues in front of it, and the thread that pays what the GPU has run.
use super::around_the_queues::AroundTheQueues;
use super::game_queues::GameQueues;
use super::games_window::GamesWindow;
use super::metal_queue::OneQueue;
use super::page_mappings::ShowPages;
use super::present::{Pictures, Presenting};
use crate::submission::lists_of_the_game::Moment;
use crate::submission::owed::CommitNumber;
use graphics_layer_metal::native_library::NativeLibrary;
use graphics_layer_metal::present::{PipelinesBeingMade, PresentResultWords};
use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;

pub type QueuesOfTheGame = GameQueues<&'static OneQueue, AroundTheQueues>;

static RESULTS_OF_THE_PRESENTS: PresentResultWords = PresentResultWords::new();
static STARTED: OnceLock<Started> = OnceLock::new();

/// What the first `start` made; nothing before it. For whoever is called by the game
/// without being handed it.
pub fn started() -> Option<Started> {
    STARTED.get().copied()
}

/// Everything stands as long as the process: the game keeps what it is given.
#[derive(Clone, Copy)]
pub struct Started {
    /// The queue lists of the layer's own go to as well (the levels of streamed textures).
    pub queue: &'static OneQueue,
    pub queues: &'static QueuesOfTheGame,
}

impl Started {
    /// The last moment up to which everything recorded into the game's lists has run on the
    /// GPU, by the queue's progress now.
    pub fn lists_run_by_now(&self) -> Moment {
        let finished = self.queue.library().progress().finished_commit;
        self.queues.lists_run.run_up_to(CommitNumber(finished))
    }
}

/// `show_pages`: who maps the game's memory, for the page mappings the game asks of a queue.
/// `pipelines`: how far the host is with the pipelines asked for, said beside the frame's rate.
pub fn start(
    library: NativeLibrary,
    pictures: &'static dyn Pictures,
    show_pages: ShowPages,
    pipelines: fn() -> PipelinesBeingMade,
) -> std::io::Result<Started> {
    let queue: &'static OneQueue = Box::leak(Box::new(OneQueue::new(library)));
    let around = AroundTheQueues {
        queue,
        presenting: Presenting::new(pictures, &RESULTS_OF_THE_PRESENTS, pipelines),
        window: GamesWindow::default(),
        show_pages,
        runs_of_pages_not_shown: AtomicU64::new(0),
    };
    let queues: &'static QueuesOfTheGame = Box::leak(Box::new(GameQueues::new(queue, around)));
    // In a trial of ways, way 3 is one commit a list, as before.
    // A GPU that has run dry gets the first list alone: 0.9 ms a frame less than all together (29 Dec, `first-1`).
    queues.commit_together_when(|| !crate::frame_book::trial::is_in_way(3), || true);
    std::thread::Builder::new()
        .name("seams paying".to_string())
        .spawn(|| queues.pay_until_stopped())?;
    let started = Started { queue, queues };
    let _ = STARTED.set(started);
    Ok(started)
}
