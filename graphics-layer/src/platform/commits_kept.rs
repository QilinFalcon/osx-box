//! The last commits by their pieces, kept so that a commit the GPU reports an error for can be
//! named: the error comes later, by the commit's number alone. Always on: one short list a
//! commit.
use graphics_layer_metal::native_library::{PieceOfACommit, said_of_the_pieces};
use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

/// How many commits are kept. Not measured: at the GPU timeout of run 28 the queue stood 42
/// commits behind when the error came.
const MOST_KEPT: usize = 512;

#[derive(Debug, Default)]
pub(super) struct CommitsKept {
    /// By number; the numbers of two threads may come out of order.
    kept: Mutex<VecDeque<(u64, Vec<PieceOfACommit>)>>,
}

impl CommitsKept {
    pub(super) fn keep(&self, commit: u64, pieces: Vec<PieceOfACommit>) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.len() == MOST_KEPT {
            kept.pop_front();
        }
        kept.push_back((commit, pieces));
    }

    /// The commit `commit` in words: its pieces with kind and place, or why none are known.
    pub(super) fn said_of(&self, commit: u64) -> String {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        match kept.iter().find(|(number, _)| *number == commit) {
            Some((_, pieces)) => format!("commit {commit} of {}", said_of_the_pieces(pieces)),
            None if kept.front().is_some_and(|(oldest, _)| commit < *oldest) => {
                format!("commit {commit}, whose pieces are kept no longer (the last {MOST_KEPT} commits are)")
            }
            None => format!("commit {commit}, whose pieces were not kept (a copy made for the frame book's pictures)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(place: u64) -> PieceOfACommit {
        PieceOfACommit {
            kind: "render pass",
            place,
            word_count: 26,
        }
    }

    #[test]
    fn a_commit_is_said_by_its_pieces_while_it_is_among_the_last_kept() {
        let commits = CommitsKept::default();
        commits.keep(7, vec![pass(0x10), pass(0)]);
        assert_eq!(
            commits.said_of(7),
            "commit 7 of 2 pieces: 1 render pass from +0x10 (26 words), 2 render pass (26 words)"
        );
        assert!(commits.said_of(8).contains("were not kept"));
        for commit in 8..8 + MOST_KEPT as u64 {
            commits.keep(commit, Vec::new());
        }
        assert!(commits.said_of(7).contains("kept no longer"), "the oldest went for the newest");
        assert_eq!(commits.said_of(8), "commit 8 of 0 pieces");
    }
}
