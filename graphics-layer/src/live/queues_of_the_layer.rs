//! The report part `queues_of_the_layer`: what the game's queues and the one Metal queue stand
//! at now. Per queue of the game what was handed in and what waits for what and since when;
//! of the Metal queue the commits made and run and the error of a commit in Metal's words; of
//! the native library the calls standing inside it. The same line goes to the report file
//! and, when nothing is shown any more, to whoever reads what the run prints
//! (`super::standstill`).
use crate::platform::start::started;
use crate::report::{StageReport, count_name_kept_once};
use crate::submission::lists_of_the_game::OutOfOrder;
use crate::submission::state_of_the_queues::StateOfTheQueues;
use crate::submission::submitter::Stopped;
use graphics_layer_metal::native_library::{CallsInside, calls_inside_now};
use std::fmt::Write as _;

pub const NAME: &str = "queues_of_the_layer";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stand {
    /// Nothing while a call holds the game's queues.
    pub of_the_game: Option<(StateOfTheQueues, Option<Stopped>)>,
    /// Commits made on the Metal queue, the layer's own lists and the frames among them.
    pub commits_made: u64,
    pub commits_run: u64,
    /// The first commit that ended in an error, by its pieces, and what Metal said of it.
    pub error_of_a_commit: Option<String>,
    pub inside_the_library: CallsInside,
    pub lists_out_of_order: OutOfOrder,
}

impl Stand {
    /// One line.
    pub fn text(&self) -> String {
        let inside = self.inside_the_library;
        let mut text = format!(
            "Metal queue: commits made {}, run {}; pipelines being made now {} (come back so far {}; how many wait in front of the maker the layer does not see), calls inside the native library: commits {}, frames being shown {}, others {}",
            self.commits_made,
            self.commits_run,
            inside.pipelines_being_made,
            inside.pipelines_come_back,
            inside.commits,
            inside.frames_being_shown,
            inside.others
        );
        if let Some(error) = &self.error_of_a_commit {
            let _ = write!(text, "; A COMMIT ENDED IN AN ERROR: {error}");
        }
        match &self.of_the_game {
            None => text.push_str("; THE GAME'S QUEUES ARE HELD BY A CALL (a commit being encoded, or a payment)"),
            Some((state, stopped)) => {
                if let Some(why) = stopped {
                    let _ = write!(text, "; THE LAYER COMMITS NOTHING MORE: {why:?}");
                }
                let _ = write!(text, "; {}", state.text());
            }
        }
        text
    }

    fn counts(&self) -> Vec<(&'static str, u64)> {
        let inside = self.inside_the_library;
        let mut counts = vec![
            ("commits made on the Metal queue", self.commits_made),
            ("commits the GPU has run", self.commits_run),
            (
                "A COMMIT ENDED IN AN ERROR (1; the commit, its pieces and Metal's words are in the state line)",
                u64::from(self.error_of_a_commit.is_some()),
            ),
            ("pipelines being made now", inside.pipelines_being_made),
            ("calls to make a pipeline come back", inside.pipelines_come_back),
            ("commits inside the native library now", inside.commits),
            ("frames being shown inside the native library now", inside.frames_being_shown),
            (
                "WORK PUT FOR A LIST AFTER ITS CLOSE, before it was submitted (a pass held by another thread than the one that closed)",
                self.lists_out_of_order.put_after_the_close,
            ),
            (
                "WORK PUT FOR A LIST AFTER IT WAS SUBMITTED: it runs with the next submission or never",
                self.lists_out_of_order.put_after_the_submission,
            ),
            (
                "LISTS BEGUN ANEW HOLDING WORK NEVER SUBMITTED, which is dropped",
                self.lists_out_of_order.begun_anew_holding_work,
            ),
        ];
        let Some((state, stopped)) = &self.of_the_game else { return counts };
        counts.push(("THE LAYER COMMITS NOTHING MORE (1)", u64::from(stopped.is_some())));
        counts.push(("values and fences owed for commits still running", state.owed as u64));
        for queue in &state.queues {
            let named = |what: &str| count_name_kept_once(format!("queue {}: {what}", queue.name.0));
            counts.push((named("lists handed in"), queue.lists_handed_in));
            counts.push((named("signals handed in"), queue.signals_handed_in));
            counts.push((named("waiting now"), queue.waiting as u64));
            if let Some(signal) = queue.last_signal {
                counts.push((named("value its fence was asked to last"), signal.asked));
                counts.push((named("value that fence stands at"), signal.reached));
            }
        }
        counts
    }
}

