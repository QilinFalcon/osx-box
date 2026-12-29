//! What is said of a commit when it goes wrong: its pieces by kind and place, and, where the
//! native code faulted while encoding it, how far it had come. Wine hands such a fault back
//! to the caller as a status, with the native stack gone; the native side writes where it is
//! into the words of the call as it goes (`native/metal4_where_a_commit_is.h`).
use super::{Entry, Work};
use std::fmt::Write;

/// One piece of a commit, as much as is said of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceOfACommit {
    pub kind: &'static str,
    /// The word of its recorder (`RecordedList::place`); 0: none was given.
    pub place: u64,
    pub word_count: usize,
}

impl PieceOfACommit {
    pub fn of(work: &Work) -> Self {
        let (kind, place, word_count) = match work {
            Work::Compute(list) => ("dispatches and copies", list.place(), list.words().len()),
            Work::Pass(list) => ("render pass", list.place(), list.words().len()),
            Work::Upscale(..) => ("upscale", 0, 0),
        };
        Self { kind, place, word_count }
    }

    pub fn said(&self) -> String {
        match self.place {
            0 => format!("{} ({} words)", self.kind, self.word_count),
            place => format!("{} from +{place:#x} ({} words)", self.kind, self.word_count),
        }
    }
}

/// The pieces in their order, numbered from 1.
pub fn said_of_the_pieces(pieces: &[PieceOfACommit]) -> String {
    let mut said = format!("{} pieces", pieces.len());
    for (index, piece) in pieces.iter().enumerate() {
        let _ = write!(said, "{} {} {}", if index == 0 { ":" } else { "," }, index + 1, piece.said());
    }
    said
}

/// Where the encoding of a commit was, as the native side left it (`SeamsWhereACommitIs`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WhereACommitIs {
    pub work: u64,
    pub word: u64,
    pub command: u64,
    pub handle: u64,
}

/// The status Wine gives for a fault of the native code that read or wrote memory it may not.
const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// Why a call into the native library did not come back with 0.
pub(super) fn said_of_a_status(entry: Entry, status: i32) -> String {
    let status = status as u32;
    let meaning = match status {
        ACCESS_VIOLATION => "an access violation inside the native code",
        _ => "not a fault this file knows: the library may have no such entry",
    };
    format!("the entry {entry:?} of the native library did not come back: Wine gave the status {status:#010x} ({meaning})")
}

/// How far a commit of `pieces` had come when the native code faulted.
pub(super) fn said_of_where_a_commit_was(at: WhereACommitIs, pieces: &[PieceOfACommit]) -> String {
    let count = pieces.len() as u64;
    let Some(piece) = at.work.checked_sub(1).and_then(|index| pieces.get(index as usize)) else {
        return match at.work {
            0 => format!("before the first of its {count} pieces was encoded"),
            _ => format!("all its {count} pieces were encoded: the command buffer was being committed to the queue"),
        };
    };
    let command = match at.word {
        0 => "before its first command".to_string(),
        word => format!("at the command of kind {} that begins at word {} behind the header", at.command, word - 1),
    };
    let handle = match at.handle {
        0 => "no handle looked up for it yet".to_string(),
        handle => format!("the last handle looked up for it {handle:#x}"),
    };
    format!("at piece {} of {count}, {}, {command}, {handle}", at.work, piece.said())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIECES: [PieceOfACommit; 2] = [
        PieceOfACommit { kind: "dispatches and copies", place: 0, word_count: 63 },
        PieceOfACommit { kind: "render pass", place: 0x4fd1d68, word_count: 82 },
    ];

    #[test]
    fn the_pieces_of_a_commit_are_said_in_order_with_kind_and_place() {
        assert_eq!(
            said_of_the_pieces(&PIECES),
            "2 pieces: 1 dispatches and copies (63 words), 2 render pass from +0x4fd1d68 (82 words)"
        );
    }

    #[test]
    fn a_fault_says_the_piece_the_command_and_the_handle_the_encoder_was_at() {
        let at = WhereACommitIs { work: 2, word: 41, command: 9, handle: 0x7cae1da800 };
        assert_eq!(
            said_of_where_a_commit_was(at, &PIECES),
            "at piece 2 of 2, render pass from +0x4fd1d68 (82 words), at the command of kind 9 that begins at word 40 behind the header, \
             the last handle looked up for it 0x7cae1da800"
        );
        let at = WhereACommitIs { work: 1, ..Default::default() };
        assert!(said_of_where_a_commit_was(at, &PIECES).ends_with("before its first command, no handle looked up for it yet"));
    }

    #[test]
    fn a_fault_outside_the_pieces_says_whether_it_was_before_them_or_at_the_commit() {
        assert_eq!(
            said_of_where_a_commit_was(WhereACommitIs::default(), &PIECES),
            "before the first of its 2 pieces was encoded"
        );
        let at = WhereACommitIs { work: 3, ..Default::default() };
        assert!(said_of_where_a_commit_was(at, &PIECES).starts_with("all its 2 pieces were encoded"));
    }

    #[test]
    fn the_status_of_an_access_violation_is_named_with_its_entry() {
        let said = said_of_a_status(Entry::Commit, -1073741819);
        assert!(said.contains("entry Commit") && said.contains("0xc0000005") && said.contains("access violation"), "{said}");
        assert!(said_of_a_status(Entry::Show, 2).contains("no such entry"));
    }
}
