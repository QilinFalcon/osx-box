//! What the steps of the layer's lists found in the game's records of counts, for the report:
//! how many were beyond a bound (`crate::translation::record_bounds`) and ran nothing, and
//! the first of them with the place of their piece of work and their numbers. A record is
//! written by the GPU, so only the GPU sees it; the steps count where they copy it.
use crate::report::StageReport;
use graphics_layer_metal::native_library::step_counts::{FirstOne, Found, StepCounts};
use std::fmt::Write;

const NAME: &str = "records of counts bounded on the GPU";

fn form_said(form: u32) -> &'static str {
    match form {
        0 => "three counts multiplied",
        1 => "a draw",
        2 => "an indexed draw",
        3 => "a row of mesh threadgroups",
        4 => "a dispatch",
        _ => "a form not known here",
    }
}

fn said_of(one: &FirstOne) -> String {
    let found = match one.found {
        Found::BeyondABound => "beyond its bound, ran nothing",
        Found::ARowAboveTheWatchedCount => "a row above the watched count, drawn as it is",
        Found::BeyondTheBudgetOfItsList => "beyond the budget of its list, ran nothing (the fourth number: threads the list had run)",
    };
    let [first, second, third, fourth] = one.numbers;
    let place = match one.place {
        0 => "a piece with no place".to_string(),
        place => format!("+{place:#x}"),
    };
    format!(
        "{place}: the record of {} ({first}, {second}, {third}, {fourth}) {found}",
        form_said(one.form)
    )
}

fn report_of(counts: &StepCounts) -> StageReport {
    let mut first_ones = String::new();
    for one in &counts.first_ones {
        let _ = write!(
            first_ones,
            "{}{}",
            if first_ones.is_empty() { "the first found: " } else { "; " },
            said_of(one)
        );
    }
    StageReport {
        name: NAME.to_string(),
        counts: vec![
            (
                "RECORDS BEYOND A BOUND, which ran nothing (expected 0)",
                u64::from(counts.records_over_the_bound),
            ),
            (
                "RECORDS OF DISPATCHES BEYOND THE BUDGET OF THEIR LIST, which ran nothing (expected 0)",
                u64::from(counts.records_beyond_the_budget),
            ),
            (
                "rows of mesh threadgroups above the watched count of 65,535, drawn as they are",
                u64::from(counts.rows_above_the_watched),
            ),
            (
                "the greatest row of mesh threadgroups within the bound",
                u64::from(counts.greatest_row),
            ),
            (
                "draws of rectangles given no threadgroups: more than a mesh draw may have",
                u64::from(counts.cut_draws),
            ),
            (
                "the most threads one record of a dispatch asked for",
                u64::from(counts.most_threads_of_a_record),
            ),
            (
                "the most threads the dispatches by records of one list ran",
                u64::from(counts.most_threads_of_a_list),
            ),
            (
                "records found beyond a bound, above the watched count or beyond the budget, in all",
                u64::from(counts.found),
            ),
        ],
        first_difference: (!first_ones.is_empty()).then_some(first_ones),
    }
}

/// Nothing before the layer's queues stand.
pub fn report() -> Option<StageReport> {
    let counts = crate::platform::start::started()?.queue.library().step_counts()?;
    Some(report_of(&counts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_records_found_are_said_with_place_form_and_numbers() {
        let counts = StepCounts {
            records_over_the_bound: 1,
            rows_above_the_watched: 1,
            greatest_row: 70_000,
            found: 2,
            first_ones: vec![
                FirstOne {
                    found: Found::BeyondABound,
                    form: 3,
                    place: 0x5215856,
                    numbers: [0xdead_beef, 0, 0, 0],
                },
                FirstOne {
                    found: Found::ARowAboveTheWatchedCount,
                    form: 3,
                    place: 0,
                    numbers: [70_000, 0, 0, 0],
                },
            ],
            ..StepCounts::default()
        };
        let report = report_of(&counts);
        assert!(
            report
                .counts
                .contains(&("RECORDS BEYOND A BOUND, which ran nothing (expected 0)", 1))
        );
        assert!(
            report
                .counts
                .contains(&("the greatest row of mesh threadgroups within the bound", 70_000))
        );
        assert_eq!(
            report.first_difference.as_deref(),
            Some(
                "the first found: +0x5215856: the record of a row of mesh threadgroups (3735928559, 0, 0, 0) beyond its bound, ran nothing; \
                 a piece with no place: the record of a row of mesh threadgroups (70000, 0, 0, 0) a row above the watched count, drawn as it is"
            )
        );
        assert_eq!(report_of(&StepCounts::default()).first_difference, None);
    }
}