/// Nothing before the layer's own side has started.
pub fn stand_now() -> Option<Stand> {
    let started = started()?;
    let progress = started.queue.library().progress();
    Some(Stand {
        of_the_game: started.queues.state(),
        commits_made: started.queue.last_commit(),
        commits_run: progress.finished_commit,
        error_of_a_commit: started.queue.error_of_a_commit(),
        inside_the_library: calls_inside_now(),
        lists_out_of_order: started.queues.lists.out_of_order(),
    })
}

pub fn report_of(stand: &Stand) -> StageReport {
    StageReport {
        name: NAME.to_string(),
        counts: stand.counts(),
        first_difference: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submission::order::GameQueue;
    use crate::submission::owed::{CommitNumber, Fence};
    use crate::submission::state_of_the_queues::{LastSignal, StateOfAQueue};
    use std::time::Duration;

    fn stand() -> Stand {
        let queue = StateOfAQueue {
            name: GameQueue(2),
            lists_handed_in: 9,
            signals_handed_in: 4,
            taken: 13,
            waiting: 0,
            first_waits: None,
            last_signal: Some(LastSignal {
                fence: Fence(0x10),
                asked: 7974,
                reached: 7973,
                asked_before: Duration::from_secs(5),
            }),
        };
        Stand {
            of_the_game: Some((
                StateOfTheQueues {
                    queues: vec![queue],
                    owed: 0,
                    first_owed_for: None,
                    last_commit: CommitNumber(40),
                },
                None,
            )),
            commits_made: 41,
            commits_run: 41,
            error_of_a_commit: None,
            inside_the_library: CallsInside {
                pipelines_being_made: 8,
                pipelines_come_back: 409,
                ..CallsInside::default()
            },
            lists_out_of_order: OutOfOrder::default(),
        }
    }

    #[test]
    fn the_line_says_the_metal_queue_the_pipelines_and_the_fence_that_stands() {
        let text = stand().text();
        assert!(
            text.starts_with("Metal queue: commits made 41, run 41; pipelines being made now 8 (come back so far 409;"),
            "{text}"
        );
        assert!(text.ends_with("FENCE 0x10 ASKED TO 7974 5.0 s AGO STANDS AT 7973"), "{text}");
    }

    #[test]
    fn an_error_of_a_commit_is_said_in_metals_words_on_the_one_line() {
        let failed = Stand {
            error_of_a_commit: Some("commit 9 of 0 pieces; in Metal's words: Error Code=3".to_string()),
            of_the_game: None,
            ..stand()
        };
        let text = failed.text();
        assert!(
            text.contains(
                "A COMMIT ENDED IN AN ERROR: commit 9 of 0 pieces; in Metal's words: Error Code=3; THE GAME'S QUEUES ARE HELD BY A CALL"
            ),
            "{text}"
        );
        assert!(!text.contains('\n'));
        assert!(report_of(&failed).counts.contains(&(
            "A COMMIT ENDED IN AN ERROR (1; the commit, its pieces and Metal's words are in the state line)",
            1
        )));
    }

    #[test]
    fn the_counts_name_each_queue_of_the_game() {
        let counts = report_of(&stand()).counts;
        assert!(counts.contains(&("queue 2: value its fence was asked to last", 7974)));
        assert!(counts.contains(&("queue 2: value that fence stands at", 7973)));
        assert!(counts.contains(&("pipelines being made now", 8)));
    }
}
