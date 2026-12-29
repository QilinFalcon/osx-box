//! The book of the game's memory as the ray structures ask it for the vertices and indices a
//! build reads, with every range it does not give counted by why: a first byte the book does
//! not hold, or a range that runs past the piece it begins in, by the few bytes a range is
//! rounded up to whole words or by more, and whether the book holds the memory behind that
//! piece at all. Only the book's public questions are asked.
//!
//! Read or written is the same here: the buffer is the game's own pages, so the game reads at
//! its address what the GPU wrote.
use super::memory_of_the_game::{for_the_gpu, piece_for_the_gpu};
use crate::memory::book::NotForTheGpu;
use crate::pass::host::BytesOfTheGame;
use crate::rays::base::UseOnTheGpu;
use crate::rays::base_over_the_library::GameMemoryOnTheGpu;
use crate::rays::memory::GameRange;
use crate::report::StageReport;
use graphics_layer_metal::GpuAddress;
use std::sync::atomic::{AtomicU64, Ordering};

/// The kernel reads whole words of four bytes: a range of 16-bit indices or of packed indices
/// is asked rounded up, at most this far past the bytes the game named.
const MOST_BYTES_OF_ROUNDING: u64 = 3;

const NAMES: [&str; 6] = [
    "ranges given",
    "NOT GIVEN: the first byte is in no commit and no view of a section",
    "NOT GIVEN: ends at most 3 bytes past its piece (the rounding to whole words), the book holds nothing behind the piece",
    "NOT GIVEN: ends at most 3 bytes past its piece (the rounding to whole words), another piece of the book follows",
    "NOT GIVEN: ends more than 3 bytes past its piece, the book holds nothing behind the piece",
    "NOT GIVEN: ends more than 3 bytes past its piece, another piece of the book follows",
];
const GIVEN: usize = 0;
const IN_NO_MEMORY: usize = 1;

static COUNTS: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

/// The row of a range that begins in `piece` and does not lie whole in it. `another_follows`:
/// the book holds the byte behind the piece.
fn row_of_a_range_past_its_piece(range: GameRange, piece: BytesOfTheGame, another_follows: bool) -> usize {
    let end_of_the_piece = piece.address.saturating_add(piece.byte_count);
    let past = range.address.saturating_add(range.byte_count).saturating_sub(end_of_the_piece);
    2 + 2 * usize::from(past > MOST_BYTES_OF_ROUNDING) + usize::from(another_follows)
}

fn row_of_a_range_not_given(range: GameRange, why: NotForTheGpu) -> usize {
    let piece = match why {
        NotForTheGpu::InNoMemoryOfTheBook => None,
        NotForTheGpu::RunsIntoNoMemory | NotForTheGpu::RunsIntoAnotherBuffer | NotForTheGpu::RunsIntoPagesThatDoNotFollow => {
            piece_for_the_gpu(range.address)
        }
    };
    let Some(piece) = piece else { return IN_NO_MEMORY };
    let behind = piece.bytes.address.saturating_add(piece.bytes.byte_count);
    row_of_a_range_past_its_piece(range, piece.bytes, piece_for_the_gpu(behind).is_some())
}

pub struct RayInputsOfTheBook;

impl GameMemoryOnTheGpu for RayInputsOfTheBook {
    fn resident(&mut self, range: GameRange, _: UseOnTheGpu) -> Option<GpuAddress> {
        let given = for_the_gpu(BytesOfTheGame {
            address: range.address,
            byte_count: range.byte_count,
        });
        let row = match given {
            Ok(_) => GIVEN,
            Err(why) => row_of_a_range_not_given(range, why),
        };
        COUNTS[row].fetch_add(1, Ordering::Relaxed);
        given.ok()
    }
}

pub fn report() -> Option<StageReport> {
    let counts: Vec<(&'static str, u64)> = NAMES
        .into_iter()
        .zip(COUNTS.iter().map(|count| count.load(Ordering::Relaxed)))
        .collect();
    counts.iter().any(|(_, count)| *count != 0).then(|| StageReport {
        name: "ray_inputs_of_the_book".to_string(),
        counts,
        first_difference: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIECE: BytesOfTheGame = BytesOfTheGame {
        address: 0x1_0000,
        byte_count: 0x1000,
    };

    fn ending(past_the_piece: u64) -> GameRange {
        GameRange {
            address: 0x1_0ff0,
            byte_count: 0x10 + past_the_piece,
        }
    }

    #[test]
    fn a_range_past_its_piece_is_counted_by_how_far_and_by_what_follows() {
        let rows = [(2, false), (3, true), (4, false), (0x2000, true)]
            .map(|(past, follows)| NAMES[row_of_a_range_past_its_piece(ending(past), PIECE, follows)]);
        assert!(rows[0].contains("at most 3 bytes") && rows[0].ends_with("nothing behind the piece"));
        assert!(rows[1].contains("at most 3 bytes") && rows[1].ends_with("another piece of the book follows"));
        assert!(rows[2].contains("more than 3 bytes") && rows[2].ends_with("nothing behind the piece"));
        assert!(rows[3].contains("more than 3 bytes") && rows[3].ends_with("another piece of the book follows"));
    }

    #[test]
    fn a_range_the_book_has_no_first_byte_of_is_its_own_row() {
        let range = GameRange {
            address: 0x7fff_0000_0000,
            byte_count: 12,
        };
        assert_eq!(row_of_a_range_not_given(range, NotForTheGpu::InNoMemoryOfTheBook), IN_NO_MEMORY);
    }
}
