//! The rows of the report: what the book, the notes and the bringing thread counted, and the
//! time the game's calls spent waiting and untiling.
use super::*;

/// Time the game's calls spent on something, in all and the longest once.
#[derive(Default)]
pub(super) struct Spent {
    pub(super) times: u64,
    pub(super) in_all: Duration,
    pub(super) longest: Duration,
}

impl Spent {
    pub(super) fn add(&mut self, once: Duration) {
        self.times += 1;
        self.in_all += once;
        self.longest = self.longest.max(once);
    }

    pub(super) fn microseconds(&self) -> [u64; 2] {
        [self.in_all.as_micros() as u64, self.longest.as_micros() as u64]
    }
}

impl Shared {
    /// The rounds whose lists are among those up to `finished` are what programs read now.
    pub(super) fn entries_were_changed_up_to(&mut self, finished: ListNumber) {
        while self.not_shown.front().is_some_and(|(list, _)| *list <= finished) {
            let (_, brought) = self.not_shown.pop_front().expect("looked at above");
            let shown = Instant::now();
            for brought in &brought {
                self.from_a_rewrite_to_the_entry.add(shown - brought.written);
                if let Some(trace) = &mut self.trace {
                    trace.shown(brought, shown);
                }
            }
        }
    }
}

impl Layer {
    pub(super) fn report(&self) -> StageReport {
        let shared = self.shared();
        let [waited_in_all, waited_longest] = shared.waited_for_the_bringing.microseconds();
        let [untiled_in_all, untiled_longest] = shared.untiled_in_the_call.microseconds();
        let [to_the_commit_in_all, to_the_commit_longest] = shared.from_a_rewrite_to_the_commit.microseconds();
        let [to_the_entry_in_all, to_the_entry_longest] = shared.from_a_rewrite_to_the_entry.microseconds();
        let [planning_in_all, planning_longest] = shared.planning.microseconds();
        let [hands_in_all, hands_longest] = shared.waited_for_the_hands.microseconds();
        let [committing_in_all, committing_longest] = shared.committing.microseconds();
        let now = [
            (
                "from a view's rewrite to the entry programs read: how many",
                shared.from_a_rewrite_to_the_entry.times,
            ),
            (
                "from a view's rewrite to the entry programs read: microseconds in all",
                to_the_entry_in_all,
            ),
            (
                "from a view's rewrite to the entry programs read: microseconds, the longest",
                to_the_entry_longest,
            ),
            (
                "from a view's rewrite to the commit of the list with its levels: microseconds in all",
                to_the_commit_in_all,
            ),
            (
                "from a view's rewrite to the commit of the list with its levels: microseconds, the longest",
                to_the_commit_longest,
            ),
            ("rounds that brought levels", shared.planning.times),
            ("such rounds, tiles and staging: microseconds in all", planning_in_all),
            ("such rounds, tiles and staging: microseconds, the longest", planning_longest),
            ("such rounds, waiting for the hands that untile: microseconds in all", hands_in_all),
            ("such rounds, waiting for the hands that untile: microseconds, the longest", hands_longest),
            ("such rounds, the commit: microseconds in all", committing_in_all),
            ("such rounds, the commit: microseconds, the longest", committing_longest),
            ("the game's call waited for the bringing thread: microseconds in all", waited_in_all),
            (
                "the game's call waited for the bringing thread: microseconds, the longest wait",
                waited_longest,
            ),
            ("untiled inside the game's call: microseconds in all", untiled_in_all),
            ("untiled inside the game's call: microseconds, the longest call", untiled_longest),
            ("named by a take-in or a swap-in and not given back", shared.named.len() as u64),
            ("noted and not brought yet", shared.noted.len() as u64),
            ("noted and waiting for room on the device", shared.waiting_for_room.len() as u64),
        ];
        StageReport {
            name: NAME.to_string(),
            counts: shared
                .said
                .counts()
                .into_iter()
                .chain(shared.counts.iter().map(|(what, count)| (*what, *count)))
                .chain(shared.counts_of_the_bringing.iter().copied())
                .chain(shared.counts_in_place.iter().copied())
                .chain(crate::live::pages_the_gpu_reads::counts())
                .chain(now)
                .chain(super::described::counts())
                .collect(),
            first_difference: None,
        }
    }
}
