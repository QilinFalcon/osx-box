//! What the steps of the lists count on the GPU, and the first records they found beyond a
//! bound, as the native side lays them out (`native/metal4_pass_steps.h`).
use std::sync::atomic::{AtomicU32, Ordering};

pub const WORD_COUNT: usize = 74;
const FIRST_ONES: usize = 8;
const MOST_FIRST_ONES: usize = 8;
const WORDS_OF_A_FIRST_ONE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    BeyondABound,
    ARowAboveTheWatchedCount,
    BeyondTheBudgetOfItsList,
}

/// One record the steps found, of the first ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstOne {
    pub found: Found,
    /// The form of the record as its step was told it (`render_pass::RecordForm`); 4: the
    /// record of a dispatch.
    pub form: u32,
    /// The word of the recorder of its piece of work; 0: none was given.
    pub place: u64,
    /// The numbers of the record; for one beyond the budget its three counts and the threads
    /// its list had run before it.
    pub numbers: [u32; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepCounts {
    pub cut_draws: u32,
    pub records_over_the_bound: u32,
    pub rows_above_the_watched: u32,
    pub records_beyond_the_budget: u32,
    pub most_threads_of_a_record: u32,
    pub most_threads_of_a_list: u32,
    /// The greatest row of mesh threadgroups within the bound.
    pub greatest_row: u32,
    /// How many records were found in all; `first_ones` has the first of them.
    pub found: u32,
    pub first_ones: Vec<FirstOne>,
}

impl StepCounts {
    /// Read while the GPU may add: each word is whole, the words are not of one moment. A
    /// first one whose words the GPU has not written yet is left out.
    pub fn of_words(words: &[AtomicU32]) -> Option<Self> {
        if words.len() < WORD_COUNT {
            return None;
        }
        let word = |at: usize| words[at].load(Ordering::Relaxed);
        let found = word(7);
        let first_ones = (0..MOST_FIRST_ONES.min(found as usize))
            .filter_map(|index| {
                let at = FIRST_ONES + index * WORDS_OF_A_FIRST_ONE;
                let found = match word(at) {
                    1 => Found::BeyondABound,
                    2 => Found::ARowAboveTheWatchedCount,
                    3 => Found::BeyondTheBudgetOfItsList,
                    _ => return None,
                };
                Some(FirstOne {
                    found,
                    form: word(at + 1),
                    place: u64::from(word(at + 2)) | u64::from(word(at + 3)) << 32,
                    numbers: [word(at + 4), word(at + 5), word(at + 6), word(at + 7)],
                })
            })
            .collect();
        Some(Self {
            cut_draws: word(0),
            records_over_the_bound: word(1),
            rows_above_the_watched: word(2),
            records_beyond_the_budget: word(3),
            most_threads_of_a_record: word(4),
            most_threads_of_a_list: word(5),
            greatest_row: word(6),
            found,
            first_ones,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = include_str!("../../native/metal4_pass_steps.h");

    #[test]
    fn the_words_stand_where_the_header_counts_them() {
        for line in [
            "GRAPHICS_LAYER_STEP_COUNT_OF_CUT_DRAWS = 0",
            "GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_OVER_THE_BOUND = 1",
            "GRAPHICS_LAYER_STEP_COUNT_OF_ROWS_ABOVE_THE_WATCHED = 2",
            "GRAPHICS_LAYER_STEP_COUNT_OF_RECORDS_BEYOND_THE_BUDGET = 3",
            "GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_RECORD = 4",
            "GRAPHICS_LAYER_STEP_MOST_THREADS_OF_A_LIST = 5",
            "GRAPHICS_LAYER_STEP_GREATEST_ROW = 6",
            "GRAPHICS_LAYER_STEP_FIRST_ONES_FOUND = 7",
            "GRAPHICS_LAYER_STEP_FIRST_ONES = 8",
            "GRAPHICS_LAYER_STEP_MOST_FIRST_ONES = 8",
            "GRAPHICS_LAYER_STEP_WORDS_OF_A_FIRST_ONE = 8",
            "GRAPHICS_LAYER_STEP_WORD_COUNT = 74",
        ] {
            assert!(HEADER.contains(line), "{line}");
        }
    }

    #[test]
    fn the_first_ones_are_read_with_place_and_numbers_and_one_not_written_yet_is_left_out() {
        let words: Vec<AtomicU32> = (0..WORD_COUNT).map(|_| AtomicU32::new(0)).collect();
        let set = |at: usize, values: &[u32]| {
            for (index, value) in values.iter().enumerate() {
                words[at + index].store(*value, Ordering::Relaxed);
            }
        };
        set(0, &[1, 2, 3, 4, 5, 6, 70_000, 11]);
        set(8, &[2, 3, 0x5215856, 0x1, 70_000, 0, 0, 0]);
        set(16, &[1, 3, 0, 0, 0xdead_beef, 0, 0, 0]);
        set(24, &[3, 4, 9, 0, 8, 8, 8, 1 << 27]);
        let counts = StepCounts::of_words(&words).expect("enough words");
        assert_eq!((counts.cut_draws, counts.records_over_the_bound, counts.rows_above_the_watched), (1, 2, 3));
        assert_eq!((counts.records_beyond_the_budget, counts.greatest_row, counts.found), (4, 70_000, 11));
        assert_eq!(
            counts.first_ones,
            [
                FirstOne { found: Found::ARowAboveTheWatchedCount, form: 3, place: 0x1_0521_5856, numbers: [70_000, 0, 0, 0] },
                FirstOne { found: Found::BeyondABound, form: 3, place: 0, numbers: [0xdead_beef, 0, 0, 0] },
                FirstOne { found: Found::BeyondTheBudgetOfItsList, form: 4, place: 9, numbers: [8, 8, 8, 1 << 27] },
            ],
            "eight are kept of the eleven found, and five of them are not written yet"
        );
        assert_eq!(StepCounts::of_words(&words[..WORD_COUNT - 1]), None);
    }
}
